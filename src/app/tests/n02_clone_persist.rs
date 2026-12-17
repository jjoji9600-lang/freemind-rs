//! 测试分组：N-02：FreeMind 克隆 hook 持久化与兼容保护集成

use super::t24_t25::tabs_dir;
use super::test_app;
use super::*;

// -----------------------------------------------------------------------
// N-02：FreeMind 克隆 hook 持久化与兼容保护集成
// -----------------------------------------------------------------------

fn n02_clone_xml(body: &str) -> String {
    format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<map version=\"1.0.1\">\n  <node TEXT=\"根\" ID=\"ID_ROOT\">\n{body}  </node>\n</map>\n"
        )
}

fn n02_three_clone_fixture() -> String {
    n02_clone_xml(
        r##"    <node TEXT="节点" ID="ID_A">
      <hook NAME="accessories/plugins/ClonePlugin.properties">
        <Parameters CLONE_ID="CLONE_ABC" CLONE_IDS="ID_A,ID_B,ID_C," CLONE_ITSELF="true"/>
      </hook>
      <node TEXT="子" ID="ID_A1"/>
    </node>
    <node TEXT="节点" ID="ID_B">
      <hook NAME="accessories/plugins/ClonePlugin.properties">
        <Parameters CLONE_ID="CLONE_ABC" CLONE_IDS="ID_A,ID_B,ID_C," CLONE_ITSELF="true"/>
      </hook>
      <node TEXT="子" ID="ID_B1"/>
    </node>
    <node TEXT="节点" ID="ID_C">
      <hook NAME="accessories/plugins/ClonePlugin.properties">
        <Parameters CLONE_ID="CLONE_ABC" CLONE_IDS="ID_A,ID_B,ID_C," CLONE_ITSELF="true"/>
      </hook>
      <node TEXT="子" ID="ID_C1"/>
    </node>
"##,
    )
}

fn n02_children_only_fixture() -> String {
    n02_clone_xml(
        r##"    <node TEXT="甲" ID="ID_CA">
      <hook NAME="accessories/plugins/ClonePlugin.properties">
        <Parameters CLONE_ID="CLONE_CH" CLONE_IDS="ID_CA,ID_CB," CLONE_ITSELF="false"/>
      </hook>
      <node TEXT="子" ID="ID_CA1"/>
    </node>
    <node TEXT="乙" ID="ID_CB">
      <hook NAME="accessories/plugins/ClonePlugin.properties">
        <Parameters CLONE_ID="CLONE_CH" CLONE_IDS="ID_CA,ID_CB," CLONE_ITSELF="false"/>
      </hook>
    </node>
    <node TEXT="普通" ID="ID_PLAIN"/>
"##,
    )
}

fn n02_edit_text(app: &mut FreemindApp, id: NodeId, ctx: &Context, text: &str) {
    app.select_only(id);
    app.start_edit(id, false, app.dirty);
    if let Some(ed) = app.editing.as_mut() {
        ed.buf = text.to_string();
    }
    app.commit_edit(ctx);
}

