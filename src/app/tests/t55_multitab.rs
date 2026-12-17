//! 测试分组：T55：多标签页下的导出与插入（T24/T25 集成）

use super::key_event;
use super::run_shortcuts;
use super::t15_dir;
use super::t24_t25::tabs_dir;
use super::t24_t25::write_tab_file;
use super::t55_branch::t55_external_map;
use super::test_app;
use super::*;

// -----------------------------------------------------------------------
// T55：多标签页下的导出与插入（T24/T25 集成）
// -----------------------------------------------------------------------

fn t55_tab_xml_a() -> &'static str {
    r#"<map version="1.0.1"><node TEXT="A根"><node TEXT="A分支"><richcontent TYPE="NOTE"><html><head></head><body><p>A备注</p></body></html></richcontent><node TEXT="A子"/></node><node TEXT="A折叠" FOLDED="true"><node TEXT="A隐藏"/></node></node></map>"#
}

fn t55_tab_xml_b() -> &'static str {
    r#"<map version="1.0.1"><node TEXT="B根"><node TEXT="B分支"><richcontent TYPE="NOTE"><html><head></head><body><p>B备注</p></body></html></richcontent><node TEXT="B子"/></node></node></map>"#
}

/// T55：导出设置与导出字节只使用当前活动标签页的地图/选区/撤销栈；切换或关闭标签页会重置设置窗口。
#[test]
fn t55_多标签页导出使用活动文档并重置导出设置() {
    let ctx = Context::default();
    let dir = tabs_dir("export-tabs");
    let a_path = dir.join("a.mm");
    let b_path = dir.join("b.mm");
    std::fs::write(&a_path, t55_tab_xml_a()).unwrap();
    std::fs::write(&b_path, t55_tab_xml_b()).unwrap();
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));
    app.open_path_with_backup(&a_path, &ctx);
    app.open_path_with_backup(&b_path, &ctx);
    assert_eq!(app.tabs.entries.len(), 2);
    assert_eq!(app.tabs.active, 1, "B 应为活动标签页");

    // 活动标签页 B：分支导出只读 B 的地图与选区
    let b_branch = app.map.root.children[0].id;
    app.select_only(b_branch);
    let mut state = ExportDialogState::new(ExportKind::Opml);
    state.branch_only = true;
    let out = String::from_utf8(app.export_dialog_bytes(&state, None).unwrap()).unwrap();
    assert!(out.contains("text=\"B分支\""));
    assert!(out.contains("B备注"));
    assert!(!out.contains("A根") && !out.contains("A分支"));
    // T57：PDF 导出同样只作用于活动标签页（B），不串入另一标签页内容
    let pdf = app
        .export_dialog_bytes(&ExportDialogState::new(ExportKind::Pdf), None)
        .unwrap();
    let extracted = crate::export_pdf::debug_extract_text(&pdf);
    assert!(extracted.contains("B根") && extracted.contains("B分支"));
    assert!(!extracted.contains("A根") && !extracted.contains("A分支"));

    // 打开导出设置窗口后切换标签页：设置窗口被重置，不会带着旧文档范围继续导出
    app.open_export_dialog(ExportKind::Png);
    assert!(app.export_dialog.is_some());
    app.switch_tab(0, &ctx);
    assert_eq!(app.tabs.active, 0);
    assert!(app.export_dialog.is_none(), "切换标签页应重置导出设置");

    // 活动标签页 A：全图当前折叠导出不含 A 隐藏后代，也不串入 B 的内容
    let a_branch = app.map.root.children[0].id;
    app.select_only(a_branch);
    let mut whole = ExportDialogState::new(ExportKind::Html);
    whole.current_fold = true;
    let html = String::from_utf8(app.export_dialog_bytes(&whole, None).unwrap()).unwrap();
    assert!(html.contains("A根"));
    assert!(html.contains("A子"));
    assert!(
        !html.contains("A隐藏"),
        "A 当前折叠导出不应包含折叠隐藏的后代"
    );
    assert!(!html.contains("B根") && !html.contains("B分支"));
    // 分支导出只含 A 分支（根为 A分支，含 A子 与 A备注）
    let mut branch = ExportDialogState::new(ExportKind::Opml);
    branch.branch_only = true;
    let out = String::from_utf8(app.export_dialog_bytes(&branch, None).unwrap()).unwrap();
    assert!(out.contains("text=\"A分支\""));
    assert!(out.contains("A备注"));
    assert!(out.contains("text=\"A子\""));
    assert!(!out.contains("A根"));
    assert!(!out.contains("B根"));
    // 导出不改动 A 的选区/撤销栈/脏标记
    assert_eq!(app.selected, Some(a_branch));
    assert_eq!(app.undo.len(), 0);
    assert!(!app.dirty);

    // 切回 B：B 的选区与内容保持不变（T24），导出仍只读 B
    app.switch_tab(1, &ctx);
    assert_eq!(app.selected, Some(b_branch));
    assert_eq!(app.map.root.text, "B根");
    let out = String::from_utf8(app.export_dialog_bytes(&branch, None).unwrap()).unwrap();
    assert!(out.contains("text=\"B分支\""));
    assert!(!out.contains("A分支"));
    let pdf = app
        .export_dialog_bytes(&ExportDialogState::new(ExportKind::Pdf), None)
        .unwrap();
    let extracted = crate::export_pdf::debug_extract_text(&pdf);
    assert!(extracted.contains("B根") && !extracted.contains("A根"));

    // 关闭非活动标签页（A）时收起导出设置窗口；仅剩 B
    app.open_export_dialog(ExportKind::Markdown);
    app.close_tab_request(0, &ctx);
    assert!(
        app.export_dialog.is_none(),
        "关闭其他标签页也应重置导出设置"
    );
    assert_eq!(app.tabs.entries.len(), 1);
    assert_eq!(app.tabs.active, 0);
    assert_eq!(app.map.root.text, "B根");

    // 关闭活动标签页（B）同样重置；最后一个标签页关闭后回退为空白文档
    app.open_export_dialog(ExportKind::Svg);
    app.close_active_tab(&ctx);
    assert!(app.export_dialog.is_none(), "关闭活动标签页应重置导出设置");
    assert_eq!(app.tabs.entries.len(), 1);
    assert_eq!(app.map.root.text, "中心主题");

    // T52/T54 导入替换当前文档：导出设置重置，标签页与另一个标签页的文档状态保留（T24/T25）
    app.open_path_with_backup(&a_path, &ctx);
    app.open_path_with_backup(&b_path, &ctx);
    assert_eq!(app.tabs.entries.len(), 2);
    assert_eq!(app.tabs.active, 1);
    app.open_export_dialog(ExportKind::Html);
    app.start_text_import(
        dir.join("import.txt"),
        "导入根\n  导入子\n".as_bytes().to_vec(),
        ImportKind::Txt,
        &ctx,
    );
    assert!(
        app.export_dialog.is_none(),
        "导入替换当前文档应重置导出设置"
    );
    assert!(
        app.pending_text_decode(&ctx).is_none(),
        "导入完成后不应残留待处理的文本编码对话框"
    );
    assert_eq!(app.tabs.entries.len(), 2, "导入替换不应丢失其他标签页");
    assert_eq!(app.tabs.active, 1, "导入替换应留在当前标签页");
    assert_eq!(app.map.root.text, "导入根");
    assert_eq!(app.map.total_nodes(), 2);
    assert!(app.undo.is_empty());
    assert_eq!(app.file_path, None);
    assert!(app.dirty);
    // 另一个标签页 A 保持原内容；切回导入后的标签页，新内容仍在
    app.switch_tab(0, &ctx);
    assert_eq!(app.map.root.text, "A根");
    assert_eq!(app.map.total_nodes(), 5);
    app.switch_tab(1, &ctx);
    assert_eq!(app.map.root.text, "导入根");
    assert_eq!(app.tabs.entries.len(), 2);
    app.reset_transient_state();
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

/// T55：插入导图只修改当前活动标签页的文档（一次撤销可还原），不影响其他标签页的地图与撤销栈。
#[test]
fn t55_多标签页插入导图只改当前文档且撤销栈隔离() {
    let ctx = Context::default();
    let dir = tabs_dir("insert-tabs");
    let a_path = dir.join("a.mm");
    let b_path = dir.join("b.mm");
    std::fs::write(&a_path, t55_tab_xml_a()).unwrap();
    std::fs::write(&b_path, t55_tab_xml_b()).unwrap();
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));
    app.open_path_with_backup(&a_path, &ctx);
    app.open_path_with_backup(&b_path, &ctx);
    app.switch_tab(0, &ctx);
    assert_eq!(app.tabs.active, 0);
    let a_branch = app.map.root.children[0].id;
    app.select_only(a_branch);
    let a_total = app.map.total_nodes();
    let new_id = app
        .insert_external_map(t55_external_map())
        .expect("插入应成功");
    assert_eq!(app.map.total_nodes(), a_total + 2);
    assert_eq!(app.map.parent_of(new_id), Some(a_branch));
    assert_eq!(app.map.find(new_id).unwrap().text, "外部根");
    assert_eq!(app.undo.len(), 1);
    assert!(app.dirty);

    // 切到 B：B 的地图、撤销栈、脏标记与选区均未被 A 的插入改动
    app.switch_tab(1, &ctx);
    let b_root = app.map.root.id;
    assert_eq!(app.map.root.text, "B根");
    assert_eq!(app.map.total_nodes(), 3);
    assert!(app.undo.is_empty(), "插入导图不应改动其他标签页的撤销栈");
    assert!(!app.dirty);
    assert_eq!(app.selected, Some(b_root));
    let b_total = app.map.total_nodes();
    // 在 B 上导出也不包含 A 插入的子树
    let state = ExportDialogState::new(ExportKind::Markdown);
    let md = String::from_utf8(app.export_dialog_bytes(&state, None).unwrap()).unwrap();
    assert!(md.starts_with("# B根"));
    assert!(!md.contains("外部根"));

    // 切回 A：插入内容仍在且只有 A 的 1 条撤销记录；一步撤销只还原 A
    app.switch_tab(0, &ctx);
    assert_eq!(app.map.total_nodes(), a_total + 2);
    assert_eq!(app.undo.len(), 1);
    app.do_undo(&ctx);
    assert_eq!(app.map.total_nodes(), a_total);
    assert!(app.map.find(new_id).is_none());
    assert_eq!(app.undo.len(), 0);
    assert_eq!(app.redo.len(), 1);

    // B 再次切换仍保持原样
    app.switch_tab(1, &ctx);
    assert_eq!(app.map.total_nodes(), b_total);
    assert_eq!(app.map.root.text, "B根");
    assert!(app.undo.is_empty());
    // 在 B 上打开导出设置后切换标签页会被重置
    app.open_export_dialog(ExportKind::Png);
    app.switch_tab(0, &ctx);
    assert!(app.export_dialog.is_none());
    app.reset_transient_state();
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

/// T40：属性键值增删改、顺序、重名覆盖/追加与撤销/保存重开一致。
#[test]
fn t40_属性增删改顺序重名与撤销保存重开() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    app.select_only(a);

    // 空属性名拒绝，不产生撤销
    app.set_node_attribute(a, "  ", "x", AttributeDuplicatePolicy::Overwrite, &ctx);
    assert!(app.map.find(a).unwrap().attributes.is_empty());
    assert!(app.undo.is_empty());
    assert!(app.status.contains("不能为空"));

    app.set_node_attribute(
        a,
        " 优先级 ",
        "高",
        AttributeDuplicatePolicy::Overwrite,
        &ctx,
    );
    app.set_node_attribute(
        a,
        "状态",
        "进行中",
        AttributeDuplicatePolicy::Overwrite,
        &ctx,
    );
    app.set_node_attribute(a, "标签", "x", AttributeDuplicatePolicy::Append, &ctx);
    app.set_node_attribute(a, "标签", "y", AttributeDuplicatePolicy::Append, &ctx);
    assert_eq!(
        app.map.find(a).unwrap().attributes,
        vec![
            ("优先级".to_string(), "高".to_string()),
            ("状态".to_string(), "进行中".to_string()),
            ("标签".to_string(), "x".to_string()),
            ("标签".to_string(), "y".to_string()),
        ]
    );
    assert_eq!(app.undo.len(), 4);

    // 同名覆盖：无变化不产生撤销；有变化时合并重复项并保留首处位置
    app.set_node_attribute(a, "优先级", "高", AttributeDuplicatePolicy::Overwrite, &ctx);
    assert_eq!(app.undo.len(), 4, "属性未变化不应产生撤销");
    assert!(app.status.contains("未变化"));
    app.set_node_attribute(a, "标签", "z", AttributeDuplicatePolicy::Overwrite, &ctx);
    assert_eq!(
        app.map.find(a).unwrap().attributes,
        vec![
            ("优先级".to_string(), "高".to_string()),
            ("状态".to_string(), "进行中".to_string()),
            ("标签".to_string(), "z".to_string()),
        ]
    );
    assert_eq!(app.undo.len(), 5);

    // 顺序调整：上移/下移；越界不产生撤销
    app.move_node_attribute(a, 2, -1, &ctx);
    assert_eq!(
        app.map.find(a).unwrap().attributes,
        vec![
            ("优先级".to_string(), "高".to_string()),
            ("标签".to_string(), "z".to_string()),
            ("状态".to_string(), "进行中".to_string()),
        ]
    );
    assert_eq!(app.undo.len(), 6);
    app.move_node_attribute(a, 0, -1, &ctx);
    assert_eq!(app.undo.len(), 6);
    assert!(app.status.contains("无法移动"));

    // 行内编辑：空键拒绝；无变化不撤销；成功后可用撤销/重做恢复
    app.edit_node_attribute(a, 1, "  ", "q", &ctx);
    assert_eq!(app.map.find(a).unwrap().attributes[1].1, "z");
    assert_eq!(app.undo.len(), 6);
    app.edit_node_attribute(a, 1, "标签", "z", &ctx);
    assert_eq!(app.undo.len(), 6);
    app.edit_node_attribute(a, 1, "标签", "w", &ctx);
    assert_eq!(
        app.map.find(a).unwrap().attributes[1],
        ("标签".to_string(), "w".to_string())
    );
    assert_eq!(app.undo.len(), 7);
    app.do_undo(&ctx);
    assert_eq!(app.map.find(a).unwrap().attributes[1].1, "z");
    app.do_redo(&ctx);
    assert_eq!(app.map.find(a).unwrap().attributes[1].1, "w");

    // 保存重开一致：属性键值、重复项与顺序保持一致
    let xml = mm::to_xml(&app.map).unwrap();
    let reopened = mm::parse(xml.as_bytes()).unwrap();
    assert_eq!(
        reopened.root.children[0].attributes,
        app.map.find(a).unwrap().attributes
    );
    assert_eq!(mm::to_xml(&reopened).unwrap(), xml);

    // 删除单行后撤销恢复
    let before_remove = mm::to_xml(&app.map).unwrap();
    app.remove_node_attribute(a, 1, &ctx);
    assert_eq!(
        app.map.find(a).unwrap().attributes,
        vec![
            ("优先级".to_string(), "高".to_string()),
            ("状态".to_string(), "进行中".to_string()),
        ]
    );
    app.do_undo(&ctx);
    assert_eq!(mm::to_xml(&app.map).unwrap(), before_remove);
}

/// T40：批量赋值只作用于当前选区，一次撤销；重名策略与未变化节点不误写。
#[test]
fn t40_批量赋值仅作用于选中节点一次撤销() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    let c = app.map.add_child(root, "C", None).unwrap();

    app.select_only(a);
    app.toggle_select_node(b);
    app.assign_attribute_to_selected("负责人", "张三", AttributeDuplicatePolicy::Overwrite, &ctx);
    assert_eq!(app.map.find(a).unwrap().attributes.len(), 1);
    assert_eq!(app.map.find(b).unwrap().attributes.len(), 1);
    assert!(
        app.map.find(c).unwrap().attributes.is_empty(),
        "未选中的节点不得被修改"
    );
    assert_eq!(app.undo.len(), 1, "批量赋值只产生一次撤销");
    assert!(app.status.contains("已为 2 个节点赋值"));

    // c、a 单独赋不同值；随后对 a/b/c 覆盖为张三：a、c 变化，b 未变化
    app.select_only(c);
    app.assign_attribute_to_selected("负责人", "李四", AttributeDuplicatePolicy::Overwrite, &ctx);
    assert_eq!(
        app.map.find(c).unwrap().attributes[0],
        ("负责人".to_string(), "李四".to_string())
    );
    assert_eq!(app.undo.len(), 2);
    app.select_only(a);
    app.assign_attribute_to_selected("负责人", "李四", AttributeDuplicatePolicy::Overwrite, &ctx);
    assert_eq!(app.undo.len(), 3);
    app.select_only(a);
    app.toggle_select_node(b);
    app.toggle_select_node(c);
    app.assign_attribute_to_selected("负责人", "张三", AttributeDuplicatePolicy::Overwrite, &ctx);
    assert_eq!(app.undo.len(), 4);
    assert!(app.status.contains("已为 2 个节点赋值"), "{}", app.status);
    assert!(app.status.contains("1 个节点未变化"), "{}", app.status);
    for id in [a, b, c] {
        assert_eq!(
            app.map.find(id).unwrap().attribute_values("负责人"),
            vec!["张三"]
        );
    }
    app.do_undo(&ctx);
    assert_eq!(
        app.map.find(c).unwrap().attributes[0],
        ("负责人".to_string(), "李四".to_string())
    );
    assert_eq!(
        app.map.find(a).unwrap().attributes[0],
        ("负责人".to_string(), "李四".to_string())
    );

    // 追加策略允许重名
    app.select_only(a);
    app.toggle_select_node(b);
    app.assign_attribute_to_selected("标签", "x", AttributeDuplicatePolicy::Append, &ctx);
    app.assign_attribute_to_selected("标签", "y", AttributeDuplicatePolicy::Append, &ctx);
    assert_eq!(
        app.map.find(a).unwrap().attribute_values("标签"),
        vec!["x", "y"]
    );
    assert_eq!(
        app.map.find(b).unwrap().attribute_values("标签"),
        vec!["x", "y"]
    );
    assert!(app.map.find(c).unwrap().attribute_values("标签").is_empty());

    // 空键与空选区拒绝，不产生撤销
    let undo_before = app.undo.len();
    app.assign_attribute_to_selected(" ", "v", AttributeDuplicatePolicy::Overwrite, &ctx);
    app.clear_selection();
    app.assign_attribute_to_selected("k", "v", AttributeDuplicatePolicy::Overwrite, &ctx);
    assert_eq!(app.undo.len(), undo_before);
    assert!(app.status.contains("请先选择"));
}

/// T40：旧文件重复键在行编辑/追加/保存时保留；覆盖策略才合并重复项。
#[test]
fn t40_旧文件重复键与行编辑覆盖策略() {
    let ctx = Context::default();
    let xml = r#"<map version="1.0.1"><node TEXT="根"><node TEXT="旧"><attribute NAME="k" VALUE="v1"/><attribute NAME="a" VALUE="1"/><attribute NAME="k" VALUE="v2"/></node></node></map>"#;
    let mut app = test_app();
    app.map = mm::parse(xml.as_bytes()).unwrap();
    let old = app.map.root.children[0].id;
    app.select_only(old);
    let before = mm::to_xml(&app.map).unwrap();

    // 行编辑只改该行，不合并其它同名项；撤销恢复旧文件
    app.edit_node_attribute(old, 0, "k", "v3", &ctx);
    assert_eq!(
        app.map.find(old).unwrap().attributes,
        vec![
            ("k".to_string(), "v3".to_string()),
            ("a".to_string(), "1".to_string()),
            ("k".to_string(), "v2".to_string()),
        ]
    );
    app.do_undo(&ctx);
    assert_eq!(mm::to_xml(&app.map).unwrap(), before, "撤销应恢复旧重复键");

    // 追加策略保留同名重复项
    app.set_node_attribute(old, "k", "v3", AttributeDuplicatePolicy::Append, &ctx);
    assert_eq!(
        app.map.find(old).unwrap().attribute_values("k"),
        vec!["v1", "v2", "v3"]
    );

    // 覆盖策略才合并同名项并保留首处位置
    app.set_node_attribute(old, "k", "v4", AttributeDuplicatePolicy::Overwrite, &ctx);
    assert_eq!(
        app.map.find(old).unwrap().attributes,
        vec![
            ("k".to_string(), "v4".to_string()),
            ("a".to_string(), "1".to_string()),
        ]
    );
    // 保存重开仍一致
    let saved = mm::to_xml(&app.map).unwrap();
    let reopened = mm::parse(saved.as_bytes()).unwrap();
    assert_eq!(
        reopened.root.children[0].attributes,
        vec![
            ("k".to_string(), "v4".to_string()),
            ("a".to_string(), "1".to_string()),
        ]
    );
    // 删除全部同名键不误删其它键
    app.set_node_attribute(old, "k", "v5", AttributeDuplicatePolicy::Append, &ctx);
    app.remove_node_attributes_by_key(old, "k", &ctx);
    assert_eq!(
        app.map.find(old).unwrap().attributes,
        vec![("a".to_string(), "1".to_string())]
    );
}

/// T41：编辑只更新受影响节点；浏览/搜索/导出/折叠不改时间；撤销重做恢复；新节点补时间戳。
#[test]
fn t41_编辑仅更新受影响节点时间且浏览不变() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let a1 = app.map.add_child(a, "A1", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    let b1 = app.map.add_child(b, "B1", None).unwrap();
    const OLD_MS: &str = "1000000000000";
    const OLD_SEC: &str = "1000000000";
    for id in [root, a, a1, b, b1] {
        let node = app.map.find_mut(id).unwrap();
        node.created = Some(OLD_SEC.to_string());
        node.modified = Some(OLD_MS.to_string());
    }
    // 模拟加载旧文件后建立基线
    app.time_baseline = app.map.clone();
    let unchanged = |app: &FreemindApp, ids: &[NodeId]| {
        for id in ids {
            let node = app.map.find(*id).unwrap();
            assert_eq!(
                node.modified.as_deref(),
                Some(OLD_MS),
                "节点 {id} 的修改时间不应被非编辑操作改写"
            );
        }
    };

    // 选择、折叠/展开、浏览不改变任何节点时间
    app.select_only(a);
    app.toggle_fold(&ctx);
    assert!(app.map.find(a).unwrap().folded);
    unchanged(&app, &[root, a, a1, b, b1]);
    app.toggle_fold(&ctx);
    assert!(!app.map.find(a).unwrap().folded);
    unchanged(&app, &[root, a, a1, b, b1]);

    // 搜索与跳转不改变时间
    app.open_search();
    app.search.query = "B1".into();
    app.refresh_search(true);
    app.search_step(true);
    unchanged(&app, &[root, a, a1, b, b1]);
    app.close_search();

    // 导出不改时间
    let markdown = crate::export::to_markdown(&app.map);
    let opml = crate::export::to_opml(&app.map);
    let html = crate::export::to_html(&app.map);
    assert!(!markdown.is_empty() && !opml.is_empty() && !html.is_empty());
    for id in [root, a, a1, b, b1] {
        let node = app.map.find(id).unwrap();
        assert_eq!(node.created.as_deref(), Some(OLD_SEC));
        assert_eq!(node.modified.as_deref(), Some(OLD_MS));
    }

    // 编辑单个节点：仅该节点 MODIFIED 更新；CREATED 保留（旧秒级原值不动），父/子/兄弟不变
    app.select_only(a);
    app.set_node_background(a, Some("#ff0000"), &ctx);
    let a_modified = app.map.find(a).unwrap().modified.clone().unwrap();
    assert_ne!(a_modified, OLD_MS);
    assert!(crate::model::parse_node_timestamp(&a_modified).unwrap() > 1_000_000_000_000);
    assert_eq!(
        app.map.find(a).unwrap().created.as_deref(),
        Some(OLD_SEC),
        "编辑不应改写创建时间或把旧秒级值格式化"
    );
    unchanged(&app, &[root, a1, b, b1]);

    // 撤销恢复旧时间；重做恢复编辑后的时间
    app.do_undo(&ctx);
    assert_eq!(app.map.find(a).unwrap().background, None);
    assert_eq!(app.map.find(a).unwrap().modified.as_deref(), Some(OLD_MS));
    app.do_redo(&ctx);
    assert_eq!(
        app.map.find(a).unwrap().background.as_deref(),
        Some("#ff0000")
    );
    assert_eq!(
        app.map.find(a).unwrap().modified.as_deref(),
        Some(a_modified.as_str())
    );

    // 子节点文字变化只更新子节点自身，不波及父节点
    let b_modified_before = app.map.find(b).unwrap().modified.clone();
    app.map.find_mut(b1).unwrap().text = "B1 修改".into();
    app.touch();
    let b1_modified = app.map.find(b1).unwrap().modified.clone().unwrap();
    assert_ne!(b1_modified, OLD_MS);
    assert_eq!(
        app.map.find(b).unwrap().modified,
        b_modified_before,
        "子节点内容变化不更新父节点时间"
    );

    // 新建子节点：新节点补 CREATED/MODIFIED；父节点因直接孩子变化更新；其它节点不变
    app.select_only(b);
    let before_nodes = app.map.total_nodes();
    app.add_child_node(&ctx);
    app.editing = None;
    assert_eq!(app.map.total_nodes(), before_nodes + 1);
    let new_id = app.selected.expect("新建子节点应被选中");
    let new_node = app.map.find(new_id).unwrap();
    assert!(
        new_node
            .created
            .as_deref()
            .and_then(crate::model::parse_node_timestamp)
            .is_some(),
        "新节点应记录创建时间"
    );
    assert!(
        new_node
            .modified
            .as_deref()
            .and_then(crate::model::parse_node_timestamp)
            .is_some(),
        "新节点应记录修改时间"
    );
    assert_eq!(app.map.find(b).unwrap().created.as_deref(), Some(OLD_SEC));
    assert_ne!(
        app.map.find(b).unwrap().modified.as_deref(),
        Some(OLD_MS),
        "直接孩子变化应更新父节点修改时间"
    );
    assert_eq!(
        app.map.find(root).unwrap().modified.as_deref(),
        Some(OLD_MS)
    );

    // 时间显示：毫秒/旧秒级同一 UTC 文本；未记录与无法解析有明确提示
    assert_eq!(node_time_label(None), "未记录");
    assert_eq!(
        node_time_label(Some("1700000000000")),
        "2023-11-14 22:13:20 UTC"
    );
    assert_eq!(
        node_time_label(Some("1700000000")),
        "2023-11-14 22:13:20 UTC"
    );
    assert_eq!(node_time_label(Some("abc")), "无法解析（abc）");
}