#[test]
fn n02_打开完整克隆hook恢复同步保存重开与解除删除() {
    let ctx = Context::default();
    let dir = tabs_dir("n02-complete");
    let file = dir.join("clone.mm");
    write_file_atomic(&file, n02_three_clone_fixture().as_bytes()).unwrap();
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));
    app.open_path_with_backup(&file, &ctx);
    assert_eq!(app.map.clone_group_count(), 1);
    assert!(app.map.clone_compat_warning().is_none());
    let a = app.map.find_by_file_id("ID_A").unwrap();
    let b = app.map.find_by_file_id("ID_B").unwrap();
    let c = app.map.find_by_file_id("ID_C").unwrap();
    assert_eq!(app.map.clone_members_of(a).unwrap(), vec![a, b, c]);
    // 重开后的完整克隆恢复双向同步：编辑克隆子节点 → 三成员同步
    let c_child = app.map.find(c).unwrap().children[0].id;
    n02_edit_text(&mut app, c_child, &ctx, "子改");
    for id in [a, b, c] {
        assert_eq!(app.map.find(id).unwrap().children[0].text, "子改");
    }
    // 保存写出 3 个兼容 hook（同一 CLONE_ID/CLONE_IDS）
    assert!(app.save_document(&ctx));
    assert!(app.pending_save.is_none());
    assert!(!app.dirty);
    let disk = std::fs::read_to_string(&file).unwrap();
    assert_eq!(
        disk.matches("<hook NAME=\"accessories/plugins/ClonePlugin.properties\">")
            .count(),
        3,
        "{disk}"
    );
    assert!(disk.contains("CLONE_ID=\"CLONE_ABC\""), "{disk}");
    assert!(disk.contains("CLONE_IDS=\"ID_A,ID_B,ID_C,\""), "{disk}");
    // 新应用实例重开：仍恢复组并双向同步（编辑源根文本 → 克隆同步）
    let mut app2 = test_app();
    app2.backup_root = Some(dir.join("backups"));
    app2.tabs.session_path_override = Some(dir.join("session.json"));
    app2.open_path_with_backup(&file, &ctx);
    assert_eq!(app2.map.clone_group_count(), 1);
    let a2 = app2.map.find_by_file_id("ID_A").unwrap();
    let b2 = app2.map.find_by_file_id("ID_B").unwrap();
    let c2 = app2.map.find_by_file_id("ID_C").unwrap();
    n02_edit_text(&mut app2, a2, &ctx, "源改");
    assert_eq!(app2.map.find(b2).unwrap().text, "源改");
    assert_eq!(app2.map.find(c2).unwrap().text, "源改");
    // 解除一个成员：保存只写剩余 2 个 hook；撤销/重做恢复 3 成员关系与 hook 数据
    app2.select_only(b2);
    app2.detach_clone_selected(&ctx);
    assert_eq!(app2.map.clone_members_of(a2).unwrap(), vec![a2, c2]);
    assert!(!app2.map.is_clone_member(b2));
    let det_xml = mm::to_xml(&app2.map).unwrap();
    assert_eq!(
        det_xml
            .matches("<hook NAME=\"accessories/plugins/ClonePlugin.properties\">")
            .count(),
        2,
        "{det_xml}"
    );
    assert!(det_xml.contains("CLONE_IDS=\"ID_A,ID_C,\""), "{det_xml}");
    assert!(!det_xml.contains("ID_B,"), "{det_xml}");
    app2.do_undo(&ctx);
    assert_eq!(app2.map.clone_members_of(a2).unwrap(), vec![a2, b2, c2]);
    let undo_xml = mm::to_xml(&app2.map).unwrap();
    assert_eq!(
        undo_xml
            .matches("<hook NAME=\"accessories/plugins/ClonePlugin.properties\">")
            .count(),
        3
    );
    assert!(undo_xml.contains("CLONE_ID=\"CLONE_ABC\""));
    app2.do_redo(&ctx);
    assert_eq!(app2.map.clone_members_of(a2).unwrap(), vec![a2, c2]);
    app2.do_undo(&ctx);
    assert_eq!(app2.map.clone_members_of(a2).unwrap(), vec![a2, b2, c2]);
    // 普通复制/粘贴克隆成员：副本独立、不写入 hook；原组仍 3 成员
    app2.select_only(b2);
    app2.copy_selected(&ctx);
    app2.select_only(app2.map.root.id);
    app2.paste_into_selected(&ctx, None);
    let pasted = app2.selected.expect("粘贴后应选中新节点");
    assert!(!app2.map.is_clone_member(pasted));
    assert_eq!(app2.map.clone_members_of(a2).unwrap(), vec![a2, b2, c2]);
    let paste_xml = mm::to_xml(&app2.map).unwrap();
    assert_eq!(
        paste_xml
            .matches("<hook NAME=\"accessories/plugins/ClonePlugin.properties\">")
            .count(),
        3,
        "粘贴副本不应带克隆 hook：{paste_xml}"
    );
    app2.do_undo(&ctx); // 撤销粘贴，回到 3 成员状态
    assert_eq!(app2.map.clone_members_of(a2).unwrap(), vec![a2, b2, c2]);
    // 删除一个成员（3→2）：剩余成员继续同步并保留 CLONE_ID，hook 只写剩余 2 个
    app2.select_only(b2);
    app2.delete_selected(&ctx);
    assert_eq!(app2.map.clone_members_of(a2).unwrap(), vec![a2, c2]);
    assert_eq!(app2.map.clone_group_count(), 1);
    n02_edit_text(&mut app2, c2, &ctx, "删除后同步");
    assert_eq!(app2.map.find(a2).unwrap().text, "删除后同步");
    let del_xml = mm::to_xml(&app2.map).unwrap();
    assert_eq!(
        del_xml
            .matches("<hook NAME=\"accessories/plugins/ClonePlugin.properties\">")
            .count(),
        2,
        "{del_xml}"
    );
    assert!(del_xml.contains("CLONE_ID=\"CLONE_ABC\""));
    assert!(del_xml.contains("CLONE_IDS=\"ID_A,ID_C,\""));
    let reopened = mm::parse(del_xml.as_bytes()).unwrap();
    assert_eq!(reopened.clone_group_count(), 1);
    let ra = reopened.find_by_file_id("ID_A").unwrap();
    let rc = reopened.find_by_file_id("ID_C").unwrap();
    assert_eq!(reopened.clone_members_of(ra).unwrap(), vec![ra, rc]);
    // 撤销“删除后同步”的文字编辑（组仍为 2 成员），再撤销删除恢复 3 成员关系
    app2.do_undo(&ctx);
    assert_eq!(app2.map.clone_members_of(a2).unwrap(), vec![a2, c2]);
    app2.do_undo(&ctx);
    assert_eq!(app2.map.clone_members_of(a2).unwrap(), vec![a2, b2, c2]);
    app.reset_transient_state();
    app2.reset_transient_state();
    drop(app);
    drop(app2);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn n02_不支持的克隆hook警告保存确认与复制清理() {
    let ctx = Context::default();
    let dir = tabs_dir("n02-protect");
    let file = dir.join("children-only.mm");
    write_file_atomic(&file, n02_children_only_fixture().as_bytes()).unwrap();
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));
    app.open_path_with_backup(&file, &ctx);
    assert_eq!(
        app.map.clone_group_count(),
        0,
        "children-only 不建立运行期同步"
    );
    assert!(app.map.has_unsupported_clone_hooks());
    let warning = app.map.clone_compat_warning().expect("应提示保护");
    assert!(warning.contains("children-only"), "{warning}");
    assert!(
        app.status.contains(&warning),
        "加载时应提示克隆保护：status={} warning={}",
        app.status,
        warning
    );
    assert!(app
        .map
        .save_risks()
        .iter()
        .any(|r| r.what.contains("FreeMind")));
    // 受保护节点/子树不能创建新克隆；解除也有清晰提示
    let ca = app.map.find_by_file_id("ID_CA").unwrap();
    app.select_only(ca);
    app.clone_selected_branch(&ctx);
    assert_eq!(app.map.clone_group_count(), 0);
    assert!(app.status.contains("FreeMind"), "{}", app.status);
    app.select_only(ca);
    app.detach_clone_selected(&ctx);
    assert!(app.status.contains("FreeMind"), "{}", app.status);
    // 普通无关节点仍可编辑，保护记录与警告保留
    let plain = app.map.find_by_file_id("ID_PLAIN").unwrap();
    n02_edit_text(&mut app, plain, &ctx, "普通改");
    assert_eq!(app.map.find(plain).unwrap().text, "普通改");
    assert!(app.map.clone_compat_warning().is_some());
    // 保存前必须先确认风险提示；取消不写文件
    let before_disk = std::fs::read(&file).unwrap();
    assert!(!app.save_document(&ctx));
    let pending = app.pending_save.clone().expect("保存应提示克隆 hook 风险");
    assert!(
        pending.risks.iter().any(|r| r.what.contains("FreeMind")),
        "{:?}",
        pending.risks
    );
    app.cancel_pending_save(&ctx);
    assert!(app.pending_save.is_none());
    assert_eq!(std::fs::read(&file).unwrap(), before_disk);
    // 确认保存：写回普通节点修改并原样保留两个 children-only hook
    assert!(!app.save_document(&ctx));
    assert!(app.confirm_pending_save(&ctx));
    assert!(app.pending_save.is_none());
    let disk = std::fs::read_to_string(&file).unwrap();
    assert!(disk.contains("普通改"), "{disk}");
    assert_eq!(
        disk.matches("<hook NAME=\"accessories/plugins/ClonePlugin.properties\">")
            .count(),
        2,
        "{disk}"
    );
    assert_eq!(disk.matches("CLONE_ITSELF=\"false\"").count(), 2);
    // 保存后风险提示仍在（不会静默变成可同步关系）
    assert!(app
        .map
        .save_risks()
        .iter()
        .any(|r| r.what.contains("FreeMind")));
    // 复制受保护节点到剪贴板/粘贴副本：不携带 ClonePlugin hook
    app.select_only(ca);
    app.copy_selected(&ctx);
    app.select_only(plain);
    app.paste_into_selected(&ctx, None);
    let pasted = app.selected.expect("粘贴后应选中副本");
    assert!(app
        .map
        .find(pasted)
        .unwrap()
        .extra_xml
        .iter()
        .all(|x| !x.raw.contains("ClonePlugin")));
    let after_paste = mm::to_xml(&app.map).unwrap();
    assert_eq!(
        after_paste
            .matches("<hook NAME=\"accessories/plugins/ClonePlugin.properties\">")
            .count(),
        2,
        "粘贴副本不能保留/伪造克隆 hook：{after_paste}"
    );
    // 分支另存不携带克隆 hook
    let branch = crate::export::branch_to_mm(&app.map, ca).unwrap();
    assert!(!branch.contains("ClonePlugin"), "{branch}");
    app.reset_transient_state();
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

/// V-01：应用层选区过滤、显示后代、视图展开、预设选项与 .mmfilter 不修改文档/折叠/撤销。
#[test]
fn v01_选区显示后代展开与mmfilter不改文档状态() {
    use crate::filter::FilterCompareOp;

    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "Target", None).unwrap();
    let a1 = app.map.add_child(a, "Child One", None).unwrap();
    let a2 = app.map.add_child(a, "Child Two", None).unwrap();
    let b = app.map.add_child(root, "Other", None).unwrap();
    app.select_only(a1);
    app.toggle_select_node(b);
    let before_xml = mm::to_xml(&app.map).unwrap();
    assert!(!app.dirty && app.undo.is_empty());

    // Selected：仅匹配“应用过滤时”的选区快照；祖先仅为显示可见
    let expected_selection = app.selected_ids();
    app.filter.logic = FilterLogic::And;
    app.filter.conditions = vec![FilterCondition::Selected];
    assert_eq!(app.apply_filter(&ctx), 2);
    assert_eq!(app.filter.matches, vec![a1, b]);
    assert_eq!(app.filter.selection, expected_selection);
    assert_eq!(app.map.visible_nodes(), 4, "根、祖先 A、选区 A1/B 可见");
    assert!(app.map.find(a2).unwrap().filter_hidden);
    assert!(!app.dirty, "应用过滤不改脏标记");
    assert!(app.undo.is_empty(), "应用过滤不产生撤销");
    assert_eq!(mm::to_xml(&app.map).unwrap(), before_xml);
    app.clear_filter(&ctx);
    assert!(!app.filter.active && app.filter.selection.is_empty());
    assert!(!app.map.find(a2).unwrap().filter_hidden);

    // 显示后代 + 视图展开：折叠状态与文档内容保持不变，但布局/大纲可见
    app.map.find_mut(root).unwrap().folded = true;
    app.map.find_mut(a).unwrap().folded = true;
    let xml_before_view = mm::to_xml(&app.map).unwrap();
    app.filter.conditions = vec![FilterCondition::Text {
        op: FilterCompareOp::Contains,
        value: "Target".into(),
        ignore_case: false,
    }];
    app.filter.logic = FilterLogic::And;
    app.filter.negate = false;
    app.filter.show_descendants = true;
    app.filter.unfold_ancestors = true;
    assert_eq!(app.apply_filter(&ctx), 1);
    assert_eq!(app.filter.matches, vec![a]);
    assert_eq!(app.map.visible_nodes(), 4, "匹配 A 及其后代 A1/A2 可见");
    assert!(app.map.find(b).unwrap().filter_hidden);
    assert!(app.map.root.folded && app.map.find(a).unwrap().folded);
    assert!(app.map.root.filter_unfolded && app.map.find(a).unwrap().filter_unfolded);
    assert!(!app.map.find(a1).unwrap().filter_unfolded);
    let outline_ids: Vec<NodeId> = app
        .outline_visible_ids()
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    assert_eq!(outline_ids, vec![root, a, a1, a2]);
    let lay = crate::layout::layout(&app.map, &app.style, |_, _| egui::vec2(80.0, 24.0));
    assert!(lay.boxes.contains_key(&a1), "视图展开后布局包含匹配后代");
    assert!(!app.dirty && app.undo.is_empty());
    assert_eq!(mm::to_xml(&app.map).unwrap(), xml_before_view);

    // 预设选项往返到应用状态：整体 NOT / 显示后代 / 视图展开
    app.clear_filter(&ctx);
    let mut preset = FilterPreset::new(
        "V01 选项",
        FilterLogic::And,
        vec![FilterCondition::Text {
            op: FilterCompareOp::Contains,
            value: "Target".into(),
            ignore_case: false,
        }],
    );
    preset.negate = true;
    preset.show_descendants = true;
    preset.unfold_ancestors = true;
    app.prefs.filter_presets = vec![preset];
    assert!(app.load_filter_preset("V01 选项", &ctx));
    assert!(app.filter.active);
    assert!(app.filter.negate && app.filter.show_descendants && app.filter.unfold_ancestors);
    assert_eq!(
        app.filter.matches,
        vec![root, a1, a2, b],
        "整体 NOT 排除唯一匹配 A"
    );
    assert_eq!(
        app.map.visible_nodes(),
        5,
        "根为匹配项且开启显示后代，整图可见"
    );
    assert!(app.map.root.folded && app.map.find(a).unwrap().folded);
    assert!(!app.dirty && app.undo.is_empty());
    app.clear_filter(&ctx);

    // .mmfilter 文件保存/加载；加载后文档状态、折叠与撤销栈不变
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join(format!("v01-filter-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    app.filter.logic = FilterLogic::Or;
    app.filter.conditions = vec![
        FilterCondition::Text {
            op: FilterCompareOp::Contains,
            value: "Child".into(),
            ignore_case: false,
        },
        FilterCondition::AttributeNotExists { key: "x".into() },
    ];
    app.filter.negate = true;
    let path = dir.join("preset.mmfilter");
    assert!(app.save_filter_mmfilter_file(&path, &ctx));
    let xml = std::fs::read_to_string(&path).unwrap();
    assert!(xml.is_ascii());
    assert!(xml.contains("<filter_conditions>"));
    assert!(xml.contains("<negate_condition>"));
    let saved_conditions = app.filter.conditions.clone();
    app.filter.conditions = vec![FilterCondition::Selected];
    app.filter.logic = FilterLogic::And;
    app.filter.negate = false;
    let xml_before_load = mm::to_xml(&app.map).unwrap();
    assert!(app.load_filter_mmfilter_file(&path, &ctx));
    assert_eq!(app.filter.logic, FilterLogic::Or);
    assert_eq!(app.filter.conditions, saved_conditions);
    assert!(app.filter.negate);
    assert!(app.filter.active);
    assert!(!app.filter.show_descendants && !app.filter.unfold_ancestors);
    assert!(app.map.root.folded && app.map.find(a).unwrap().folded);
    assert!(!app.dirty && app.undo.is_empty());
    assert_eq!(mm::to_xml(&app.map).unwrap(), xml_before_load);

    // 损坏文件不修改当前过滤；不支持的条件导出失败且不写文件
    let bad = dir.join("bad.mmfilter");
    std::fs::write(&bad, "<filter_conditions><unknown/></filter_conditions>").unwrap();
    let before_conditions = app.filter.conditions.clone();
    let before_logic = app.filter.logic;
    let before_negate = app.filter.negate;
    assert!(!app.load_filter_mmfilter_file(&bad, &ctx));
    assert_eq!(app.filter.conditions, before_conditions);
    assert_eq!(app.filter.logic, before_logic);
    assert_eq!(app.filter.negate, before_negate);
    assert!(app.status.contains("加载 .mmfilter 失败"));
    app.filter.conditions = vec![FilterCondition::Selected];
    let unsupported = dir.join("unsupported.mmfilter");
    assert!(!app.save_filter_mmfilter_file(&unsupported, &ctx));
    assert!(!unsupported.exists());
    assert!(app.status.contains("导出 .mmfilter 失败"));

    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

/// V-01：过滤面板新条件/NOT/选项/.mmfilter 按钮渲染冒烟（无头、不 panic、窗口不关闭）。
#[test]
fn v01_过滤窗口新条件与选项渲染冒烟() {
    use crate::filter::FilterCompareOp;
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.filter.open = true;
    app.filter.negate = true;
    app.filter.show_descendants = true;
    app.filter.unfold_ancestors = true;
    app.filter.conditions = vec![
        FilterCondition::Text {
            op: FilterCompareOp::Contains,
            value: "value".into(),
            ignore_case: true,
        },
        FilterCondition::IconNotContained { icon: "*".into() },
        FilterCondition::AttributeNotExists { key: "k".into() },
        FilterCondition::AttributeCompare {
            key: "n".into(),
            op: FilterCompareOp::Gt,
            value: "2".into(),
            ignore_case: true,
        },
        FilterCondition::Selected,
        FilterCondition::Not(Box::new(FilterCondition::Group {
            logic: FilterLogic::And,
            conditions: vec![
                FilterCondition::Text {
                    op: FilterCompareOp::Eq,
                    value: "x".into(),
                    ignore_case: false,
                },
                FilterCondition::IconNotContained {
                    icon: "idea".into(),
                },
            ],
        })),
        FilterCondition::Group {
            logic: FilterLogic::Or,
            conditions: vec![
                FilterCondition::Attribute {
                    key: "k".into(),
                    value: None,
                },
                FilterCondition::AttributeNotExists { key: "y".into() },
            ],
        },
        FilterCondition::Not(Box::new(FilterCondition::Text {
            op: FilterCompareOp::Ne,
            value: "z".into(),
            ignore_case: false,
        })),
    ];
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        app.filter_window(ctx);
    });
    assert!(app.filter.open, "仅渲染不应关闭过滤窗口");
    assert!(app.filter.negate && app.filter.show_descendants && app.filter.unfold_ancestors);
    assert_eq!(app.filter.conditions.len(), 8);
}