/// T23：应用过滤仅显示匹配项及祖先；清除还原；批处理只作用于明确选中的结果。
#[test]
fn t23_过滤显示匹配项及祖先并清除还原() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A 分支", None).unwrap();
    let a1 = app.map.add_child(a, "A1 命中", None).unwrap();
    let a2 = app.map.add_child(a, "A2 普通", None).unwrap();
    let b = app.map.add_child(root, "B 分支", None).unwrap();
    let b1 = app.map.add_child(b, "B1 命中", None).unwrap();
    let c = app.map.add_child(root, "C 普通", None).unwrap();
    for id in [a1, b1] {
        app.map.find_mut(id).unwrap().icons.push("idea".into());
    }
    app.time_baseline = app.map.clone();
    let before = mm::to_xml(&app.map).unwrap();
    let dirty_before = app.dirty;
    assert_eq!(app.selected, Some(root));

    app.filter.logic = FilterLogic::And;
    app.filter.conditions = vec![FilterCondition::Icon {
        icon: "idea".into(),
    }];
    let count = app.apply_filter(&ctx);
    assert_eq!(count, 2);
    assert!(app.filter.active);
    assert_eq!(app.filter.matches, vec![a1, b1]);
    assert_eq!(app.map.visible_nodes(), 5);
    for id in [root, a, a1, b, b1] {
        assert!(!app.map.find(id).unwrap().filter_hidden, "节点 {id} 应可见");
    }
    for id in [a2, c] {
        assert!(
            app.map.find(id).unwrap().filter_hidden,
            "节点 {id} 应被过滤隐藏"
        );
    }
    assert_eq!(mm::to_xml(&app.map).unwrap(), before, "应用过滤不修改文档");
    assert_eq!(app.dirty, dirty_before);
    assert!(app.undo.is_empty());
    assert_eq!(app.selected, None, "非匹配的旧选区应清空");

    // T55/T56 集成：导出派生副本不继承过滤隐藏标记，导出只读当前文档与视图状态
    app.open_export_dialog(ExportKind::Svg);
    let export_state = app.export_dialog.clone().unwrap();
    let svg = String::from_utf8(app.export_dialog_bytes(&export_state, None).unwrap()).unwrap();
    for hidden in ["A2 普通", "C 普通"] {
        assert!(
            svg.contains(hidden),
            "导出 SVG 应包含被过滤隐藏的节点：{hidden}"
        );
    }
    assert!(app.filter.active);
    assert!(app.map.find(a2).unwrap().filter_hidden);
    assert_eq!(app.map.visible_nodes(), 5);
    app.close_export_dialog();

    // 未明确选中任何结果时，批处理不生效，也不会自动作用于全部匹配
    app.set_selected_background(Some("#00ff00"), &ctx);
    assert!(app.undo.is_empty());
    assert!(app.map.find(a1).unwrap().background.is_none());
    assert!(app.map.find(b1).unwrap().background.is_none());
    assert!(app.status.contains("请先选择"));

    // 选中全部匹配：只选匹配节点，不选仅作为祖先显示的节点
    app.select_all_filter_matches(&ctx);
    assert_eq!(app.selected_ids(), vec![a1, b1]);
    assert_eq!(app.selected, Some(a1));
    // 取消 b1，只批量修改 a1：其它匹配与祖先不得被修改
    app.toggle_select_node(b1);
    assert_eq!(app.selected_ids(), vec![a1]);
    app.set_selected_background(Some("#ff0000"), &ctx);
    assert_eq!(
        app.map.find(a1).unwrap().background.as_deref(),
        Some("#ff0000")
    );
    assert_eq!(app.map.find(b1).unwrap().background, None);
    assert_eq!(app.map.find(a).unwrap().background, None);
    assert_eq!(app.filter.matches, vec![a1, b1], "批处理后过滤结果保持");
    assert_eq!(app.map.visible_nodes(), 5);

    // 撤销：过滤视图仍生效，隐藏节点保持隐藏
    app.do_undo(&ctx);
    assert_eq!(app.map.find(a1).unwrap().background, None);
    assert!(app.filter.active);
    assert_eq!(app.filter.matches, vec![a1, b1]);
    assert_eq!(app.map.visible_nodes(), 5);
    assert!(app.map.find(a2).unwrap().filter_hidden);

    // 清除过滤：恢复完整视图，不修改文档/撤销栈
    let undo_len = app.undo.len();
    app.clear_filter(&ctx);
    assert!(!app.filter.active);
    assert!(app.filter.matches.is_empty());
    for id in [root, a, a1, a2, b, b1, c] {
        assert!(!app.map.find(id).unwrap().filter_hidden);
    }
    assert_eq!(app.map.visible_nodes(), app.map.total_nodes());
    assert_eq!(app.undo.len(), undo_len);
    assert!(app.status.contains("恢复完整视图"));

    // 无匹配时仅根节点可见（视图不崩溃）
    app.filter.conditions = vec![FilterCondition::Icon {
        icon: "missing".into(),
    }];
    let count = app.apply_filter(&ctx);
    assert_eq!(count, 0);
    assert_eq!(app.map.visible_nodes(), 1);
    assert!(!app.map.find(root).unwrap().filter_hidden);
    assert!(app.map.find(a).unwrap().filter_hidden);
    app.clear_filter(&ctx);

    // 编辑改变条件属性后，生效中的过滤应随地图变化刷新匹配与可见性
    let d = app.map.add_child(root, "D 新节点", None).unwrap();
    app.filter.conditions = vec![FilterCondition::Attribute {
        key: "状态".into(),
        value: Some("完成".into()),
    }];
    let count = app.apply_filter(&ctx);
    assert_eq!(count, 0);
    assert!(app.map.find(d).unwrap().filter_hidden);
    app.set_node_attribute(d, "状态", "完成", AttributeDuplicatePolicy::Overwrite, &ctx);
    assert_eq!(app.filter.matches, vec![d], "编辑属性后过滤匹配应刷新");
    assert!(!app.map.find(d).unwrap().filter_hidden);
    assert!(app.map.find(b).unwrap().filter_hidden);
    assert_eq!(app.map.visible_nodes(), 2, "仅根节点与新命中的 D 可见");
    app.clear_filter(&ctx);
}

/// T23：过滤预设保存/覆盖/加载、偏好文本往返与切换文档清理视图状态。
#[test]
fn t23_过滤预设保存加载与偏好往返() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let a1 = app.map.add_child(a, "A1", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    let c = app.map.add_child(root, "C", None).unwrap();
    app.map.find_mut(a1).unwrap().icons.push("idea".into());
    app.map
        .find_mut(b)
        .unwrap()
        .attributes
        .push(("优先级".into(), "高".into()));
    app.map.find_mut(c).unwrap().icons.push("warning".into());
    let conditions = vec![
        FilterCondition::Icon {
            icon: "idea".into(),
        },
        FilterCondition::Attribute {
            key: "优先级".into(),
            value: Some("高".into()),
        },
    ];

    // 预设保存（通过偏好 upsert + 文本往返验证，避免测试写用户偏好文件）
    let preset = FilterPreset::new("组合预设", FilterLogic::Or, conditions.clone());
    assert!(!app.prefs.upsert_filter_preset(preset.clone()));
    assert_eq!(app.prefs.filter_presets.len(), 1);
    let text = app.prefs.to_text();
    assert!(text.contains("filter_preset="));
    let back = AppPrefs::from_text(&text);
    assert_eq!(back.filter_presets, vec![preset.clone()]);
    assert!(back.recent_files.is_empty());
    // 损坏/缺字段的预设行被忽略，不影响合法预设
    let bad = AppPrefs::from_text(
            "filter_preset=not-json\n\
             filter_preset={\"name\":\"x\",\"logic\":\"xor\",\"conditions\":[]}\n\
             filter_preset={\"name\":\"y\",\"logic\":\"and\",\"conditions\":[{\"kind\":\"icon\"}]}\n\
             filter_preset={\"name\":\"z\",\"logic\":\"and\",\"conditions\":[]}\n",
        );
    assert_eq!(bad.filter_presets.len(), 1, "仅合法预设行被解析");
    assert_eq!(bad.filter_presets[0].name, "z");
    // 同名预设覆盖
    let replacement = FilterPreset::new(
        "组合预设",
        FilterLogic::And,
        vec![FilterCondition::Icon { icon: "*".into() }],
    );
    assert!(app.prefs.upsert_filter_preset(replacement.clone()));
    assert_eq!(app.prefs.filter_presets, vec![replacement]);

    // 加载预设：写回条件/逻辑并立即应用；OR 命中 a1 与 b
    app.prefs.filter_presets = vec![preset.clone()];
    assert!(app.load_filter_preset("组合预设", &ctx));
    assert!(app.filter.active);
    assert_eq!(app.filter.logic, FilterLogic::Or);
    assert_eq!(app.filter.conditions, conditions);
    assert_eq!(app.filter.matches, vec![a1, b]);
    assert_eq!(app.map.visible_nodes(), 4);
    assert!(app.map.find(c).unwrap().filter_hidden);
    assert!(!app.map.find(b).unwrap().filter_hidden);

    // 加载不存在预设：返回 false 且不改变当前条件
    let before_conditions = app.filter.conditions.clone();
    assert!(!app.load_filter_preset("不存在", &ctx));
    assert_eq!(app.filter.conditions, before_conditions);
    assert!(app.status.contains("未找到"));

    // 切换文档清理视图过滤条件/窗口/隐藏标记，但已保存预设仍保留在偏好中
    app.filter.open = true;
    let presets_before = app.prefs.filter_presets.clone();
    app.reset_transient_state();
    assert!(!app.filter.open);
    assert!(!app.filter.active);
    assert!(app.filter.conditions.is_empty());
    assert!(app.filter.matches.is_empty());
    assert_eq!(app.prefs.filter_presets, presets_before);
    assert!(!app.map.find(c).unwrap().filter_hidden);
}

/// T24 集成：切换标签页不串属性编辑/时间基线/过滤与编辑器草稿；预设列表为全局偏好。
#[test]
fn t24_标签页隔离属性时间过滤与编辑器状态() {
    let ctx = Context::default();
    let dir = tabs_dir("filter-props-isolation");
    let a = write_tab_file(&dir, "a.mm", "A根", &["A一", "A二"]);
    let b = write_tab_file(&dir, "b.mm", "B根", &["B一", "B二"]);
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));
    const OLD_CREATED: &str = "1000000000";
    const OLD_MODIFIED: &str = "1000000000000";

    app.open_path_with_backup(&a, &ctx);
    assert_eq!(app.tabs.entries.len(), 1);
    let a_root = app.map.root.id;
    let a1 = app.map.root.children[0].id;
    let a2 = app.map.root.children[1].id;
    for id in [a_root, a1, a2] {
        let node = app.map.find_mut(id).unwrap();
        node.created = Some(OLD_CREATED.to_string());
        node.modified = Some(OLD_MODIFIED.to_string());
    }
    // A：属性编辑 + 图标编辑；撤销栈、属性与时间戳属于 A
    app.select_only(a1);
    app.set_node_attribute(
        a1,
        "优先级",
        "高",
        AttributeDuplicatePolicy::Overwrite,
        &ctx,
    );
    app.toggle_node_icon(a1, "idea", &ctx);
    assert_eq!(app.undo.len(), 2);
    let a1_modified = app.map.find(a1).unwrap().modified.clone().unwrap();
    assert_ne!(a1_modified, OLD_MODIFIED);
    assert_eq!(
        app.map.find(a1).unwrap().created.as_deref(),
        Some(OLD_CREATED)
    );
    assert_eq!(
        app.map.find(a_root).unwrap().modified.as_deref(),
        Some(OLD_MODIFIED)
    );
    assert_eq!(
        app.map.find(a2).unwrap().modified.as_deref(),
        Some(OLD_MODIFIED)
    );
    // A：属性编辑器草稿与过滤状态
    app.attr_editor.node = Some(a1);
    app.attr_editor.new_key = "A待新增".into();
    app.attr_editor.new_value = "A值".into();
    app.attr_editor.edit_index = Some(0);
    app.attr_editor.edit_key = "优先级".into();
    app.attr_editor.edit_value = "高".into();
    app.attr_editor.policy = AttributeDuplicatePolicy::Append;
    app.attr_editor.batch_key = "A批量键".into();
    app.attr_editor.batch_value = "A批量值".into();
    app.attr_editor.batch_policy = AttributeDuplicatePolicy::Append;
    app.filter.logic = FilterLogic::And;
    app.filter.conditions = vec![FilterCondition::Icon {
        icon: "idea".into(),
    }];
    app.filter.preset_name = "A预设名".into();
    app.filter.open = true;
    assert_eq!(app.apply_filter(&ctx), 1);
    assert_eq!(app.filter.matches, vec![a1]);
    assert_eq!(app.map.visible_nodes(), 2);
    assert!(app.map.find(a2).unwrap().filter_hidden);
    let global_preset =
        FilterPreset::new("全局预设", FilterLogic::And, app.filter.conditions.clone());
    assert!(!app.prefs.upsert_filter_preset(global_preset));
    assert!(app.dirty);

    // 打开 B：新标签页默认状态，不继承 A 的属性草稿、时间、过滤或撤销
    app.open_export_dialog(ExportKind::Markdown);
    app.open_dir_import(dir.clone(), &ctx);
    assert!(app.export_dialog.is_some());
    assert!(app.dir_import_dialog(&ctx).is_some());
    app.open_path_with_backup(&b, &ctx);
    assert_eq!(app.tabs.entries.len(), 2);
    assert_eq!(app.tabs.active, 1);
    assert_eq!(app.map.root.text, "B根");
    assert!(app.export_dialog.is_none(), "打开新标签页应重置导出设置");
    assert!(
        app.dir_import_dialog(&ctx).is_none(),
        "打开文件应清理导入对话框"
    );
    assert!(!app.dirty);
    assert!(app.undo.is_empty());
    assert!(!app.filter.active && !app.filter.open);
    assert!(app.filter.conditions.is_empty() && app.filter.matches.is_empty());
    assert!(app.filter.preset_name.is_empty());
    assert_eq!(app.attr_editor.node, None);
    assert!(app.attr_editor.new_key.is_empty());
    assert_eq!(app.attr_editor.edit_index, None);
    assert!(app.attr_editor.batch_key.is_empty());
    assert_eq!(app.attr_editor.policy, AttributeDuplicatePolicy::Overwrite);
    assert_eq!(app.map.visible_nodes(), app.map.total_nodes());
    assert!(app
        .map
        .root
        .children
        .iter()
        .all(|c| c.attributes.is_empty() && !c.filter_hidden));
    assert_eq!(app.prefs.filter_presets.len(), 1, "预设列表是全局偏好");

    // B：旧时间戳 + 编辑/批量赋值/过滤，均只作用于 B
    let b_root = app.map.root.id;
    let b1 = app.map.root.children[0].id;
    let b2 = app.map.root.children[1].id;
    for id in [b_root, b1, b2] {
        let node = app.map.find_mut(id).unwrap();
        node.created = Some(OLD_CREATED.to_string());
        node.modified = Some(OLD_MODIFIED.to_string());
    }
    app.set_node_background(b1, Some("#ff0000"), &ctx);
    assert_eq!(app.undo.len(), 1);
    assert_ne!(
        app.map.find(b1).unwrap().modified.as_deref(),
        Some(OLD_MODIFIED)
    );
    assert_eq!(
        app.map.find(b_root).unwrap().modified.as_deref(),
        Some(OLD_MODIFIED),
        "B 根不应被 A 的时间基线误判"
    );
    assert_eq!(
        app.map.find(b2).unwrap().modified.as_deref(),
        Some(OLD_MODIFIED)
    );
    app.select_only(b1);
    app.toggle_select_node(b2);
    app.assign_attribute_to_selected("标签", "B", AttributeDuplicatePolicy::Overwrite, &ctx);
    assert_eq!(app.undo.len(), 2);
    assert_eq!(
        app.map.find(b1).unwrap().attribute_values("标签"),
        vec!["B"]
    );
    assert_eq!(
        app.map.find(b2).unwrap().attribute_values("标签"),
        vec!["B"]
    );
    let b1_modified = app.map.find(b1).unwrap().modified.clone().unwrap();
    let b2_modified = app.map.find(b2).unwrap().modified.clone().unwrap();
    app.attr_editor.node = Some(b1);
    app.attr_editor.new_key = "B待新增".into();
    app.attr_editor.batch_key = "B批量键".into();
    app.filter.conditions = vec![FilterCondition::Attribute {
        key: "标签".into(),
        value: Some("B".into()),
    }];
    app.filter.preset_name = "B预设名".into();
    app.filter.open = true;
    assert_eq!(app.apply_filter(&ctx), 2);
    assert_eq!(app.filter.matches, vec![b1, b2]);
    assert_eq!(app.map.visible_nodes(), 3);

    // 切回 A：A 的属性、撤销栈、时间、过滤与编辑器草稿原样恢复；B 的编辑/过滤不串入
    app.open_export_dialog(ExportKind::Html);
    app.open_dir_import(dir.clone(), &ctx);
    assert!(app.export_dialog.is_some());
    assert!(app.dir_import_dialog(&ctx).is_some());
    app.switch_tab(0, &ctx);
    assert_eq!(app.file_path.as_deref(), Some(a.as_path()));
    assert_eq!(app.map.root.text, "A根");
    assert!(app.export_dialog.is_none(), "切换标签页应重置导出设置");
    assert!(
        app.dir_import_dialog(&ctx).is_none(),
        "切换标签页应清理导入对话框"
    );
    assert!(app.filter.active && app.filter.open);
    assert_eq!(
        app.filter.conditions,
        vec![FilterCondition::Icon {
            icon: "idea".into()
        }]
    );
    assert_eq!(app.filter.matches, vec![a1]);
    assert_eq!(app.filter.preset_name, "A预设名");
    assert_eq!(app.map.visible_nodes(), 2);
    assert!(app.map.find(a2).unwrap().filter_hidden);
    assert!(!app.map.find(a1).unwrap().filter_hidden);
    assert_eq!(
        app.map.find(a1).unwrap().attribute_values("优先级"),
        vec!["高"]
    );
    assert!(
        app.map.find(a2).unwrap().attributes.is_empty(),
        "B 批量赋值不得串入 A"
    );
    assert_eq!(app.undo.len(), 2);
    assert!(app.undo.iter().all(|m| m.root.text == "A根"));
    assert_eq!(
        app.map.find(a1).unwrap().modified.as_deref(),
        Some(a1_modified.as_str())
    );
    assert_eq!(
        app.map.find(a_root).unwrap().modified.as_deref(),
        Some(OLD_MODIFIED)
    );
    assert_eq!(
        app.map.find(a2).unwrap().modified.as_deref(),
        Some(OLD_MODIFIED)
    );
    assert_eq!(app.attr_editor.node, Some(a1));
    assert_eq!(app.attr_editor.new_key, "A待新增");
    assert_eq!(app.attr_editor.new_value, "A值");
    assert_eq!(app.attr_editor.edit_index, Some(0));
    assert_eq!(app.attr_editor.edit_key, "优先级");
    assert_eq!(app.attr_editor.edit_value, "高");
    assert_eq!(app.attr_editor.policy, AttributeDuplicatePolicy::Append);
    assert_eq!(app.attr_editor.batch_key, "A批量键");
    assert_eq!(
        app.attr_editor.batch_policy,
        AttributeDuplicatePolicy::Append
    );

    // A 上修改使过滤随当前文档重算；B 的过滤状态不受影响
    app.select_only(a2);
    app.toggle_node_icon(a2, "idea", &ctx);
    assert_eq!(app.filter.matches, vec![a1, a2]);
    assert!(!app.map.find(a2).unwrap().filter_hidden);
    assert_eq!(app.map.visible_nodes(), 3);
    assert_eq!(app.undo.len(), 3);

    app.switch_tab(1, &ctx);
    assert_eq!(app.map.root.text, "B根");
    assert!(app.filter.active && app.filter.open);
    assert_eq!(
        app.filter.conditions,
        vec![FilterCondition::Attribute {
            key: "标签".into(),
            value: Some("B".into())
        }]
    );
    assert_eq!(app.filter.matches, vec![b1, b2]);
    assert_eq!(app.filter.preset_name, "B预设名");
    assert_eq!(app.map.visible_nodes(), 3);
    assert_eq!(
        app.map.find(b1).unwrap().attribute_values("标签"),
        vec!["B"]
    );
    assert!(
        app.map
            .find(b1)
            .unwrap()
            .attributes
            .iter()
            .all(|(k, _)| k != "优先级"),
        "A 属性不得串入 B"
    );
    assert_eq!(app.undo.len(), 2);
    assert_eq!(
        app.map.find(b1).unwrap().modified.as_deref(),
        Some(b1_modified.as_str())
    );
    assert_eq!(
        app.map.find(b2).unwrap().modified.as_deref(),
        Some(b2_modified.as_str())
    );
    assert_eq!(
        app.map.find(b_root).unwrap().modified.as_deref(),
        Some(OLD_MODIFIED)
    );
    assert_eq!(app.attr_editor.new_key, "B待新增");
    assert_eq!(app.attr_editor.policy, AttributeDuplicatePolicy::Overwrite);
    assert_eq!(app.attr_editor.batch_key, "B批量键");
    assert_eq!(app.prefs.filter_presets.len(), 1, "保存的预设仍为全局偏好");

    // 全局预设加载到当前文档 B 只作用于 B；A 的过滤状态保持不变
    assert!(app.load_filter_preset("全局预设", &ctx));
    assert!(app.filter.active);
    assert_eq!(app.filter.preset_name, "全局预设");
    assert_eq!(
        app.filter.conditions,
        vec![FilterCondition::Icon {
            icon: "idea".into()
        }]
    );
    assert!(app.filter.matches.is_empty(), "B 中没有 idea 节点");
    assert_eq!(app.map.visible_nodes(), 1);
    assert!(app.map.find(b1).unwrap().filter_hidden);
    app.switch_tab(0, &ctx);
    assert_eq!(app.filter.preset_name, "A预设名");
    assert_eq!(app.filter.matches, vec![a1, a2]);
    assert_eq!(app.map.visible_nodes(), 3);

    // T52/T55/T24 集成：目录预览不改文档；确认导入替换后重置本页属性草稿、时间基线、
    // 过滤隐藏视图与引用旧文档的导出设置
    let import_root = dir.join("import-src");
    std::fs::create_dir_all(&import_root).unwrap();
    std::fs::write(import_root.join("leaf.txt"), "leaf").unwrap();
    app.open_export_dialog(ExportKind::Markdown);
    app.open_dir_import(import_root, &ctx);
    assert!(app.export_dialog.is_some());
    assert!(app.dir_import_dialog(&ctx).is_some());
    assert!(app.filter.active);
    assert_eq!(app.filter.matches, vec![a1, a2]);
    assert_eq!(app.attr_editor.new_key, "A待新增");
    assert_eq!(app.map.root.text, "A根");
    app.confirm_dir_import(&ctx);
    assert!(app.dir_import_dialog(&ctx).is_none());
    assert!(
        app.export_dialog.is_none(),
        "导入替换应关闭引用旧文档的导出设置"
    );
    assert_eq!(app.map.root.text, "import-src");
    assert!(!app.filter.active && !app.filter.open);
    assert!(app.filter.conditions.is_empty() && app.filter.matches.is_empty());
    assert!(app.filter.preset_name.is_empty());
    assert_eq!(app.attr_editor.node, None);
    assert!(app.attr_editor.new_key.is_empty());
    assert!(app.attr_editor.edit_key.is_empty());
    assert!(app.attr_editor.batch_key.is_empty());
    assert_eq!(app.attr_editor.policy, AttributeDuplicatePolicy::Overwrite);
    assert!(app.undo.is_empty() && app.redo.is_empty());
    assert!(!app.map.root.filter_hidden);
    assert!(app.map.root.children.iter().all(|c| !c.filter_hidden));
    let imported_child = app.map.root.children[0].id;
    assert_eq!(app.map.find(imported_child).unwrap().text, "leaf.txt");
    let root_modified_before = app.map.root.modified.clone();
    let child_modified_before = app.map.find(imported_child).unwrap().modified.clone();
    app.toggle_node_icon(imported_child, "idea", &ctx);
    assert_eq!(app.undo.len(), 1);
    assert_eq!(
        app.map.root.modified, root_modified_before,
        "导入替换后的时间基线应指向新地图"
    );
    assert_ne!(
        app.map.find(imported_child).unwrap().modified,
        child_modified_before
    );

    app.reset_transient_state();
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

/// T25 集成：关闭未保存标签页与恢复快照保留本页属性/时间/过滤/编辑器状态，不串到其它标签页。
#[test]
fn t25_关闭恢复保留属性时间过滤与编辑器状态() {
    let ctx = Context::default();
    let dir = tabs_dir("filter-props-close-reopen");
    let a = write_tab_file(&dir, "a.mm", "A根", &["A一", "A二"]);
    let b = write_tab_file(&dir, "b.mm", "B根", &["B一", "B二"]);
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));
    const OLD: &str = "1000000000000";

    app.open_path_with_backup(&a, &ctx);
    let a1 = app.map.root.children[0].id;
    let a2 = app.map.root.children[1].id;
    for child in &mut app.map.root.children {
        child.modified = Some(OLD.to_string());
    }
    app.select_only(a1);
    app.set_node_attribute(
        a1,
        "负责人",
        "甲",
        AttributeDuplicatePolicy::Overwrite,
        &ctx,
    );
    app.toggle_node_icon(a1, "idea", &ctx);
    let a1_modified = app.map.find(a1).unwrap().modified.clone().unwrap();
    app.attr_editor.node = Some(a1);
    app.attr_editor.new_key = "A草稿".into();
    app.attr_editor.batch_key = "A批量".into();
    app.filter.conditions = vec![FilterCondition::Icon {
        icon: "idea".into(),
    }];
    app.filter.preset_name = "关闭前过滤".into();
    app.filter.open = true;
    assert_eq!(app.apply_filter(&ctx), 1);
    assert_eq!(app.filter.matches, vec![a1]);
    assert!(app.map.find(a2).unwrap().filter_hidden);
    assert!(app.dirty);

    // 打开 B 并建立不同的过滤/编辑器状态
    app.open_path_with_backup(&b, &ctx);
    let b1 = app.map.root.children[0].id;
    let b2 = app.map.root.children[1].id;
    app.toggle_node_icon(b1, "star", &ctx);
    app.filter.conditions = vec![FilterCondition::Icon {
        icon: "star".into(),
    }];
    app.filter.preset_name = "B过滤".into();
    app.filter.open = true;
    assert_eq!(app.apply_filter(&ctx), 1);
    assert_eq!(app.filter.matches, vec![b1]);
    assert!(app.map.find(b2).unwrap().filter_hidden);

    // 切回 A（脏、过滤生效）并关闭/丢弃
    app.open_dir_import(dir.clone(), &ctx);
    assert!(app.dir_import_dialog(&ctx).is_some());
    app.switch_tab(0, &ctx);
    assert!(
        app.dir_import_dialog(&ctx).is_none(),
        "切换标签页应清理导入对话框"
    );
    assert_eq!(app.filter.preset_name, "关闭前过滤");
    app.open_dir_import(dir.clone(), &ctx);
    assert!(app.dir_import_dialog(&ctx).is_some());
    app.close_tab_request(0, &ctx);
    assert!(
        app.dir_import_dialog(&ctx).is_none(),
        "关闭标签页应清理导入对话框"
    );
    assert!(app.tabs.pending_close.is_some());
    assert_eq!(app.tabs.active, 0);
    app.confirm_close_tab_discard(&ctx);
    assert_eq!(app.tabs.entries.len(), 1);
    // 关闭后活动 B：B 自己的过滤/草稿/撤销仍在，不是 A 的隐藏视图
    assert_eq!(app.file_path.as_deref(), Some(b.as_path()));
    assert_eq!(app.map.root.text, "B根");
    assert!(app.filter.active && app.filter.open);
    assert_eq!(
        app.filter.conditions,
        vec![FilterCondition::Icon {
            icon: "star".into()
        }]
    );
    assert_eq!(app.filter.matches, vec![b1]);
    assert_eq!(app.filter.preset_name, "B过滤");
    assert_eq!(app.map.visible_nodes(), 2);
    assert!(app.map.find(b2).unwrap().filter_hidden);
    assert!(!app.map.find(b1).unwrap().filter_hidden);
    assert_eq!(app.attr_editor.node, None);
    assert!(app.attr_editor.new_key.is_empty());
    assert_eq!(app.undo.len(), 1, "B 的撤销栈仅含自己的图标编辑");

    // 恢复关闭的脏标签页（内存快照，保留属性/时间/过滤/编辑器状态）
    app.open_dir_import(dir.clone(), &ctx);
    assert!(app.dir_import_dialog(&ctx).is_some());
    assert!(app.reopen_closed_tab(&ctx));
    assert!(
        app.dir_import_dialog(&ctx).is_none(),
        "恢复关闭标签页应清理导入对话框"
    );
    assert_eq!(app.tabs.entries.len(), 2);
    assert_eq!(app.tabs.active, 1);
    assert_eq!(app.file_path.as_deref(), Some(a.as_path()));
    assert!(app.dirty);
    assert!(app.filter.active && app.filter.open);
    assert_eq!(
        app.filter.conditions,
        vec![FilterCondition::Icon {
            icon: "idea".into()
        }]
    );
    assert_eq!(app.filter.matches, vec![a1]);
    assert_eq!(app.filter.preset_name, "关闭前过滤");
    assert_eq!(app.map.visible_nodes(), 2);
    assert!(app.map.find(a2).unwrap().filter_hidden);
    assert!(!app.map.find(a1).unwrap().filter_hidden);
    assert_eq!(
        app.map.find(a1).unwrap().attribute_values("负责人"),
        vec!["甲"]
    );
    assert_eq!(
        app.map.find(a1).unwrap().modified.as_deref(),
        Some(a1_modified.as_str())
    );
    assert_eq!(app.undo.len(), 2);
    assert_eq!(app.attr_editor.node, Some(a1));
    assert_eq!(app.attr_editor.new_key, "A草稿");
    assert_eq!(app.attr_editor.batch_key, "A批量");

    // 再切到 B：B 自身状态保持，未被恢复的 A 覆盖
    app.switch_tab(0, &ctx);
    assert_eq!(app.map.root.text, "B根");
    assert!(app.filter.active && app.filter.open);
    assert_eq!(app.filter.preset_name, "B过滤");
    assert_eq!(app.filter.matches, vec![b1]);
    assert_eq!(app.attr_editor.node, None);
    assert!(app.attr_editor.new_key.is_empty());

    app.reset_transient_state();
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}
/// 生成一张纯色 PNG 测试图片（无个人信息）。
pub(super) fn test_png(w: u32, h: u32, rgba: [u8; 4]) -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(w, h, image::Rgba(rgba));
    let mut out = Vec::new();
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .unwrap();
    out
}