/// 图标选择小窗：Alt+I 命令开关、无选区/多选/只读渲染无异常，且渲染与开关本身不改文档。
#[test]
fn t_icon_picker_小窗命令渲染与只读不改文档() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    app.select_only(a);

    // 命令表：沿用 FreeMind 的 Alt+I；不修改文档；默认方案无冲突；窗口本身不因未选/只读被禁用。
    let spec = CommandId::ShowIconPicker.spec();
    assert!(spec.defaults.contains(&"Alt+I"));
    assert!(!commands::is_mutating(CommandId::ShowIconPicker));
    assert!(commands::conflicts(&commands::default_bindings()).is_empty());
    assert!(app
        .command_disabled_reason(CommandId::ShowIconPicker)
        .is_none());
    app.execute_command(CommandId::ShowIconPicker, &ctx);
    assert!(app.show_icon_picker, "命令应打开图标小窗");
    app.execute_command(CommandId::ShowIconPicker, &ctx);
    assert!(!app.show_icon_picker, "再次执行命令应关闭图标小窗");

    // 单选 + 已有图标 + 多选均能渲染；仅渲染不写文档、不产生撤销、不改选区、小窗保持打开。
    app.toggle_node_icon(a, "idea", &ctx);
    app.toggle_node_icon(a, "star", &ctx);
    app.toggle_select_node(b);
    assert_eq!(app.selected_ids(), vec![b, a]);
    app.show_icon_picker = true;
    let input = || egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::Vec2::new(900.0, 700.0),
        )),
        ..Default::default()
    };
    let map_rev_before = app.map_rev;
    let undo_before = app.undo.len();
    let dirty_before = app.dirty;
    let selected_before = app.selected_ids();
    let out = ctx.run(input(), |ctx| app.show_windows(ctx));
    assert!(!out.shapes.is_empty(), "图标小窗应产生绘制内容");
    assert!(app.show_icon_picker, "仅渲染不应关闭图标小窗");
    assert_eq!(app.map_rev, map_rev_before);
    assert_eq!(app.undo.len(), undo_before);
    assert_eq!(app.dirty, dirty_before);
    assert_eq!(app.selected_ids(), selected_before);

    // 无选区时仍显示小窗与引导，不 panic、不自动关闭。
    app.clear_selection();
    app.show_icon_picker = true;
    let out = ctx.run(input(), |ctx| app.show_windows(ctx));
    assert!(!out.shapes.is_empty());
    assert!(app.show_icon_picker);

    // 只读模式仍可打开与查看小窗（修改动作由既有守卫拒绝）；开关/渲染不写文档。
    app.select_only(a);
    app.prefs.read_only = true;
    app.show_icon_picker = false;
    app.execute_command(CommandId::ShowIconPicker, &ctx);
    assert!(app.show_icon_picker);
    let rev = app.map_rev;
    let undo = app.undo.len();
    let out = ctx.run(input(), |ctx| app.show_windows(ctx));
    assert!(!out.shapes.is_empty());
    assert_eq!(app.map_rev, rev);
    assert_eq!(app.undo.len(), undo);
    assert!(app.show_icon_picker);
}