#[test]
fn t29_图片入口暂存保存与截图插入保持文字() {
    let ctx = Context::default();
    let dir = t15_dir("t29-media");
    let map_dir = dir.join("map");
    std::fs::create_dir_all(&map_dir).unwrap();
    let map_path = map_dir.join("demo.mm");
    let img_path = dir.join("photo.png");
    let img_bytes = test_png(40, 20, [200, 10, 10, 255]);
    std::fs::write(&img_path, &img_bytes).unwrap();

    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    let id = app.map.root.id;
    app.select_only(id);

    // 本地选择：未命名文档暂存为 pending 引用，保留原文字与宽高，产生一次撤销
    assert!(app.insert_image_file_into_selected(&img_path, &ctx));
    let html = app.map.find(id).unwrap().rich_html.clone().unwrap();
    assert!(html.contains(crate::media::PENDING_PREFIX));
    assert!(html.contains("width=\"40\""));
    assert!(html.contains("height=\"20\""));
    assert_eq!(app.map.find(id).unwrap().text, "根");
    assert!(app.dirty);
    assert_eq!(app.undo.len(), 1);
    // 未命名时显示层也能解析暂存图片
    let (w, h) = crate::rich::image_display_size(
        &crate::media::html_image_srcs(&html)[0],
        None,
        Some(40.0),
        Some(20.0),
        Some(280.0),
        1.0,
    );
    assert!((w - 40.0).abs() < 0.1 && (h - 20.0).abs() < 0.1);

    // 保存：暂存图片写入 images/，引用改写为相对路径，不覆盖同名文件
    assert!(app.write_file(&map_path, &ctx));
    assert_eq!(app.file_path.as_deref(), Some(map_path.as_path()));
    assert!(map_dir.join("images/photo.png").is_file());
    assert_eq!(
        std::fs::read(map_dir.join("images/photo.png")).unwrap(),
        img_bytes
    );
    let html = app.map.find(id).unwrap().rich_html.clone().unwrap();
    assert!(html.contains("src=\"images/photo.png\""));
    assert!(!html.contains(crate::media::PENDING_PREFIX));

    // 已保存地图再次插入同名文件：自动改为 photo-1.png，不覆盖已有 photo.png
    let other = test_png(40, 20, [10, 10, 200, 255]);
    std::fs::write(dir.join("photo.png"), &other).unwrap();
    assert!(app.insert_image_file_into_selected(&img_path, &ctx));
    assert!(map_dir.join("images/photo-1.png").is_file());
    assert_eq!(
        std::fs::read(map_dir.join("images/photo.png")).unwrap(),
        img_bytes
    );
    assert!(app
        .map
        .find(id)
        .unwrap()
        .rich_html
        .as_deref()
        .unwrap()
        .contains("images/photo-1.png"));

    // 粘贴截图（PNG 字节）插入当前节点：写入 images/screenshot.png
    let shot = test_png(12, 8, [0, 200, 0, 255]);
    assert!(app.insert_image_bytes_into_selected("screenshot.png", shot.clone(), &ctx));
    assert_eq!(
        std::fs::read(map_dir.join("images/screenshot.png")).unwrap(),
        shot
    );

    // 文字剪贴板策略不回退为图片（含同时存在图片时的判断）
    assert_eq!(
        crate::media::choose_clipboard_paste(Some("文字"), true),
        "text"
    );
    assert_eq!(crate::media::choose_clipboard_paste(None, true), "image");
    // 文字粘贴仍按原有路径生成子节点
    let before = app.map.total_nodes();
    app.paste_into_selected(&ctx, Some("- 文字节点\n  - 子项"));
    assert_eq!(app.map.total_nodes(), before + 2);

    // 保存后重开：相对路径与宽高属性保留
    app.dirty = true;
    assert!(app.write_file(&map_path, &ctx));
    let reopened = crate::mm::parse(&std::fs::read(&map_path).unwrap()).unwrap();
    let root_html = reopened.root.rich_html.as_deref().unwrap();
    assert!(root_html.contains("src=\"images/photo.png\""));
    assert!(root_html.contains("width=\"40\""));
    assert!(root_html.contains("height=\"20\""));
    assert!(root_html.contains("images/screenshot.png"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t30_图片显示导出重开尺寸一致并可重新定位() {
    let ctx = Context::default();
    ctx.set_visuals(egui::Visuals::light());
    crate::text::install_fonts(&ctx);
    // egui 字体系统需运行过一帧后才能测量文字
    let _ = ctx.run(egui::RawInput::default(), |_| {});
    let dir = t15_dir("t30-media");
    let map_dir = dir.join("map");
    std::fs::create_dir_all(map_dir.join("images")).unwrap();
    let png = test_png(80, 40, [1, 2, 3, 255]);
    std::fs::write(map_dir.join("images/pic.png"), &png).unwrap();
    let mut map = MindMap::with_root_text("图");
    // 指定 120×30 适配框：80×40 的原图必须等比放入，结果为 60×30，而不是拉伸成 120×30。
    map.root.rich_html = Some(
            r#"<html><head></head><body><p>图</p><img src="images/pic.png" width="120" height="30"/></body></html>"#
                .into(),
        );
    let style = LayoutStyle::default();
    let lay = crate::layout::layout(&map, &style, |n, font| {
        crate::rich::measure_node(&ctx, n, font, style.max_text_w, Some(&map_dir))
    });
    let svg = crate::export::to_svg_with_base(&map, &lay, &style, Some(&map_dir));
    let (w, h) = crate::rich::image_display_size(
        "images/pic.png",
        Some(&map_dir),
        Some(120.0),
        Some(30.0),
        style.max_text_w,
        1.0,
    );
    assert!((w - 60.0).abs() < 0.1 && (h - 30.0).abs() < 0.1);
    assert!(
        svg.contains("width=\"60.0\" height=\"30.0\""),
        "SVG 导出尺寸应与等比缩放结果一致：{svg}"
    );
    assert!(svg.contains("data:image/png;base64,"), "SVG 应内嵌本地图片");

    // 写回 .mm 并重开：尺寸属性与显示结果保持一致
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.map = map;
    app.file_path = Some(map_dir.join("demo.mm"));
    app.dirty = true;
    assert!(app.write_file(&map_dir.join("demo.mm"), &ctx));
    let reopened = crate::mm::parse(&std::fs::read(map_dir.join("demo.mm")).unwrap()).unwrap();
    let (rw, rh) = crate::rich::image_display_size(
        "images/pic.png",
        Some(&map_dir),
        Some(120.0),
        Some(30.0),
        style.max_text_w,
        1.0,
    );
    assert!((rw - w).abs() < 0.01 && (rh - h).abs() < 0.01);
    assert!(reopened
        .root
        .rich_html
        .as_deref()
        .unwrap()
        .contains("width=\"120\" height=\"30\""));

    // 缺图占位与重新定位：选择外部新文件后复制进 images/ 并改写引用，不移动外部原件
    std::fs::remove_file(map_dir.join("images/pic.png")).unwrap();
    let (pw, ph) = crate::rich::image_display_size(
        "images/pic.png",
        Some(&map_dir),
        None,
        None,
        style.max_text_w,
        1.0,
    );
    assert!(pw > 0.0 && ph > 0.0, "缺图应有占位尺寸");
    let replacement = dir.join("replacement.png");
    let new_png = test_png(10, 30, [9, 9, 9, 255]);
    std::fs::write(&replacement, &new_png).unwrap();
    app.map = reopened;
    app.file_path = Some(map_dir.join("demo.mm"));
    assert!(app.relocate_image("images/pic.png", &replacement, &ctx));
    assert!(map_dir.join("images/replacement.png").is_file());
    assert_eq!(
        std::fs::read(map_dir.join("images/replacement.png")).unwrap(),
        new_png
    );
    assert!(replacement.is_file(), "重新定位不得移动或删除外部原件");
    let html = app.map.root.rich_html.as_deref().unwrap();
    assert!(html.contains("src=\"images/replacement.png\""));
    assert!(!html.contains("src=\"images/pic.png\""));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t31_另存复制资源清理预览与不删外部原件() {
    let ctx = Context::default();
    let dir = t15_dir("t31-media");
    let old_dir = dir.join("old");
    let new_dir = dir.join("new");
    std::fs::create_dir_all(old_dir.join("images")).unwrap();
    std::fs::create_dir_all(new_dir.join("images")).unwrap();
    let img_a = test_png(20, 10, [5, 6, 7, 255]);
    let img_ext = test_png(8, 8, [8, 9, 10, 255]);
    let img_unused = test_png(4, 4, [1, 1, 1, 255]);
    std::fs::write(old_dir.join("images/a.png"), &img_a).unwrap();
    std::fs::write(old_dir.join("images/unused.png"), &img_unused).unwrap();
    // 目标目录已有同名不同内容文件：另存不得覆盖
    std::fs::write(new_dir.join("images/a.png"), b"KEEP").unwrap();
    let external = dir.join("external.png");
    std::fs::write(&external, &img_ext).unwrap();

    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.map.root.rich_html = Some(crate::ui_fmt!(
        r#"<html><head></head><body><p>图</p><img src="images/a.png"/><img src="{}"/></body></html>"#,
        external.display()
    ));
    app.file_path = Some(old_dir.join("old.mm"));
    app.dirty = true;

    // 另存为：复制相对/外部资源到新目录并改写地图；原目录与外部原件保留
    let new_map = new_dir.join("new.mm");
    assert!(app.save_as_path(&new_map, &ctx));
    assert_eq!(app.file_path.as_deref(), Some(new_map.as_path()));
    assert_eq!(
        std::fs::read(new_dir.join("images/a.png")).unwrap(),
        b"KEEP"
    );
    assert_eq!(
        std::fs::read(new_dir.join("images/a-1.png")).unwrap(),
        img_a
    );
    let html = app.map.root.rich_html.as_deref().unwrap();
    assert!(html.contains("src=\"images/a-1.png\""));
    assert!(html.contains("src=\"images/external.png\""));
    assert!(!html.contains(&external.display().to_string()));
    assert!(old_dir.join("images/a.png").is_file());
    assert!(old_dir.join("images/unused.png").is_file());
    assert!(external.is_file());

    // 目标目录地图可重开；引用均为相对路径，移动目录后仍可解析
    let reopened = crate::mm::parse(&std::fs::read(&new_map).unwrap()).unwrap();
    let refs = crate::media::collect_image_srcs(&reopened);
    assert!(refs.iter().all(|s| s.starts_with("images/")));
    let entries = crate::media::collect_resources(&reopened, Some(&new_dir));
    assert!(entries
        .iter()
        .all(|e| e.kind == crate::media::ResourceKind::Local));
    assert!(entries.iter().any(|e| e.src == "images/a-1.png"));

    // 清理预览：仅列出 images/ 下未引用文件，确认前不删除
    std::fs::write(new_dir.join("images/unused-new.png"), &img_unused).unwrap();
    app.preview_unused_resources(&ctx);
    let preview = app.pending_cleanup.clone().expect("应生成清理预览");
    assert!(preview.files.iter().any(|f| f.name == "unused-new.png"));
    // 目标目录里未被新地图引用的 a.png（冲突保留的旧文件）也在未引用预览中列出
    assert!(preview.files.iter().any(|f| f.name == "a.png"));
    assert!(new_dir.join("images/unused-new.png").exists());
    app.confirm_cleanup_unused(&ctx);
    assert!(app.pending_cleanup.is_none());
    assert!(!new_dir.join("images/unused-new.png").exists());
    assert!(
        new_dir.join("images/a-1.png").is_file(),
        "仍被引用的图片不得清理"
    );
    assert!(external.is_file(), "外部原件不得清理或删除");
    assert!(
        old_dir.join("images/unused.png").is_file(),
        "旧目录未引用文件不属于本次清理范围"
    );
    let backups = dir.join("backups").join("cleaned-images");
    assert!(backups.exists(), "清理应移入备份目录而非永久删除");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t29_t30_t31_按文档标签页隔离并随导入替换清理() {
    let ctx = Context::default();
    let dir = tabs_dir("media-isolation");
    let a_path = write_tab_file(&dir, "a.mm", "A根", &["A子"]);
    let b_dir = dir.join("bdir");
    std::fs::create_dir_all(&b_dir).unwrap();
    let b_path = write_tab_file(&b_dir, "b.mm", "B根", &[]);
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));
    app.open_path_with_backup(&a_path, &ctx);
    assert_eq!(app.tabs.entries.len(), 1);

    // 未命名标签页 U：插入图片只做内存暂存，并打开图片查看/附件窗口。
    app.action_new(&ctx);
    assert_eq!(app.tabs.entries.len(), 2);
    assert_eq!(app.tabs.active, 1);
    let u_img = dir.join("u.png");
    let u_bytes = test_png(14, 7, [1, 2, 3, 255]);
    std::fs::write(&u_img, &u_bytes).unwrap();
    assert!(app.insert_image_file_into_selected(&u_img, &ctx));
    let u_html = app.map.root.rich_html.clone().unwrap();
    let u_token = crate::media::html_image_srcs(&u_html)[0].clone();
    assert!(crate::media::is_pending_image(&u_token));
    app.open_image_viewer(&u_token, Some(app.map.root.id));
    app.show_resources = true;

    // 打开 B 新标签页：查看器/附件/清理预览均不继承 U 的状态。
    app.open_path_with_backup(&b_path, &ctx);
    assert_eq!(app.tabs.entries.len(), 3);
    assert_eq!(app.tabs.active, 2);
    assert!(app.image_viewer.is_none());
    assert!(!app.show_resources);
    assert!(app.pending_cleanup.is_none());
    assert!(!app
        .map
        .root
        .rich_html
        .as_deref()
        .unwrap_or("")
        .contains(&u_token));
    assert!(crate::media::collect_resources(&app.map, Some(&b_dir)).is_empty());

    // B 已保存：插入图片写入 B 的 images/；打开查看器、附件窗口并生成清理预览。
    let b_img = dir.join("b.png");
    let b_bytes = test_png(10, 10, [20, 30, 40, 255]);
    std::fs::write(&b_img, &b_bytes).unwrap();
    assert!(app.insert_image_file_into_selected(&b_img, &ctx));
    assert_eq!(std::fs::read(b_dir.join("images/b.png")).unwrap(), b_bytes);
    app.open_image_viewer("images/b.png", Some(app.map.root.id));
    app.show_resources = true;
    let stale = test_png(2, 2, [9, 9, 9, 255]);
    std::fs::write(b_dir.join("images/stale.png"), &stale).unwrap();
    app.preview_unused_resources(&ctx);
    assert!(app
        .pending_cleanup
        .as_ref()
        .unwrap()
        .files
        .iter()
        .any(|f| f.name == "stale.png"));
    assert!(!b_dir.join("images/u.png").exists());
    assert!(
        crate::media::pending_image_bytes(&u_token).is_some(),
        "切换到其它文档不得消费 A 的暂存图片"
    );

    // 切回 U：U 的查看器/附件窗口与暂存引用恢复，B 的清理预览不串入。
    app.switch_tab(1, &ctx);
    assert_eq!(app.image_viewer.as_ref().unwrap().src, u_token);
    assert!(app.show_resources);
    assert!(app.pending_cleanup.is_none());
    assert!(app
        .map
        .root
        .rich_html
        .as_deref()
        .unwrap()
        .contains(&u_token));

    // 再切回 B：B 自身的查看器与清理预览恢复；确认清理只作用于 B 目录。
    app.switch_tab(2, &ctx);
    assert_eq!(app.image_viewer.as_ref().unwrap().src, "images/b.png");
    assert!(app.show_resources);
    assert!(app.pending_cleanup.is_some());
    app.confirm_cleanup_unused(&ctx);
    assert!(app.pending_cleanup.is_none());
    assert!(!b_dir.join("images/stale.png").exists());
    assert!(b_dir.join("images/b.png").is_file());

    // 回 U 另存：仅 U 的暂存图片写入 U 的目录，不污染 B。
    app.switch_tab(1, &ctx);
    let u_dir = dir.join("udir");
    std::fs::create_dir_all(&u_dir).unwrap();
    let u_path = u_dir.join("u.mm");
    assert!(app.save_as_path(&u_path, &ctx));
    assert_eq!(std::fs::read(u_dir.join("images/u.png")).unwrap(), u_bytes);
    assert!(crate::media::pending_image_bytes(&u_token).is_none());
    assert!(app
        .map
        .root
        .rich_html
        .as_deref()
        .unwrap()
        .contains("images/u.png"));
    assert!(!b_dir.join("images/u.png").exists());

    // 在 B 打开查看器/附件/导出窗口后执行导入替换：相关界面状态与时间基线按新文档清理。
    app.switch_tab(2, &ctx);
    assert!(app.image_viewer.is_some());
    app.show_resources = true;
    app.export_dialog = Some(ExportDialogState::new(ExportKind::Svg));
    app.apply_imported_map(MindMap::with_root_text("导入根"));
    assert_eq!(app.map.root.text, "导入根");
    assert!(app.image_viewer.is_none());
    assert!(!app.show_resources);
    assert!(app.pending_cleanup.is_none());
    assert!(app.export_dialog.is_none());
    assert_eq!(app.time_baseline.root.text, "导入根");
    assert!(app.undo.is_empty());
    assert!(app.file_path.is_none());
    assert!(app.dirty);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t41_图片插入与另存迁移时间基线及离屏导出整合() {
    let ctx = Context::default();
    let dir = t15_dir("media-time-export");
    let old_dir = dir.join("old");
    let new_dir = dir.join("new");
    std::fs::create_dir_all(old_dir.join("images")).unwrap();
    std::fs::create_dir_all(new_dir.join("images")).unwrap();
    let old_img = test_png(12, 6, [60, 70, 80, 255]);
    std::fs::write(old_dir.join("images/a.png"), &old_img).unwrap();
    // 目标目录已有同名不同内容文件：另存迁移必须改名并保留目标文件。
    std::fs::write(new_dir.join("images/a.png"), b"KEEP").unwrap();

    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    let root = app.map.root.id;
    app.map.root.rich_html = Some(
            r#"<html><head></head><body><p>根</p><img src="images/a.png" width="12" height="6"/></body></html>"#
                .into(),
        );
    let child = app.map.add_child(root, "子", None).unwrap();
    let old_ts = "1700000000000";
    app.map.root.modified = Some(old_ts.into());
    app.map.find_mut(child).unwrap().modified = Some(old_ts.into());
    app.file_path = Some(old_dir.join("old.mm"));
    app.time_baseline = app.map.clone();
    app.select_only(root);

    // 1) 插入图片：走一次撤销、置脏，仅修改被编辑的根节点 MODIFIED。
    let add_img = dir.join("add.png");
    std::fs::write(&add_img, test_png(8, 4, [1, 1, 1, 255])).unwrap();
    assert!(app.insert_image_file_into_selected(&add_img, &ctx));
    assert!(app.dirty);
    assert_eq!(app.undo.len(), 1);
    assert_ne!(app.map.root.modified.as_deref(), Some(old_ts));
    assert_eq!(
        app.map.find(child).unwrap().modified.as_deref(),
        Some(old_ts)
    );
    let root_ts_after_insert = app.map.root.modified.clone();

    // 2) 另存为到新目录：复制/改名资源并改写 src，但不修改节点时间戳，且同步基线。
    let new_map = new_dir.join("new.mm");
    assert!(app.save_as_path(&new_map, &ctx));
    assert_eq!(
        std::fs::read(new_dir.join("images/a.png")).unwrap(),
        b"KEEP"
    );
    assert_eq!(
        std::fs::read(new_dir.join("images/a-1.png")).unwrap(),
        old_img
    );
    assert!(new_dir.join("images/add.png").is_file());
    assert_eq!(app.map.root.modified, root_ts_after_insert);
    assert_eq!(
        app.map.find(child).unwrap().modified.as_deref(),
        Some(old_ts)
    );
    assert_eq!(app.time_baseline.root.modified, root_ts_after_insert);
    // 保存迁移后仅修改子节点：父节点不因 src 改写被误判为内容修改。
    app.map.find_mut(child).unwrap().text = "子改".into();
    app.touch();
    assert_eq!(
        app.map.root.modified, root_ts_after_insert,
        "父节点未编辑，不得因资源路径迁移补写修改时间"
    );
    assert_ne!(
        app.map.find(child).unwrap().modified.as_deref(),
        Some(old_ts)
    );

    // 3) 离屏导出 SVG/PNG/JPEG：解析相对图片，不修改文档/撤销/脏/时间。
    let dirty_before = app.dirty;
    let undo_before = app.undo.len();
    let html_before = app.map.root.rich_html.clone();
    let root_ts_before = app.map.root.modified.clone();
    let base = app.map_base_dir();
    let svg_bytes = app
        .export_dialog_bytes(&ExportDialogState::new(ExportKind::Svg), base.as_deref())
        .unwrap();
    let svg = String::from_utf8(svg_bytes).unwrap();
    assert!(svg.contains("<image"));
    assert!(svg.contains("data:image/png;base64,"));
    let png = app
        .export_dialog_bytes(&ExportDialogState::new(ExportKind::Png), base.as_deref())
        .unwrap();
    assert!(png.starts_with(&[0x89, b'P', b'N', b'G']));
    let jpg = app
        .export_dialog_bytes(&ExportDialogState::new(ExportKind::Jpeg), base.as_deref())
        .unwrap();
    assert!(jpg.starts_with(&[0xFF, 0xD8]));
    assert_eq!(app.dirty, dirty_before);
    assert_eq!(app.undo.len(), undo_before);
    assert_eq!(app.map.root.rich_html, html_before);
    assert_eq!(app.map.root.modified, root_ts_before);

    // 4) 未命名文档的待保存图片同样可离屏导出，且导出不消费暂存。
    let mut unsaved = test_app();
    let token = crate::media::register_pending_image("shot.png", test_png(4, 4, [7, 8, 9, 255]));
    unsaved.map.root.text = "图".into();
    unsaved.map.root.rich_html = Some(crate::ui_fmt!(
        r#"<html><head></head><body><p>图</p><img src="{token}" width="4" height="4"/></body></html>"#
    ));
    unsaved.time_baseline = unsaved.map.clone();
    let svg = String::from_utf8(
        unsaved
            .export_dialog_bytes(&ExportDialogState::new(ExportKind::Svg), None)
            .unwrap(),
    )
    .unwrap();
    assert!(svg.contains("data:image/png;base64,"));
    let png = unsaved
        .export_dialog_bytes(&ExportDialogState::new(ExportKind::Png), None)
        .unwrap();
    assert!(png.starts_with(&[0x89, b'P', b'N', b'G']));
    assert!(
        crate::media::pending_image_bytes(&token).is_some(),
        "导出不得消费未保存文档的暂存图片"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
/// T46：展开至 N 层、递归展开、折叠其他、仅显示路径与恢复原状态；隐藏节点不丢失。
#[test]
fn t46_层级折叠仅路径与恢复原状态保留隐藏节点() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let a1 = app.map.add_child(a, "A1", None).unwrap();
    let a11 = app.map.add_child(a1, "A11", None).unwrap();
    let a2 = app.map.add_child(a, "A2", None).unwrap();
    let a21 = app.map.add_child(a2, "A21", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    let _b1 = app.map.add_child(b, "B1", None).unwrap();
    let total = app.map.total_nodes();
    let before = mm::to_xml(&app.map).unwrap();
    // T41：加载后建立时间基线；折叠/展开/浏览不改写节点时间戳。
    app.time_baseline = app.map.clone();
    app.undo.clear();
    app.redo.clear();
    app.dirty = false;
    app.selected = Some(a1);

    // 展开至 1 层：根展开，一级分支（有孩子）折叠；节点总数与内容不变。
    app.fold_to_level_cmd(1, &ctx);
    assert!(!app.map.find(root).unwrap().folded);
    assert!(app.map.find(a).unwrap().folded);
    assert!(app.map.find(b).unwrap().folded);
    assert_eq!(app.map.total_nodes(), total, "折叠不能删除隐藏节点");
    assert_eq!(app.map.find(a11).unwrap().text, "A11");
    assert_eq!(app.undo.len(), 1);
    assert!(app.dirty);
    // 恢复原状态：折叠状态与视图还原，节点仍在。
    app.restore_fold_state_cmd(&ctx);
    assert!(!app.map.find(a).unwrap().folded);
    assert!(!app.map.find(b).unwrap().folded);
    assert!(!app.map.find(a2).unwrap().folded);
    assert_eq!(mm::to_xml(&app.map).unwrap(), before);
    assert!(app.fold_restore.is_none());
    assert_eq!(app.map.total_nodes(), total);

    // 递归展开当前分支：只影响当前子树。
    app.undo.clear();
    app.redo.clear();
    app.dirty = false;
    app.map.find_mut(a).unwrap().folded = true;
    app.map.find_mut(a1).unwrap().folded = true;
    app.map.find_mut(b).unwrap().folded = true;
    app.selected = Some(a);
    app.expand_current_recursive(&ctx);
    assert!(!app.map.find(a).unwrap().folded);
    assert!(!app.map.find(a1).unwrap().folded);
    assert!(app.map.find(b).unwrap().folded, "其他分支保持不变");
    assert_eq!(app.undo.len(), 1);
    assert_eq!(app.map.total_nodes(), total);
    app.restore_fold_state_cmd(&ctx);
    app.undo.clear();
    app.redo.clear();
    app.dirty = false;

    // 折叠其他：保留根路径与当前子树，折叠 A2/B；隐藏节点仍存在。
    app.map.find_mut(a).unwrap().folded = false;
    app.map.find_mut(a1).unwrap().folded = false;
    app.map.find_mut(a2).unwrap().folded = false;
    app.map.find_mut(b).unwrap().folded = false;
    app.selected = Some(a11);
    app.fold_others_cmd(&ctx);
    assert!(!app.map.find(root).unwrap().folded);
    assert!(!app.map.find(a).unwrap().folded);
    assert!(!app.map.find(a1).unwrap().folded);
    assert!(app.map.find(a2).unwrap().folded);
    assert!(app.map.find(b).unwrap().folded);
    assert_eq!(app.map.total_nodes(), total);
    assert_eq!(app.map.find(a21).unwrap().text, "A21");
    assert_eq!(app.map.find(a11).unwrap().text, "A11");
    app.do_undo(&ctx);
    assert!(!app.map.find(a2).unwrap().folded);
    assert!(!app.map.find(b).unwrap().folded);
    app.fold_restore = None;
    app.undo.clear();
    app.redo.clear();
    app.dirty = false;

    // 仅显示路径：视图只包含根→A→A1→A11，原树与折叠状态不变，不产生撤销/脏标记。
    let folds_snapshot = app.map.collect_fold_states();
    let view_before = app.view;
    app.selected = Some(a11);
    app.show_only_path_cmd(&ctx);
    assert_eq!(app.path_only, Some(a11));
    assert!(!app.dirty);
    assert!(app.undo.is_empty());
    app.refresh_view_projection();
    let projected = app.display_map().clone();
    let mut projected_ids = Vec::new();
    projected.for_each(|n| projected_ids.push(n.id));
    assert_eq!(projected_ids, vec![root, a, a1, a11]);
    assert!(projected.find(b).is_none());
    assert!(projected.find(a2).is_none());
    assert_eq!(app.map.total_nodes(), total, "原树隐藏节点不丢失");
    assert_eq!(app.map.collect_fold_states(), folds_snapshot);
    // 恢复原状态：清除路径过滤并还原视图；隐藏节点重新可见。
    app.restore_fold_state_cmd(&ctx);
    assert!(app.path_only.is_none());
    assert_eq!(app.view.pan, view_before.pan);
    assert_eq!(app.view.zoom, view_before.zoom);
    app.refresh_view_projection();
    assert!(app.display_map().find(b).is_some());
    assert_eq!(app.map.total_nodes(), total);
}

/// T47：专注临时根、面包屑、上级/全图、Esc/Home、全屏；退出还原视图且不改原树。
#[test]
fn t47_专注临时根面包屑上级退出还原视图且不改原树() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let a1 = app.map.add_child(a, "A1", None).unwrap();
    let _a11 = app.map.add_child(a1, "A11", None).unwrap();
    let a2 = app.map.add_child(a, "A2", None).unwrap();
    let _a21 = app.map.add_child(a2, "A21", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    let _b1 = app.map.add_child(b, "B1", None).unwrap();
    app.map.find_mut(a1).unwrap().folded = true;
    let before = mm::to_xml(&app.map).unwrap();
    let total = app.map.total_nodes();
    let saved_view = View {
        pan: Vec2::new(12.0, -7.0),
        zoom: 1.7,
    };
    app.view = saved_view;
    app.selected = Some(a1);
    app.enter_focus(&ctx);
    assert_eq!(app.focus_root, Some(a1));
    assert_eq!(mm::to_xml(&app.map).unwrap(), before, "进入专注不改原树");
    assert!(!app.dirty);
    assert!(app.undo.is_empty());
    let crumbs = app.focus_breadcrumb();
    let crumb_ids: Vec<NodeId> = crumbs.iter().map(|(id, _)| *id).collect();
    let crumb_labels: Vec<&str> = crumbs.iter().map(|(_, t)| t.as_str()).collect();
    assert_eq!(crumb_ids, vec![root, a, a1]);
    assert_eq!(crumb_labels, vec!["根", "A", "A1"]);
    app.refresh_view_projection();
    let view_map = app.display_map();
    assert_eq!(view_map.root.id, a1, "专注视图以临时根为根");
    assert!(!view_map.root.folded, "临时根强制展开以便看到子节点");
    assert!(view_map.find(b).is_none());
    assert!(view_map.find(_a11).is_some());
    assert!(app.map.find(a1).unwrap().folded, "原折叠状态不被专注修改");
    assert_eq!(app.map.total_nodes(), total);

    // 专注临时根受根级保护：不能升降级/删除/插父/复制/合并/改同级顺序。
    app.selected = Some(a1);
    app.promote_selected(&ctx);
    app.demote_selected(&ctx);
    app.delete_selected(&ctx);
    app.insert_parent_node(&ctx);
    app.duplicate_selected_branch(&ctx);
    app.merge_selected_siblings(&ctx);
    app.move_selected_sibling(&ctx, -1);
    assert!(app.undo.is_empty());
    assert!(app.editing.is_none());
    assert_eq!(mm::to_xml(&app.map).unwrap(), before);
    // 临时根上“添加兄弟”等价于添加子节点；取消编辑完整回滚。
    app.add_sibling_node(&ctx);
    assert!(app.editing.is_some());
    assert_eq!(app.map.find(a1).unwrap().children.len(), 2);
    app.cancel_edit(&ctx);
    assert_eq!(app.map.find(a1).unwrap().children.len(), 1);
    assert_eq!(mm::to_xml(&app.map).unwrap(), before);
    assert!(app.undo.is_empty());

    // 上级：临时根移到父节点；父节点为根时退出并还原视图。
    app.focus_to_parent(&ctx);
    assert_eq!(app.focus_root, Some(a));
    assert_eq!(app.selected, Some(a));
    assert_eq!(
        app.focus_breadcrumb()
            .iter()
            .map(|(id, _)| *id)
            .collect::<Vec<_>>(),
        vec![root, a]
    );
    app.refresh_view_projection();
    assert_eq!(app.display_map().root.id, a);
    assert!(app.display_map().find(b).is_none());
    assert!(app.display_map().find(a2).is_some());
    app.view = View {
        pan: Vec2::new(90.0, 40.0),
        zoom: 0.4,
    };
    app.focus_to_parent(&ctx);
    assert!(app.focus_root.is_none());
    assert_eq!(app.view.pan, saved_view.pan);
    assert_eq!(app.view.zoom, saved_view.zoom);
    assert_eq!(mm::to_xml(&app.map).unwrap(), before);
    assert!(!app.dirty);
    app.refresh_view_projection();
    assert_eq!(app.display_map().root.id, root);

    // 面包屑跳转 + Esc 退出。
    app.enter_focus(&ctx);
    app.focus_jump(a, &ctx);
    assert_eq!(app.focus_root, Some(a));
    run_shortcuts(
        &mut app,
        &ctx,
        vec![key_event(Key::Escape)],
        eframe::egui::Modifiers::default(),
    );
    assert!(app.focus_root.is_none(), "Esc 退出专注");
    assert_eq!(app.view.pan, saved_view.pan);

    // Home 退出专注并回到根；F11 切换全屏。
    app.enter_focus(&ctx);
    run_shortcuts(
        &mut app,
        &ctx,
        vec![key_event(Key::Home)],
        eframe::egui::Modifiers::default(),
    );
    assert!(app.focus_root.is_none());
    assert_eq!(app.selected, Some(root));
    assert!(app.fit_pending);
    run_shortcuts(
        &mut app,
        &ctx,
        vec![key_event(Key::F11)],
        eframe::egui::Modifiers::default(),
    );
    assert!(app.fullscreen);
    run_shortcuts(
        &mut app,
        &ctx,
        vec![key_event(Key::F11)],
        eframe::egui::Modifiers::default(),
    );
    assert!(!app.fullscreen);

    // 专注节点被撤销删除后自动退出并还原视图。
    app.selected = Some(a);
    app.undo.clear();
    app.redo.clear();
    app.dirty = false;
    app.add_child_node(&ctx);
    let temp_id = app.editing.as_ref().unwrap().id;
    app.editing.as_mut().unwrap().buf = "临时焦点".into();
    app.commit_edit(&ctx);
    let saved2 = View {
        pan: Vec2::new(-3.0, 5.0),
        zoom: 1.2,
    };
    app.view = saved2;
    assert_eq!(app.selected, Some(temp_id));
    app.enter_focus(&ctx);
    assert_eq!(app.focus_root, Some(temp_id));
    app.do_undo(&ctx);
    assert!(app.map.find(temp_id).is_none());
    assert!(app.focus_root.is_none(), "专注目标被撤销后自动退出");
    assert_eq!(app.view.pan, saved2.pan);
    assert_eq!(app.view.zoom, saved2.zoom);
}

/// T47：只读禁止修改/撤销/保存/批量操作，保留导航、选择、复制；偏好可持久化往返。
#[test]
fn t47_只读禁写保留导航复制且偏好往返() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    let _a1 = app.map.add_child(a, "A1", None).unwrap();
    // 先制造一条撤销记录并进入脏状态。
    app.select_only(a);
    app.edit_node(a, &ctx);
    app.editing.as_mut().unwrap().buf = "A改".into();
    app.commit_edit(&ctx);
    assert_eq!(app.map.find(a).unwrap().text, "A改");
    assert_eq!(app.undo.len(), 1);
    assert!(app.dirty);

    app.prefs.read_only = true;
    let before = mm::to_xml(&app.map).unwrap();
    let undo_len = app.undo.len();
    let dirty_before = app.dirty;
    let total = app.map.total_nodes();
    app.select_only(a);
    app.add_child_node(&ctx);
    app.add_sibling_node(&ctx);
    app.add_sibling_before_node(&ctx);
    app.edit_node(a, &ctx);
    app.outline_begin_edit(a, &ctx);
    app.outline_enter_new(&ctx);
    app.outline_indent(true, &ctx);
    assert!(app.editing.is_none());
    app.toggle_fold(&ctx);
    assert!(!app.map.find(a).unwrap().folded);
    app.delete_selected(&ctx);
    app.delete_selected_keep_children(&ctx);
    app.cut_selected(&ctx);
    app.paste_into_selected(&ctx, Some("- 外部"));
    app.insert_current_time(&ctx);
    app.promote_selected(&ctx);
    app.demote_selected(&ctx);
    app.move_selected_sibling(&ctx, -1);
    app.duplicate_selected_branch(&ctx);
    app.insert_parent_node(&ctx);
    app.merge_selected_siblings(&ctx);
    app.balance_sides(&ctx);
    app.set_all_folded(true, &ctx);
    assert!(!app.apply_note_edit(a, "备注", "", true, &ctx));
    assert!(!app.apply_batch_note(&[a], "批量", &ctx));
    assert!(!app.move_nodes_relative(&[a], b, false, &ctx));
    app.do_undo(&ctx);
    app.do_redo(&ctx);
    assert!(!app.save_document(&ctx));
    assert!(!app.save_as(&ctx));
    app.restore_fold_state_cmd(&ctx);
    app.go_home(&ctx);
    assert_eq!(app.selected, Some(root), "导航与选择仍可用");
    assert_eq!(mm::to_xml(&app.map).unwrap(), before);
    assert_eq!(app.undo.len(), undo_len);
    assert_eq!(app.dirty, dirty_before);
    assert_eq!(app.map.total_nodes(), total);

    // 只读下仍可多选、复制、专注查看。
    app.select_only(b);
    app.toggle_select_node(a);
    assert_eq!(app.selected_ids().len(), 2);
    app.copy_selected(&ctx);
    assert_eq!(app.clipboard.len(), 2);
    app.enter_focus(&ctx);
    assert_eq!(app.focus_root, Some(a));
    app.exit_focus(&ctx);
    assert!(app.focus_root.is_none());
    assert_eq!(mm::to_xml(&app.map).unwrap(), before);

    // 偏好读写往返。
    let prefs = AppPrefs {
        read_only: true,
        ..AppPrefs::default()
    };
    let text = prefs.to_text();
    assert!(text.contains("read_only=true"));
    assert!(AppPrefs::from_text(&text).read_only);
    assert!(!AppPrefs::default().read_only);
    assert!(!AppPrefs::from_text("read_only=false\n").read_only);

    // 关闭只读后恢复写入与撤销。
    app.prefs.read_only = false;
    app.select_only(a);
    app.add_child_node(&ctx);
    assert!(app.editing.is_some());
    app.cancel_edit(&ctx);
    app.do_undo(&ctx);
    assert_eq!(app.map.find(a).unwrap().text, "A");
}

/// T48：独占大纲行内改名、Enter 新增、Tab/Shift+Tab 降升；退出后画布 Tab 仍添加孩子。
#[test]
fn t48_独占大纲改名新增降升与退出后画布_tab() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    app.undo.clear();
    app.redo.clear();
    app.dirty = false;
    app.selected = Some(a);
    app.set_outline_mode(true, &ctx);
    assert!(app.outline_mode);
    assert_eq!(
        app.outline_visible_ids()
            .iter()
            .map(|(id, d)| (*id, *d))
            .collect::<Vec<_>>(),
        vec![(root, 0), (a, 1), (b, 1)]
    );

    // 行内改名。
    app.outline_begin_edit(a, &ctx);
    assert_eq!(app.editing.as_ref().map(|e| e.id), Some(a));
    assert_eq!(app.outline_pending_focus, Some(a));
    app.editing.as_mut().unwrap().buf = "A改名".into();
    app.commit_edit(&ctx);
    assert_eq!(app.map.find(a).unwrap().text, "A改名");
    assert_eq!(app.undo.len(), 1);
    assert!(app.editing.is_none());

    // Enter 新增：在当前节点后新增兄弟并保持编辑。
    app.selected = Some(a);
    app.outline_enter_new(&ctx);
    let new_id = app.editing.as_ref().unwrap().id;
    assert!(app.editing.as_ref().unwrap().is_new);
    assert_eq!(app.map.parent_of(new_id), Some(root));
    assert_eq!(app.map.index_of(root, new_id), Some(1));
    assert_eq!(app.outline_pending_focus, Some(new_id));
    assert_eq!(app.undo.len(), 2);
    app.editing.as_mut().unwrap().buf = "新节点".into();
    app.commit_edit(&ctx);
    assert_eq!(app.map.find(new_id).unwrap().text, "新节点");
    assert_eq!(app.undo.len(), 2);

    // Tab 降一级：成为前一个兄弟 A 的孩子，并保持编辑。
    app.select_only(new_id);
    app.outline_indent(true, &ctx);
    assert_eq!(app.map.parent_of(new_id), Some(a));
    assert_eq!(app.editing.as_ref().map(|e| e.id), Some(new_id));
    assert_eq!(app.outline_pending_focus, Some(new_id));
    assert_eq!(app.map.find(new_id).unwrap().text, "新节点");
    // Shift+Tab 升一级：回到根的兄弟位置。
    app.outline_indent(false, &ctx);
    assert_eq!(app.map.parent_of(new_id), Some(root));
    assert_eq!(app.map.index_of(root, new_id), Some(1));
    assert_eq!(app.editing.as_ref().map(|e| e.id), Some(new_id));
    assert_eq!(app.map.find(new_id).unwrap().text, "新节点");

    // 编辑中退出大纲：提交编辑；空的新建节点回滚。
    app.outline_enter_new(&ctx);
    let blank = app.editing.as_ref().unwrap().id;
    let total_before_blank = app.map.total_nodes();
    app.set_outline_mode(false, &ctx);
    assert!(!app.outline_mode);
    assert!(app.editing.is_none());
    assert!(app.map.find(blank).is_none(), "空白新节点退出时回滚");
    assert_eq!(app.map.total_nodes(), total_before_blank - 1);

    // 焦点离开大纲后，画布 Tab 仍添加孩子。
    app.select_only(a);
    let a_children = app.map.find(a).unwrap().children.len();
    run_shortcuts(
        &mut app,
        &ctx,
        vec![key_event(Key::Tab)],
        eframe::egui::Modifiers::default(),
    );
    assert_eq!(app.map.find(a).unwrap().children.len(), a_children + 1);
    assert!(app.editing.is_some());
    app.cancel_edit(&ctx);
    assert_eq!(app.map.find(a).unwrap().children.len(), a_children);
}

/// T49：大纲多行粘贴、拖动排序（含循环/无变化拒绝）、批量备注与共用撤销栈。
#[test]
fn t49_大纲多行粘贴拖动排序批量备注共享撤销栈() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let a1 = app.map.add_child(a, "A1", None).unwrap();
    let _a11 = app.map.add_child(a1, "A11", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    let c = app.map.add_child(root, "C", None).unwrap();
    let total = app.map.total_nodes();
    app.undo.clear();
    app.redo.clear();
    app.dirty = false;
    app.set_outline_mode(true, &ctx);

    // 多行粘贴（缩进大纲）插入到 A 下：一次撤销。
    app.select_only(a);
    app.outline_paste_multiline("- 粘贴1\n  - 粘贴1.1\n- 粘贴2", &ctx);
    {
        let children = &app.map.find(a).unwrap().children;
        assert_eq!(children.len(), 3);
        assert_eq!(children[1].text, "粘贴1");
        assert_eq!(children[1].children[0].text, "粘贴1.1");
        assert_eq!(children[2].text, "粘贴2");
    }
    assert_eq!(app.undo.len(), 1);

    // 拖动排序：C 移到 B 前 -> A,C,B；一次撤销。
    assert!(app.move_nodes_relative(&[c], b, false, &ctx));
    let order = |app: &FreemindApp| -> Vec<String> {
        app.map
            .root
            .children
            .iter()
            .map(|n| n.text.clone())
            .collect()
    };
    assert_eq!(order(&app), vec!["A", "C", "B"]);
    assert_eq!(app.undo.len(), 2);
    // 多选拖动 [B,C] 移到 A 前，按文档顺序保持 C,B -> C,B,A；一次撤销。
    assert!(app.move_nodes_relative(&[b, c], a, false, &ctx));
    assert_eq!(order(&app), vec!["C", "B", "A"]);
    assert_eq!(app.undo.len(), 3);
    // 同父顺序未变化：不写文档、不产生撤销、不改变脏标记。
    let undo_before = app.undo.len();
    let dirty_before = app.dirty;
    assert!(!app.move_nodes_relative(&[c], b, false, &ctx));
    assert_eq!(app.undo.len(), undo_before);
    assert_eq!(app.dirty, dirty_before);
    assert_eq!(order(&app), vec!["C", "B", "A"]);
    // 循环/拖入自身子树拒绝；根节点不可拖动。
    let xml_before = mm::to_xml(&app.map).unwrap();
    let undo_before = app.undo.len();
    assert!(!app.move_nodes_relative(&[a], a1, true, &ctx));
    assert!(!app.move_nodes_relative(&[root], b, false, &ctx));
    assert!(!app.move_nodes_relative(&[a], root, false, &ctx));
    assert_eq!(app.undo.len(), undo_before);
    assert_eq!(mm::to_xml(&app.map).unwrap(), xml_before);

    // 批量备注：A、B 多选；B 原有带格式备注，写入后保留外框并重建正文。
    app.select_only(a);
    app.toggle_select_node(b);
    app.map.find_mut(b).unwrap().note = Some("旧备注".into());
    app.map.find_mut(b).unwrap().note_html =
        Some("<html><head></head><body><p><b>旧备注</b></p></body></html>".into());
    app.outline_batch_note_open = true;
    app.outline_batch_note = "新备注".into();
    let undo_before = app.undo.len();
    assert!(app.apply_batch_note_selected(&ctx));
    assert_eq!(app.undo.len(), undo_before + 1);
    assert_eq!(app.map.find(a).unwrap().note.as_deref(), Some("新备注"));
    assert_eq!(app.map.find(b).unwrap().note.as_deref(), Some("新备注"));
    let b_html = app.map.find(b).unwrap().note_html.clone().unwrap();
    assert!(b_html.contains("<html") && b_html.contains("新备注"));
    // 一次撤销恢复两个节点的备注与富文本外框。
    app.do_undo(&ctx);
    assert_eq!(app.map.find(a).unwrap().note, None);
    assert_eq!(app.map.find(b).unwrap().note.as_deref(), Some("旧备注"));
    assert!(app
        .map
        .find(b)
        .unwrap()
        .note_html
        .as_deref()
        .unwrap()
        .contains("<b>旧备注</b>"));
    // 继续撤销共用的层级操作：多选移动、单节点移动、多行粘贴依次还原。
    app.do_undo(&ctx);
    assert_eq!(order(&app), vec!["A", "C", "B"]);
    app.do_undo(&ctx);
    assert_eq!(order(&app), vec!["A", "B", "C"]);
    app.do_undo(&ctx);
    assert_eq!(app.map.find(a).unwrap().children.len(), 1);
    assert_eq!(app.map.find(a).unwrap().children[0].text, "A1");
    assert_eq!(app.map.total_nodes(), total);
    assert!(app.undo.is_empty());
}

/// T49：大纲与画布共用选区/折叠/撤销栈；退出大纲后画布 Tab 恢复添加孩子。
#[test]
fn t49_大纲与画布选择折叠同步且退出大纲后_tab恢复() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let a1 = app.map.add_child(a, "A1", None).unwrap();
    let _a11 = app.map.add_child(a1, "A11", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    app.undo.clear();
    app.redo.clear();
    app.dirty = false;
    app.set_outline_mode(true, &ctx);

    // 大纲选择与画布共用 selected/multi_selected。
    app.select_only(a);
    app.toggle_select_node(b);
    let selected = app.selected_ids();
    assert_eq!(selected.len(), 2);
    assert!(selected.contains(&a) && selected.contains(&b));
    // 在大纲中折叠 A：大纲可见行与画布使用同一折叠状态。
    app.select_only(a);
    app.toggle_fold(&ctx);
    assert!(app.map.find(a).unwrap().folded);
    let visible: Vec<NodeId> = app
        .outline_visible_ids()
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    assert_eq!(visible, vec![root, a, b]);
    assert_eq!(app.map.visible_nodes(), 3);
    app.toggle_fold(&ctx);
    assert!(!app.map.find(a).unwrap().folded);
    assert_eq!(app.map.visible_nodes(), 5);
    let visible: Vec<NodeId> = app
        .outline_visible_ids()
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    assert!(visible.contains(&a1));
    assert!(visible.contains(&_a11));

    // 大纲编辑中退出：提交改名并释放焦点；画布 Tab 添加孩子。
    app.select_only(a);
    app.outline_begin_edit(a, &ctx);
    app.editing.as_mut().unwrap().buf = "A同步".into();
    app.set_outline_mode(false, &ctx);
    assert!(!app.outline_mode);
    assert!(app.editing.is_none());
    assert_eq!(app.map.find(a).unwrap().text, "A同步");
    let children_before = app.map.find(a).unwrap().children.len();
    run_shortcuts(
        &mut app,
        &ctx,
        vec![key_event(Key::Tab)],
        eframe::egui::Modifiers::default(),
    );
    assert_eq!(app.map.find(a).unwrap().children.len(), children_before + 1);
    assert!(app.editing.is_some());
    app.cancel_edit(&ctx);
    assert_eq!(app.map.find(a).unwrap().children.len(), children_before);
    // 共享撤销栈：撤销最近一次改名。
    app.do_undo(&ctx);
    assert_eq!(app.map.find(a).unwrap().text, "A");
}

/// T23+T46/T47：过滤隐藏与专注/仅路径投影协同；过滤变化立即刷新投影与大纲列表。
#[test]
fn t23_t46_t47_过滤与专注仅路径投影协同并刷新缓存() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let a1 = app.map.add_child(a, "A1", None).unwrap();
    let a2 = app.map.add_child(a, "A2", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    let b1 = app.map.add_child(b, "B1", None).unwrap();
    app.map.find_mut(a1).unwrap().icons.push("idea".into());
    app.map.find_mut(b1).unwrap().icons.push("star".into());
    app.time_baseline = app.map.clone();
    let before = mm::to_xml(&app.map).unwrap();

    // 专注 A 内选中 A1，再应用 idea 过滤：A 作为匹配祖先保持可见，A2 被过滤隐藏。
    app.select_only(a1);
    app.enter_focus(&ctx);
    app.focus_jump(a, &ctx);
    app.select_only(a1);
    app.filter.conditions = vec![FilterCondition::Icon {
        icon: "idea".into(),
    }];
    assert_eq!(app.apply_filter(&ctx), 1);
    assert_eq!(app.focus_root, Some(a), "专注根 A 是匹配祖先，应保留专注");
    assert_eq!(app.selected, Some(a1));
    assert_eq!(app.filter.matches, vec![a1]);
    assert!(app.map.find(a2).unwrap().filter_hidden);
    assert!(
        app.view_projection_key.is_some(),
        "过滤应用后应立即刷新投影缓存"
    );
    {
        let view = app.display_map();
        assert_eq!(view.root.id, a);
        assert!(view.find(a1).is_some());
        assert!(view.find(a2).map(|n| n.filter_hidden).unwrap_or(false));
        assert!(view.find(b).is_none(), "专注投影不包含子树外节点");
    }
    let ids: Vec<NodeId> = app
        .outline_visible_ids()
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    assert_eq!(ids, vec![root, a, a1], "大纲列表跳过被过滤隐藏的节点");

    // 清除过滤：专注仍保留，A2 在投影与大纲中恢复可见。
    app.clear_filter(&ctx);
    assert_eq!(app.focus_root, Some(a));
    assert_eq!(app.selected, Some(a1));
    app.refresh_view_projection();
    assert!(app.display_map().find(a2).is_some());
    assert!(app.display_map().find(b).is_none());
    let ids: Vec<NodeId> = app
        .outline_visible_ids()
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    assert!(ids.contains(&a2) && ids.contains(&b1));
    app.exit_focus(&ctx);

    // 仅显示路径 A1 + idea 过滤：路径目标为匹配节点，过滤器与路径投影并存。
    app.select_only(a1);
    app.show_only_path_cmd(&ctx);
    assert_eq!(app.path_only, Some(a1));
    app.filter.conditions = vec![FilterCondition::Icon {
        icon: "idea".into(),
    }];
    assert_eq!(app.apply_filter(&ctx), 1);
    assert_eq!(app.path_only, Some(a1), "路径目标可见时应保留仅路径");
    app.refresh_view_projection();
    {
        let view = app.display_map();
        assert_eq!(view.root.id, root);
        let mut ids = Vec::new();
        view.for_each(|n| ids.push(n.id));
        assert_eq!(ids, vec![root, a, a1]);
    }
    let ids: Vec<NodeId> = app
        .outline_visible_ids()
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    assert_eq!(ids, vec![root, a, a1]);

    // 仅路径下插入导图：新节点在路径过滤中不可见，选区可见性规则应退出仅路径。
    let total_before_insert = app.map.total_nodes();
    let undo_before_insert = app.undo.len();
    let inserted = app
        .insert_external_map(MindMap::with_root_text("插入根"))
        .expect("非只读模式应可插入导图");
    assert_eq!(app.map.parent_of(inserted), Some(a1));
    assert!(
        app.path_only.is_none(),
        "选中被路径过滤隐藏的新节点时应退出仅路径"
    );
    assert_eq!(app.map.total_nodes(), total_before_insert + 1);
    assert_eq!(app.undo.len(), undo_before_insert + 1);
    app.do_undo(&ctx);
    assert_eq!(app.map.total_nodes(), total_before_insert);
    assert!(app.map.find(inserted).is_none());

    // 过滤改为 star：路径目标 A1 变为隐藏，仅路径应自动退出；投影只呈现 star 匹配及祖先。
    app.filter.conditions = vec![FilterCondition::Icon {
        icon: "star".into(),
    }];
    assert_eq!(app.apply_filter(&ctx), 1);
    assert!(app.path_only.is_none(), "路径目标被过滤隐藏时应退出仅路径");
    assert!(app.focus_root.is_none());
    assert_eq!(app.filter.matches, vec![b1]);
    app.refresh_view_projection();
    {
        let view = app.display_map();
        assert!(view.find(a1).unwrap().filter_hidden);
        assert!(view.find(b1).is_some());
    }
    let ids: Vec<NodeId> = app
        .outline_visible_ids()
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    assert_eq!(ids, vec![root, b, b1]);

    // 清除后在 A 上专注，再应用 star：专注根 A 被隐藏，应自动退出专注并还原视图。
    app.clear_filter(&ctx);
    let saved_view = View {
        pan: Vec2::new(17.0, -9.0),
        zoom: 1.4,
    };
    app.view = saved_view;
    app.select_only(a);
    app.enter_focus(&ctx);
    assert_eq!(app.focus_root, Some(a));
    app.filter.conditions = vec![FilterCondition::Icon {
        icon: "star".into(),
    }];
    assert_eq!(app.apply_filter(&ctx), 1);
    assert!(app.focus_root.is_none(), "专注根被过滤隐藏时应退出专注");
    assert_eq!(app.view.pan, saved_view.pan);
    assert_eq!(app.view.zoom, saved_view.zoom);
    app.clear_filter(&ctx);
    assert_eq!(mm::to_xml(&app.map).unwrap(), before, "视图过滤不修改原树");
}

/// T23+T46/T47：过滤/投影/专注/大纲批量瞬态在切换、新建、打开、关闭、导入替换时清理或按文档恢复。
#[test]
fn t23_t46_t47_标签页新建关闭打开与导入替换清理瞬态不串过滤() {
    let ctx = Context::default();
    let dir = tabs_dir("outline-filter-transient");
    let a_path = dir.join("a.mm");
    let b_path = dir.join("b.mm");
    let c_path = dir.join("c.mm");
    std::fs::write(&a_path, t55_tab_xml_a()).unwrap();
    std::fs::write(&b_path, t55_tab_xml_b()).unwrap();
    std::fs::write(
        &c_path,
        r#"<map version="1.0.1"><node TEXT="C根"><node TEXT="C子"/></node></map>"#,
    )
    .unwrap();
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));
    app.open_path_with_backup(&a_path, &ctx);
    app.open_path_with_backup(&b_path, &ctx);
    assert_eq!(app.tabs.entries.len(), 2);
    assert_eq!(app.tabs.active, 1);
    assert_eq!(app.map.root.text, "B根");

    // B：图标 + star 过滤；专注 B分支 + 独占大纲 + 批量备注草稿。
    let b_branch = app.map.root.children[0].id;
    let b_child = app.map.find(b_branch).unwrap().children[0].id;
    app.select_only(b_branch);
    app.toggle_node_icon(b_branch, "star", &ctx);
    app.filter.conditions = vec![FilterCondition::Icon {
        icon: "star".into(),
    }];
    assert_eq!(app.apply_filter(&ctx), 1);
    assert_eq!(app.filter.matches, vec![b_branch]);
    assert!(app.map.find(b_child).unwrap().filter_hidden);
    app.select_only(b_branch);
    app.enter_focus(&ctx);
    app.refresh_view_projection();
    assert_eq!(app.display_map().root.id, b_branch);
    app.set_outline_mode(true, &ctx);
    app.outline_batch_note_open = true;
    app.outline_batch_note = "B草稿".into();

    // 切换到 A：B 的投影/专注/大纲/批量瞬态不得串入 A；A 自身过滤初始为空。
    app.switch_tab(0, &ctx);
    assert_eq!(app.map.root.text, "A根");
    assert!(app.focus_root.is_none() && app.focus_view_backup.is_none());
    assert!(app.path_only.is_none() && app.fold_restore.is_none());
    assert!(app.view_projection.is_none() && app.view_projection_key.is_none());
    assert!(!app.outline_mode && !app.outline_batch_note_open);
    assert!(app.outline_batch_note.is_empty());
    assert!(!app.filter.active && app.filter.conditions.is_empty());
    assert!(app.map.root.children.iter().all(|c| !c.filter_hidden));
    // A 建立自己的 idea 过滤与隐藏视图。
    let a_branch = app.map.root.children[0].id;
    let a_child = app.map.find(a_branch).unwrap().children[0].id;
    app.select_only(a_branch);
    app.toggle_node_icon(a_branch, "idea", &ctx);
    app.filter.conditions = vec![FilterCondition::Icon {
        icon: "idea".into(),
    }];
    assert_eq!(app.apply_filter(&ctx), 1);
    assert_eq!(app.filter.matches, vec![a_branch]);
    assert!(app.map.find(a_child).unwrap().filter_hidden);

    // 切回 B：B 的过滤/隐藏按文档恢复，其它视图瞬态保持清理状态。
    app.switch_tab(1, &ctx);
    assert_eq!(app.map.root.text, "B根");
    assert!(app.filter.active);
    assert_eq!(app.filter.matches, vec![b_branch]);
    assert!(app.map.find(b_child).unwrap().filter_hidden);
    assert!(!app.map.find(b_branch).unwrap().filter_hidden);
    assert!(app.focus_root.is_none() && app.path_only.is_none());
    assert!(app.view_projection.is_none() && app.view_projection_key.is_none());
    assert!(!app.outline_mode && !app.outline_batch_note_open);
    let ids: Vec<NodeId> = app
        .outline_visible_ids()
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    assert_eq!(ids, vec![app.map.root.id, b_branch]);

    // 新建标签页：退出专注/大纲/批量并清空新文档过滤；关闭后 B 的过滤保留但瞬态不回流。
    app.select_only(b_branch);
    app.enter_focus(&ctx);
    app.set_outline_mode(true, &ctx);
    app.outline_batch_note_open = true;
    app.outline_batch_note = "新建前草稿".into();
    app.action_new(&ctx);
    assert_eq!(app.tabs.entries.len(), 3);
    assert_eq!(app.tabs.active, 2);
    assert_eq!(app.map.root.text, "中心主题");
    assert!(app.focus_root.is_none() && app.path_only.is_none());
    assert!(app.view_projection.is_none() && app.view_projection_key.is_none());
    assert!(!app.outline_mode && !app.outline_batch_note_open && app.outline_batch_note.is_empty());
    assert!(!app.filter.active && app.filter.conditions.is_empty());
    app.close_tab_request(2, &ctx);
    assert!(app.tabs.pending_close.is_none());
    assert_eq!(app.tabs.entries.len(), 2);
    assert_eq!(app.tabs.active, 1);
    assert_eq!(app.map.root.text, "B根");
    assert!(app.filter.active);
    assert_eq!(app.filter.matches, vec![b_branch]);
    assert!(app.focus_root.is_none() && app.path_only.is_none());
    assert!(!app.outline_mode && !app.outline_batch_note_open);

    // 打开文件：新标签页 C 不继承 B 的过滤/投影/大纲状态；切回 B 过滤仍按文档保留。
    app.select_only(b_branch);
    app.enter_focus(&ctx);
    app.set_outline_mode(true, &ctx);
    app.outline_batch_note_open = true;
    app.outline_batch_note = "打开前草稿".into();
    app.open_path_with_backup(&c_path, &ctx);
    assert_eq!(app.tabs.entries.len(), 3);
    assert_eq!(app.tabs.active, 2);
    assert_eq!(app.map.root.text, "C根");
    assert!(app.focus_root.is_none() && app.path_only.is_none());
    assert!(app.view_projection.is_none() && app.view_projection_key.is_none());
    assert!(!app.outline_mode && !app.outline_batch_note_open && app.outline_batch_note.is_empty());
    assert!(!app.filter.active && app.filter.conditions.is_empty());
    assert!(app.map.root.children.iter().all(|c| !c.filter_hidden));
    app.switch_tab(1, &ctx);
    assert_eq!(app.map.root.text, "B根");
    assert!(app.filter.active && app.filter.matches == vec![b_branch]);
    assert!(app.map.find(b_child).unwrap().filter_hidden);
    assert!(app.focus_root.is_none() && app.path_only.is_none());
    assert!(app.view_projection.is_none() && app.view_projection_key.is_none());
    assert!(!app.outline_mode);

    // 导入替换：清除过滤隐藏/匹配与所有视图瞬态，新树无隐藏标记。
    app.select_only(b_branch);
    app.enter_focus(&ctx);
    app.set_outline_mode(true, &ctx);
    app.outline_batch_note_open = true;
    app.outline_batch_note = "导入前草稿".into();
    app.apply_imported_map(MindMap::with_root_text("替换根"));
    assert_eq!(app.map.root.text, "替换根");
    assert!(app.focus_root.is_none() && app.focus_view_backup.is_none());
    assert!(app.path_only.is_none() && app.fold_restore.is_none());
    assert!(app.view_projection.is_none() && app.view_projection_key.is_none());
    assert!(!app.outline_mode && !app.outline_batch_note_open && app.outline_batch_note.is_empty());
    assert!(
        !app.filter.active && app.filter.conditions.is_empty() && app.filter.matches.is_empty()
    );
    assert!(!app.map.root.filter_hidden);

    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

/// T23+T47：只读不阻断过滤/预设/导出，但阻止插入导图与导入确认；偏好往返保留两者。
#[test]
fn t23_t47_只读不阻断过滤预设导出且阻止插入与导入确认() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A 分支", None).unwrap();
    let a1 = app.map.add_child(a, "A1 命中", None).unwrap();
    let a2 = app.map.add_child(a, "A2 普通", None).unwrap();
    let b = app.map.add_child(root, "B 分支", None).unwrap();
    let b1 = app.map.add_child(b, "B1 命中", None).unwrap();
    app.map.find_mut(a1).unwrap().icons.push("idea".into());
    app.map.find_mut(b1).unwrap().icons.push("star".into());
    app.time_baseline = app.map.clone();
    let preset = FilterPreset::new(
        "只读预设",
        FilterLogic::Or,
        vec![FilterCondition::Icon {
            icon: "star".into(),
        }],
    );
    app.prefs.filter_presets.push(preset.clone());
    app.prefs.read_only = true;
    // 只读阻止 T40 属性写入（单节点与批量赋值）。
    app.select_only(a);
    app.set_node_attribute(a, "只读键", "值", AttributeDuplicatePolicy::Overwrite, &ctx);
    app.assign_attribute_to_selected("只读键", "值", AttributeDuplicatePolicy::Overwrite, &ctx);
    assert!(app.map.find(a).unwrap().attributes.is_empty());
    assert!(app.undo.is_empty());
    app.filter.open = true;
    app.filter.conditions = vec![FilterCondition::Icon {
        icon: "idea".into(),
    }];
    // 只读下仍可应用/清除过滤与加载预设，过滤窗口与只读偏好互不影响。
    assert_eq!(app.apply_filter(&ctx), 1);
    assert!(app.filter.active && app.filter.open && app.prefs.read_only);
    assert_eq!(app.filter.matches, vec![a1]);
    assert!(app.map.find(a2).unwrap().filter_hidden);
    app.clear_filter(&ctx);
    assert!(!app.filter.active && app.filter.open && app.prefs.read_only);
    assert!(app.load_filter_preset("只读预设", &ctx));
    assert!(app.filter.active && app.filter.open && app.prefs.read_only);
    assert_eq!(app.filter.matches, vec![b1]);
    let text = app.prefs.to_text();
    assert!(text.contains("read_only=true"));
    assert!(text.contains("filter_preset="));
    let loaded = AppPrefs::from_text(&text);
    assert!(loaded.read_only);
    assert_eq!(loaded.filter_presets, vec![preset]);

    // 过滤 + 专注可同时存在：B 为匹配祖先，专注投影只覆盖 B 子树；导出仍按整图且忽略过滤隐藏。
    app.select_only(b);
    app.enter_focus(&ctx);
    assert_eq!(app.focus_root, Some(b));
    app.refresh_view_projection();
    assert_eq!(app.display_map().root.id, b);
    let export_state = ExportDialogState::new(ExportKind::Svg);
    let svg = String::from_utf8(app.export_dialog_bytes(&export_state, None).unwrap()).unwrap();
    for name in ["A 分支", "A1 命中", "A2 普通", "B 分支", "B1 命中"] {
        assert!(svg.contains(name), "导出应包含全部节点：{name}");
    }
    assert!(app.filter.active && app.prefs.read_only);
    assert!(app.map.find(a1).unwrap().filter_hidden);
    assert_eq!(app.focus_root, Some(b), "导出不改过滤/专注/只读状态");
    let xml = mm::to_xml(&app.map).unwrap();
    assert!(xml.contains("A1 命中") && xml.contains("A2 普通"));
    assert!(!xml.contains("filter_hidden"));

    // 只读阻止插入导图（不改地图/撤销栈）。
    let before_nodes = app.map.total_nodes();
    let before_undo = app.undo.len();
    let before_xml = mm::to_xml(&app.map).unwrap();
    assert!(app
        .insert_external_map(MindMap::with_root_text("外部插入"))
        .is_none());
    assert_eq!(app.map.total_nodes(), before_nodes);
    assert_eq!(app.undo.len(), before_undo);
    assert_eq!(mm::to_xml(&app.map).unwrap(), before_xml);

    // 只读阻止目录树确认导入与编码失败强制导入；对话框/待处理状态保留、地图不变。
    let dir = tabs_dir("readonly-filter-dir");
    std::fs::write(dir.join("leaf.txt"), "root\n  child\n").unwrap();
    app.open_dir_import(dir.clone(), &ctx);
    assert!(app.dir_import_dialog(&ctx).is_some());
    app.confirm_dir_import(&ctx);
    assert!(
        app.dir_import_dialog(&ctx).is_some(),
        "只读确认导入被拒绝后应保留预览对话框"
    );
    assert_eq!(app.map.total_nodes(), before_nodes);
    assert_eq!(app.map.root.text, "根");
    app.cancel_dir_import(&ctx);
    app.start_text_import(
        PathBuf::from("坏.txt"),
        vec![b'a', 0xFF, b'\n'],
        ImportKind::Txt,
        &ctx,
    );
    assert!(app.pending_text_decode(&ctx).is_some());
    app.force_pending_text_decode(import::TextEncoding::Utf8, &ctx);
    assert!(
        app.pending_text_decode(&ctx).is_some(),
        "只读强制导入被拒绝后应保留待处理状态"
    );
    assert_eq!(app.map.total_nodes(), before_nodes);
    app.cancel_pending_text_decode(&ctx);
    assert!(!app.save_document(&ctx), "只读禁止保存");
    assert_eq!(app.map.total_nodes(), before_nodes);
    assert!(app.prefs.read_only);

    app.exit_focus(&ctx);
    app.clear_filter(&ctx);
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

/// T29–T31+T47：只读阻止写入图片/定位/清理/ZIP 解包，允许查看/放大/附件列表与导出。
#[test]
fn t29_t31_只读阻止媒体写入允许查看且替换清理媒体状态() {
    let ctx = Context::default();
    let dir = t15_dir("readonly-media");
    let map_dir = dir.join("map");
    std::fs::create_dir_all(&map_dir).unwrap();
    let map_path = map_dir.join("demo.mm");
    std::fs::write(
        &map_path,
        r#"<map version="1.0.1"><node TEXT="根"><node TEXT="子"/></node></map>"#,
    )
    .unwrap();
    let photo = dir.join("photo.png");
    let replacement = dir.join("replacement.png");
    std::fs::write(&photo, test_png(16, 8, [200, 10, 10, 255])).unwrap();
    std::fs::write(&replacement, test_png(8, 8, [10, 200, 10, 255])).unwrap();
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.open_path_with_backup(&map_path, &ctx);
    let root = app.map.root.id;
    app.select_only(root);

    // 非只读：先正常插入图片，产生 images/ 资源与引用。
    assert!(app.insert_image_file_into_selected(&photo, &ctx));
    let html_ref = app.map.find(root).unwrap().rich_html.clone().unwrap();
    assert!(html_ref.contains("images/"));
    let images_dir = map_dir.join("images");
    let files_after_insert: Vec<String> = std::fs::read_dir(&images_dir)
        .unwrap()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    assert_eq!(files_after_insert.len(), 1);
    // 增加一个未引用文件，供清理预览/确认测试。
    std::fs::write(images_dir.join("orphan.png"), [1u8, 2, 3, 4]).unwrap();
    let xml_before = mm::to_xml(&app.map).unwrap();
    let undo_before = app.undo.len();
    let dirty_before = app.dirty;

    app.prefs.read_only = true;
    app.select_only(root);
    // 插入图片（本地/字节/直接写入资源）均被阻止，不写文件、不改地图/撤销栈。
    assert!(!app.insert_image_file_into_selected(&photo, &ctx));
    assert!(!app.insert_image_bytes_into_selected(
        "shot.png",
        test_png(4, 4, [9, 9, 9, 255]),
        &ctx
    ));
    assert!(app
        .stage_image_bytes("x.png", test_png(2, 2, [0, 0, 0, 255]))
        .is_err());
    assert!(app.rich_image_src(&photo).is_err());
    assert_eq!(mm::to_xml(&app.map).unwrap(), xml_before);
    assert_eq!(app.undo.len(), undo_before);
    assert_eq!(app.dirty, dirty_before);
    let names: Vec<String> = std::fs::read_dir(&images_dir)
        .unwrap()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    assert_eq!(names.len(), 2, "只读不得复制新图片文件");
    assert!(names.contains(&"orphan.png".to_string()));

    // 只读允许查看/放大图片与附件列表，窗口状态保留。
    app.open_image_viewer("images/photo.png", Some(root));
    assert!(app.image_viewer.is_some());
    app.show_resources = true;
    if let Some(v) = app.image_viewer.as_mut() {
        v.zoom = 2.0;
        v.fit = false;
    }
    assert_eq!(app.image_viewer.as_ref().unwrap().zoom, 2.0);
    assert!(app.show_resources);

    // 重新定位/清理/解包等会改引用或写文件的媒体操作被阻止。
    assert!(!app.relocate_image("images/photo.png", &replacement, &ctx));
    assert!(app.status.contains("只读模式"), "{}", app.status);
    app.relocate_image_dialog("images/photo.png", &ctx);
    assert!(app.status.contains("只读模式"), "{}", app.status);
    assert_eq!(mm::to_xml(&app.map).unwrap(), xml_before);
    assert_eq!(app.undo.len(), undo_before);
    let names: Vec<String> = std::fs::read_dir(&images_dir)
        .unwrap()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    assert_eq!(names.len(), 2, "只读重新定位不得复制新图片文件");

    // 清理预览只读可生成，但确认移动文件被拒绝且预览保留。
    app.preview_unused_resources(&ctx);
    let preview = app.pending_cleanup.clone().expect("应生成未引用资源预览");
    assert!(preview.files.iter().any(|f| f.name == "orphan.png"));
    app.confirm_cleanup_unused(&ctx);
    assert!(
        app.pending_cleanup.is_some(),
        "只读确认清理被拒绝应保留预览"
    );
    assert!(images_dir.join("orphan.png").exists());
    assert!(app.status.contains("只读模式"), "{}", app.status);
    app.pending_cleanup = None;

    // ZIP 解包（写入新目录并打开地图）在只读下被拒绝，不弹文件选择器。
    app.unpack_zip_dialog(&ctx);
    assert!(app.status.contains("只读模式"), "{}", app.status);
    // 只读导出仍可用（离屏派生输出，不改文档）。
    let export_state = ExportDialogState::new(ExportKind::Svg);
    assert!(app.export_dialog_bytes(&export_state, None).is_ok());
    assert!(app.image_viewer.is_some() && app.show_resources);
    assert_eq!(mm::to_xml(&app.map).unwrap(), xml_before);

    // 替换文档/重置瞬态会清理媒体查看器/附件/清理预览，但只读全局偏好保留。
    app.preview_unused_resources(&ctx);
    assert!(app.pending_cleanup.is_some());
    app.apply_imported_map(MindMap::with_root_text("替换后"));
    assert!(app.image_viewer.is_none());
    assert!(!app.show_resources);
    assert!(app.pending_cleanup.is_none());
    assert!(app.prefs.read_only, "只读是全局偏好，替换文档不清除");
    assert_eq!(app.map.root.text, "替换后");
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

/// T29–T31+T23/T46/T47：媒体窗口按文档隔离，专注/仅路径/过滤不破坏图片查看与附件状态。
#[test]
fn t29_t31_媒体状态随文档隔离且专注路径过滤不互相破坏() {
    let ctx = Context::default();
    let dir = tabs_dir("media-view-tabs");
    let a_path = dir.join("a.mm");
    let b_path = dir.join("b.mm");
    std::fs::write(
        &a_path,
        r#"<map version="1.0.1"><node TEXT="A根"><node TEXT="A子"/></node></map>"#,
    )
    .unwrap();
    std::fs::write(
            &b_path,
            r#"<map version="1.0.1"><node TEXT="B根"><node TEXT="B分支"><node TEXT="B子"/></node></node></map>"#,
        )
        .unwrap();
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));
    app.open_path_with_backup(&a_path, &ctx);
    app.open_path_with_backup(&b_path, &ctx);
    assert_eq!(app.tabs.entries.len(), 2);
    assert_eq!(app.tabs.active, 1);
    let b_branch = app.map.root.children[0].id;
    let b_child = app.map.find(b_branch).unwrap().children[0].id;
    app.select_only(b_branch);
    app.toggle_node_icon(b_branch, "star", &ctx);
    app.filter.conditions = vec![FilterCondition::Icon {
        icon: "star".into(),
    }];
    assert_eq!(app.apply_filter(&ctx), 1);
    assert_eq!(app.filter.matches, vec![b_branch]);
    assert!(app.map.find(b_child).unwrap().filter_hidden);

    // B：打开图片查看与附件窗口；专注/仅路径/过滤切换不得清掉或破坏媒体窗口状态。
    app.open_image_viewer("images/b.png", Some(b_branch));
    app.show_resources = true;
    app.select_only(b_branch);
    app.enter_focus(&ctx);
    app.refresh_view_projection();
    assert_eq!(app.display_map().root.id, b_branch);
    assert_eq!(app.image_viewer.as_ref().unwrap().src, "images/b.png");
    assert!(app.show_resources);
    app.exit_focus(&ctx);
    app.select_only(b_branch);
    app.show_only_path_cmd(&ctx);
    assert_eq!(app.path_only, Some(b_branch));
    app.refresh_view_projection();
    let mut ids: Vec<NodeId> = Vec::new();
    app.display_map().for_each(|n| ids.push(n.id));
    assert_eq!(ids, vec![app.map.root.id, b_branch]);
    assert_eq!(app.image_viewer.as_ref().unwrap().src, "images/b.png");
    assert!(app.show_resources);
    app.clear_filter(&ctx);
    assert!(app.image_viewer.is_some() && app.show_resources);
    assert_eq!(app.path_only, Some(b_branch));
    // 再次应用过滤，用于核对切换标签后按 B 文档恢复过滤/隐藏状态。
    app.filter.conditions = vec![FilterCondition::Icon {
        icon: "star".into(),
    }];
    assert_eq!(app.apply_filter(&ctx), 1);
    app.exit_focus(&ctx);

    // 切到 A：A 没有 B 的媒体/过滤状态；不得串文档。
    app.switch_tab(0, &ctx);
    assert_eq!(app.map.root.text, "A根");
    assert!(app.image_viewer.is_none());
    assert!(!app.show_resources);
    assert!(app.pending_cleanup.is_none());
    assert!(!app.filter.active && app.filter.conditions.is_empty());
    assert!(app.focus_root.is_none() && app.path_only.is_none());

    // 切回 B：媒体窗口与过滤按 B 恢复，但专注/仅路径/投影瞬态保持清理。
    app.switch_tab(1, &ctx);
    assert_eq!(app.map.root.text, "B根");
    assert_eq!(app.image_viewer.as_ref().unwrap().src, "images/b.png");
    assert!(app.show_resources);
    assert!(app.filter.active);
    assert_eq!(app.filter.matches, vec![b_branch]);
    assert!(app.focus_root.is_none() && app.path_only.is_none());
    assert!(app.view_projection.is_none() && app.view_projection_key.is_none());
    let ids: Vec<NodeId> = app
        .outline_visible_ids()
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    assert_eq!(ids, vec![app.map.root.id, b_branch]);
    // 过滤/视图投影不改变图片查看与附件状态。
    app.clear_filter(&ctx);
    assert_eq!(app.image_viewer.as_ref().unwrap().src, "images/b.png");
    assert!(app.show_resources);
    app.refresh_view_projection();
    assert!(app.display_map().find(b_child).is_some());

    // 导入替换清空当前文档媒体窗口与过滤，预置的只读偏好仍保留。
    app.prefs.read_only = true;
    app.apply_imported_map(MindMap::with_root_text("替换根"));
    assert!(app.image_viewer.is_none());
    assert!(!app.show_resources);
    assert!(app.pending_cleanup.is_none());
    assert!(!app.filter.active && app.filter.conditions.is_empty());
    assert!(app.focus_root.is_none() && app.path_only.is_none());
    assert!(app.prefs.read_only);
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t27_富文本标题支持局部字体列表链接并保存重开() {
    let ctx = Context::default();
    let mut app = test_app();
    let id = app.map.root.id;
    app.map.root.rich_html = Some(
        "<html><head><style>p{margin:0}</style></head><body><p>旧标题</p></body></html>".into(),
    );
    app.map.root.note = Some("备注不动".into());
    app.map.root.note_html = Some("<html><head></head><body><p>备注不动</p></body></html>".into());
    let markup = r##"<p><font face="SimSun">宋体字</font> <font color="#e53935">红</font> <b>粗</b><i>斜</i><u>下划</u><s>删除</s> <a href="https://example.com/?a=1&amp;b=2">链接</a></p><ol><li>第一项</li><li>第二项</li></ol><ul><li>要点</li></ul>"##;
    app.apply_rich_edit(id, markup, &ctx);
    let n = app.map.find(id).unwrap();
    let html = n.rich_html.clone().expect("应为富文本标题");
    assert!(html.contains("<style>p{margin:0}</style>"), "保留原 head");
    assert!(html.contains("<font face=\"SimSun\">宋体字</font>"));
    assert!(html.contains("<font color=\"#e53935\">红</font>"));
    assert!(html.contains("<a href=\"https://example.com/?a=1&amp;b=2\">链接</a>"));
    assert!(html.contains("<ol><li>第一项</li><li>第二项</li></ol>"));
    assert!(html.contains("<ul><li>要点</li></ul>"));

    // 编辑缓冲（预览）与保存后的标题使用同一套解析：局部字体、颜色、样式、链接、列表
    let doc = crate::rich::parse_html(&html);
    let preview_doc = crate::rich::parse_html(markup);
    assert_eq!(doc.blocks.len(), preview_doc.blocks.len());
    let crate::rich::RichBlock::Text { runs, .. } = &doc.blocks[0] else {
        panic!("首块应为文本");
    };
    assert_eq!(runs[0].style.family.as_deref(), Some("SimSun"));
    assert!(runs
        .iter()
        .any(|r| r.style.color == Some(eframe::egui::Color32::from_rgb(0xe5, 0x39, 0x35))));
    assert!(runs.iter().any(|r| r.style.bold));
    assert!(runs.iter().any(|r| r.style.italic));
    assert!(runs.iter().any(|r| r.style.underline));
    assert!(runs.iter().any(|r| r.style.strike));
    assert!(runs
        .iter()
        .any(|r| r.style.link.as_deref() == Some("https://example.com/?a=1&b=2")));
    assert!(doc.blocks.iter().any(|b| matches!(
        b,
        crate::rich::RichBlock::Text {
            number: Some(1),
            ..
        }
    )));
    assert!(doc.blocks.iter().any(|b| matches!(
        b,
        crate::rich::RichBlock::Text {
            number: Some(2),
            ..
        }
    )));
    assert!(doc.blocks.iter().any(|b| matches!(
        b,
        crate::rich::RichBlock::Text {
            bullet: true,
            number: None,
            ..
        }
    )));

    // TEXT 纯文本回退同步，备注不被触碰
    assert_eq!(n.text, crate::rich::html_to_plain(&html));
    assert!(n.text.contains("1. 第一项"));
    assert!(n.text.contains("2. 第二项"));
    assert!(n.text.contains("• 要点"));
    assert_eq!(n.note.as_deref(), Some("备注不动"));
    assert!(n.note_html.as_deref().unwrap().contains("<p>备注不动</p>"));

    // 保存为 .mm 再解析：富文本原文、纯文本回退与备注均保留
    let xml = mm::to_xml(&app.map).unwrap();
    assert!(xml.contains("<richcontent TYPE=\"NODE\">"));
    let reopened = mm::parse(xml.as_bytes()).unwrap();
    let rn = reopened.find(id).unwrap();
    assert_eq!(rn.rich_html.as_deref(), Some(html.as_str()));
    assert_eq!(rn.text, n.text);
    assert_eq!(rn.note.as_deref(), Some("备注不动"));
    // 供手工原版 FreeMind 重开验证（默认不写文件）
    if let Some(dir) = std::env::var_os("FREEMIND_T27_EMIT") {
        let _ = std::fs::create_dir_all(&dir);
        std::fs::write(PathBuf::from(dir).join("t27-richtext.mm"), xml.as_bytes()).unwrap();
    }
}

#[test]
fn t27_未知片段与表格不被静默降级() {
    let ctx = Context::default();
    let mut app = test_app();
    let id = app.map.root.id;
    app.map.root.rich_html =
        Some("<html><head><style>p{color:blue}</style></head><body><p>旧</p></body></html>".into());
    // 含自定义片段与表格：不能被解析器当作“无格式”而降级成纯文本
    app.apply_rich_edit(
        id,
        "<p><custom data-x=\"1\">片段</custom></p><table><tr><td>格</td><td>二</td></tr></table>",
        &ctx,
    );
    let n = app.map.find(id).unwrap();
    let html = n.rich_html.clone().expect("未知片段应保留 rich_html");
    assert!(html.contains("<custom data-x=\"1\">片段</custom>"));
    assert!(html.contains("<table><tr><td>格</td><td>二</td></tr></table>"));
    assert!(html.contains("<style>p{color:blue}</style>"));
    assert!(n.text.contains("片段"));
    assert!(n.text.contains("格 | 二"));

    // 只有未知片段、没有任何受支持样式时也不能静默删除
    app.apply_rich_edit(id, "<p><custom data-x=\"1\">只有未知</custom></p>", &ctx);
    let n = app.map.find(id).unwrap();
    let html = n.rich_html.clone().expect("仅未知片段时仍保留 rich_html");
    assert!(html.contains("<custom data-x=\"1\">只有未知</custom>"));
    assert_eq!(n.text, "只有未知");

    // 保存重开保留未知片段与 head
    let xml = mm::to_xml(&app.map).unwrap();
    let reopened = mm::parse(xml.as_bytes()).unwrap();
    let rn = reopened.find(id).unwrap();
    assert_eq!(rn.rich_html.as_deref(), Some(html.as_str()));
    assert_eq!(rn.text, "只有未知");
}

#[test]
fn t28_备注常驻面板切换选区不串写且取消可恢复() {
    let ctx = Context::default();
    let mut app = test_app();
    let a = app.map.alloc_id();
    let b = app.map.alloc_id();
    app.map.root.children.push(Node::new(a, "甲"));
    app.map.root.children.push(Node::new(b, "乙"));
    let a_orig = "<html><head><style>p{color:red}</style></head><body><p>甲备注</p></body></html>";
    {
        let na = app.map.find_mut(a).unwrap();
        na.note = Some("甲备注".into());
        na.note_html = Some(a_orig.into());
        na.link = Some("https://example.com".into());
        na.rich_html = Some("<html><head></head><body><p><b>甲标题</b></p></body></html>".into());
    }
    app.map.find_mut(b).unwrap().note = Some("乙备注".into());

    // 在甲上编辑：草稿按节点 ID 绑定
    app.selected = Some(a);
    assert!(app.set_note_panel_draft(a, "<p>甲草稿</p>"));
    assert!(app.note_panel.has_dirty_for(&app.map));
    assert_eq!(app.note_panel_markup(a).as_deref(), Some("<p>甲草稿</p>"));

    // 切换选区到乙：甲草稿不串写到乙，乙显示自己的已保存备注
    app.selected = Some(b);
    assert_eq!(app.note_panel_markup(b).as_deref(), Some("乙备注"));
    assert_eq!(app.note_panel_markup(a).as_deref(), Some("<p>甲草稿</p>"));
    assert!(!app.note_panel_read_only(b));
    let undo_before = app.undo.len();
    // 在乙选区保存未修改内容：不写甲、不改乙、不产生撤销
    assert!(app.apply_note_panel_edit(b, "乙备注", &ctx));
    assert_eq!(app.map.find(b).unwrap().note.as_deref(), Some("乙备注"));
    assert_eq!(app.map.find(a).unwrap().note.as_deref(), Some("甲备注"));
    assert_eq!(
        app.note_panel.drafts.get(&a).map(|d| d.html.as_str()),
        Some("<p>甲草稿</p>")
    );
    assert_eq!(app.undo.len(), undo_before);

    // 纯文本备注在面板中改为富文本：生成 note_html，且不改标题
    assert!(app.set_note_panel_draft(b, "<p>乙新备注</p>"));
    assert!(app.apply_note_panel_edit(b, "<p>乙新备注</p>", &ctx));
    let nb = app.map.find(b).unwrap();
    assert_eq!(nb.note.as_deref(), Some("乙新备注"));
    assert!(nb.note_html.as_deref().unwrap().contains("<p>乙新备注</p>"));
    assert_eq!(nb.rich_html, None);
    // 清空正文即移除备注（note 与 note_html 同时清空）
    assert!(app.set_note_panel_draft(b, ""));
    assert!(app.apply_note_panel_edit(b, "", &ctx));
    let nb = app.map.find(b).unwrap();
    assert_eq!(nb.note, None);
    assert_eq!(nb.note_html, None);
    let undo_before = app.undo.len();

    // 切回甲：草稿恢复；取消可恢复已保存备注，节点不变
    app.selected = Some(a);
    assert_eq!(app.note_panel_markup(a).as_deref(), Some("<p>甲草稿</p>"));
    app.cancel_note_panel_edit(a, &ctx);
    assert_eq!(app.note_panel_markup(a).as_deref(), Some("<p>甲备注</p>"));
    assert!(!app.note_panel.has_dirty_for(&app.map));
    assert_eq!(app.map.find(a).unwrap().note.as_deref(), Some("甲备注"));
    assert_eq!(app.undo.len(), undo_before);

    // 保存富文本备注：保留 head、只更新 note/note_html，不触碰标题与链接
    assert!(app.set_note_panel_draft(a, "<p>甲新备注 <b>加粗</b></p>"));
    assert!(app.apply_note_panel_edit(a, "<p>甲新备注 <b>加粗</b></p>", &ctx));
    let na = app.map.find(a).unwrap();
    assert_eq!(na.note.as_deref(), Some("甲新备注 加粗"));
    let note_html = na.note_html.as_deref().unwrap();
    assert!(note_html.contains("<style>p{color:red}</style>"));
    assert!(note_html.contains("<body>"));
    assert!(note_html.contains("<p>甲新备注 <b>加粗</b></p>"));
    assert_eq!(na.link.as_deref(), Some("https://example.com"));
    assert!(na.rich_html.as_deref().unwrap().contains("<b>甲标题</b>"));
    assert_eq!(app.undo.len(), undo_before + 1);
    assert!(!app.note_panel.has_dirty_for(&app.map));

    // 保存重开往返
    let xml = mm::to_xml(&app.map).unwrap();
    let reopened = mm::parse(xml.as_bytes()).unwrap();
    let ra = reopened.find(a).unwrap();
    assert_eq!(ra.note.as_deref(), Some("甲新备注 加粗"));
    assert_eq!(ra.note_html.as_deref(), Some(note_html));
    assert_eq!(
        ra.rich_html.as_deref(),
        app.map.find(a).unwrap().rich_html.as_deref()
    );

    // 撤销恢复原备注
    app.do_undo(&ctx);
    assert_eq!(app.map.find(a).unwrap().note.as_deref(), Some("甲备注"));
    assert!(app
        .map
        .find(a)
        .unwrap()
        .note_html
        .as_deref()
        .unwrap()
        .contains("<p>甲备注</p>"));

    // 关闭/收起面板：丢弃未保存草稿，节点保持已保存内容
    app.prefs.show_notes_panel = true;
    assert!(app.set_note_panel_draft(a, "<p>未保存修改</p>"));
    app.close_notes_panel(&ctx);
    assert!(!app.prefs.show_notes_panel);
    assert!(!app.note_panel.has_dirty_for(&app.map));
    assert!(app.note_panel.drafts.is_empty());
    assert_eq!(app.map.find(a).unwrap().note.as_deref(), Some("甲备注"));
    assert_eq!(
        app.note_panel_markup(a).as_deref(),
        app.note_panel_source(a).as_deref()
    );

    // 原「编辑备注 / 链接」弹窗保留，与常驻面板互斥
    app.selected = Some(a);
    app.open_note_editor(&ctx);
    assert!(app.note_editor.is_some());
    assert!(app.rich_editor.is_none());
    app.note_editor = None;
}

#[test]
fn t28_复杂表格只读且简单表格富文本备注可保存重开() {
    let ctx = Context::default();
    let mut app = test_app();
    let id = app.map.root.id;
    app.map.root.rich_html =
        Some("<html><head></head><body><p><b>标题</b></p></body></html>".into());
    let complex = "<html><head></head><body><table><tr><td colspan=\"2\">合并</td></tr></table></body></html>";
    app.map.root.note = Some("合并".into());
    app.map.root.note_html = Some(complex.into());
    assert!(app.note_panel_read_only(id));
    // 复杂表格：拒绝写入草稿与保存，不产生撤销，节点内容不变
    assert!(!app.set_note_panel_draft(id, "<p>尝试修改</p>"));
    assert!(app.note_panel.drafts.is_empty());
    let undo_before = app.undo.len();
    assert!(!app.apply_note_panel_edit(id, "<p>尝试修改</p>", &ctx));
    assert_eq!(app.map.root.note.as_deref(), Some("合并"));
    assert_eq!(app.map.root.note_html.as_deref(), Some(complex));
    assert_eq!(app.undo.len(), undo_before);
    // 复杂表格的嵌套段落/合并单元格也被识别
    app.map.root.note_html = Some(
            "<html><body><table><tr><td><table><tr><td>嵌套</td></tr></table></td></tr></table></body></html>"
                .into(),
        );
    app.map.root.note = Some("嵌套".into());
    assert!(app.note_panel_read_only(id));
    assert!(!app.apply_note_panel_edit(id, "<table><tr><td>嵌套</td></tr></table>", &ctx));

    // 简单表格：可编辑、预览可测量，保存重开保留表格与纯文本显示
    app.map.root.note = Some("旧".into());
    app.map.root.note_html = Some("<html><head></head><body><p>旧</p></body></html>".into());
    assert!(!app.note_panel_read_only(id));
    let table = "<table><tr><td>甲</td><td>乙</td></tr><tr><td>丙</td><td>丁</td></tr></table>";
    assert!(app.set_note_panel_draft(id, table));
    assert!(app.note_panel.has_dirty_for(&app.map));
    assert!(app.apply_note_panel_edit(id, table, &ctx));
    let n = app.map.find(id).unwrap();
    let note_html = n.note_html.as_deref().unwrap();
    assert!(note_html.contains(table));
    // mm 备注纯文本按表格行分段、同行单元格直接相连
    assert_eq!(n.note.as_deref(), Some("甲乙\n丙丁"));
    assert!(n.rich_html.as_deref().unwrap().contains("<b>标题</b>"));
    let doc = crate::rich::parse_html(note_html);
    assert!(doc
        .blocks
        .iter()
        .any(|b| matches!(b, crate::rich::RichBlock::Table { complex: false, .. })));
    let xml = mm::to_xml(&app.map).unwrap();
    let reopened = mm::parse(xml.as_bytes()).unwrap();
    let rn = reopened.find(id).unwrap();
    assert_eq!(rn.note_html.as_deref(), Some(note_html));
    assert_eq!(rn.note.as_deref(), Some("甲乙\n丙丁"));
    assert_eq!(rn.rich_html, n.rich_html);
    // 供手工原版 FreeMind 重开验证（默认不写文件）
    if let Some(dir) = std::env::var_os("FREEMIND_T28_EMIT") {
        let _ = std::fs::create_dir_all(&dir);
        std::fs::write(PathBuf::from(dir).join("t28-table-note.mm"), xml.as_bytes()).unwrap();
    }
}

#[test]
fn t28_常驻备注面板偏好往返() {
    let mut prefs = AppPrefs::default();
    assert!(!prefs.show_notes_panel);
    prefs.show_notes_panel = true;
    let text = prefs.to_text();
    assert!(text.contains("show_notes_panel=true"));
    assert!(AppPrefs::from_text(&text).show_notes_panel);
    prefs.show_notes_panel = false;
    assert!(!AppPrefs::from_text(&prefs.to_text()).show_notes_panel);
}

#[test]
fn t28_常驻备注面板与富文本编辑器界面冒烟() {
    let ctx = Context::default();
    let mut app = test_app();
    let id = app.map.root.id;
    app.map.root.text = "根标题".into();
    app.map.root.note = Some("甲乙\n丙丁".into());
    app.map.root.note_html = Some(
            "<html><head></head><body><p><font face=\"SimSun\">备注</font></p><table><tr><td>甲</td><td>乙</td></tr><tr><td>丙</td><td>丁</td></tr></table></body></html>"
                .into(),
        );
    app.map.root.rich_html = Some(
            "<html><head></head><body><p><font face=\"KaiTi\">标题</font> <b>粗</b> <a href=\"https://example.com/?a=1&amp;b=2\">链接</a></p><ol><li>第一</li></ol></body></html>"
                .into(),
        );
    app.prefs.show_notes_panel = true;
    app.selected = Some(id);
    let input = || egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1100.0, 760.0))),
        ..Default::default()
    };
    // 两帧：首帧初始化字体，第二帧完成备注面板、工具栏与表格预览布局
    let _ = ctx.run(input(), |ctx| app.notes_panel(ctx));
    let second = ctx.run(input(), |ctx| app.notes_panel(ctx));
    assert!(!second.shapes.is_empty(), "备注面板应产生绘制内容");
    assert!(!app.note_panel_read_only(id));
    assert!(app.note_panel.drafts.is_empty());

    // 富文本编辑器窗口冒烟：新工具栏、预览中的表格/局部字体与链接
    app.open_rich_editor(id, &ctx);
    assert!(app.rich_editor.is_some());
    let _ = ctx.run(input(), |ctx| app.show_windows(ctx));
    let third = ctx.run(input(), |ctx| app.show_windows(ctx));
    assert!(!third.shapes.is_empty(), "富文本编辑器应产生绘制内容");
    assert!(app.rich_editor.is_some());
    app.rich_editor = None;
    // 复杂表格只读提示界面冒烟：不崩溃、不写草稿
    app.map.root.note_html = Some(
        "<html><body><table><tr><td colspan=\"2\">合并</td></tr></table></body></html>".into(),
    );
    app.map.root.note = Some("合并".into());
    let _ = ctx.run(input(), |ctx| app.notes_panel(ctx));
    let fourth = ctx.run(input(), |ctx| app.notes_panel(ctx));
    assert!(!fourth.shapes.is_empty());
    assert!(app.note_panel_read_only(id));
    assert!(app.note_panel.drafts.is_empty());
}

#[test]
fn t28_标签页新建与会话隔离备注草稿() {
    let ctx = Context::default();
    let dir = tabs_dir("rich-notes-isolation");
    let a = write_tab_file(&dir, "a.mm", "A根", &["A一"]);
    let b = write_tab_file(&dir, "b.mm", "B根", &["B一"]);
    let session = dir.join("session.json");
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(session.clone());

    // 标签页 A：节点带备注与未保存的常驻备注草稿
    app.open_path_with_backup(&a, &ctx);
    let a1 = app.map.root.children[0].id;
    {
        let node = app.map.find_mut(a1).unwrap();
        node.note = Some("A一旧备注".into());
        node.note_html = Some("<html><body><p>A一旧备注</p></body></html>".into());
    }
    app.select_only(a1);
    assert!(app.set_note_panel_draft(a1, "<p>A 草稿</p>"));
    assert!(app.note_panel.has_dirty_for(&app.map));

    // 打开 B（新标签页）：B 不继承 A 的备注草稿
    app.open_path_with_backup(&b, &ctx);
    assert_eq!(app.tabs.entries.len(), 2);
    assert!(
        app.note_panel.drafts.is_empty(),
        "新打开的标签页不应继承上一张图的备注草稿"
    );
    assert!(!app.note_panel.has_dirty_for(&app.map));
    let b1 = app.map.root.children[0].id;
    app.map.find_mut(b1).unwrap().note = Some("B一旧备注".into());
    app.select_only(b1);
    assert!(app.set_note_panel_draft(b1, "<p>B 草稿</p>"));

    // 切回 A：草稿按标签页隔离保存/恢复（即使两个文档的节点 id 相同）
    app.switch_tab(0, &ctx);
    assert_eq!(app.map.root.text, "A根");
    assert_eq!(app.note_panel.drafts.len(), 1);
    assert_eq!(app.note_panel_markup(a1).as_deref(), Some("<p>A 草稿</p>"));
    assert_eq!(
        app.map.find(a1).unwrap().note.as_deref(),
        Some("A一旧备注"),
        "仅编辑草稿不应改写文档"
    );

    // 在 B 保存自己的草稿：A 的草稿与备注不受影响
    app.switch_tab(1, &ctx);
    assert_eq!(app.note_panel_markup(b1).as_deref(), Some("<p>B 草稿</p>"));
    assert!(app.apply_note_panel_edit(b1, "<p>B 草稿</p>", &ctx));
    assert_eq!(app.map.find(b1).unwrap().note.as_deref(), Some("B 草稿"));
    assert!(!app.note_panel.has_dirty_for(&app.map));
    app.switch_tab(0, &ctx);
    assert_eq!(app.map.find(a1).unwrap().note.as_deref(), Some("A一旧备注"));
    assert_eq!(app.note_panel_markup(a1).as_deref(), Some("<p>A 草稿</p>"));
    assert!(app.note_panel.has_dirty_for(&app.map));

    // 新建标签页：新文档无草稿；旧标签页 A 的草稿仍保留
    let old_tabs = app.tabs.entries.len();
    app.action_new(&ctx);
    assert_eq!(app.tabs.entries.len(), old_tabs + 1);
    assert!(app.note_panel.drafts.is_empty());
    assert!(app.note_panel_markup(app.map.root.id).is_some());
    app.switch_tab(0, &ctx);
    assert_eq!(app.map.root.text, "A根");
    assert_eq!(app.note_panel_markup(a1).as_deref(), Some("<p>A 草稿</p>"));

    // 会话保存与恢复：只恢复文档/视图，不把旧备注草稿带入恢复后的标签页
    app.save_session();
    drop(app);
    let mut restored = test_app();
    restored.backup_root = Some(dir.join("backups"));
    restored.tabs.session_path_override = Some(session);
    assert!(restored.restore_session(&ctx));
    assert!(restored.note_panel.drafts.is_empty());
    for i in 0..restored.tabs.entries.len() {
        restored.switch_tab(i, &ctx);
        assert!(
            restored.note_panel.drafts.is_empty(),
            "会话恢复后标签页 {i} 不应携带旧备注草稿"
        );
        assert!(!restored.note_panel.has_dirty_for(&restored.map));
    }
}

#[test]
fn t28_导入确认替换清理草稿而取消保留() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    app.map.root.note = Some("原备注".into());
    app.map.root.note_html = Some("<html><body><p>原备注</p></body></html>".into());
    app.select_only(root);
    assert!(app.set_note_panel_draft(root, "<p>未保存备注草稿</p>"));
    assert!(app.replace_blocked(), "存在脏备注草稿时应阻止替换");

    // T52 目录树导入：预览与取消不改图、保留草稿
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join(format!("t28-import-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let import_root = base.join("root");
    std::fs::create_dir_all(import_root.join("a")).unwrap();
    std::fs::write(import_root.join("a").join("x.txt"), "x").unwrap();
    app.open_dir_import(import_root.clone(), &ctx);
    assert!(app.dir_import_dialog(&ctx).is_some());
    assert!(app.note_panel.has_dirty_for(&app.map));
    app.cancel_dir_import(&ctx);
    assert!(app.dir_import_dialog(&ctx).is_none());
    assert!(app.note_panel.has_dirty_for(&app.map));
    assert_eq!(
        app.note_panel_markup(root).as_deref(),
        Some("<p>未保存备注草稿</p>")
    );
    assert_eq!(app.map.root.note.as_deref(), Some("原备注"));

    // T52 编码失败：挂起与取消都不改图、不丢草稿
    app.start_text_import(
        PathBuf::from("坏.txt"),
        vec![b'a', 0xFF, b'\n'],
        ImportKind::Txt,
        &ctx,
    );
    assert!(app.pending_text_decode(&ctx).is_some());
    assert!(app.note_panel.has_dirty_for(&app.map));
    app.cancel_pending_text_decode(&ctx);
    assert!(app.pending_text_decode(&ctx).is_none());
    assert!(app.note_panel.has_dirty_for(&app.map));
    assert_eq!(app.map.root.note.as_deref(), Some("原备注"));

    // 确认目录树导入（替换当前图）：旧文档备注草稿必须清空
    app.open_dir_import(import_root.clone(), &ctx);
    app.confirm_dir_import(&ctx);
    assert!(app.dir_import_dialog(&ctx).is_none());
    assert!(
        app.note_panel.drafts.is_empty(),
        "导入替换后不应保留旧文档的备注草稿"
    );
    assert!(!app.note_panel.has_dirty_for(&app.map));
    assert_eq!(app.map.root.text, "root");
    assert!(!app.replace_blocked());
    let imported_root = app.map.root.id;
    assert_eq!(app.note_panel_markup(imported_root).as_deref(), Some(""));

    // T54 XMind：打开/预览/取消保留当前文档草稿；确认替换后清空草稿
    app.map.find_mut(imported_root).unwrap().note = Some("导入后备注".into());
    assert!(app.set_note_panel_draft(imported_root, "<p>XMind 前草稿</p>"));
    let b64 = "UEsDBBQAAAAAAAAAIVhlvKIAIQEAACEBAAAMAAAAY29udGVudC5qc29uW3siaWQiOiJzMSIsImNsYXNzIjoic2hlZXQiLCJ0aXRsZSI6IueUsueUu+W4gyIsInJvb3RUb3BpYyI6eyJpZCI6InIxIiwiY2xhc3MiOiJ0b3BpYyIsInRpdGxlIjoi5qC555SyIiwiY2hpbGRyZW4iOnsiYXR0YWNoZWQiOlt7ImlkIjoiYzEiLCJ0aXRsZSI6IuWtkOeUsiJ9XX19fSx7ImlkIjoiczIiLCJjbGFzcyI6InNoZWV0IiwidGl0bGUiOiLkuZnnlLvluIMiLCJyb290VG9waWMiOnsiaWQiOiJyMiIsImNsYXNzIjoidG9waWMiLCJ0aXRsZSI6IuagueS5mSIsImxhYmVscyI6WyLmoIfnrb7kuIAiXX19XVBLAQIUABQAAAAAAAAAIVhlvKIAIQEAACEBAAAMAAAAAAAAAAAAAACAAQAAAABjb250ZW50Lmpzb25QSwUGAAAAAAEAAQA6AAAASwEAAAAA";
    use base64::Engine as _;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(b64)
        .unwrap();
    app.start_xmind_import(PathBuf::from("示例.xmind"), bytes.clone(), &ctx);
    assert!(app.xmind_dialog(&ctx).is_some());
    app.preview_xmind_sheet(&ctx);
    assert!(app.note_panel.has_dirty_for(&app.map));
    app.cancel_xmind_import(&ctx);
    assert!(app.xmind_dialog(&ctx).is_none());
    assert!(app.note_panel.has_dirty_for(&app.map));
    assert_eq!(
        app.note_panel_markup(imported_root).as_deref(),
        Some("<p>XMind 前草稿</p>")
    );
    assert_eq!(app.map.root.text, "root");
    app.start_xmind_import(PathBuf::from("示例.xmind"), bytes, &ctx);
    app.preview_xmind_sheet(&ctx);
    app.confirm_xmind_import(&ctx);
    assert!(app.xmind_dialog(&ctx).is_none());
    assert!(app.note_panel.drafts.is_empty());
    assert!(!app.note_panel.has_dirty_for(&app.map));
    assert_eq!(app.map.root.text, "根甲");
    assert!(!app.replace_blocked());

    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn t28_备注保存更新时间过滤搜索与导出() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "富文本标题", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    const OLD_CREATED: &str = "1000000000";
    const OLD_MODIFIED: &str = "1000000000000";
    for id in [root, a, b] {
        let node = app.map.find_mut(id).unwrap();
        node.created = Some(OLD_CREATED.to_string());
        node.modified = Some(OLD_MODIFIED.to_string());
    }
    {
        let node = app.map.find_mut(a).unwrap();
        node.note = Some("旧备注".into());
        node.note_html = Some("<html><body><p>旧备注</p></body></html>".into());
        node.rich_html = Some(
                "<html><body><p><font face=\"SimSun\">富文本</font> <b>标题</b></p><table><tr><td>格甲</td><td>格乙</td></tr></table></body></html>"
                    .into(),
            );
    }
    app.map.find_mut(b).unwrap().icons.push("idea".into());
    app.time_baseline = app.map.clone();

    // 搜索刷新：保存备注前查不到草稿文本，保存后命中
    app.open_search();
    app.search.query = "新备注".into();
    app.refresh_search(false);
    assert!(app.search.matches.is_empty());
    app.select_only(a);
    assert!(app.set_note_panel_draft(a, "<p>新备注</p>"));
    assert!(app.replace_blocked(), "脏备注草稿应阻止搜索替换");
    let undo_before = app.undo.len();
    assert!(app.apply_note_panel_edit(a, "<p>新备注</p>", &ctx));
    assert!(!app.note_panel.has_dirty_for(&app.map));
    assert_eq!(app.undo.len(), undo_before + 1);
    assert!(app.dirty);
    // T41：只更新被编辑节点 A 的 MODIFIED，CREATED 与其它节点时间不变
    let a_modified = app.map.find(a).unwrap().modified.clone().unwrap();
    assert_ne!(a_modified, OLD_MODIFIED);
    assert!(crate::model::parse_node_timestamp(&a_modified).unwrap() > 1_000_000_000_000);
    assert_eq!(
        app.map.find(a).unwrap().created.as_deref(),
        Some(OLD_CREATED)
    );
    assert_eq!(
        app.map.find(root).unwrap().modified.as_deref(),
        Some(OLD_MODIFIED)
    );
    assert_eq!(
        app.map.find(b).unwrap().modified.as_deref(),
        Some(OLD_MODIFIED)
    );
    // 搜索随文档变更刷新并命中新备注
    assert_eq!(app.search.matches, vec![a]);
    assert!(!app.replace_blocked());

    // T23：过滤匹配随备注保存后的时间戳变化刷新
    app.close_search();
    for id in [root, a, b] {
        app.map.find_mut(id).unwrap().modified = Some(OLD_MODIFIED.to_string());
    }
    app.time_baseline = app.map.clone();
    app.filter.conditions = vec![FilterCondition::Time {
        field: crate::model::FilterTimeField::Modified,
        op: crate::model::FilterTimeOp::WithinDays,
        days: 1,
    }];
    assert_eq!(app.apply_filter(&ctx), 0);
    assert!(app.filter.active);
    assert!(app.map.find(a).unwrap().filter_hidden);
    assert!(app.set_note_panel_draft(a, "<p>再改备注</p>"));
    let undo_before = app.undo.len();
    assert!(app.apply_note_panel_edit(a, "<p>再改备注</p>", &ctx));
    assert_eq!(app.undo.len(), undo_before + 1);
    assert_eq!(app.filter.matches, vec![a]);
    assert!(!app.map.find(a).unwrap().filter_hidden);

    // 取消/收起草稿不写入文档、不更新时间、不产生撤销
    let a_modified = app.map.find(a).unwrap().modified.clone();
    let undo_len = app.undo.len();
    assert!(app.set_note_panel_draft(a, "<p>不保存的修改</p>"));
    app.cancel_note_panel_edit(a, &ctx);
    assert_eq!(app.map.find(a).unwrap().modified, a_modified);
    assert_eq!(app.undo.len(), undo_len);
    assert_eq!(app.map.find(a).unwrap().note.as_deref(), Some("再改备注"));
    assert!(app.set_note_panel_draft(a, "<p>灰掉不保存</p>"));
    app.close_notes_panel(&ctx);
    assert_eq!(app.map.find(a).unwrap().modified, a_modified);
    assert_eq!(app.undo.len(), undo_len);
    assert_eq!(app.map.find(a).unwrap().note.as_deref(), Some("再改备注"));

    // T23 + T55/T56：过滤隐藏富文本/表格节点时，SVG/PNG 离屏导出仍包含该节点与最新备注
    app.filter.conditions = vec![FilterCondition::Icon {
        icon: "idea".into(),
    }];
    assert_eq!(app.apply_filter(&ctx), 1);
    assert!(app.filter.active);
    assert_eq!(app.filter.matches, vec![b]);
    assert!(app.map.find(a).unwrap().filter_hidden);
    let mut svg_state = ExportDialogState::new(ExportKind::Svg);
    svg_state.include_notes = true;
    let svg = String::from_utf8(app.export_dialog_bytes(&svg_state, None).unwrap()).unwrap();
    for needle in [
        "富文本",
        "标题",
        "格甲",
        "格乙",
        "font-family=\"SimSun\"",
        "再改备注",
    ] {
        assert!(svg.contains(needle), "SVG 导出缺少：{needle}");
    }
    assert!(
        app.map.find(a).unwrap().filter_hidden,
        "导出不能改变过滤隐藏视图"
    );
    let mut png_state = ExportDialogState::new(ExportKind::Png);
    png_state.width_px = Some(640);
    png_state.include_notes = true;
    let png = app.export_dialog_bytes(&png_state, None).unwrap();
    assert!(png.starts_with(&[0x89, b'P', b'N', b'G']));
    assert!(png.len() > 1024);
    // T56：JPEG 离屏导出同样包含富文本标题/表格/备注且不改文档状态。
    let mut jpeg_state = ExportDialogState::new(ExportKind::Jpeg);
    jpeg_state.width_px = Some(640);
    jpeg_state.include_notes = true;
    let jpeg = app.export_dialog_bytes(&jpeg_state, None).unwrap();
    assert!(jpeg.starts_with(&[0xFF, 0xD8]));
    assert!(jpeg.len() > 1024);
    // 导出与过滤/取消均不更新时间或撤销栈
    assert_eq!(app.map.find(a).unwrap().modified, a_modified);
    assert_eq!(app.undo.len(), undo_len);
    assert_eq!(app.map.find(a).unwrap().note.as_deref(), Some("再改备注"));
    app.clear_filter(&ctx);
    assert!(!app.map.find(a).unwrap().filter_hidden);
    assert!(app.map.find(a).unwrap().rich_html.is_some());
    assert!(app.map.find(a).unwrap().note_html.is_some());
    assert_eq!(app.map.find(a).unwrap().note.as_deref(), Some("再改备注"));
}

#[test]
fn t28_备注图片与暂存资源随保存改写且清理不误删() {
    let ctx = Context::default();
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join(format!("t28-media-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("images")).unwrap();
    let png = test_png(4, 4, [9, 8, 7, 255]);
    std::fs::write(dir.join("images/unused.png"), &png).unwrap();
    let mut app = test_app();
    let root = app.map.root.id;
    // T29：未命名文档暂存图片，备注中引用暂存 token
    let token = app.stage_image_bytes("note.png", png.clone()).unwrap();
    assert!(crate::media::is_pending_image(&token));
    app.map.root.note = Some("旧备注".into());
    app.map.root.note_html = Some(crate::ui_fmt!(
        "<html><head></head><body><p>旧备注</p><img src=\"{token}\"/></body></html>"
    ));
    app.select_only(root);
    let draft = crate::ui_fmt!("<p>面板新备注</p><img src=\"{token}\"/>");
    assert!(app.set_note_panel_draft(root, &draft));
    assert!(app.note_panel.has_dirty_for(&app.map));
    // T30：图片查看属于当前文档，备注草稿操作不会清掉它
    app.open_image_viewer("images/note.png", Some(root));
    assert!(app.image_viewer.is_some());

    // 保存：暂存 token 写入 images/，并同步改写地图备注与备注草稿里的引用
    assert!(app.save_as_path(&dir.join("saved.mm"), &ctx));
    let note_html = app.map.find(root).unwrap().note_html.clone().unwrap();
    assert!(!note_html.contains(crate::media::PENDING_PREFIX));
    assert!(note_html.contains("images/note.png"), "{note_html}");
    let draft_after = app.note_panel.drafts.get(&root).unwrap().html.clone();
    assert!(!draft_after.contains(crate::media::PENDING_PREFIX));
    assert!(draft_after.contains("images/note.png"));
    assert!(app.image_viewer.is_some());

    // 用改写后的草稿保存备注：保留图片引用、更新纯文本并可撤销
    let undo_before = app.undo.len();
    assert!(app.apply_note_panel_edit(root, &draft_after, &ctx));
    assert_eq!(app.undo.len(), undo_before + 1);
    let node = app.map.find(root).unwrap();
    assert_eq!(node.note.as_deref(), Some("面板新备注"));
    assert!(node
        .note_html
        .as_deref()
        .unwrap()
        .contains("images/note.png"));
    assert!(node.rich_html.is_none());

    // 再次另存并重开：备注图片被引用，未引用图片只出现在清理列表（T31）
    app.dirty = true;
    assert!(app.save_as_path(&dir.join("saved2.mm"), &ctx));
    let reopened = mm::parse(&std::fs::read(dir.join("saved2.mm")).unwrap()).unwrap();
    let refs = crate::media::collect_image_srcs(&reopened);
    assert!(refs.iter().any(|s| s.ends_with("note.png")), "{refs:?}");
    let unused = crate::media::scan_unused_images(&reopened, &dir).unwrap();
    assert!(unused.iter().any(|f| f.name == "unused.png"));
    assert!(
        !unused.iter().any(|f| f.name == "note.png"),
        "备注引用的图片不应列为未引用"
    );

    // 新建/替换文档时备注草稿与图片查看窗口清空
    app.reset_transient_state();
    assert!(app.note_panel.drafts.is_empty());
    assert!(app.image_viewer.is_none());
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t28_只读阻止备注与富文本编辑而查看导航可用() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    {
        let node = app.map.find_mut(a).unwrap();
        node.note = Some("A旧备注".into());
        node.note_html = Some(
            "<html><body><p>A旧备注</p><table><tr><td>格</td></tr></table></body></html>".into(),
        );
        node.rich_html = Some("<html><body><p><b>A标题</b></p></body></html>".into());
    }
    app.select_only(a);
    // 只读开启前有未保存草稿：toggle 进入只读时取消并丢弃草稿，原树不变。
    assert!(app.set_note_panel_draft(a, "<p>只读前草稿</p>"));
    assert!(app.note_panel.has_dirty_for(&app.map));
    let before = mm::to_xml(&app.map).unwrap();
    let undo_before = app.undo.len();
    app.toggle_read_only(&ctx);
    assert!(app.prefs.read_only);
    assert!(app.note_panel.drafts.is_empty());
    assert_eq!(mm::to_xml(&app.map).unwrap(), before);
    assert_eq!(app.undo.len(), undo_before);

    // 只读：备注/富文本的草稿、保存、弹窗、批量备注与图片暂存全部被阻止
    assert!(app.note_panel_read_only(a));
    assert_eq!(
        app.note_panel_markup(a).as_deref(),
        Some("<p>A旧备注</p><table><tr><td>格</td></tr></table>")
    );
    assert!(!app.set_note_panel_draft(a, "<p>只读修改</p>"));
    assert!(!app.apply_note_panel_edit(a, "<p>只读修改</p>", &ctx));
    assert!(app.status.contains("只读"));
    assert!(!app.set_note_panel_draft(a, "<a href=\"https://example.com\">链接</a>"));
    assert!(!app.set_note_panel_draft(a, "<ul><li>列表</li></ul>"));
    app.open_note_editor(&ctx);
    assert!(app.note_editor.is_none());
    app.open_rich_editor(a, &ctx);
    assert!(app.rich_editor.is_none());
    app.edit_node(a, &ctx);
    assert!(app.editing.is_none());
    app.outline_begin_edit(a, &ctx);
    assert!(app.editing.is_none());
    app.apply_rich_edit(a, "<p><i>新标题</i></p>", &ctx);
    assert!(!app.apply_batch_note(&[a, b], "批量备注", &ctx));
    assert!(app
        .stage_image_bytes("readonly.png", vec![1, 2, 3, 4])
        .is_err());
    assert!(app.rich_image_src(Path::new("readonly.png")).is_err());
    assert_eq!(mm::to_xml(&app.map).unwrap(), before);
    assert_eq!(app.undo.len(), undo_before);
    assert!(app
        .map
        .find(a)
        .unwrap()
        .rich_html
        .as_deref()
        .unwrap()
        .contains("A标题"));
    // T47：只读同样阻止 T32/T35/T36 的样式、字体、云框、连线与图标写入。
    let style_before = mm::to_xml(&app.map).unwrap();
    app.update_node_look(a, "只读样式", &ctx, |n| {
        n.style = Some("bubble".into());
        n.background = Some("#ff0000".into());
    });
    app.set_node_background(a, Some("#00ff00"), &ctx);
    app.set_node_color(a, Some("#0000ff"), &ctx);
    app.set_node_cloud(a, Some("#123456".into()), &ctx);
    app.update_node_font(a, |f| f.bold = true, &ctx);
    app.clear_node_font(a, &ctx);
    app.update_node_edge(a, |e| e.color = Some("#111111".into()), &ctx);
    app.clear_node_edge(a, &ctx);
    app.toggle_node_icon(a, "idea", &ctx);
    app.remove_node_icon_at(a, 0, &ctx);
    app.move_node_icon(a, 0, 1, &ctx);
    app.clear_node_icons(a, &ctx);
    app.reset_node_appearance(a, &ctx);
    assert_eq!(mm::to_xml(&app.map).unwrap(), style_before);
    assert_eq!(app.undo.len(), undo_before);

    // 只读下仍允许查看、选择、搜索、专注与切换大纲/过滤。
    app.select_only(b);
    app.toggle_select_node(a);
    assert_eq!(app.selected_ids().len(), 2);
    app.open_search();
    app.search.query = "A旧备注".into();
    app.refresh_search(false);
    assert!(app.search.matches.contains(&a));
    app.close_search();
    app.select_only(a);
    app.enter_focus(&ctx);
    assert_eq!(app.focus_root, Some(a));
    app.exit_focus(&ctx);
    assert!(app.focus_root.is_none());
    app.set_outline_mode(true, &ctx);
    assert!(app.outline_mode);
    app.set_outline_mode(false, &ctx);
    assert_eq!(mm::to_xml(&app.map).unwrap(), before);

    // 关闭只读恢复写入能力。
    app.toggle_read_only(&ctx);
    assert!(!app.prefs.read_only);
    assert!(!app.note_panel_read_only(a));
    assert!(app.set_note_panel_draft(a, "<p>解锁后备注</p>"));
    assert!(app.apply_note_panel_edit(a, "<p>解锁后备注</p>", &ctx));
    assert_eq!(app.map.find(a).unwrap().note.as_deref(), Some("解锁后备注"));
}

#[test]
fn t28_大纲专注过滤切换保留草稿且不串写() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let a1 = app.map.add_child(a, "A1", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    {
        let na = app.map.find_mut(a).unwrap();
        na.note = Some("A旧备注".into());
        na.note_html = Some("<html><body><p>A旧备注</p></body></html>".into());
        let na1 = app.map.find_mut(a1).unwrap();
        na1.note = Some("A1旧备注".into());
        na1.note_html = Some("<html><body><p>A1旧备注</p></body></html>".into());
        let nb = app.map.find_mut(b).unwrap();
        nb.note = Some("B旧备注".into());
        nb.note_html = Some("<html><body><p>B旧备注</p></body></html>".into());
        nb.icons.push("idea".into());
    }
    // A1 上编辑草稿，随后进入 T48 独占大纲并切换到大纲行 B。
    app.select_only(a1);
    assert!(app.set_note_panel_draft(a1, "<p>A1 大纲草稿</p>"));
    app.set_outline_mode(true, &ctx);
    assert!(app.outline_mode);
    assert_eq!(
        app.note_panel_markup(a1).as_deref(),
        Some("<p>A1 大纲草稿</p>")
    );
    app.select_only(b);
    assert_eq!(app.note_panel_markup(b).as_deref(), Some("<p>B旧备注</p>"));
    assert_eq!(
        app.note_panel_markup(a1).as_deref(),
        Some("<p>A1 大纲草稿</p>")
    );
    // 大纲行内改名 B 不应影响 A1 草稿或备注。
    app.outline_begin_edit(b, &ctx);
    assert!(app.editing.is_some());
    app.editing.as_mut().unwrap().buf = "B改".into();
    app.commit_edit(&ctx);
    assert_eq!(app.map.find(b).unwrap().text, "B改");
    assert_eq!(app.map.find(a1).unwrap().note.as_deref(), Some("A1旧备注"));
    assert_eq!(
        app.note_panel_markup(a1).as_deref(),
        Some("<p>A1 大纲草稿</p>")
    );
    // 在 B 选区保存备注只写 B；A1 草稿仍绑定 A1。
    assert!(app.apply_note_panel_edit(b, "<p>B 新备注</p>", &ctx));
    assert_eq!(app.map.find(b).unwrap().note.as_deref(), Some("B 新备注"));
    assert_eq!(app.map.find(a1).unwrap().note.as_deref(), Some("A1旧备注"));
    assert_eq!(
        app.note_panel_markup(a1).as_deref(),
        Some("<p>A1 大纲草稿</p>")
    );
    // 退出独占大纲后草稿仍在并可正常保存。
    app.set_outline_mode(false, &ctx);
    assert!(!app.outline_mode);
    app.select_only(a1);
    assert_eq!(
        app.note_panel_markup(a1).as_deref(),
        Some("<p>A1 大纲草稿</p>")
    );
    assert!(app.apply_note_panel_edit(a1, "<p>A1 大纲草稿</p>", &ctx));
    assert_eq!(
        app.map.find(a1).unwrap().note.as_deref(),
        Some("A1 大纲草稿")
    );

    // T46 仅显示路径：投影变化不丢草稿、不写隐藏节点。
    assert!(app.set_note_panel_draft(b, "<p>B 路径草稿</p>"));
    app.select_only(b);
    app.show_only_path_cmd(&ctx);
    assert_eq!(app.path_only, Some(b));
    assert_eq!(
        app.note_panel_markup(a1).as_deref(),
        Some("<p>A1 大纲草稿</p>")
    );
    assert_eq!(
        app.note_panel_markup(b).as_deref(),
        Some("<p>B 路径草稿</p>")
    );
    assert_eq!(
        app.map.find(a1).unwrap().note.as_deref(),
        Some("A1 大纲草稿")
    );
    app.restore_fold_state_cmd(&ctx);
    assert!(app.path_only.is_none());
    assert!(app.note_panel.has_dirty_for(&app.map));
    // T47 专注：同样保留草稿且不改备注。
    app.select_only(a);
    app.enter_focus(&ctx);
    assert_eq!(app.focus_root, Some(a));
    assert_eq!(
        app.note_panel_markup(b).as_deref(),
        Some("<p>B 路径草稿</p>")
    );
    assert_eq!(
        app.note_panel_markup(a1).as_deref(),
        Some("<p>A1 大纲草稿</p>")
    );
    app.exit_focus(&ctx);
    assert!(app.focus_root.is_none());
    // T23 过滤：A/A1 被隐藏、选区清空，但草稿保留；切到 B 保存不误写 A1。
    app.filter.conditions = vec![FilterCondition::Icon {
        icon: "idea".into(),
    }];
    assert_eq!(app.apply_filter(&ctx), 1);
    assert_eq!(app.filter.matches, vec![b]);
    assert!(app.map.find(a1).unwrap().filter_hidden);
    assert_eq!(
        app.note_panel_markup(a1).as_deref(),
        Some("<p>A1 大纲草稿</p>")
    );
    assert_eq!(
        app.map.find(a1).unwrap().note.as_deref(),
        Some("A1 大纲草稿")
    );
    app.select_only(b);
    assert!(app.apply_note_panel_edit(b, "<p>B 路径草稿</p>", &ctx));
    assert_eq!(app.map.find(b).unwrap().note.as_deref(), Some("B 路径草稿"));
    assert_eq!(
        app.map.find(a1).unwrap().note.as_deref(),
        Some("A1 大纲草稿")
    );
    assert_eq!(
        app.note_panel_markup(a1).as_deref(),
        Some("<p>A1 大纲草稿</p>")
    );
    // 清除过滤后草稿恢复并可在选区确认保存。
    app.clear_filter(&ctx);
    assert!(!app.map.find(a1).unwrap().filter_hidden);
    app.select_only(a1);
    assert_eq!(
        app.note_panel_markup(a1).as_deref(),
        Some("<p>A1 大纲草稿</p>")
    );
    assert!(app.apply_note_panel_edit(a1, "<p>A1 大纲草稿</p>", &ctx));
    assert_eq!(
        app.map.find(a1).unwrap().note.as_deref(),
        Some("A1 大纲草稿")
    );
    // T49 批量备注写入节点时，作废该节点的旧备注草稿，避免旧草稿之后覆盖批量结果。
    app.select_only(a);
    assert!(app.set_note_panel_draft(a, "<p>批量前草稿</p>"));
    assert!(app.apply_batch_note(&[a], "批量新备注", &ctx));
    assert_eq!(app.map.find(a).unwrap().note.as_deref(), Some("批量新备注"));
    assert!(!app.note_panel.drafts.contains_key(&a));
}

#[test]
fn t27_t28_外观字段未知属性与富文本备注共存往返() {
    use crate::model::{EdgeStyle, ExtraXml, FilterColorField, NodeFont};
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let old_note = "<html><head></head><body><p>旧备注</p></body></html>";
    {
        let n = app.map.find_mut(a).unwrap();
        n.text = "旧标题".into();
        n.style = Some("bubble".into());
        n.color = Some("#112233".into());
        n.background = Some("#eef2ff".into());
        n.max_width = Some(160.0);
        n.wrap = Some(false);
        n.padding_x = Some(18.0);
        n.padding_y = Some(9.0);
        n.border_color = Some("#ff0000".into());
        n.border_width = Some(2.5);
        n.border_dash = Some("DASHES".into());
        n.font = Some(NodeFont {
            name: Some("Microsoft YaHei".into()),
            size: Some(16.0),
            bold: true,
            italic: true,
        });
        n.cloud = Some("#60a5fa".into());
        n.cloud_shape = Some("STAR".into());
        n.edge = Some(EdgeStyle {
            color: Some("#00aa00".into()),
            style: Some("horizontal".into()),
            width: Some(3.0),
            dash: Some("DASHES".into()),
        });
        n.icons = vec![
            "idea".to_string(),
            "custom-unknown".to_string(),
            "star".to_string(),
        ];
        n.attributes = vec![("k".into(), "v".into())];
        n.extra_attrs = vec![("FMR_EXTRA".into(), "值".into())];
        n.extra_xml = vec![ExtraXml {
            after_children: 0,
            raw: "<custom-node data-x=\"1\"/>".into(),
        }];
        n.link = Some("https://example.com".into());
        n.note = Some("旧备注".into());
        n.note_html = Some(old_note.into());
        n.rich_html = Some(
                "<html><head><style>p{color:red}</style></head><body><p><b>旧标题</b></p></body></html>"
                    .into(),
            );
        n.created = Some("1000000000".into());
        n.modified = Some("1000000000000".into());
    }
    app.time_baseline = app.map.clone();
    let assert_look = |app: &FreemindApp| {
        let n = app.map.find(a).unwrap();
        assert_eq!(n.style.as_deref(), Some("bubble"));
        assert_eq!(n.color.as_deref(), Some("#112233"));
        assert_eq!(n.max_width, Some(160.0));
        assert_eq!(n.wrap, Some(false));
        assert_eq!(n.padding_x, Some(18.0));
        assert_eq!(n.padding_y, Some(9.0));
        assert_eq!(n.border_color.as_deref(), Some("#ff0000"));
        assert_eq!(n.border_width, Some(2.5));
        assert_eq!(n.border_dash.as_deref(), Some("DASHES"));
        let f = n.font.as_ref().unwrap();
        assert_eq!(f.name.as_deref(), Some("Microsoft YaHei"));
        assert_eq!(f.size, Some(16.0));
        assert!(f.bold && f.italic);
        assert_eq!(n.cloud.as_deref(), Some("#60a5fa"));
        assert_eq!(n.cloud_shape.as_deref(), Some("STAR"));
        let e = n.edge.as_ref().unwrap();
        assert_eq!(e.color.as_deref(), Some("#00aa00"));
        assert_eq!(e.style.as_deref(), Some("horizontal"));
        assert_eq!(e.width, Some(3.0));
        assert_eq!(e.dash.as_deref(), Some("DASHES"));
        assert_eq!(n.icons, vec!["idea", "custom-unknown", "star"]);
        assert_eq!(n.attributes, vec![("k".to_string(), "v".to_string())]);
        assert_eq!(
            n.extra_attrs,
            vec![("FMR_EXTRA".to_string(), "值".to_string())]
        );
        assert_eq!(n.extra_xml.len(), 1);
        assert!(n.extra_xml[0].raw.contains("custom-node"));
        assert_eq!(n.link.as_deref(), Some("https://example.com"));
    };

    // T23 颜色过滤：初始背景匹配 A。
    app.filter.conditions = vec![FilterCondition::Color {
        field: FilterColorField::Background,
        hex: "#eef2ff".into(),
    }];
    assert_eq!(app.apply_filter(&ctx), 1);
    assert_eq!(app.filter.matches, vec![a]);

    // 编辑富文本标题：局部字体/链接/有序列表/表格/未知片段，外观与其它字段不变。
    app.apply_rich_edit(
            a,
            "<p><font face=\"KaiTi\">标题</font> <a href=\"https://example.com/?a=1&amp;b=2\">链接</a></p><ol><li>一</li></ol><table><tr><td>格甲</td></tr></table><custom data-x=\"1\">保留</custom>",
            &ctx,
        );
    assert_look(&app);
    assert_eq!(
        app.map.find(a).unwrap().background.as_deref(),
        Some("#eef2ff")
    );
    let rich = app.map.find(a).unwrap().rich_html.clone().unwrap();
    assert!(rich.contains("<head><style>p{color:red}</style></head>"));
    assert!(rich.contains("<font face=\"KaiTi\">"));
    assert!(rich.contains("<a href=\"https://example.com/?a=1&amp;b=2\">链接</a>"));
    assert!(rich.contains("<ol><li>一</li></ol>"));
    assert!(rich.contains("<table><tr><td>格甲</td></tr></table>"));
    assert!(rich.contains("<custom data-x=\"1\">保留</custom>"));
    assert_eq!(
        app.map.find(a).unwrap().note_html.as_deref(),
        Some(old_note)
    );
    assert!(app.filter.active);
    assert_eq!(app.filter.matches, vec![a]);

    // 常驻备注面板编辑：字体/表格/未知片段，保留标题、外观、图标、属性与未知元素。
    let note_markup = "<p>新备注 <font face=\"KaiTi\">楷</font></p><table><tr><td>甲</td><td>乙</td></tr></table><custom data-y=\"2\">未知</custom>";
    assert!(app.set_note_panel_draft(a, note_markup));
    let undo_before = app.undo.len();
    assert!(app.apply_note_panel_edit(a, note_markup, &ctx));
    assert_eq!(app.undo.len(), undo_before + 1);
    assert_look(&app);
    assert_eq!(
        app.map.find(a).unwrap().background.as_deref(),
        Some("#eef2ff")
    );
    {
        let n = app.map.find(a).unwrap();
        assert_eq!(n.rich_html.as_deref(), Some(rich.as_str()));
        let note_html = n.note_html.as_deref().unwrap();
        assert!(note_html.contains("新备注"));
        assert!(note_html.contains("<font face=\"KaiTi\">楷</font>"));
        assert!(note_html.contains("<table><tr><td>甲</td><td>乙</td></tr></table>"));
        assert!(note_html.contains("<custom data-y=\"2\">未知</custom>"));
        assert!(n.note.as_deref().unwrap().contains("新备注"));
        // T41：真实备注修改更新 MODIFIED，CREATED 与无关节点不变。
        assert_ne!(n.modified.as_deref(), Some("1000000000000"));
        assert!(parse_node_timestamp(n.modified.as_deref().unwrap()).unwrap() > 1_000_000_000_000);
        assert_eq!(n.created.as_deref(), Some("1000000000"));
        assert_eq!(app.map.find(root).unwrap().modified, None);
    }
    assert!(app.filter.active);
    assert_eq!(app.filter.matches, vec![a]);

    // 保存重开：外观、字体族、图标、属性、未知元素与标题/备注全部保留。
    let xml = mm::to_xml(&app.map).unwrap();
    let reopened = mm::parse(xml.as_bytes()).unwrap();
    let rn = reopened.find(a).unwrap();
    assert_eq!(rn.style.as_deref(), Some("bubble"));
    assert_eq!(rn.color.as_deref(), Some("#112233"));
    assert_eq!(rn.background.as_deref(), Some("#eef2ff"));
    assert_eq!(rn.max_width, Some(160.0));
    assert_eq!(rn.wrap, Some(false));
    assert_eq!(rn.padding_x, Some(18.0));
    assert_eq!(rn.padding_y, Some(9.0));
    assert_eq!(rn.border_color.as_deref(), Some("#ff0000"));
    assert_eq!(rn.border_width, Some(2.5));
    assert_eq!(rn.border_dash.as_deref(), Some("DASHES"));
    let rf = rn.font.as_ref().unwrap();
    assert_eq!(rf.name.as_deref(), Some("Microsoft YaHei"));
    assert_eq!(rf.size, Some(16.0));
    assert!(rf.bold && rf.italic);
    assert_eq!(rn.cloud.as_deref(), Some("#60a5fa"));
    assert_eq!(rn.cloud_shape.as_deref(), Some("STAR"));
    let re = rn.edge.as_ref().unwrap();
    assert_eq!(re.color.as_deref(), Some("#00aa00"));
    assert_eq!(re.style.as_deref(), Some("horizontal"));
    assert_eq!(re.width, Some(3.0));
    assert_eq!(re.dash.as_deref(), Some("DASHES"));
    assert_eq!(rn.icons, vec!["idea", "custom-unknown", "star"]);
    assert_eq!(rn.attributes, vec![("k".to_string(), "v".to_string())]);
    assert_eq!(
        rn.extra_attrs,
        vec![("FMR_EXTRA".to_string(), "值".to_string())]
    );
    assert_eq!(rn.extra_xml.len(), 1);
    assert!(rn.extra_xml[0].raw.contains("custom-node"));
    assert_eq!(rn.link.as_deref(), Some("https://example.com"));
    assert_eq!(rn.rich_html.as_deref(), Some(rich.as_str()));
    assert_eq!(
        rn.note_html.as_deref(),
        app.map.find(a).unwrap().note_html.as_deref()
    );
    assert_eq!(rn.note.as_deref(), app.map.find(a).unwrap().note.as_deref());

    // T23 颜色过滤随样式修改刷新：背景改白后不匹配并隐藏；清除过滤恢复可见。
    app.update_node_look(a, "修改背景", &ctx, |n| {
        n.background = Some("#ffffff".into());
    });
    assert!(app.filter.active);
    assert!(app.filter.matches.is_empty());
    assert!(app.map.find(a).unwrap().filter_hidden);
    app.clear_filter(&ctx);
    assert!(!app.map.find(a).unwrap().filter_hidden);

    // T23 图标过滤：备注保存刷新后仍匹配；清除图标后重新刷新为不匹配并隐藏。
    app.filter.conditions = vec![FilterCondition::Icon {
        icon: "idea".into(),
    }];
    assert_eq!(app.apply_filter(&ctx), 1);
    let note_markup2 = "<p>再改备注</p><custom data-y=\"3\">未知</custom>";
    assert!(app.set_note_panel_draft(a, note_markup2));
    assert!(app.apply_note_panel_edit(a, note_markup2, &ctx));
    assert!(app.filter.active);
    assert_eq!(app.filter.matches, vec![a]);
    assert_look(&app);
    assert_eq!(
        app.map.find(a).unwrap().background.as_deref(),
        Some("#ffffff")
    );
    app.clear_node_icons(a, &ctx);
    assert!(app.filter.active);
    assert!(app.filter.matches.is_empty());
    assert!(app.map.find(a).unwrap().filter_hidden);
    app.clear_filter(&ctx);
    // 撤销清除图标，恢复图标供重置外观测试核对“重置不丢图标”。
    app.do_undo(&ctx);
    assert_eq!(
        app.map.find(a).unwrap().icons,
        vec!["idea", "custom-unknown", "star"]
    );

    // 一键重置外观：只清样式字段，保留标题/备注、图标、属性、未知元素与链接；
    // 撤销恢复全部外观字段，富文本与备注仍保持。
    let rich_before_reset = app.map.find(a).unwrap().rich_html.clone();
    let note_before_reset = app.map.find(a).unwrap().note_html.clone();
    // 固定重置前时间：避免与上一次真实编辑落在同一毫秒导致“时间已更新”断言抖动。
    app.map.find_mut(a).unwrap().modified = Some("1000000000000".into());
    app.time_baseline = app.map.clone();
    let pending_before = app.map.find(a).unwrap().modified.clone();
    app.reset_node_appearance(a, &ctx);
    {
        let n = app.map.find(a).unwrap();
        assert_eq!(n.style, None);
        assert_eq!(n.color, None);
        assert_eq!(n.background, None);
        assert_eq!(n.max_width, None);
        assert_eq!(n.wrap, None);
        assert_eq!(n.padding_x, None);
        assert_eq!(n.padding_y, None);
        assert_eq!(n.border_color, None);
        assert_eq!(n.border_width, None);
        assert_eq!(n.border_dash, None);
        assert_eq!(n.font, None);
        assert_eq!(n.cloud, None);
        assert_eq!(n.cloud_shape, None);
        assert_eq!(n.edge, None);
        assert_eq!(n.rich_html, rich_before_reset);
        assert_eq!(n.note_html, note_before_reset);
        assert_eq!(n.icons, vec!["idea", "custom-unknown", "star"]);
        assert_eq!(n.attributes, vec![("k".to_string(), "v".to_string())]);
        assert_eq!(
            n.extra_attrs,
            vec![("FMR_EXTRA".to_string(), "值".to_string())]
        );
        assert_eq!(n.extra_xml.len(), 1);
        assert_eq!(n.link.as_deref(), Some("https://example.com"));
        assert_ne!(n.modified, pending_before);
    }
    app.do_undo(&ctx);
    assert_look(&app);
    assert_eq!(
        app.map.find(a).unwrap().background.as_deref(),
        Some("#ffffff")
    );
    assert_eq!(app.map.find(a).unwrap().rich_html, rich_before_reset);
    assert_eq!(app.map.find(a).unwrap().note_html, note_before_reset);
}

/// T72：应用层拼音/简繁检索与替换安全、自然排序、T22 正则/分支兼容，搜索不改原文。
#[test]
fn t72_应用拼音简繁自然排序与匹配不改原文() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "项目管理", None).unwrap();
    app.map.find_mut(a).unwrap().note = Some("项目里程碑".into());
    let b = app.map.add_child(root, "任務10", None).unwrap();
    let c = app.map.add_child(root, "任務2", None).unwrap();
    let d = app.map.add_child(root, "任務1", None).unwrap();
    let before = mm::to_xml(&app.map).unwrap();
    let dirty_before = app.dirty;

    app.open_search();
    // 默认开启拼音：xmgl 命中“项目管理”，全拼、大小写不敏感、备注也可命中。
    assert!(app.search.pinyin);
    app.search.query = "xmgl".into();
    app.refresh_search(false);
    assert_eq!(app.search.matches, vec![a]);
    assert_eq!(app.search.occurrences, 1);
    assert!(app.search.error.is_none());
    app.search.query = "XIANGMU".into();
    app.refresh_search(false);
    assert_eq!(app.search.matches, vec![a]);
    // 拼音命中不提供可替换的字面量：替换操作不得修改原文或产生撤销。
    app.search.query = "xmgl".into();
    app.search.replace = "X".into();
    app.refresh_search(false);
    app.replace_current(&ctx, false);
    app.replace_all(&ctx, false);
    assert_eq!(
        mm::to_xml(&app.map).unwrap(),
        before,
        "拼音匹配不得修改原文"
    );
    assert!(app.undo.is_empty());
    assert_eq!(app.dirty, dirty_before);
    assert!(!app.status.contains("已替换"));

    // 关闭拼音后 xmgl 不再命中。
    app.search.pinyin = false;
    app.refresh_search(false);
    assert!(app.search.matches.is_empty());
    app.search.pinyin = true;

    // 可选简繁匹配：默认“項目”不命中简体节点；开启后命中且不修改原文。
    app.search.query = "項目".into();
    app.search.traditional = false;
    app.refresh_search(false);
    assert!(app.search.matches.is_empty());
    app.search.traditional = true;
    app.refresh_search(false);
    assert_eq!(app.search.matches, vec![a]);
    assert_eq!(mm::to_xml(&app.map).unwrap(), before);

    // 自然排序：默认文档顺序，开启后按标题数字段自然排序（1 < 2 < 10）。
    app.search.traditional = false;
    app.search.query = "任務".into();
    app.search.natural_sort = false;
    app.refresh_search(false);
    assert_eq!(app.search.matches, vec![b, c, d]);
    app.search.natural_sort = true;
    app.refresh_search(false);
    assert_eq!(app.search.matches, vec![d, c, b]);
    assert_eq!(app.search.occurrences, 3);
    assert!(app.search.labels[0].contains("任務1"));
    // 自然排序不改变文档顺序与原文
    assert_eq!(mm::to_xml(&app.map).unwrap(), before);

    // T22 兼容：正则模式忽略拼音转写、仍按原文匹配。
    app.search.natural_sort = false;
    app.search.regex = true;
    app.search.pinyin = true;
    app.search.query = "^任務\\d+$".into();
    app.refresh_search(false);
    assert!(app.search.error.is_none());
    assert_eq!(app.search.matches, vec![b, c, d]);
    app.search.query = "^項目.*$".into();
    app.search.traditional = true;
    app.refresh_search(false);
    assert_eq!(app.search.matches, vec![a], "简繁 + 正则可匹配简体节点");

    // 当前分支范围：仅返回分支内命中，且切换主选后跟随。
    app.search.regex = false;
    app.search.traditional = false;
    app.search.range = SearchRange::Branch;
    app.select_only(c);
    app.search.query = "任務".into();
    app.refresh_search(false);
    assert_eq!(app.search.matches, vec![c]);
    app.select_only(d);
    assert_eq!(app.search.matches, vec![d]);
    assert_eq!(mm::to_xml(&app.map).unwrap(), before);
    assert!(app.undo.is_empty());
    assert_eq!(app.dirty, dirty_before);
}

/// T72：拼音/简繁检索与 T23 条件过滤互不篡改，清除过滤后搜索仍可用。
#[test]
fn t72_与条件过滤正交互不串用() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "项目管理", None).unwrap();
    let b = app.map.add_child(root, "项目风险", None).unwrap();
    app.map.find_mut(b).unwrap().icons.push("flag".into());
    app.time_baseline = app.map.clone();
    let before = mm::to_xml(&app.map).unwrap();

    app.open_search();
    app.search.query = "xm".into();
    app.refresh_search(false);
    assert_eq!(app.search.matches, vec![a, b]);

    // 条件过滤只看图标：仅 b 命中，应用过滤不修改文档也不改动搜索条件。
    app.filter.logic = FilterLogic::And;
    app.filter.conditions = vec![FilterCondition::Icon {
        icon: "flag".into(),
    }];
    assert_eq!(app.apply_filter(&ctx), 1);
    assert_eq!(app.filter.matches, vec![b]);
    assert_eq!(app.search.query, "xm");
    assert_eq!(app.search.matches, vec![a, b]);
    assert_eq!(mm::to_xml(&app.map).unwrap(), before);
    app.clear_filter(&ctx);
    assert!(!app.filter.active);
    // 过滤清除后拼音检索继续可用，仍命中两处；文档未改动。
    app.select_only(a);
    app.refresh_search(false);
    assert_eq!(app.search.matches, vec![a, b]);
    assert_eq!(mm::to_xml(&app.map).unwrap(), before);
    assert!(app.undo.is_empty());
}

/// T73：切换界面语言只影响界面文本，不翻译/改写用户内容；偏好往返持久化。
#[test]
fn t73_切换界面语言不改用户内容且偏好往返() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "项目管理", None).unwrap();
    app.map.find_mut(a).unwrap().note = Some("用户备注内容".into());
    app.select_only(a);
    app.push_undo();
    app.map.find_mut(a).unwrap().text = "项目管理 已编辑".into();
    app.touch();
    app.clipboard = vec![app.map.find(a).unwrap().clone()];
    let before = mm::to_xml(&app.map).unwrap();
    let undo_len = app.undo.len();
    let dirty_before = app.dirty;
    // T69/T62：搜索状态与布局/大纲缓存版本在切换界面语言时保持不变。
    app.open_search();
    app.search.query = "项目管理".into();
    app.refresh_search(false);
    assert!(app.search.open);
    let search_matches = app.search.matches.clone();
    let map_rev_before = app.map_rev;
    let layout_rev_before = app.layout_rev;
    let outline_cache_before = app.outline_cache.is_some();

    app.set_ui_language(Language::En);
    assert_eq!(app.ui_lang(), UiLocale::En);
    assert_eq!(i18n::tr(app.ui_lang(), "文件"), "File");
    assert_eq!(
        i18n::tr(app.ui_lang(), "尚未翻译的菜单项"),
        "尚未翻译的菜单项"
    );
    // 用户内容、选区、撤销栈、剪贴板与脏标记均不受语言切换影响。
    assert_eq!(mm::to_xml(&app.map).unwrap(), before);
    assert_eq!(app.map.find(a).unwrap().text, "项目管理 已编辑");
    assert_eq!(
        app.map.find(a).unwrap().note.as_deref(),
        Some("用户备注内容")
    );
    assert_eq!(app.selected, Some(a));
    assert_eq!(app.undo.len(), undo_len);
    assert_eq!(app.dirty, dirty_before);
    assert_eq!(app.clipboard.len(), 1);
    assert_eq!(app.clipboard[0].text, "项目管理 已编辑");
    assert_eq!(app.search.query, "项目管理");
    assert_eq!(app.search.matches, search_matches);
    assert!(app.search.open, "切换语言不关闭搜索栏");
    assert_eq!(app.map_rev, map_rev_before, "切换语言不改文档修订号");
    assert_eq!(
        app.layout_rev, layout_rev_before,
        "切换语言不失效布局/大纲缓存"
    );
    assert_eq!(app.outline_cache.is_some(), outline_cache_before);

    app.set_ui_language(Language::ZhCn);
    assert_eq!(app.ui_lang(), UiLocale::ZhCn);
    assert_eq!(i18n::tr(app.ui_lang(), "文件"), "文件");
    assert_eq!(mm::to_xml(&app.map).unwrap(), before, "切回中文不改内容");

    // 偏好序列化往返：语言标签写入并可恢复；未知值回退跟随系统。
    let prefs = AppPrefs {
        language: Language::En,
        ..AppPrefs::default()
    };
    let text = prefs.to_text();
    assert!(text.contains("language=en"));
    assert_eq!(AppPrefs::from_text(&text).language, Language::En);
    assert_eq!(
        AppPrefs::from_text("language=zh\n").language,
        Language::ZhCn
    );
    assert_eq!(
        AppPrefs::from_text("language=garbage\n").language,
        Language::System
    );
    let _ = ctx;
}

/// T73：英文模式下新主功能（主题/模板/格式刷/自定义图标/链接克隆）标签与状态动态提示
/// 即时翻译；界面文本切换不改写文档与用户内容。
#[test]
fn t73_英文状态动态提示与主题模板标签不改用户内容() {
    let ctx = Context::default();
    let mut app = test_app();
    app.prefs.language = Language::En;
    assert_eq!(app.ui_lang(), UiLocale::En);
    let before_xml = mm::to_xml(&app.map).unwrap();

    // T34/T33/T37/T38–T42 标签（模型/主题/模板/图标状态）
    assert_eq!(crate::theme::MapTheme::Business.label(), "Business");
    assert_eq!(
        crate::theme::MapTheme::Business.description(),
        "Low-saturation blue-gray/teal, great for reports"
    );
    assert_eq!(crate::model::FilterColorField::Text.label(), "Text color");
    assert_eq!(
        crate::model::ArrowDirection::Forward.label(),
        "Forward (toward target)"
    );
    assert_eq!(
        crate::templates::TemplateKind::Meeting.label(),
        "Meeting Notes"
    );
    assert_eq!(crate::icons::IconSort::Code.label(), "By code");
    assert_eq!(crate::icons::CustomIconState::Pending.label(), "Unsaved");
    // 搜索正则错误按当前界面语言生成
    app.open_search();
    app.search.regex = true;
    app.search.query = "(".into();
    app.refresh_search(false);
    let err = app.search.error.clone().expect("非法正则应有错误提示");
    assert!(err.contains("Invalid regular expression"), "{err}");
    // 动作状态提示为英文；取消编辑后不留下文档变化
    app.select_only(app.map.root.id);
    app.add_child_node(&ctx);
    assert!(app.editing.is_some());
    assert!(
        app.status.contains("Enter child text"),
        "英文状态提示：{}",
        app.status
    );
    app.cancel_edit(&ctx);
    let msg = crate::ui_fmt!("已复制节点链接 {}", "demo.mm#ID");
    assert_eq!(msg, "Copied node link demo.mm#ID");
    // T61/T62：命令快捷键错误、本地资源错误与偏好坏配置提示按当前界面语言生成。
    let shortcut_err = crate::commands::Shortcut::parse("Ctrl+Bogus").unwrap_err();
    assert!(
        shortcut_err.contains("Unrecognized key: Bogus"),
        "{shortcut_err}"
    );
    let missing = tabs_dir("t73-missing-local-resource").join("不存在-资源.bin");
    let open_err = crate::platform::open_local_path(&missing).unwrap_err();
    assert!(
        open_err.starts_with("Resource does not exist:"),
        "{open_err}"
    );
    let prefs_dir = tabs_dir("t73-prefs-en");
    std::fs::create_dir_all(&prefs_dir).unwrap();
    let prefs_path = prefs_dir.join("prefs.txt");
    std::fs::write(&prefs_path, "language=en\ntheme=bogus\n").unwrap();
    let (parsed, issues) = AppPrefs::load_from(&prefs_path);
    assert_eq!(parsed.language, Language::En);
    assert!(
        issues
            .iter()
            .any(|s| s.contains("Invalid theme config: bogus")),
        "英文偏好问题提示：{issues:?}"
    );
    // T26：分屏/窗格标签、焦点切换与关闭分屏状态按英文生成，且不改写文档内容。
    assert_eq!(PaneSide::Left.label(), "Left");
    assert_eq!(PaneSide::Right.label(), "Right");
    assert_eq!(
        i18n::translate(UiLocale::En, "跨图拖放失败：源标签页已关闭；文档未修改"),
        "Cross-map drop failed: source tab closed; document unchanged"
    );
    let mut split_app = test_app();
    split_app.prefs.language = Language::En;
    assert_eq!(split_app.ui_lang(), UiLocale::En);
    let before_split = mm::to_xml(&split_app.map).unwrap();
    split_app.set_split_enabled(true, &ctx);
    assert!(split_app.tabs.split.is_some());
    assert!(
        split_app.status.starts_with("Split view opened: left "),
        "分屏开启状态：{}",
        split_app.status
    );
    split_app.toggle_focus_pane(&ctx);
    assert!(
        split_app
            .status
            .starts_with("Focus moved to the Right pane: "),
        "焦点切换状态：{}",
        split_app.status
    );
    split_app.set_split_enabled(false, &ctx);
    assert!(
        split_app
            .status
            .starts_with("Split view closed; showing single pane: "),
        "关闭分屏状态：{}",
        split_app.status
    );
    assert_eq!(
        mm::to_xml(&split_app.map).unwrap(),
        before_split,
        "分屏开关与焦点切换不改写文档内容"
    );
    split_app.prefs.language = Language::ZhCn;
    assert_eq!(split_app.ui_lang(), UiLocale::ZhCn);
    // 切换界面语言与生成提示不改用户文档内容；切回中文恢复中文标签
    assert_eq!(mm::to_xml(&app.map).unwrap(), before_xml);
    app.prefs.language = Language::ZhCn;
    assert_eq!(app.ui_lang(), UiLocale::ZhCn);
    assert_eq!(crate::templates::TemplateKind::Meeting.label(), "会议纪要");
    assert_eq!(i18n::trc("文件"), "文件");
    assert_eq!(mm::to_xml(&app.map).unwrap(), before_xml);
}

/// T71：中文目录/文件名下打开 GBK 旧文件、保存为 UTF-8 并可重新解析；
/// 备份与路径记录均按真实中文路径工作。
#[test]
fn t71_中文路径打开gbk保存utf8并可重开() {
    let ctx = Context::default();
    let root_dir = tabs_dir("t71-chinese-path");
    let dir = root_dir.join("项目 文档");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("年度计划.mm");
    let xml = r#"<map version="1.0.1"><node TEXT="项目根"><node TEXT="子节点"/><node TEXT="中文备注"/></node></map>"#;
    // 用 GBK 编码写入（非 UTF-8 字节），模拟国内旧文件。
    let (gbk_bytes, _, had_errors) = encoding_rs::GBK.encode(xml);
    assert!(!had_errors);
    assert!(
        std::str::from_utf8(&gbk_bytes).is_err(),
        "测试样本应为非 UTF-8 的 GBK 字节"
    );
    std::fs::write(&path, &gbk_bytes).unwrap();

    let mut app = test_app();
    app.backup_root = Some(root_dir.join("backups"));
    app.tabs.session_path_override = Some(root_dir.join("session.json"));
    app.open_path_with_backup(&path, &ctx);
    assert_eq!(app.file_path.as_deref(), Some(path.as_path()));
    assert_eq!(app.map.root.text, "项目根");
    assert_eq!(
        app.map
            .root
            .children
            .iter()
            .map(|n| n.text.as_str())
            .collect::<Vec<_>>(),
        vec!["子节点", "中文备注"]
    );
    assert!(!app.dirty);
    assert!(
        app.pending_save.is_none(),
        "可解码 GBK 不应触发保存风险确认"
    );

    // 中文检索仍可定位原节点（拼音首字母），且不改动文档。
    app.open_search();
    app.search.query = "zjd".into();
    app.refresh_search(false);
    let child = app.map.root.children[0].id;
    assert_eq!(app.search.matches, vec![child]);
    app.search.query.clear();
    app.close_search();

    // 修改并保存：写回同一中文路径，编码升级为 UTF-8（无 BOM）。
    app.map.find_mut(child).unwrap().text = "项目子节点".into();
    app.touch();
    assert!(app.save_document(&ctx));
    let saved = std::fs::read(&path).unwrap();
    assert!(std::str::from_utf8(&saved).is_ok(), "保存后应为合法 UTF-8");
    assert!(!saved.starts_with(&[0xEF, 0xBB, 0xBF]), "不应附加 BOM");
    let reparsed = mm::parse(&saved).expect("保存结果应可重新解析");
    assert_eq!(reparsed.root.text, "项目根");
    assert_eq!(reparsed.root.children[0].text, "项目子节点");
    assert_eq!(reparsed.root.children[1].text, "中文备注");
    assert!(!app.dirty);
    drop(app);
    let _ = std::fs::remove_dir_all(&root_dir);
}
