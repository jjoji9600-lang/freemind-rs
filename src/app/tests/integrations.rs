//! 测试分组：T38/T39/T42 与 T23/T27/T28/T32/T35/T41/T46/T47 集成测试

use super::key_event;
use super::run_shortcuts;
use super::styled_style_node;
use super::t15_dir;
use super::t24_t25::tabs_dir;
use super::t24_t25::write_tab_file;
use super::t37_png_fixture;
use super::t55_multitab::test_png;
use super::test_app;
use super::*;

// -----------------------------------------------------------------------
// T38/T39/T42 与 T23/T27/T28/T32/T35/T41/T46/T47 集成测试
// -----------------------------------------------------------------------

#[test]
fn t38_t39_t42_只读阻止链接箭头克隆写入且导航可用() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    let c = app.map.add_child(root, "C", None).unwrap();
    let c1 = app.map.add_child(c, "C1", None).unwrap();
    app.map.find_mut(a).unwrap().file_id = Some("ID_A".into());
    app.map.find_mut(b).unwrap().file_id = Some("ID_B".into());
    // 只读前建立多链接、箭头与克隆组，供只读态验证“写入被拒、状态保留”。
    app.select_only(a);
    assert!(app.add_node_link(a, "https://example.com/a", &ctx));
    app.add_arrowlink(a, b, &ctx);
    app.map.find_mut(c).unwrap().file_id = Some("ID_C".into());
    app.select_only(c);
    app.clone_selected_branch(&ctx);
    let clone_c = app.selected.expect("克隆后应选中克隆节点");
    assert_eq!(app.map.clone_group_count(), 1);
    let before_xml = mm::to_xml(&app.map).unwrap();
    let undo_before = app.undo.len();
    app.dirty = false;
    app.prefs.read_only = true;

    // 箭头写入被方法级阻止（新增/删除/编辑/撤销不产生）。
    let arrows_before = app.map.find(a).unwrap().arrowlinks.len();
    app.add_arrowlink(b, a, &ctx);
    assert_eq!(app.map.find(b).unwrap().arrowlinks.len(), 0);
    assert!(app.status.contains("只读模式"));
    app.remove_arrowlink(a, 0, &ctx);
    assert_eq!(app.map.find(a).unwrap().arrowlinks.len(), arrows_before);
    let edit = ArrowLinkEdit {
        start_arrow: None,
        end_arrow: None,
        color: Some("#00ff00".into()),
        shape: Some("LINE".into()),
        start_inclination: Some("10;0;".into()),
        end_inclination: None,
    };
    assert!(!app.apply_arrowlink_edit(a, 0, &edit, &ctx));
    assert!(app.map.find(a).unwrap().arrowlinks[0].color.is_none());
    app.open_arrow_editor(a, 0, &ctx);
    let mut state = app.arrow_editor.clone().expect("编辑窗口仍可打开查看");
    state.color = "#ff0000".into();
    assert!(!app.apply_arrow_editor_form(&ctx, &state));
    assert!(app.arrow_editor.is_some(), "只读拒绝保存后保留编辑窗口");
    assert!(app
        .arrow_editor
        .as_ref()
        .unwrap()
        .status
        .contains("只读模式"));
    app.close_arrow_editor();
    // 链接写入被方法级阻止。
    assert!(!app.add_node_link(a, "extra", &ctx));
    assert!(!app.remove_node_link(a, 0, &ctx));
    assert!(!app.promote_node_link(a, 0, &ctx));
    assert!(!app.add_internal_link_to_node(b, a, &ctx));
    // 复制已有 ID 的节点链接允许（查看/分享）；需要补写 ID 时阻止。
    app.select_only(a);
    app.copy_node_link_local(&ctx);
    assert_eq!(app.clipboard_text.as_deref(), Some("#ID_A"));
    assert!(app.map.find(c1).unwrap().file_id.is_none());
    app.select_only(c1);
    app.clipboard_text = Some("保留".into());
    app.copy_node_link_local(&ctx);
    assert_eq!(
        app.clipboard_text.as_deref(),
        Some("保留"),
        "只读下不得为复制链接补写 ID"
    );
    assert!(app.status.contains("只读模式"));
    // 克隆创建/解除被阻止。
    app.select_only(a);
    app.clone_selected_branch(&ctx);
    app.detach_clone_selected(&ctx);
    assert_eq!(app.map.clone_group_count(), 1);
    assert_eq!(app.map.clone_members_of(c).unwrap(), vec![c, clone_c]);
    // T33/T37/T47：只读下复制样式快照允许，但套用样式、改背景、改图标（T36/T37）均被拒绝。
    assert!(app.copy_node_style(b, &ctx), "只读下复制样式快照不写文档");
    app.select_only(a);
    assert_eq!(app.apply_style_to_selected(&ctx, false), 0);
    assert!(app.status.contains("只读模式"));
    let icons_before = app.map.find(a).unwrap().icons.clone();
    app.toggle_node_icon(a, "idea", &ctx);
    app.clear_node_icons(a, &ctx);
    app.remove_node_icon_at(a, 0, &ctx);
    app.move_node_icon(a, 0, 1, &ctx);
    assert_eq!(app.map.find(a).unwrap().icons, icons_before);
    let bg_before = app.map.find(a).unwrap().background.clone();
    app.set_node_background(a, Some("#123456"), &ctx);
    assert_eq!(app.map.find(a).unwrap().background, bg_before);
    // 备注/富文本写入被阻止（T28/T02 只读守卫）。
    assert!(!app.apply_note_edit(a, "只读备注", "#ID_B", true, &ctx));
    app.apply_rich_edit(a, "<b>只读富文本</b>", &ctx);
    app.open_note_editor(&ctx);
    assert!(app.note_editor.is_none());
    app.open_rich_editor(a, &ctx);
    assert!(app.rich_editor.is_none());
    // 全部失败路径不得修改地图、脏标记或撤销栈。
    assert_eq!(mm::to_xml(&app.map).unwrap(), before_xml);
    assert_eq!(app.undo.len(), undo_before);
    assert!(!app.dirty);
    // 导航/选择/查看仍可用。
    app.map.find_mut(a).unwrap().link = Some("#ID_B".into());
    app.select_only(a);
    app.open_link(&ctx);
    assert_eq!(app.selected, Some(b), "只读模式仍应允许图内链接跳转");
    app.link_back(&ctx);
    assert_eq!(app.selected, Some(a));
    app.open_link_editor(&ctx);
    assert!(app.link_editor.is_some());
    app.close_link_editor();
    app.map.find_mut(a).unwrap().link = Some("https://example.com/view".into());
    app.open_link(&ctx);
    assert!(
        app.pending_link_open.is_some(),
        "只读模式仍允许进入外部资源确认窗口"
    );
    app.cancel_link_open(&ctx);
    // 只读视图不改变克隆组状态。
    assert_eq!(app.map.clone_group_count(), 1);
}

#[test]
fn t38_链接跳转与过滤专注路径视图协同() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    let c = app.map.add_child(root, "C", None).unwrap();
    let c1 = app.map.add_child(c, "C1", None).unwrap();
    app.map.find_mut(a).unwrap().file_id = Some("ID_A".into());
    app.map.find_mut(b).unwrap().file_id = Some("ID_B".into());
    app.map.find_mut(b).unwrap().icons.push("idea".into());
    // 只匹配 B 的过滤：A/C/C1 被隐藏。
    app.filter.conditions = vec![FilterCondition::Icon {
        icon: "idea".into(),
    }];
    app.apply_filter(&ctx);
    assert!(app.filter.active);
    assert!(app.map.find(a).unwrap().filter_hidden);
    // 从可见的 B 跳到被过滤隐藏的 A：跳转时清除过滤以显示目标。
    app.map.find_mut(b).unwrap().link = Some("#ID_A".into());
    app.select_only(b);
    app.open_link(&ctx);
    assert_eq!(app.selected, Some(a));
    assert!(!app.filter.active, "链接跳转到隐藏目标时应清除过滤");
    assert!(!app.map.find(a).unwrap().filter_hidden);
    assert!(app.status.contains("已通过链接跳转"));
    // 专注模式下跳到专注范围之外的节点：自动退出专注（投影协同）。
    app.select_only(c);
    app.enter_focus(&ctx);
    assert_eq!(app.focus_root, Some(c));
    app.open_link_value("#ID_A", &ctx);
    assert_eq!(app.selected, Some(a));
    assert!(app.focus_root.is_none(), "链接跳到专注范围外应退出专注视图");
    // 仅路径模式下跳到路径外节点：自动退出仅路径。
    app.select_only(c1);
    app.show_only_path_cmd(&ctx);
    assert_eq!(app.path_only, Some(c1));
    app.open_link_value("#ID_B", &ctx);
    assert_eq!(app.selected, Some(b));
    assert!(
        app.path_only.is_none(),
        "链接跳到仅路径范围外应退出仅路径视图"
    );
}

#[test]
fn t42_克隆同步富文本备注图片与时间戳() {
    let ctx = Context::default();
    let dir = tabs_dir("t42-rich");
    let map_dir = dir.join("map");
    std::fs::create_dir_all(map_dir.join("images")).unwrap();
    std::fs::write(
        map_dir.join("images/pic.png"),
        test_png(8, 8, [20, 120, 220, 255]),
    )
    .unwrap();
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));
    app.file_path = Some(map_dir.join("map.mm"));
    let root = app.map.root.id;
    let a = app.map.add_child(root, "源标题", None).unwrap();
    let _a1 = app.map.add_child(a, "子", None).unwrap();
    {
        let n = app.map.find_mut(a).unwrap();
        n.file_id = Some("ID_RICH".into());
        n.created = Some("1000".into());
        n.modified = Some("1000".into());
        n.rich_html = Some(
                "<html><head></head><body><p><b>源标题</b> <img src=\"images/pic.png\"/></p><table><tr><td>表格格</td></tr></table></body></html>".into(),
            );
        n.note = Some("源备注".into());
        n.note_html = Some(
                "<html><head></head><body><p>源备注</p><table><tr><td>备注格</td></tr></table></body></html>".into(),
            );
    }
    app.select_only(a);
    app.clone_selected_branch(&ctx);
    let clone = app.selected.expect("应选中克隆");
    assert_eq!(
        app.map.find(clone).unwrap().rich_html,
        app.map.find(a).unwrap().rich_html,
        "克隆应完整复制富文本标题与图片引用"
    );
    assert_eq!(
        app.map.find(clone).unwrap().note_html,
        app.map.find(a).unwrap().note_html
    );
    // 编辑源标题（含表格/图片）与备注（面板富文本含表格）→ 克隆同步。
    app.apply_rich_edit(
        a,
        "<b>新标题</b> <table><tr><td>新格</td></tr></table> <img src=\"images/pic.png\"/>",
        &ctx,
    );
    let src_rich = app.map.find(a).unwrap().rich_html.clone().unwrap();
    assert!(src_rich.contains("新标题") && src_rich.contains("images/pic.png"));
    assert_eq!(
        app.map.find(clone).unwrap().rich_html.as_deref(),
        Some(src_rich.as_str())
    );
    assert_eq!(
        app.map.find(clone).unwrap().text,
        app.map.find(a).unwrap().text
    );
    assert!(app.apply_note_panel_edit(
        a,
        "<p>新备注</p><table><tr><td>新备注格</td></tr></table>",
        &ctx
    ));
    let src_note = app.map.find(a).unwrap().note_html.clone().unwrap();
    assert!(src_note.contains("新备注格"));
    assert_eq!(
        app.map.find(clone).unwrap().note_html.as_deref(),
        Some(src_note.as_str())
    );
    assert_eq!(
        app.map.find(clone).unwrap().note,
        app.map.find(a).unwrap().note
    );
    // T41：两侧 modified 都被更新且保持原 created（各成员自身生命周期）。
    let src = app.map.find(a).unwrap().clone();
    let clo = app.map.find(clone).unwrap().clone();
    assert_eq!(src.created.as_deref(), Some("1000"));
    assert_eq!(clo.created.as_deref(), Some("1000"));
    assert_ne!(src.modified.as_deref(), Some("1000"));
    assert_eq!(src.modified, clo.modified, "同一次同步两侧修改时间一致");
    // 历史指纹随之变化。
    let h_before = history_node_content_hash(&app.map.find(clone).unwrap().clone());
    assert!(app.apply_note_panel_edit(clone, "<p>克隆侧备注</p>", &ctx));
    assert_eq!(app.map.find(a).unwrap().note.as_deref(), Some("克隆侧备注"));
    assert_eq!(
        app.map.find(a).unwrap().note,
        app.map.find(clone).unwrap().note
    );
    let h_after = history_node_content_hash(&app.map.find(clone).unwrap().clone());
    assert_ne!(h_before, h_after, "克隆同步后的内容变化应反映在历史指纹");
    // 保存重开：富文本/备注与克隆关系都完整保留，重开后继续同步（N-02）。
    let xml = mm::to_xml(&app.map).unwrap();
    assert!(!xml.contains("freemind-rs-clone"));
    assert_eq!(
        xml.matches("<hook NAME=\"accessories/plugins/ClonePlugin.properties\">")
            .count(),
        2
    );
    let mut reopened = mm::parse(xml.as_bytes()).unwrap();
    assert_eq!(reopened.clone_group_count(), 1);
    let reopened_members = reopened
        .clone_members_of(reopened.root.children[0].id)
        .expect("重开后应恢复克隆组");
    assert_eq!(reopened_members.len(), 2);
    reopened.find_mut(reopened_members[0]).unwrap().text = "重开同步".into();
    assert!(reopened.sync_clones().is_empty());
    assert_eq!(reopened.find(reopened_members[1]).unwrap().text, "重开同步");
    let with_rich = reopened
        .root
        .children
        .iter()
        .filter(|n| {
            n.rich_html
                .as_deref()
                .is_some_and(|h| h.contains("新标题") && h.contains("images/pic.png"))
        })
        .count();
    assert!(with_rich >= 2, "源与克隆重开后都应保留富文本标题与图片引用");
    assert!(reopened
        .root
        .children
        .iter()
        .any(|n| n.note.as_deref() == Some("克隆侧备注")));
    app.reset_transient_state();
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t42_克隆跨标签页隔离且冲突解除保留富文本原数据() {
    let ctx = Context::default();
    let dir = tabs_dir("t42-tabs");
    let fa = write_tab_file(&dir, "a.mm", "A根", &["甲"]);
    let fb = write_tab_file(&dir, "b.mm", "B根", &["乙"]);
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));
    app.open_path_with_backup(&fa, &ctx);
    app.open_path_with_backup(&fb, &ctx);
    assert_eq!(app.tabs.active, 1);
    // 在 B 标签页建立克隆组，并放入富文本标题/备注与图片引用。
    let src = app.map.root.children[0].id;
    {
        let n = app.map.find_mut(src).unwrap();
        n.file_id = Some("ID_B_SRC".into());
        n.rich_html = Some(
                "<html><body><p><b>B富文本</b></p><img src=\"images/b.png\"/><table><tr><td>格</td></tr></table></body></html>".into(),
            );
        n.note = Some("B备注".into());
        n.note_html = Some(
            "<html><body><p>B备注</p><table><tr><td>备注格</td></tr></table></body></html>".into(),
        );
    }
    app.select_only(src);
    app.clone_selected_branch(&ctx);
    let clone = app.selected.expect("应选中克隆");
    assert_eq!(app.map.clone_group_count(), 1);
    // 切到 A 标签页：克隆关系不串用；编辑 A 不影响 B。
    app.switch_tab(0, &ctx);
    assert_eq!(app.map.clone_group_count(), 0);
    let a_child = app.map.root.children[0].id;
    app.start_edit(a_child, false, app.dirty);
    if let Some(ed) = app.editing.as_mut() {
        ed.buf = "A改".into();
    }
    app.commit_edit(&ctx);
    assert_eq!(app.map.find(a_child).unwrap().text, "A改");
    // 切回 B：克隆组与内容仍在，富文本与备注未被 A 标签页或切换破坏。
    app.switch_tab(1, &ctx);
    assert_eq!(app.map.clone_group_count(), 1);
    assert_eq!(app.map.clone_members_of(src).unwrap(), vec![src, clone]);
    assert_eq!(
        app.map.find(clone).unwrap().rich_html,
        app.map.find(src).unwrap().rich_html
    );
    // 两成员同时被改为不同内容：touch 时解除克隆并保留各自富文本/备注（不丢图不丢表）。
    let src_rich = "<html><body><p><b>源侧新富文本</b></p><img src=\"images/src.png\"/><table><tr><td>源表</td></tr></table></body></html>".to_string();
    let clone_rich = "<html><body><p><b>克隆侧新富文本</b></p><img src=\"images/clone.png\"/><table><tr><td>克隆表</td></tr></table></body></html>".to_string();
    let src_note =
        "<html><body><p>源侧备注</p><table><tr><td>源备注格</td></tr></table></body></html>"
            .to_string();
    let clone_note =
        "<html><body><p>克隆侧备注</p><table><tr><td>克隆备注格</td></tr></table></body></html>"
            .to_string();
    {
        let n = app.map.find_mut(src).unwrap();
        n.rich_html = Some(src_rich.clone());
        n.note = Some("源侧备注".into());
        n.note_html = Some(src_note.clone());
    }
    {
        let n = app.map.find_mut(clone).unwrap();
        n.rich_html = Some(clone_rich.clone());
        n.note = Some("克隆侧备注".into());
        n.note_html = Some(clone_note.clone());
    }
    let nodes_before = app.map.total_nodes();
    app.touch();
    assert_eq!(app.map.clone_group_count(), 0);
    assert!(app.clone_notice.as_deref().unwrap_or("").contains("解除"));
    assert_eq!(
        app.map.total_nodes(),
        nodes_before,
        "冲突解除不得丢节点/子树"
    );
    assert_eq!(
        app.map.find(src).unwrap().rich_html.as_deref(),
        Some(src_rich.as_str())
    );
    assert_eq!(
        app.map.find(src).unwrap().note_html.as_deref(),
        Some(src_note.as_str())
    );
    assert_eq!(
        app.map.find(clone).unwrap().rich_html.as_deref(),
        Some(clone_rich.as_str())
    );
    assert_eq!(
        app.map.find(clone).unwrap().note_html.as_deref(),
        Some(clone_note.as_str())
    );
    // 保存风险仍可汇总（结构失效但没有未解析箭头时为空）；rich 图片引用不被改写。
    assert!(app
        .map
        .find(src)
        .unwrap()
        .rich_html
        .as_deref()
        .unwrap()
        .contains("images/src.png"));
    assert!(app
        .map
        .find(clone)
        .unwrap()
        .rich_html
        .as_deref()
        .unwrap()
        .contains("images/clone.png"));
    app.reset_transient_state();
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t42_克隆同步后条件过滤视图重算() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "源", None).unwrap();
    app.map
        .find_mut(a)
        .unwrap()
        .attributes
        .push(("tag".into(), "hot".into()));
    app.select_only(a);
    app.clone_selected_branch(&ctx);
    let clone = app.selected.expect("应选中克隆");
    app.filter.conditions = vec![FilterCondition::Attribute {
        key: "tag".into(),
        value: Some("hot".into()),
    }];
    app.apply_filter(&ctx);
    assert!(!app.map.find(a).unwrap().filter_hidden);
    assert!(
        !app.map.find(clone).unwrap().filter_hidden,
        "克隆复制属性后应同样匹配过滤"
    );
    // 只改源节点属性：克隆同步后属性一致，过滤重算使两者同时被隐藏。
    app.set_node_attribute(a, "tag", "cold", AttributeDuplicatePolicy::Overwrite, &ctx);
    assert_eq!(
        app.map.find(clone).unwrap().attributes,
        vec![("tag".to_string(), "cold".to_string())]
    );
    assert!(
        app.map.find(a).unwrap().filter_hidden,
        "源节点不再匹配过滤应隐藏"
    );
    assert!(
        app.map.find(clone).unwrap().filter_hidden,
        "克隆同步后不再匹配过滤也应隐藏"
    );
    // 清除过滤恢复可见，克隆组与文本保持一致。
    app.clear_filter(&ctx);
    assert!(!app.map.find(a).unwrap().filter_hidden);
    assert!(!app.map.find(clone).unwrap().filter_hidden);
    assert_eq!(app.map.clone_group_count(), 1);
    assert_eq!(
        app.map.find(a).unwrap().text,
        app.map.find(clone).unwrap().text
    );
}

#[test]
fn t33_t34_t37_克隆复制合并保存保留自定义图标主题样式与未知属性() {
    let ctx = Context::default();
    let dir = tabs_dir("t37-clone");
    let map_dir = dir.join("map");
    std::fs::create_dir_all(&map_dir).unwrap();
    let source_icon = dir.join("badge.png");
    std::fs::write(&source_icon, test_png(16, 16, [200, 80, 40, 255])).unwrap();
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));
    app.file_path = Some(map_dir.join("map.mm"));
    let root = app.map.root.id;
    let a = app.map.add_child(root, "甲", None).unwrap();
    let _b = app.map.add_child(root, "乙", None).unwrap();
    // 主题样式（T33/T34 节点外观）、未知属性与自定义图标（T37）。
    {
        let n = app.map.find_mut(a).unwrap();
        n.color = Some("#112233".into());
        n.background = Some("#f0f0f0".into());
        n.style = Some("bubble".into());
        n.max_width = Some(280.0);
        n.wrap = Some(true);
        n.padding_x = Some(10.0);
        n.padding_y = Some(4.0);
        n.border_color = Some("#445566".into());
        n.border_width = Some(2.0);
        n.border_dash = Some("DASHES".into());
        n.cloud = Some("#eeeeee".into());
        n.cloud_shape = Some("STAR".into());
        n.edge = Some(EdgeStyle {
            color: Some("#334455".into()),
            style: Some("bezier".into()),
            width: Some(2.5),
            dash: Some("DASHES".into()),
        });
        n.extra_attrs = vec![
            ("X-CUSTOM".into(), "keep".into()),
            ("data-x".into(), "1".into()),
        ];
        n.attributes = vec![("tag".into(), "v".into())];
        n.file_id = Some("ID_THEME".into());
        n.link = Some("https://example.com/theme".into());
    }
    app.select_only(a);
    let icon_code = app
        .import_custom_icon_file(&source_icon, &ctx)
        .expect("导入自定义图标");
    assert_eq!(icon_code, "user:badge.png");
    assert!(app
        .map
        .find(a)
        .unwrap()
        .icons
        .iter()
        .any(|i| i == "user:badge.png"));
    app.toggle_node_icon(a, "idea", &ctx);
    // 克隆：自定义图标、主题样式与未知属性完整复制。
    app.select_only(a);
    app.clone_selected_branch(&ctx);
    let clone = app.selected.expect("应选中克隆");
    {
        let src = app.map.find(a).unwrap();
        let c = app.map.find(clone).unwrap();
        assert_eq!(c.icons, src.icons);
        assert_eq!(c.extra_attrs, src.extra_attrs);
        assert_eq!(c.attributes, src.attributes);
        assert_eq!(c.edge, src.edge);
        assert_eq!(c.cloud_shape, src.cloud_shape);
        assert_eq!(c.link, src.link);
        assert_ne!(c.file_id, src.file_id, "克隆应使用独立文件内 ID");
    }
    // 源节点修改图标/外观/未知属性，再用公开写入命令触发 touch → 克隆同步。
    app.toggle_node_icon(a, "star", &ctx);
    {
        let n = app.map.find_mut(a).unwrap();
        n.extra_attrs.push(("X-NEW".into(), "克隆也要有".into()));
        n.edge.as_mut().unwrap().dash = Some("DOT".into());
        n.cloud_shape = Some("ARC".into());
        n.border_color = Some("#778899".into());
    }
    app.set_node_background(a, Some("#ffffff"), &ctx);
    {
        let src = app.map.find(a).unwrap();
        let c = app.map.find(clone).unwrap();
        assert!(c.icons.contains(&"star".to_string()));
        assert!(c.icons.contains(&"user:badge.png".to_string()));
        assert_eq!(c.extra_attrs, src.extra_attrs);
        assert_eq!(c.edge, src.edge);
        assert_eq!(c.cloud_shape.as_deref(), Some("ARC"));
        assert_eq!(c.border_color.as_deref(), Some("#778899"));
    }
    // 普通复制/粘贴同样保留自定义图标、主题样式与未知属性（且不带克隆关系）。
    app.select_only(a);
    app.copy_selected(&ctx);
    app.select_only(root);
    app.paste_into_selected(&ctx, None);
    let pasted = app.selected.expect("粘贴后应选中副本");
    assert!(!app.map.is_clone_member(pasted));
    {
        let src = app.map.find(a).unwrap();
        let p = app.map.find(pasted).unwrap();
        assert_eq!(p.icons, src.icons);
        assert_eq!(p.extra_attrs, src.extra_attrs);
        assert_eq!(p.edge, src.edge);
        assert_eq!(p.color, src.color);
        assert_eq!(p.background, src.background);
        assert_eq!(p.file_id, None, "普通粘贴不复制文件内 ID");
    }
    // 合并：保留第一个节点的主题样式/自定义图标/未知属性，图标合并去重。
    let m1 = app.map.add_child(root, "M1", None).unwrap();
    let m2 = app.map.add_child(root, "M2", None).unwrap();
    {
        let n = app.map.find_mut(m1).unwrap();
        n.icons = vec!["user:badge.png".into(), "idea".into()];
        n.background = Some("#aaeecc".into());
        n.border_color = Some("#123456".into());
        n.cloud_shape = Some("ROUND_RECT".into());
        n.extra_attrs = vec![("X-MERGE".into(), "v".into())];
        n.edge = Some(EdgeStyle {
            color: Some("#00aa00".into()),
            style: None,
            width: Some(2.0),
            dash: Some("DASHES".into()),
        });
    }
    {
        let n = app.map.find_mut(m2).unwrap();
        n.icons = vec!["idea".into(), "user:badge.png".into(), "star".into()];
        n.background = Some("#ffdddd".into());
    }
    app.select_only(m1);
    app.toggle_select_node(m2);
    app.merge_selected_siblings(&ctx);
    if app.pending_merge.is_some() {
        app.confirm_merge(&ctx);
    }
    let merged = app.map.find(m1).expect("合并保留第一个节点");
    assert_eq!(merged.text, "M1\nM2");
    assert!(merged.icons.contains(&"user:badge.png".to_string()));
    assert!(merged.icons.contains(&"idea".to_string()));
    assert!(merged.icons.contains(&"star".to_string()));
    assert_eq!(merged.background.as_deref(), Some("#aaeecc"));
    assert_eq!(merged.border_color.as_deref(), Some("#123456"));
    assert_eq!(merged.cloud_shape.as_deref(), Some("ROUND_RECT"));
    assert_eq!(
        merged.extra_attrs,
        vec![("X-MERGE".to_string(), "v".to_string())]
    );
    assert_eq!(
        merged.edge.as_ref().and_then(|e| e.dash.as_deref()),
        Some("DASHES")
    );
    // 保存并重开：自定义图标引用、主题样式与未知属性完整保留。
    let xml = mm::to_xml(&app.map).unwrap();
    let reopened = mm::parse(xml.as_bytes()).unwrap();
    let ra = reopened
        .root
        .children
        .iter()
        .find(|n| n.text == "甲")
        .expect("甲应保留");
    assert!(ra.icons.iter().any(|i| i == "user:badge.png"));
    assert!(ra.icons.iter().any(|i| i == "star"));
    assert_eq!(
        ra.extra_attrs,
        vec![
            ("X-CUSTOM".to_string(), "keep".to_string()),
            ("data-x".to_string(), "1".to_string()),
            ("X-NEW".to_string(), "克隆也要有".to_string()),
        ]
    );
    assert_eq!(
        ra.edge.as_ref().and_then(|e| e.dash.as_deref()),
        Some("DOT")
    );
    assert_eq!(ra.cloud_shape.as_deref(), Some("ARC"));
    assert_eq!(ra.border_color.as_deref(), Some("#778899"));
    assert_eq!(ra.background.as_deref(), Some("#ffffff"));
    // 源、克隆、粘贴副本与合并节点都保留自定义图标引用。
    let with_user_icon = reopened
        .root
        .children
        .iter()
        .filter(|n| n.icons.iter().any(|i| i == "user:badge.png"))
        .count();
    assert!(
        with_user_icon >= 4,
        "源、克隆、粘贴副本与合并节点都应保留自定义图标引用，实际 {with_user_icon}"
    );
    // 自定义图标文件仍在原地图目录（复制/克隆/合并不删除或改写资源）。
    assert!(map_dir.join("icons/badge.png").exists());
    assert!(source_icon.exists());
    app.reset_transient_state();
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

/// 旧递归展开的大纲可见行（测试对照）：顺序、深度、是否有子节点、是否折叠、首行标签。
pub(super) fn outline_expected(map: &MindMap) -> Vec<(NodeId, u32, bool, bool, String)> {
    fn walk(n: &Node, depth: u32, out: &mut Vec<(NodeId, u32, bool, bool, String)>) {
        let label = if n.text.trim().is_empty() {
            "（空节点）".to_string()
        } else {
            n.text.lines().next().unwrap_or("").to_string()
        };
        // T23：过滤隐藏的子节点不显示；只有仍有可见子节点时才显示展开箭头。
        out.push((
            n.id,
            depth,
            n.children.iter().any(|c| !c.filter_hidden),
            n.folded,
            label,
        ));
        if !n.folded {
            for c in &n.children {
                if c.filter_hidden {
                    continue;
                }
                walk(c, depth + 1, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(&map.root, 0, &mut out);
    out
}

pub(super) fn outline_cache_rows(app: &FreemindApp) -> Vec<(NodeId, u32, bool, bool, String)> {
    app.outline_cache
        .as_ref()
        .expect("大纲缓存应已建立")
        .rows
        .iter()
        .map(|r| (r.id, r.depth, r.has_children, r.folded, r.label.clone()))
        .collect()
}

#[test]
fn t69_大纲虚拟化只渲染可见行并随地图版本重建() {
    use eframe::egui;

    // 3001 节点：根下 10 个分支各 299 个子节点，行数远超一屏。
    let mut map = MindMap::with_root_text("根");
    let mut branch_ids = Vec::new();
    for b in 0..10 {
        let branch = map.add_child(1, format!("分支 {b}"), None).unwrap();
        for i in 0..299 {
            map.add_child(branch, format!("节点 {b}-{i}"), None)
                .unwrap();
        }
        branch_ids.push(branch);
    }
    let mut app = test_app();
    app.map = map;
    app.map_rev += 1;
    app.prefs.show_outline = true;
    let ctx = egui::Context::default();
    let input = || egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::pos2(0.0, 0.0),
            egui::vec2(1280.0, 820.0),
        )),
        ..Default::default()
    };
    let _ = crate::ui::take_outline_rendered_rows();
    let _ = ctx.run(input(), |ctx| app.outline_panel(ctx));
    let first_rows = crate::ui::take_outline_rendered_rows();
    let total = app.map.visible_nodes();
    assert_eq!(total, 3001);
    assert!(
        first_rows > 0 && first_rows <= 80,
        "3001 节点的大纲每帧应只渲染约一屏可见行，实际 {first_rows}"
    );
    assert!(first_rows < total / 10);
    // 行内容与旧递归展开的可见节点逐一一致。
    let expected_before = outline_expected(&app.map);
    assert_eq!(outline_cache_rows(&app), expected_before);
    assert_eq!(app.outline_cache.as_ref().unwrap().rows.len(), total);

    // 地图版本不变：行缓存复用（同一 Arc），稳定帧仍只渲染可见行。
    let held_rows = app.outline_cache.as_ref().unwrap().rows.clone();
    let ptr = std::sync::Arc::as_ptr(&held_rows);
    let _ = ctx.run(input(), |ctx| app.outline_panel(ctx));
    let stable_rows = crate::ui::take_outline_rendered_rows();
    assert!(
        stable_rows > 0 && stable_rows <= 80,
        "稳定帧应只渲染约一屏可见行，实际 {stable_rows}（首帧 {first_rows}）"
    );
    assert_eq!(
        std::sync::Arc::as_ptr(&app.outline_cache.as_ref().unwrap().rows),
        ptr,
        "地图未变时不应重建行缓存"
    );

    // 改文本并递增 map_rev（等价 touch）：重建缓存，标签更新。
    let target = branch_ids[0];
    app.map.find_mut(target).unwrap().text = "分支 0 已改".into();
    app.map_rev += 1;
    let _ = ctx.run(input(), |ctx| app.outline_panel(ctx));
    let _ = crate::ui::take_outline_rendered_rows();
    assert_ne!(
        std::sync::Arc::as_ptr(&app.outline_cache.as_ref().unwrap().rows),
        ptr
    );
    assert_eq!(outline_cache_rows(&app), outline_expected(&app.map));
    assert!(outline_cache_rows(&app)
        .iter()
        .any(|r| r.4 == "分支 0 已改"));

    // 折叠一个分支：后代不出现在行缓存（与旧递归一致），行数减少 299。
    app.map.find_mut(target).unwrap().folded = true;
    app.map_rev += 1;
    let _ = ctx.run(input(), |ctx| app.outline_panel(ctx));
    let _ = crate::ui::take_outline_rendered_rows();
    let rows = outline_cache_rows(&app);
    assert_eq!(rows.len(), total - 299);
    assert!(
        rows.iter().any(|r| r.0 == target && r.3),
        "折叠节点自身应保留并带折叠标记"
    );
    assert!(!rows.iter().any(|r| r.4.starts_with("节点 0-")));
    assert_eq!(rows, outline_expected(&app.map));

    // 展开恢复全部行。
    app.map.find_mut(target).unwrap().folded = false;
    app.map_rev += 1;
    let _ = ctx.run(input(), |ctx| app.outline_panel(ctx));
    let _ = crate::ui::take_outline_rendered_rows();
    assert_eq!(outline_cache_rows(&app), outline_expected(&app.map));

    // 深链 200 层：行宽估计应覆盖缩进，供横向滚动；折叠的根则只剩 1 行。
    let mut deep = MindMap::with_root_text("根");
    let mut parent = 1;
    for i in 0..200 {
        parent = deep.add_child(parent, format!("层 {i}"), None).unwrap();
    }
    app.map = deep;
    app.map_rev += 1;
    let _ = ctx.run(input(), |ctx| app.outline_panel(ctx));
    let _ = crate::ui::take_outline_rendered_rows();
    let cache = app.outline_cache.as_ref().unwrap();
    assert!(
        cache.max_row_width >= 200.0 * 14.0,
        "横向滚动宽度应覆盖深层缩进：{}",
        cache.max_row_width
    );
    assert_eq!(cache.rows.len(), 201);
    app.map.find_mut(1).unwrap().folded = true;
    app.map_rev += 1;
    let _ = ctx.run(input(), |ctx| app.outline_panel(ctx));
    let _ = crate::ui::take_outline_rendered_rows();
    assert_eq!(
        outline_cache_rows(&app).len(),
        1,
        "根节点折叠后大纲只剩根一行"
    );
}

#[test]
fn t69_大纲行高固定且长标签不换行撑高() {
    use eframe::egui::{self, TextStyle, TextWrapMode, Vec2};

    // 与 outline_panel 相同的行高公式；验证长标签不换行时控件高度不超过行高，
    // 且行分配高度正好等于虚拟滚动假定的行高。
    let ctx = egui::Context::default();
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::pos2(0.0, 0.0),
            egui::vec2(800.0, 600.0),
        )),
        ..Default::default()
    };
    let mut observed: Option<(f32, f32, f32)> = None;
    let _ = ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            let row_height = (ui.text_style_height(&TextStyle::Button)
                + 2.0 * ui.spacing().button_padding.y)
                .max(ui.text_style_height(&TextStyle::Body))
                .max(ui.spacing().interact_size.y);
            let mut child_max = 0.0_f32;
            let resp = ui.allocate_ui_with_layout(
                Vec2::new(260.0, row_height),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.style_mut().wrap_mode = Some(TextWrapMode::Extend);
                    ui.spacing_mut().interact_size.y = row_height;
                    ui.add_space(28.0);
                    let b = ui.small_button("▾");
                    let l = ui.label("·");
                    let s = ui.selectable_label(
                        false,
                        "一个非常非常长的节点标签用于验证不换行且不撑高虚拟滚动行",
                    );
                    child_max = b.rect.height().max(l.rect.height()).max(s.rect.height());
                },
            );
            observed = Some((row_height, resp.response.rect.height(), child_max));
        });
    });
    let (row_height, allocated, child_max) = observed.expect("应完成一帧布局");
    assert!(
        child_max <= row_height + 0.01,
        "长标签不换行后控件高度 {child_max} 不应超过行高 {row_height}"
    );
    assert!(
        (allocated - row_height).abs() < 0.01,
        "行分配高度 {allocated} 应等于虚拟滚动行高 {row_height}"
    );
}

/// T69 性能基准（手动运行）：`cargo test --release -- --ignored --nocapture outline_bench`。
///
/// 构造 100k 节点的宽树/深树并开启左侧大纲，统计大纲面板稳定帧耗时与每帧产生的文本
/// 形状数。虚拟化后每帧只应绘制可见行，文本形状数不应随节点总数线性增长。
#[test]
#[ignore = "性能基准，手动使用 release 运行"]
fn t69_大纲面板帧耗时基准() {
    for &(shape, nodes) in &[("wide", 100_000usize), ("deep", 100_000usize)] {
        let mut map = MindMap::with_root_text("性能根");
        let root = map.root.id;
        if shape == "wide" {
            for i in 0..nodes - 1 {
                map.add_child(root, format!("节点 {i}"), None).unwrap();
            }
        } else {
            let mut parent = root;
            for i in 0..200 {
                parent = map.add_child(parent, format!("脊 {i}"), None).unwrap();
            }
            for i in 0..nodes - 201 {
                map.add_child(parent, format!("节点 {i}"), None).unwrap();
            }
        }
        let mut app = test_app();
        app.map = map;
        app.map_rev += 1;
        app.prefs.show_outline = true;
        let ctx = eframe::egui::Context::default();
        let input = || eframe::egui::RawInput {
            screen_rect: Some(eframe::egui::Rect::from_min_size(
                eframe::egui::pos2(0.0, 0.0),
                eframe::egui::vec2(1280.0, 820.0),
            )),
            ..Default::default()
        };
        // 首帧包含行缓存构建，之后取 3 个稳定帧。
        let mut frames = Vec::new();
        let mut rendered_rows = 0usize;
        let mut text_shapes = 0usize;
        let mut total_shapes = 0usize;
        for f in 0..4 {
            let _ = crate::ui::take_outline_rendered_rows();
            let t0 = std::time::Instant::now();
            let out = ctx.run(input(), |ctx| app.outline_panel(ctx));
            let ms = t0.elapsed().as_secs_f64() * 1000.0;
            let rows = crate::ui::take_outline_rendered_rows();
            if f >= 1 {
                frames.push((ms * 100.0).round() / 100.0);
                rendered_rows = rows;
            }
            text_shapes = out
                .shapes
                .iter()
                .filter(|cs| matches!(cs.shape, eframe::egui::Shape::Text(_)))
                .count();
            total_shapes = out.shapes.len();
        }
        println!(
                "outline_bench shape={shape} nodes={nodes} stable_frame_ms={frames:?} rendered_rows={rendered_rows} text_shapes={text_shapes} total_shapes={total_shapes}"
            );
        assert!(
            rendered_rows > 0 && rendered_rows <= 80,
            "稳定帧只应渲染约一屏可见行，实际 {rendered_rows}"
        );
        // 虚拟化后每帧文本形状数只与可见行相关（约数十行），不应随节点总数线性增长。
        assert!(
            text_shapes < 2000,
            "每帧文本形状数应只与可见行相关，实际 {text_shapes}"
        );
    }
}

/// T69 + T24/T25 回归：布局缓存、缩略图缓存、大纲行缓存必须按文档隔离。
///
/// 两个标签页刻意使用相同的 `map_rev`（7）与相同的根节点 id（1），但内容、节点数、
/// 折叠、选区、缩放/平移均不同；验证切换、关闭、重新打开标签页后各自的布局、缩略图
/// 形状缓存、大纲可见行与画布渲染输入都正确恢复，不会因版本号/根 id 相同而串用缓存。
/// 文字测量缓存位于 egui 上下文，键为（文本、字号、折行宽度），与文档无关，可安全共享。
#[test]
fn t69_多标签页相同版本号与根标识时缓存按文档隔离() {
    use eframe::egui::{self, pos2, vec2};

    fn check_layout(app: &FreemindApp, ctx: &Context, label: &str) {
        // 旧全量布局（同一真实字体测量规则）作为正确性参照；测试文档均为纯文本且未编辑。
        let max_w = app.style.max_text_w;
        let expected = crate::layout::layout(&app.map, &app.style, |n, font| {
            text::measure_text(ctx, &n.text, font, max_w)
        });
        assert_eq!(
            expected.boxes.len(),
            app.layout.boxes.len(),
            "{label}: 布局节点数不同"
        );
        for (id, eb) in &expected.boxes {
            let gb = app
                .layout
                .boxes
                .get(id)
                .unwrap_or_else(|| panic!("{label}: 缺少节点 {id}"));
            assert_eq!(eb.rect, gb.rect, "{label}: 节点 {id} 矩形不同");
            assert_eq!(eb.depth, gb.depth, "{label}: 节点 {id} depth 不同");
            assert_eq!(eb.side, gb.side, "{label}: 节点 {id} side 不同");
            assert_eq!(
                eb.hidden_children, gb.hidden_children,
                "{label}: 节点 {id} hidden_children 不同"
            );
            assert_eq!(eb.branch, gb.branch, "{label}: 节点 {id} branch 不同");
            assert_eq!(
                eb.subtree_bounds, gb.subtree_bounds,
                "{label}: 节点 {id} subtree_bounds 不同"
            );
        }
        assert_eq!(expected.bounds, app.layout.bounds, "{label}: bounds 不同");
    }

    let ctx = Context::default();
    crate::text::install_fonts(&ctx);
    let input = || egui::RawInput {
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 820.0))),
        ..Default::default()
    };
    // 与完整应用 update 相同：先左侧大纲，再中央画布（含缩略图等）。
    let frame = |app: &mut FreemindApp| -> usize {
        let _ = crate::ui::take_outline_rendered_rows();
        let out = ctx.run(input(), |ctx| {
            app.outline_panel(ctx);
            egui::CentralPanel::default().show(ctx, |ui| app.canvas_ui(ui, ctx));
        });
        out.shapes.len()
    };

    let mut app = test_app();
    app.prefs.show_outline = true;

    // ---- 标签页 A：有折叠分支、左分支、较多子节点；固定版本号 7、根 id 1 ----
    let mut map_a = MindMap::with_root_text("A 根");
    let a_kept = map_a.add_child(1, "A 打开的分支", None).unwrap();
    let a_folded = map_a.add_child(1, "A 折叠分支", None).unwrap();
    map_a.find_mut(a_folded).unwrap().position = Some("left".into());
    for i in 0..30 {
        map_a
            .add_child(a_kept, format!("A 节点 {i}"), None)
            .unwrap();
    }
    for i in 0..12 {
        map_a
            .add_child(a_folded, format!("A 隐藏 {i}"), None)
            .unwrap();
    }
    map_a.find_mut(a_folded).unwrap().folded = true;
    let visible_a = map_a.visible_nodes();
    assert_eq!(map_a.root.id, 1);
    app.map = map_a;
    app.map_rev = 7;
    app.layout_rev = 0; // 首帧触发一次真实布局
    app.view = View {
        pan: vec2(24.0, -18.0),
        zoom: 1.4,
    };
    app.select_only(a_kept);
    // 标脏后“新建”会开新标签页而不是原地覆盖 A。
    app.dirty = true;

    let shapes_a = frame(&mut app);
    assert!(shapes_a > 0, "A 首帧应产生绘制形状");
    assert_eq!((app.map_rev, app.layout_rev), (7, 7));
    assert_eq!(app.layout.boxes.len(), visible_a);
    assert_eq!(
        app.layout_cache.measure_stats(),
        (0, visible_a as u64),
        "A 首帧应全量测量并建立自己的缓存"
    );
    check_layout(&app, &ctx, "A 首帧");
    let rows_a = outline_expected(&app.map);
    assert_eq!(outline_cache_rows(&app), rows_a);
    assert!(
        !rows_a.iter().any(|r| r.4.starts_with("A 隐藏")),
        "折叠分支后代不应出现在大纲"
    );
    let layout_a_rev = app.layout_rev;
    let outline_a_ptr = std::sync::Arc::as_ptr(&app.outline_cache.as_ref().unwrap().rows) as usize;
    let (a_mini_shapes, a_mini_versions, a_mini_ptr) = {
        let c = app.minimap_cache.as_ref().expect("A 应建立缩略图缓存");
        (c.shape_count(), c.cached_versions(), c.shape_ptr())
    };
    assert_eq!(a_mini_versions.0, layout_a_rev);
    assert_eq!(a_mini_versions.1, 7);
    assert_eq!(a_mini_versions.2, 1);
    assert_eq!(a_mini_versions.3, visible_a);

    // ---- 新标签页 B：无折叠、节点更少；同样 map_rev=7、根 id=1，但缩放/选区不同 ----
    app.action_new(&ctx);
    assert_eq!(app.tabs.entries.len(), 2, "非空白文档新建应开新标签页");
    assert_eq!(app.tabs.active, 1);
    assert!(
        app.minimap_cache.is_none() && app.outline_cache.is_none(),
        "新标签页应从空白缓存开始"
    );
    assert_eq!(
        app.layout_cache.measure_stats(),
        (0, 0),
        "新标签页不应继承上一标签页的布局缓存统计"
    );

    let mut map_b = MindMap::with_root_text("B 根");
    let b_branch = map_b.add_child(1, "B 分支", None).unwrap();
    for i in 0..4 {
        map_b
            .add_child(b_branch, format!("B 子 {i}"), None)
            .unwrap();
    }
    let visible_b = map_b.visible_nodes();
    assert_eq!(map_b.root.id, 1);
    assert_ne!(visible_a, visible_b);
    app.map = map_b;
    app.map_rev = 7;
    app.layout_rev = 0;
    app.view = View {
        pan: vec2(-10.0, 5.0),
        zoom: 0.8,
    };
    // 新标签页默认 fit_pending=true；测试显式指定视图，关闭自动适应以保留 0.8 缩放。
    app.fit_pending = false;
    app.select_only(b_branch);

    let shapes_b = frame(&mut app);
    assert!(shapes_b > 0, "B 首帧应产生绘制形状");
    assert_eq!((app.map_rev, app.layout_rev), (7, 7));
    assert_eq!(
        app.layout_cache.measure_stats(),
        (0, visible_b as u64),
        "B 应使用自己的空测量缓存，不命中 A 的缓存"
    );
    check_layout(&app, &ctx, "B 首帧");
    let rows_b = outline_expected(&app.map);
    assert_eq!(outline_cache_rows(&app), rows_b);
    assert_ne!(rows_a, rows_b);
    let outline_b_ptr = std::sync::Arc::as_ptr(&app.outline_cache.as_ref().unwrap().rows) as usize;
    assert_ne!(outline_a_ptr, outline_b_ptr);
    let (b_mini_shapes, b_mini_versions, b_mini_ptr) = {
        let c = app.minimap_cache.as_ref().expect("B 应建立缩略图缓存");
        (c.shape_count(), c.cached_versions(), c.shape_ptr())
    };
    assert_eq!(b_mini_versions, (7, 7, 1, visible_b));
    assert_ne!(a_mini_ptr, b_mini_ptr, "两个标签页的缩略图缓存应各自独立");
    assert_ne!(a_mini_shapes, b_mini_shapes);

    // ---- 切回 A：布局、缩略图缓存、大纲行缓存与选区/视图均恢复 A 的版本 ----
    app.switch_tab(0, &ctx);
    assert_eq!(app.map.root.text, "A 根");
    assert_eq!(app.map_rev, 7);
    // T46-T49：切页清理专注/仅路径/大纲等瞬态视图时会使布局版本失效，下一帧按
    // 本标签页自己的尺寸缓存重排（不会借用其它标签页的缓存）。
    assert_ne!(
        app.layout_rev, app.map_rev,
        "切页后应使布局失效，下一帧重排"
    );
    assert_eq!(app.view.zoom, 1.4);
    assert_eq!(app.view.pan, vec2(24.0, -18.0));
    assert_eq!(app.selected, Some(a_kept));
    assert!(app.map.find(a_folded).unwrap().folded);
    assert_eq!(
        app.layout_cache.measure_stats(),
        (0, visible_a as u64),
        "切回 A 应恢复其原有缓存统计，不借用 B 的统计"
    );
    assert_eq!(
        std::sync::Arc::as_ptr(&app.outline_cache.as_ref().unwrap().rows) as usize,
        outline_a_ptr,
        "切回 A 应恢复原大纲行缓存（同一 Arc）"
    );
    let (shapes, versions, ptr) = {
        let c = app.minimap_cache.as_ref().expect("切回 A 应有缩略图缓存");
        (c.shape_count(), c.cached_versions(), c.shape_ptr())
    };
    assert_eq!(
        (ptr, shapes, versions),
        (a_mini_ptr, a_mini_shapes, a_mini_versions)
    );
    check_layout(&app, &ctx, "切回 A");
    assert_eq!(outline_cache_rows(&app), rows_a);
    app.layout_cache.reset_measure_stats();
    let shapes_back_a = frame(&mut app);
    assert!(shapes_back_a > 0);
    assert_eq!((app.map_rev, app.layout_rev), (7, 7));
    assert_eq!(
        app.layout_cache.measure_stats(),
        (visible_a as u64, 0),
        "切回 A 重排应全部命中本文档缓存，不重新测量"
    );
    check_layout(&app, &ctx, "切回 A 帧后");
    let rendered = crate::ui::take_outline_rendered_rows();
    assert!(
        rendered > 0 && rendered <= 80,
        "切回 A 后每帧仍只渲染可见大纲行，实际 {rendered}"
    );
    assert_eq!(outline_cache_rows(&app), rows_a);
    let (shapes, versions, ptr) = {
        let c = app
            .minimap_cache
            .as_ref()
            .expect("切回 A 帧后应有缩略图缓存");
        (c.shape_count(), c.cached_versions(), c.shape_ptr())
    };
    assert_eq!(
        (ptr, shapes, versions),
        (a_mini_ptr, a_mini_shapes, a_mini_versions),
        "切回 A 重排后同内容布局仍复用原缩略图形状缓存"
    );

    // ---- 关闭活动标签页 A：B 的状态与缓存原样恢复 ----
    app.dirty = false; // 模拟已保存，直接关闭无需确认/备份
    app.close_tab_request(0, &ctx);
    assert_eq!(app.tabs.entries.len(), 1);
    assert_eq!(app.tabs.closed.len(), 1);
    assert_eq!(app.map.root.text, "B 根");
    assert_eq!(app.map_rev, 7);
    assert_ne!(app.layout_rev, app.map_rev);
    assert_eq!(app.view.zoom, 0.8);
    assert_eq!(app.view.pan, vec2(-10.0, 5.0));
    assert_eq!(app.selected, Some(b_branch));
    assert_eq!(app.layout_cache.measure_stats(), (0, visible_b as u64));
    assert_eq!(
        std::sync::Arc::as_ptr(&app.outline_cache.as_ref().unwrap().rows) as usize,
        outline_b_ptr
    );
    let (shapes, versions, ptr) = {
        let c = app
            .minimap_cache
            .as_ref()
            .expect("关闭 A 后 B 应有缩略图缓存");
        (c.shape_count(), c.cached_versions(), c.shape_ptr())
    };
    assert_eq!(
        (ptr, shapes, versions),
        (b_mini_ptr, b_mini_shapes, b_mini_versions)
    );
    check_layout(&app, &ctx, "关闭 A 后恢复 B");
    assert_eq!(outline_cache_rows(&app), rows_b);
    app.layout_cache.reset_measure_stats();
    assert!(frame(&mut app) > 0);
    assert_eq!((app.map_rev, app.layout_rev), (7, 7));
    assert_eq!(app.layout_cache.measure_stats(), (visible_b as u64, 0));
    let rendered = crate::ui::take_outline_rendered_rows();
    assert!(rendered > 0 && rendered <= 80);

    // ---- 重新打开已关闭的 A：文档快照连同缓存恢复 ----
    assert!(app.reopen_closed_tab(&ctx), "应能恢复刚关闭的 A");
    assert_eq!(app.tabs.entries.len(), 2);
    assert_eq!(app.map.root.text, "A 根");
    assert_eq!(app.map_rev, 7);
    assert_ne!(app.layout_rev, app.map_rev);
    assert_eq!(app.view.zoom, 1.4);
    assert_eq!(app.selected, Some(a_kept));
    assert!(app.map.find(a_folded).unwrap().folded);
    assert_eq!(app.layout_cache.measure_stats(), (visible_a as u64, 0));
    assert_eq!(
        std::sync::Arc::as_ptr(&app.outline_cache.as_ref().unwrap().rows) as usize,
        outline_a_ptr,
        "重新打开 A 应恢复其原有大纲行缓存"
    );
    let (shapes, versions, ptr) = {
        let c = app
            .minimap_cache
            .as_ref()
            .expect("重新打开 A 应有缩略图缓存");
        (c.shape_count(), c.cached_versions(), c.shape_ptr())
    };
    assert_eq!(
        (ptr, shapes, versions),
        (a_mini_ptr, a_mini_shapes, a_mini_versions)
    );
    check_layout(&app, &ctx, "重新打开 A");
    assert_eq!(outline_cache_rows(&app), rows_a);
    app.layout_cache.reset_measure_stats();
    assert!(frame(&mut app) > 0);
    assert_eq!((app.map_rev, app.layout_rev), (7, 7));
    assert_eq!(app.layout_cache.measure_stats(), (visible_a as u64, 0));
    let rendered = crate::ui::take_outline_rendered_rows();
    assert!(rendered > 0 && rendered <= 80);

    // ---- 再次切到 B：仍保有 B 自己的缓存与状态 ----
    app.switch_tab(0, &ctx);
    assert_eq!(app.map.root.text, "B 根");
    assert_eq!(app.layout_cache.measure_stats(), (visible_b as u64, 0));
    assert_ne!(app.layout_rev, app.map_rev);
    let (shapes, versions, ptr) = {
        let c = app
            .minimap_cache
            .as_ref()
            .expect("再次切到 B 应有缩略图缓存");
        (c.shape_count(), c.cached_versions(), c.shape_ptr())
    };
    assert_eq!(
        (ptr, shapes, versions),
        (b_mini_ptr, b_mini_shapes, b_mini_versions)
    );
    assert_eq!(
        std::sync::Arc::as_ptr(&app.outline_cache.as_ref().unwrap().rows) as usize,
        outline_b_ptr
    );
    check_layout(&app, &ctx, "再次切到 B");
    assert_eq!(outline_cache_rows(&app), rows_b);
    app.layout_cache.reset_measure_stats();
    assert!(frame(&mut app) > 0);
    assert_eq!((app.map_rev, app.layout_rev), (7, 7));
    assert_eq!(app.layout_cache.measure_stats(), (visible_b as u64, 0));
}

/// T69 + T23/T40/T41：过滤隐藏变化（应用、清除、编辑属性使匹配增减）后，布局、大纲行缓存、
/// 缩略图缓存与画布绘制都必须及时失效/更新，不能缓存已隐藏节点或漏掉重新可见节点；
/// 导出派生副本会清除隐藏标记，过滤生效时与清除过滤后的导出字节一致。
#[test]
fn t69_过滤隐藏变化后布局大纲缩略图缓存及时更新且导出不变() {
    use eframe::egui::{self, pos2, vec2};

    let ctx = Context::default();
    crate::text::install_fonts(&ctx);
    let input = || egui::RawInput {
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 820.0))),
        ..Default::default()
    };
    let frame = |app: &mut FreemindApp| -> usize {
        let _ = crate::ui::take_outline_rendered_rows();
        let out = ctx.run(input(), |ctx| {
            app.outline_panel(ctx);
            egui::CentralPanel::default().show(ctx, |ui| app.canvas_ui(ui, ctx));
        });
        out.shapes.len()
    };
    let check_outline = |app: &FreemindApp, label: &str| {
        assert_eq!(
            outline_cache_rows(app),
            outline_expected(&app.map),
            "{label}: 大纲行缓存应与当前过滤可见集合一致"
        );
    };
    let minimap_versions = |app: &FreemindApp| {
        app.minimap_cache
            .as_ref()
            .expect("应已有缩略图缓存")
            .cached_versions()
    };

    let mut app = test_app();
    app.prefs.show_outline = true;
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A 分支", None).unwrap();
    let a1 = app.map.add_child(a, "A1 命中", None).unwrap();
    let a2 = app.map.add_child(a, "A2 后改命中", None).unwrap();
    let b = app.map.add_child(root, "B 分支", None).unwrap();
    let b1 = app.map.add_child(b, "B1 命中", None).unwrap();
    let c = app.map.add_child(root, "C 隐藏", None).unwrap();
    for id in [a1, b1] {
        app.map
            .find_mut(id)
            .unwrap()
            .attributes
            .push(("负责人".into(), "甲".into()));
    }
    app.time_baseline = app.map.clone();
    app.map_rev += 1;
    app.select_only(root);
    let all_visible = app.map.visible_nodes();
    assert_eq!(all_visible, 7);

    // 首帧：建立全量布局、大纲行缓存与缩略图缓存。
    app.layout_cache.reset_measure_stats();
    assert!(frame(&mut app) > 0);
    assert_eq!(
        app.layout_cache.measure_stats(),
        (0, all_visible as u64),
        "首帧应全量测量"
    );
    assert_eq!(app.layout.boxes.len(), all_visible);
    check_outline(&app, "首帧");
    let rows_all = outline_cache_rows(&app);
    let rows_all_arc = app.outline_cache.as_ref().unwrap().rows.clone();
    assert_eq!(minimap_versions(&app).3, all_visible);
    assert!(minimap_versions(&app).0 <= app.layout_rev);
    assert_eq!(minimap_versions(&app).1, app.map_rev);
    assert_eq!(minimap_versions(&app).2, root);

    // 应用属性过滤：A1/B1 命中（及其祖先），A2/C 隐藏。
    app.filter.conditions = vec![FilterCondition::Attribute {
        key: "负责人".into(),
        value: Some("甲".into()),
    }];
    assert_eq!(app.apply_filter(&ctx), 2);
    assert!(app.filter.active);
    let visible_filtered = app.map.visible_nodes();
    assert_eq!(visible_filtered, 5);
    for id in [a2, c] {
        assert!(app.map.find(id).unwrap().filter_hidden, "节点 {id} 应隐藏");
    }
    app.layout_cache.reset_measure_stats();
    assert!(frame(&mut app) > 0);
    assert_eq!(
        app.layout_cache.measure_stats(),
        (visible_filtered as u64, 0),
        "过滤后只测量可见节点，且可见节点应命中已有尺寸缓存"
    );
    assert_eq!(app.layout.boxes.len(), visible_filtered);
    for id in [a2, c] {
        assert!(
            !app.layout.boxes.contains_key(&id),
            "过滤隐藏节点 {id} 不应参与布局"
        );
    }
    check_outline(&app, "应用过滤后");
    let rows_filtered = outline_cache_rows(&app);
    assert_ne!(rows_filtered, rows_all);
    assert!(rows_filtered
        .iter()
        .all(|r| r.4 != "A2 后改命中" && r.4 != "C 隐藏"));
    let rows_filtered_arc = app.outline_cache.as_ref().unwrap().rows.clone();
    assert!(!std::sync::Arc::ptr_eq(&rows_all_arc, &rows_filtered_arc));
    assert_eq!(
        minimap_versions(&app),
        (app.layout_rev, app.map_rev, root, visible_filtered)
    );

    // 编辑属性使原隐藏节点命中：A2 变为可见，布局/大纲/缩略图随 map_rev 与匹配重建。
    app.select_only(a2);
    app.assign_attribute_to_selected("负责人", "甲", AttributeDuplicatePolicy::Append, &ctx);
    assert!(!app.map.find(a2).unwrap().filter_hidden);
    assert_eq!(app.filter.matches.len(), 3);
    assert!(app.filter.matches.contains(&a2));
    let visible_added = app.map.visible_nodes();
    assert_eq!(visible_added, 6);
    app.layout_cache.reset_measure_stats();
    assert!(frame(&mut app) > 0);
    assert_eq!(app.layout_cache.measure_stats(), (visible_added as u64, 0));
    assert_eq!(app.layout.boxes.len(), visible_added);
    assert!(app.layout.boxes.contains_key(&a2));
    assert!(!app.layout.boxes.contains_key(&c));
    check_outline(&app, "新增匹配后");
    let rows_added = outline_cache_rows(&app);
    assert_ne!(rows_added, rows_filtered);
    assert!(rows_added.iter().any(|r| r.4 == "A2 后改命中"));
    assert!(!std::sync::Arc::ptr_eq(
        &rows_filtered_arc,
        &app.outline_cache.as_ref().unwrap().rows
    ));
    assert_eq!(minimap_versions(&app).3, visible_added);

    // 编辑属性使原命中节点失配：A1 被隐藏，布局/大纲/缩略图再次更新。
    app.select_only(a1);
    app.assign_attribute_to_selected("负责人", "乙", AttributeDuplicatePolicy::Overwrite, &ctx);
    assert!(app.map.find(a1).unwrap().filter_hidden);
    assert_eq!(app.filter.matches.len(), 2);
    assert!(!app.filter.matches.contains(&a1));
    assert!(app.filter.matches.contains(&a2));
    let visible_removed = app.map.visible_nodes();
    assert_eq!(visible_removed, 5);
    app.layout_cache.reset_measure_stats();
    assert!(frame(&mut app) > 0);
    assert_eq!(
        app.layout_cache.measure_stats(),
        (visible_removed as u64, 0)
    );
    assert_eq!(app.layout.boxes.len(), visible_removed);
    assert!(!app.layout.boxes.contains_key(&a1));
    assert!(app.layout.boxes.contains_key(&a2));
    check_outline(&app, "匹配减少后");
    let rows_removed = outline_cache_rows(&app);
    assert!(rows_removed.iter().all(|r| r.4 != "A1 命中"));
    assert!(rows_removed.iter().any(|r| r.4 == "A2 后改命中"));
    assert_eq!(minimap_versions(&app).3, visible_removed);

    // 过滤生效时导出：派生副本清除隐藏标记，隐藏节点仍被导出；与清除过滤后的字节一致。
    let mut exports_with_filter = Vec::new();
    for kind in [ExportKind::Svg, ExportKind::Opml, ExportKind::Markdown] {
        let state = ExportDialogState::new(kind);
        exports_with_filter.push((kind, app.export_dialog_bytes(&state, None).unwrap()));
    }
    let svg = String::from_utf8(exports_with_filter[0].1.clone()).unwrap();
    for hidden_label in ["A1 命中", "C 隐藏"] {
        assert!(
            svg.contains(hidden_label),
            "过滤生效时导出 SVG 仍应包含隐藏节点：{hidden_label}"
        );
    }

    // 清除过滤：全部节点恢复；导出字节与过滤生效时一致（隐藏标记不进入导出）。
    app.clear_filter(&ctx);
    assert!(!app.filter.active);
    for id in [root, a, a1, a2, b, b1, c] {
        assert!(!app.map.find(id).unwrap().filter_hidden);
    }
    assert_eq!(app.map.visible_nodes(), 7);
    app.layout_cache.reset_measure_stats();
    assert!(frame(&mut app) > 0);
    assert_eq!(app.layout_cache.measure_stats(), (7, 0));
    assert_eq!(app.layout.boxes.len(), 7);
    check_outline(&app, "清除过滤后");
    assert_eq!(outline_cache_rows(&app), rows_all);
    assert_eq!(minimap_versions(&app).3, 7);
    for (kind, filtered_bytes) in exports_with_filter {
        let state = ExportDialogState::new(kind);
        let cleared_bytes = app.export_dialog_bytes(&state, None).unwrap();
        assert_eq!(
            cleared_bytes, filtered_bytes,
            "导出 {kind:?} 应清除隐藏标记，与清除过滤后导出字节一致"
        );
    }

    // 不替换地图、仅清理隐藏标记的路径（reset_filter_state_for_document）也必须推进 map_rev，
    // 使布局/大纲/缩略图缓存失效，而不是继续使用旧隐藏视图的缓存。
    app.filter.conditions = vec![FilterCondition::Attribute {
        key: "负责人".into(),
        value: Some("甲".into()),
    }];
    assert_eq!(app.apply_filter(&ctx), 2);
    let visible_refiltered = app.map.visible_nodes();
    assert_eq!(visible_refiltered, 5);
    app.layout_cache.reset_measure_stats();
    assert!(frame(&mut app) > 0);
    assert_eq!(
        app.layout_cache.measure_stats(),
        (visible_refiltered as u64, 0)
    );
    check_outline(&app, "再次应用过滤");
    let rows_before_reset = app.outline_cache.as_ref().unwrap().rows.clone();
    let rev_before_reset = app.map_rev;
    app.reset_filter_state_for_document();
    assert_eq!(app.map.visible_nodes(), 7, "清理隐藏标记应恢复全量可见");
    assert!(
        app.map_rev > rev_before_reset,
        "清理隐藏标记必须推进 map_rev 以失效布局/大纲/缩略图缓存"
    );
    app.layout_cache.reset_measure_stats();
    assert!(frame(&mut app) > 0);
    assert_eq!(app.layout_cache.measure_stats(), (7, 0));
    assert_eq!(app.layout.boxes.len(), 7);
    check_outline(&app, "清理隐藏标记后");
    assert!(!std::sync::Arc::ptr_eq(
        &rows_before_reset,
        &app.outline_cache.as_ref().unwrap().rows
    ));
    assert_eq!(minimap_versions(&app).3, 7);
}

/// T69 + T29–T31：富文本图片宽度/样式变化、外部图片文件变化及未命名文档保存迁移
/// （pending token 改写为相对路径、base_dir 变化）后，增量布局、缩略图与大纲缓存必须
/// 及时失效并重算，不能沿用旧图片尺寸的布局。
#[test]
fn t69_富文本图片尺寸变化与保存迁移后缓存及时更新() {
    use eframe::egui::{self, pos2, vec2};

    let dir = tabs_dir("t69-media-cache");
    let ctx = Context::default();
    crate::text::install_fonts(&ctx);
    let input = || egui::RawInput {
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 820.0))),
        ..Default::default()
    };
    let frame = |app: &mut FreemindApp| -> usize {
        let _ = crate::ui::take_outline_rendered_rows();
        let out = ctx.run(input(), |ctx| {
            app.outline_panel(ctx);
            egui::CentralPanel::default().show(ctx, |ui| app.canvas_ui(ui, ctx));
        });
        out.shapes.len()
    };
    // 与画布布局完全相同的测量方式（无内联编辑）：富文本走 rich::measure_node，
    // 拿不到内容时回退纯文本；普通节点走 text::measure_text。
    let expected_layout = |app: &FreemindApp| -> Layout {
        let max_w = app.style.max_text_w;
        let base_dir = app.file_path.as_ref().and_then(|p| p.parent());
        crate::layout::layout(&app.map, &app.style, |n, font| {
            if n.rich_html.is_some() {
                let m = crate::rich::measure_node(&ctx, n, font, max_w, base_dir);
                if m.y > 0.0 {
                    m
                } else {
                    crate::text::measure_text(&ctx, &n.text, font, max_w)
                }
            } else {
                crate::text::measure_text(&ctx, &n.text, font, max_w)
            }
        })
    };
    let check_layout = |app: &FreemindApp, label: &str| {
        let expected = expected_layout(app);
        assert_eq!(
            expected.boxes.len(),
            app.layout.boxes.len(),
            "{label}: 布局节点数不同"
        );
        for (id, eb) in &expected.boxes {
            let gb = app
                .layout
                .boxes
                .get(id)
                .unwrap_or_else(|| panic!("{label}: 缺少节点 {id}"));
            assert_eq!(eb.rect, gb.rect, "{label}: 节点 {id} 矩形不同");
            assert_eq!(eb.depth, gb.depth, "{label}: 节点 {id} depth 不同");
            assert_eq!(eb.side, gb.side, "{label}: 节点 {id} side 不同");
            assert_eq!(
                eb.hidden_children, gb.hidden_children,
                "{label}: 节点 {id} hidden_children 不同"
            );
            assert_eq!(eb.branch, gb.branch, "{label}: 节点 {id} branch 不同");
            assert_eq!(
                eb.subtree_bounds, gb.subtree_bounds,
                "{label}: 节点 {id} subtree_bounds 不同"
            );
        }
        assert_eq!(expected.bounds, app.layout.bounds, "{label}: bounds 不同");
    };
    let bounds_bits = |app: &FreemindApp| -> [u32; 4] {
        app.minimap_cache
            .as_ref()
            .expect("应已有缩略图缓存")
            .cached_bounds_bits()
    };

    // 初始：100×20 图片，width 属性 40 → 显示 40×8。
    let img_path = dir.join("pic.png");
    std::fs::write(&img_path, test_png(100, 20, [10, 20, 30, 255])).unwrap();
    let mut app = test_app();
    app.prefs.show_outline = true;
    app.file_path = Some(dir.join("doc.mm"));
    app.map.root.text = "根 图".into();
    app.map.root.rich_html =
        Some(r#"<html><body><p>根 图</p><img src="pic.png" width="40"/></body></html>"#.into());
    let child = app.map.add_child(1, "普通子节点", None).unwrap();
    app.map_rev += 1;
    app.select_only(1);
    assert!(frame(&mut app) > 0);
    assert_eq!(app.layout_cache.measure_stats(), (0, 2));
    check_layout(&app, "初始图片宽度 40");
    let rect0 = app.layout.boxes[&1].rect;
    let bits0 = bounds_bits(&app);
    assert_eq!(outline_cache_rows(&app), outline_expected(&app.map));

    // 富文本样式/图片宽度变化：仅根节点重测；缩略图边界键与布局同步更新。
    app.map.root.rich_html =
        Some(r#"<html><body><p>根 图</p><img src="pic.png" width="80"/></body></html>"#.into());
    app.touch();
    app.layout_cache.reset_measure_stats();
    assert!(frame(&mut app) > 0);
    assert_eq!(
        app.layout_cache.measure_stats(),
        (1, 1),
        "仅富文本根节点因图片宽度变化重测，普通子节点命中缓存"
    );
    check_layout(&app, "图片宽度 40→80");
    let rect1 = app.layout.boxes[&1].rect;
    assert!(
        rect1.width() > rect0.width() && rect1.height() > rect0.height(),
        "图片宽度变化应改变富文本节点布局尺寸：{rect0:?} -> {rect1:?}"
    );
    let bits1 = bounds_bits(&app);
    assert_ne!(bits1, bits0, "图片尺寸变化后缩略图缓存键应失效重建");
    assert_eq!(outline_cache_rows(&app), outline_expected(&app.map));

    // 外部本地图片文件内容变化（rich_html 与 base_dir 均不变）：仅由其它编辑触发重排，
    // 富文本节点也必须因图片身份指纹变化而重测，与旧全量布局保持一致。
    let old_len = std::fs::metadata(&img_path).unwrap().len();
    std::fs::write(&img_path, test_png(200, 100, [10, 20, 30, 255])).unwrap();
    let new_len = std::fs::metadata(&img_path).unwrap().len();
    assert_ne!(old_len, new_len, "测试用图片文件长度应发生变化");
    app.map.find_mut(child).unwrap().text = "普通子节点已改".into();
    app.touch();
    app.layout_cache.reset_measure_stats();
    assert!(frame(&mut app) > 0);
    assert_eq!(
        app.layout_cache.measure_stats(),
        (0, 2),
        "图片文件变化与子节点文本变化都应重测"
    );
    check_layout(&app, "外部图片文件变化");
    let rect2 = app.layout.boxes[&1].rect;
    assert!(
        rect2.height() > rect1.height(),
        "图片自然宽高比变化后富文本节点应增高：{rect1:?} -> {rect2:?}"
    );
    assert_ne!(bounds_bits(&app), bits1);
    let rows = outline_cache_rows(&app);
    assert_eq!(rows, outline_expected(&app.map));
    assert!(rows.iter().any(|r| r.4 == "普通子节点已改"));
    assert!(rows.iter().any(|r| r.4 == "根 图"));

    // 未命名文档暂存图片保存：pending token 改写为 images/ 相对路径并建立新 base_dir；
    // 保存后必须失效并重测布局/缩略图/大纲缓存，且几何与迁移前一致。
    let mut app2 = test_app();
    app2.prefs.show_outline = true;
    app2.backup_root = Some(dir.join("backups"));
    app2.select_only(1);
    assert!(app2.insert_image_bytes_into_selected(
        "shot.png",
        test_png(60, 30, [1, 2, 3, 255]),
        &ctx
    ));
    let html_before = app2.map.root.rich_html.clone().unwrap();
    assert!(
        html_before.contains("pending-image://"),
        "未命名文档应使用暂存图片引用：{html_before}"
    );
    assert!(frame(&mut app2) > 0);
    assert_eq!(app2.layout_cache.measure_stats(), (0, 1));
    check_layout(&app2, "暂存图片布局");
    let before_rect = app2.layout.boxes[&1].rect;
    assert_eq!(outline_cache_rows(&app2), outline_expected(&app2.map));

    let save_dir = dir.join("saved");
    std::fs::create_dir_all(&save_dir).unwrap();
    let save_path = save_dir.join("doc.mm");
    assert!(app2.write_file(&save_path, &ctx), "保存应成功");
    assert_eq!(app2.file_path.as_deref(), Some(save_path.as_path()));
    let html_after = app2.map.root.rich_html.clone().unwrap();
    assert!(
        !html_after.contains("pending-image://"),
        "保存后应改写为相对路径：{html_after}"
    );
    assert!(
        html_after.contains("images/"),
        "保存后图片应指向 images 目录：{html_after}"
    );
    assert!(
        app2.minimap_cache.is_none(),
        "保存改写图片资源后缩略图缓存应立即失效"
    );
    assert!(
        app2.layout_rev != app2.map_rev,
        "保存改写图片资源后下一次绘制应重新布局"
    );
    app2.layout_cache.reset_measure_stats();
    assert!(frame(&mut app2) > 0);
    assert_eq!(
        app2.layout_cache.measure_stats(),
        (0, 1),
        "保存迁移后富文本节点应按新路径重新测量"
    );
    check_layout(&app2, "保存迁移后重新布局");
    assert_eq!(
        app2.layout.boxes[&1].rect, before_rect,
        "同一图片保存迁移前后布局尺寸应保持一致"
    );
    assert_eq!(outline_cache_rows(&app2), outline_expected(&app2.map));
    assert_eq!(app2.minimap_cache.as_ref().unwrap().cached_versions().3, 1);

    drop(app);
    drop(app2);
    let _ = std::fs::remove_dir_all(&dir);
}

/// T69 + T46/T47：层级折叠、专注投影、仅路径投影切换和只读切换后，增量布局、大纲行缓存、
/// 缩略图缓存、命中测试与导出都必须与当前显示图一致，并及时失效/恢复。
#[test]
fn t69_专注与仅路径投影切换后布局大纲缩略图缓存一致() {
    use eframe::egui::{self, pos2, vec2};

    let ctx = Context::default();
    crate::text::install_fonts(&ctx);
    let input = || egui::RawInput {
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 820.0))),
        ..Default::default()
    };
    // 与完整应用 update 相同：先刷新投影，再绘制大纲与中央画布（含缩略图）。
    let frame = |app: &mut FreemindApp| -> usize {
        let _ = crate::ui::take_outline_rendered_rows();
        let out = ctx.run(input(), |ctx| {
            app.refresh_view_projection();
            app.outline_panel(ctx);
            egui::CentralPanel::default().show(ctx, |ui| app.canvas_ui(ui, ctx));
        });
        out.shapes.len()
    };
    // 与画布布局完全相同的测量方式（本测试节点均为纯文本且无内联编辑）。
    let expected_layout = |app: &FreemindApp| -> Layout {
        let max_w = app.style.max_text_w;
        crate::layout::layout(app.display_map(), &app.style, |n, font| {
            text::measure_text(&ctx, &n.text, font, max_w)
        })
    };
    let check_layout = |app: &FreemindApp, label: &str| {
        let expected = expected_layout(app);
        assert_eq!(
            expected.boxes.len(),
            app.layout.boxes.len(),
            "{label}: 布局节点数不同"
        );
        for (id, eb) in &expected.boxes {
            let gb = app
                .layout
                .boxes
                .get(id)
                .unwrap_or_else(|| panic!("{label}: 缺少节点 {id}"));
            assert_eq!(eb.rect, gb.rect, "{label}: 节点 {id} 矩形不同");
            assert_eq!(eb.depth, gb.depth, "{label}: 节点 {id} depth 不同");
            assert_eq!(eb.side, gb.side, "{label}: 节点 {id} side 不同");
            assert_eq!(
                eb.hidden_children, gb.hidden_children,
                "{label}: 节点 {id} hidden_children 不同"
            );
            assert_eq!(eb.branch, gb.branch, "{label}: 节点 {id} branch 不同");
            assert_eq!(
                eb.subtree_bounds, gb.subtree_bounds,
                "{label}: 节点 {id} subtree_bounds 不同"
            );
        }
        assert_eq!(expected.bounds, app.layout.bounds, "{label}: bounds 不同");
    };
    let mini_snapshot = |app: &FreemindApp| {
        let c = app.minimap_cache.as_ref().expect("应有缩略图缓存");
        (
            c.shape_count(),
            c.cached_versions(),
            c.cached_projection(),
            c.cached_bounds_bits(),
        )
    };

    let mut app = test_app();
    app.prefs.show_outline = true;
    app.view = View {
        pan: vec2(80.0, 60.0),
        zoom: 1.0,
    };
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A 分支", None).unwrap();
    let a1 = app.map.add_child(a, "A1 节点", None).unwrap();
    let a1a = app.map.add_child(a1, "A1a 深层", None).unwrap();
    let a2 = app.map.add_child(a, "A2 节点", None).unwrap();
    let b = app.map.add_child(root, "B 分支", None).unwrap();
    let b1 = app.map.add_child(b, "B1 节点", None).unwrap();
    app.time_baseline = app.map.clone();
    app.map_rev += 1;
    app.undo.clear();
    app.redo.clear();
    app.dirty = false;
    app.select_only(a1a);
    let full_visible = app.map.visible_nodes();
    assert_eq!(full_visible, 7);

    // 首帧全图：建立布局/大纲/缩略图缓存。
    app.layout_cache.reset_measure_stats();
    assert!(frame(&mut app) > 0);
    assert_eq!(app.layout_cache.measure_stats(), (0, full_visible as u64));
    check_layout(&app, "全图首帧");
    assert_eq!(outline_cache_rows(&app), outline_expected(&app.map));
    let mini_full = mini_snapshot(&app);
    assert_eq!(
        mini_full.1,
        (app.layout_rev, app.map_rev, root, full_visible)
    );
    assert_eq!(mini_full.2, (None, None));

    // T46 层级折叠到 1 层：折叠分支后代不参与布局/大纲/缩略图，恢复后完整回归。
    app.select_only(root);
    app.fold_to_level_cmd(1, &ctx);
    assert_eq!(app.map.visible_nodes(), 3);
    app.layout_cache.reset_measure_stats();
    assert!(frame(&mut app) > 0);
    assert_eq!(app.layout.boxes.len(), 3);
    assert_eq!(
        app.layout_cache.measure_stats(),
        (3, 0),
        "折叠后只对可见 3 节点重排且全部命中尺寸缓存"
    );
    check_layout(&app, "折叠到 1 层");
    assert_eq!(outline_cache_rows(&app), outline_expected(&app.map));
    let mini_fold = mini_snapshot(&app);
    assert_eq!((mini_fold.1 .2, mini_fold.1 .3), (root, 3));
    assert_eq!(mini_fold.2, (None, None));
    assert_ne!(mini_fold.3, mini_full.3);
    app.restore_fold_state_cmd(&ctx);
    assert_eq!(app.map.visible_nodes(), full_visible);
    app.layout_cache.reset_measure_stats();
    assert!(frame(&mut app) > 0);
    assert_eq!(app.layout.boxes.len(), full_visible);
    assert_eq!(app.layout_cache.measure_stats(), (full_visible as u64, 0));
    check_layout(&app, "恢复折叠前状态");
    assert_eq!(outline_cache_rows(&app), outline_expected(&app.map));
    let mini_restored = mini_snapshot(&app);
    assert_eq!(
        (mini_restored.1 .2, mini_restored.1 .3),
        (root, full_visible)
    );
    assert_eq!(mini_restored.3, mini_full.3, "恢复折叠后边界应与首帧一致");
    let svg_full = app
        .export_dialog_bytes(&ExportDialogState::new(ExportKind::Svg), None)
        .unwrap();
    let md_full = app
        .export_dialog_bytes(&ExportDialogState::new(ExportKind::Markdown), None)
        .unwrap();

    // T47 专注 A：布局/大纲/缩略图切到 A 子树投影，未变节点复用尺寸缓存，隐藏分支不测量。
    app.select_only(a);
    app.enter_focus(&ctx);
    assert_eq!(app.focus_root, Some(a));
    app.fit_pending = false; // 保持视图固定，便于对照命中坐标
    app.layout_cache.reset_measure_stats();
    assert!(frame(&mut app) > 0);
    let proj_visible = app.display_map().visible_nodes();
    assert_eq!(proj_visible, 4);
    assert_eq!(app.layout.boxes.len(), proj_visible);
    for id in [root, b, b1] {
        assert!(
            !app.layout.boxes.contains_key(&id),
            "专注投影不应布局隐藏节点 {id}"
        );
    }
    for id in [a, a1, a1a, a2] {
        assert!(app.layout.boxes.contains_key(&id));
    }
    // 投影根/层级的字号可能随深度变化，部分投影节点会因字号键不同而重测；但总测量次数
    // 必须恰好等于投影内可见节点数，隐藏分支不参与测量或布局。
    let (focus_hits, focus_misses) = app.layout_cache.measure_stats();
    assert_eq!(
        focus_hits + focus_misses,
        proj_visible as u64,
        "专注投影只应处理投影内节点"
    );
    check_layout(&app, "专注 A");
    assert_eq!(
        outline_cache_rows(&app),
        outline_expected(app.display_map())
    );
    let rows_focus = outline_cache_rows(&app);
    assert!(rows_focus
        .iter()
        .all(|r| r.4 != "B 分支" && r.4 != "B1 节点"));
    assert!(rows_focus.iter().any(|r| r.4 == "A1a 深层"));
    let outline_focus = app.outline_cache.as_ref().unwrap();
    assert_eq!(
        (
            outline_focus.focus_root,
            outline_focus.path_only,
            outline_focus.root_id
        ),
        (Some(a), None, a)
    );
    let mini_focus = mini_snapshot(&app);
    assert_eq!(mini_focus.1, (app.layout_rev, app.map_rev, a, proj_visible));
    assert_eq!(mini_focus.2, (Some(a), None));
    assert_ne!(mini_focus.3, mini_full.3);
    let center_a2 = app
        .view
        .rect_to_screen(app.canvas, app.layout.boxes[&a2].rect)
        .center();
    assert!(
        app.node_at_screen(app.canvas, center_a2),
        "专注投影下应命中投影内节点"
    );
    assert!(
        !app.node_at_screen(app.canvas, app.canvas.left_top() + vec2(2.0, 2.0)),
        "画布空白处不应命中"
    );
    // 专注/投影只是视图状态：导出仍输出完整文档，字节与全图导出一致。
    assert_eq!(
        app.export_dialog_bytes(&ExportDialogState::new(ExportKind::Svg), None)
            .unwrap(),
        svg_full
    );
    assert_eq!(
        app.export_dialog_bytes(&ExportDialogState::new(ExportKind::Markdown), None)
            .unwrap(),
        md_full
    );

    // 退出专注：完整布局/大纲/缩略图恢复且全部命中尺寸缓存。
    app.exit_focus(&ctx);
    assert!(app.focus_root.is_none());
    app.fit_pending = false;
    app.layout_cache.reset_measure_stats();
    assert!(frame(&mut app) > 0);
    assert_eq!(app.layout.boxes.len(), full_visible);
    assert_eq!(app.layout_cache.measure_stats(), (full_visible as u64, 0));
    check_layout(&app, "退出专注");
    assert_eq!(outline_cache_rows(&app), outline_expected(&app.map));
    let outline_back = app.outline_cache.as_ref().unwrap();
    assert_eq!(
        (
            outline_back.focus_root,
            outline_back.path_only,
            outline_back.root_id
        ),
        (None, None, root)
    );
    let mini_back = mini_snapshot(&app);
    assert_eq!(
        mini_back.1,
        (app.layout_rev, app.map_rev, root, full_visible)
    );
    assert_eq!(mini_back.2, (None, None));
    assert_eq!(mini_back.3, mini_full.3);

    // T46 仅路径：只显示 root→A→A1→A1a；隐藏分支不布局、不进大纲、不命中、不改变导出。
    app.select_only(a1a);
    app.show_only_path_cmd(&ctx);
    assert_eq!(app.path_only, Some(a1a));
    app.fit_pending = false;
    app.layout_cache.reset_measure_stats();
    assert!(frame(&mut app) > 0);
    let path_visible = app.display_map().visible_nodes();
    assert_eq!(path_visible, 4);
    assert_eq!(app.layout.boxes.len(), path_visible);
    for id in [a2, b, b1] {
        assert!(
            !app.layout.boxes.contains_key(&id),
            "仅路径投影不应布局隐藏节点 {id}"
        );
    }
    assert_eq!(app.layout_cache.measure_stats(), (path_visible as u64, 0));
    check_layout(&app, "仅路径 A1a");
    let rows_path = outline_cache_rows(&app);
    assert_eq!(rows_path, outline_expected(app.display_map()));
    assert_eq!(
        rows_path.iter().map(|r| r.0).collect::<Vec<_>>(),
        vec![root, a, a1, a1a]
    );
    let outline_path = app.outline_cache.as_ref().unwrap();
    assert_eq!(
        (
            outline_path.focus_root,
            outline_path.path_only,
            outline_path.root_id
        ),
        (None, Some(a1a), root)
    );
    let mini_path = mini_snapshot(&app);
    assert_eq!(
        (
            mini_path.1 .0,
            mini_path.1 .1,
            mini_path.1 .2,
            mini_path.1 .3
        ),
        (app.layout_rev, app.map_rev, root, path_visible)
    );
    assert_eq!(mini_path.2, (None, Some(a1a)));
    assert_ne!(mini_path.3, mini_full.3);
    // 命中只依据当前投影布局：投影内节点可命中，画布空白不命中；隐藏节点已不在布局
    // 盒子中（上面逐 id 断言），因此不会作为命中目标。
    let center_a1a = app
        .view
        .rect_to_screen(app.canvas, app.layout.boxes[&a1a].rect)
        .center();
    assert!(app.node_at_screen(app.canvas, center_a1a));
    assert!(
        !app.node_at_screen(app.canvas, app.canvas.left_top() + vec2(2.0, 2.0)),
        "画布空白处不应命中"
    );
    assert_eq!(
        app.export_dialog_bytes(&ExportDialogState::new(ExportKind::Svg), None)
            .unwrap(),
        svg_full
    );
    assert_eq!(
        app.export_dialog_bytes(&ExportDialogState::new(ExportKind::Markdown), None)
            .unwrap(),
        md_full
    );
    app.restore_fold_state_cmd(&ctx);
    assert!(app.path_only.is_none());
    app.fit_pending = false;
    app.layout_cache.reset_measure_stats();
    assert!(frame(&mut app) > 0);
    assert_eq!(app.layout.boxes.len(), full_visible);
    assert_eq!(
        app.layout_cache.measure_stats(),
        (full_visible as u64, 0),
        "清除仅路径投影后完整布局应全部命中尺寸缓存"
    );
    check_layout(&app, "清除仅路径");
    assert_eq!(outline_cache_rows(&app), outline_expected(&app.map));
    let mini_cleared = mini_snapshot(&app);
    assert_eq!(mini_cleared.2, (None, None));
    assert_eq!(mini_cleared.3, mini_full.3);

    // T47 只读：不改变地图版本与缓存键，缓存应原样复用；编辑入口被拒绝且不产生版本变化。
    let outline_ptr = std::sync::Arc::as_ptr(&app.outline_cache.as_ref().unwrap().rows) as usize;
    let mini_before_ro = mini_snapshot(&app);
    app.prefs.read_only = true;
    let map_rev_before = app.map_rev;
    app.layout_cache.reset_measure_stats();
    assert!(frame(&mut app) > 0);
    assert_eq!(
        app.layout_cache.measure_stats(),
        (0, 0),
        "只读切换不应触发布局重算"
    );
    assert_eq!(
        std::sync::Arc::as_ptr(&app.outline_cache.as_ref().unwrap().rows) as usize,
        outline_ptr,
        "只读切换不改变大纲可见行，应复用同一行缓存"
    );
    assert_eq!(mini_snapshot(&app).1, mini_before_ro.1);
    app.select_only(a1a);
    app.outline_begin_edit(a1a, &ctx);
    assert!(app.editing.is_none(), "只读模式禁止改名编辑");
    assert_eq!(app.map_rev, map_rev_before);
    assert!(app.status.contains("只读"), "{}", app.status);
    app.prefs.read_only = false;
    app.layout_cache.reset_measure_stats();
    assert!(frame(&mut app) > 0);
    assert_eq!(app.layout_cache.measure_stats(), (0, 0));
    assert_eq!(outline_cache_rows(&app), outline_expected(&app.map));
}

/// T69 + T48/T49：独占大纲编辑列表也必须虚拟化（只渲染可见行）、缓存可见行，并覆盖
/// 行内编辑滚动定位、提交重建、只读、批量备注、折叠/备注预览与投影/模式切换的缓存隔离。
#[test]
fn t69_独占大纲编辑列表虚拟化且模式切换缓存隔离() {
    use eframe::egui::{self, pos2, vec2};

    let ctx = Context::default();
    crate::text::install_fonts(&ctx);
    let input = || egui::RawInput {
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 820.0))),
        ..Default::default()
    };
    let frame_sidebar = |app: &mut FreemindApp| -> usize {
        let _ = crate::ui::take_outline_rendered_rows();
        let out = ctx.run(input(), |ctx| {
            app.refresh_view_projection();
            app.outline_panel(ctx);
            egui::CentralPanel::default().show(ctx, |ui| app.canvas_ui(ui, ctx));
        });
        out.shapes.len()
    };
    let frame_editor = |app: &mut FreemindApp| -> usize {
        let _ = crate::ui::take_outline_editor_rendered_rows();
        let out = ctx.run(input(), |ctx| {
            app.refresh_view_projection();
            egui::CentralPanel::default().show(ctx, |ui| app.outline_editor_ui(ui, ctx));
        });
        out.shapes.len()
    };
    let rows_ptr = |app: &FreemindApp| -> usize {
        std::sync::Arc::as_ptr(&app.outline_cache.as_ref().unwrap().rows) as usize
    };

    // 1011 节点（根 + 10 分支 × 100 子节点），远超一屏；给一个分支写备注用于预览。
    let mut map = MindMap::with_root_text("根");
    let mut branch_ids = Vec::new();
    for b in 0..10 {
        let branch = map.add_child(1, format!("分支 {b}"), None).unwrap();
        for i in 0..100 {
            map.add_child(branch, format!("节点 {b}-{i}"), None)
                .unwrap();
        }
        branch_ids.push(branch);
    }
    map.find_mut(branch_ids[3]).unwrap().note = Some("第三条分支备注".into());
    let last = map.find(branch_ids[9]).unwrap().children.last().unwrap().id;
    let total = map.visible_nodes();
    assert_eq!(total, 1011);
    let mut app = test_app();
    app.prefs.show_outline = true;
    app.map = map;
    app.time_baseline = app.map.clone();
    app.map_rev += 1;
    app.undo.clear();
    app.redo.clear();
    app.dirty = false;
    app.select_only(1);

    // 进入独占大纲编辑模式：行缓存基于完整地图，每帧只渲染视口内行。
    app.set_outline_mode(true, &ctx);
    assert!(app.outline_mode);
    assert!(frame_editor(&mut app) > 0);
    let rendered_first = crate::ui::take_outline_editor_rendered_rows();
    assert!(
        rendered_first > 0 && rendered_first <= 80,
        "1011 节点独占大纲每帧只应渲染一屏可见行，实际 {rendered_first}"
    );
    assert!(rendered_first < total / 10);
    let rows_ptr_first = rows_ptr(&app);
    let rows_hold_first = app.outline_cache.as_ref().unwrap().rows.clone();
    let oc = app.outline_cache.as_ref().unwrap();
    assert_eq!(
        (
            oc.map_rev,
            oc.root_id,
            oc.focus_root,
            oc.path_only,
            oc.rows.len()
        ),
        (app.map_rev, 1, None, None, total)
    );
    assert_eq!(outline_cache_rows(&app), outline_expected(&app.map));

    // 地图未变：复用同一行缓存；仍只渲染视口行。
    assert!(frame_editor(&mut app) > 0);
    let rendered_again = crate::ui::take_outline_editor_rendered_rows();
    assert!(rendered_again > 0 && rendered_again <= 80);
    assert_eq!(
        rows_ptr(&app),
        rows_ptr_first,
        "地图未变时独占大纲应复用行缓存"
    );

    // 视口外最后一行行内编辑：显式滚动到该行并渲染/聚焦（虚拟滚动不能漏掉编辑行）。
    app.select_only(last);
    app.outline_begin_edit(last, &ctx);
    assert_eq!(app.editing.as_ref().map(|e| e.id), Some(last));
    assert_eq!(app.outline_pending_focus, Some(last));
    assert!(frame_editor(&mut app) > 0);
    let rendered_edit = crate::ui::take_outline_editor_rendered_rows();
    assert!(
        rendered_edit > 0 && rendered_edit <= 80,
        "编辑底部行时仍应只渲染可见行，实际 {rendered_edit}"
    );
    assert!(
        app.outline_pending_focus.is_none(),
        "底部编辑行应被虚拟滚动渲染并请求焦点"
    );
    assert!(
        !app.editing.as_ref().unwrap().just_opened,
        "编辑行渲染后应完成首次聚焦"
    );
    assert_eq!(app.editing.as_ref().unwrap().id, last);
    assert_eq!(app.editing.as_ref().unwrap().buf, "节点 9-99");
    assert_eq!(rows_ptr(&app), rows_ptr_first, "进入行内编辑不改地图行缓存");

    // 提交行内改名：map_rev 变化后行缓存重建，新标签可见。
    app.editing.as_mut().unwrap().buf = "底部改名".into();
    app.commit_edit(&ctx);
    assert!(app.editing.is_none());
    assert_eq!(app.map.find(last).unwrap().text, "底部改名");
    assert!(frame_editor(&mut app) > 0);
    let rendered_after_edit = crate::ui::take_outline_editor_rendered_rows();
    assert!(rendered_after_edit > 0 && rendered_after_edit <= 80);
    assert_ne!(
        rows_ptr(&app),
        std::sync::Arc::as_ptr(&rows_hold_first) as usize,
        "提交编辑后地图版本变化应重建行缓存"
    );
    assert_eq!(outline_cache_rows(&app), outline_expected(&app.map));
    assert!(outline_cache_rows(&app).iter().any(|r| r.4 == "底部改名"));
    let rows_ptr_after_edit = rows_ptr(&app);
    let rows_hold_after_edit = app.outline_cache.as_ref().unwrap().rows.clone();

    // T47 只读：禁止大纲改名/批量备注，渲染仍虚拟化且行缓存不被重建。
    app.prefs.read_only = true;
    app.outline_batch_note_open = true;
    app.outline_batch_note = "只读仍可查看".into();
    let rev_before_ro = app.map_rev;
    app.select_only(branch_ids[0]);
    app.outline_begin_edit(branch_ids[0], &ctx);
    assert!(app.editing.is_none(), "只读模式禁止大纲行内改名");
    assert!(frame_editor(&mut app) > 0);
    let rendered_ro = crate::ui::take_outline_editor_rendered_rows();
    assert!(rendered_ro > 0 && rendered_ro <= 80);
    assert!(!app.apply_batch_note_selected(&ctx), "只读模式禁止批量备注");
    assert_eq!(app.map_rev, rev_before_ro);
    assert_eq!(rows_ptr(&app), rows_ptr_after_edit);
    app.prefs.read_only = false;

    // T49 批量备注：多选后应用一次撤销，批量备注区与备注预览正常渲染；map_rev 变化重建行缓存。
    app.select_only(branch_ids[1]);
    app.toggle_select_node(branch_ids[2]);
    app.outline_batch_note = "批量备注内容".into();
    assert!(frame_editor(&mut app) > 0);
    assert!(crate::ui::take_outline_editor_rendered_rows() <= 80);
    assert!(app.apply_batch_note_selected(&ctx));
    assert_eq!(
        app.map.find(branch_ids[1]).unwrap().note.as_deref(),
        Some("批量备注内容")
    );
    assert_eq!(
        app.map.find(branch_ids[2]).unwrap().note.as_deref(),
        Some("批量备注内容")
    );
    app.outline_batch_note_open = false;
    assert!(frame_editor(&mut app) > 0);
    let rendered_batch = crate::ui::take_outline_editor_rendered_rows();
    assert!(rendered_batch > 0 && rendered_batch <= 80);
    assert_eq!(outline_cache_rows(&app), outline_expected(&app.map));
    let rows_ptr_after_batch = rows_ptr(&app);
    assert_ne!(
        rows_ptr_after_batch,
        std::sync::Arc::as_ptr(&rows_hold_after_edit) as usize
    );

    // 独占编辑模式中进入专注：编辑列表仍展示完整地图（与 outline_visible_ids 一致），
    // 不把投影缓存当作编辑列表；退出模式后侧栏才切到投影并单独重建缓存。
    app.select_only(branch_ids[0]);
    app.enter_focus(&ctx);
    assert_eq!(app.focus_root, Some(branch_ids[0]));
    assert!(frame_editor(&mut app) > 0);
    let rendered_focus_editor = crate::ui::take_outline_editor_rendered_rows();
    assert!(rendered_focus_editor > 0 && rendered_focus_editor <= 80);
    let oc = app.outline_cache.as_ref().unwrap();
    assert_eq!(
        (oc.root_id, oc.focus_root, oc.path_only, oc.rows.len()),
        (1, None, None, total),
        "独占编辑列表缓存应保持完整地图行集"
    );
    assert_eq!(outline_cache_rows(&app), outline_expected(&app.map));

    app.set_outline_mode(false, &ctx);
    assert!(!app.outline_mode);
    app.fit_pending = false;
    app.layout_cache.reset_measure_stats();
    assert!(frame_sidebar(&mut app) > 0);
    let rendered_sidebar_focus = crate::ui::take_outline_rendered_rows();
    assert!(
        rendered_sidebar_focus > 0 && rendered_sidebar_focus <= 80,
        "专注投影下侧栏大纲仍应虚拟化，实际 {rendered_sidebar_focus}"
    );
    let oc = app.outline_cache.as_ref().unwrap();
    assert_eq!(
        (oc.root_id, oc.focus_root, oc.path_only, oc.rows.len()),
        (branch_ids[0], Some(branch_ids[0]), None, 101),
        "侧栏大纲应切到专注投影并只缓存投影可见行"
    );
    assert_eq!(
        outline_cache_rows(&app),
        outline_expected(app.display_map())
    );
    assert_eq!(app.layout.boxes.len(), 101);
    let (hits, misses) = app.layout_cache.measure_stats();
    assert_eq!(hits + misses, 101, "专注投影只布局/测量投影内 101 个节点");
    assert_eq!(
        app.minimap_cache.as_ref().unwrap().cached_projection(),
        (Some(branch_ids[0]), None)
    );
    assert_eq!(app.minimap_cache.as_ref().unwrap().cached_versions().3, 101);

    // 退出专注：侧栏大纲/布局/缩略图恢复完整地图并复用尺寸缓存。
    app.exit_focus(&ctx);
    assert!(app.focus_root.is_none());
    app.fit_pending = false;
    app.layout_cache.reset_measure_stats();
    assert!(frame_sidebar(&mut app) > 0);
    let rendered_sidebar_full = crate::ui::take_outline_rendered_rows();
    assert!(rendered_sidebar_full > 0 && rendered_sidebar_full <= 80);
    let oc = app.outline_cache.as_ref().unwrap();
    assert_eq!(
        (oc.root_id, oc.focus_root, oc.path_only, oc.rows.len()),
        (1, None, None, total)
    );
    assert_eq!(outline_cache_rows(&app), outline_expected(&app.map));
    assert_eq!(app.layout.boxes.len(), total);
    let (hits, misses) = app.layout_cache.measure_stats();
    assert_eq!(hits + misses, total as u64);
    assert_eq!(
        app.minimap_cache.as_ref().unwrap().cached_projection(),
        (None, None)
    );
    assert_eq!(
        app.minimap_cache.as_ref().unwrap().cached_versions().3,
        total
    );
}

/// T69 + T27/T28/T71：富文本标题/表格与备注面板保存变更后，布局/大纲/缩略图缓存及时失效
/// 并重建；纯备注草稿不影响节点布局与导出；导出与命中一致；字体版本变化触发全量重测；
/// 富文本/备注测量不会污染普通节点的文字尺寸缓存。
#[test]
fn t69_标题表格与备注面板变更后缓存失效且笔记草稿不乱缓存() {
    use eframe::egui::{self, pos2, vec2};

    let ctx = Context::default();
    crate::text::install_fonts(&ctx);
    let input = || egui::RawInput {
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 820.0))),
        ..Default::default()
    };
    let frame = |app: &mut FreemindApp| -> usize {
        let _ = crate::ui::take_outline_rendered_rows();
        ctx.run(input(), |ctx| {
            app.refresh_view_projection();
            app.outline_panel(ctx);
            egui::CentralPanel::default().show(ctx, |ui| app.canvas_ui(ui, ctx));
        })
        .shapes
        .len()
    };
    let expected_layout = |app: &FreemindApp| -> crate::layout::Layout {
        let style = &app.style;
        crate::layout::layout(&app.map, style, |n, font| {
            let wrap_w = style.node_wrap_width(n);
            if n.rich_html.is_some() {
                let m = crate::rich::measure_node(&ctx, n, font, wrap_w, None);
                if m.y > 0.0 {
                    m
                } else {
                    crate::text::measure_node_text(&ctx, n, font, wrap_w)
                }
            } else {
                crate::text::measure_node_text(&ctx, n, font, wrap_w)
            }
        })
    };
    let check_layout = |app: &FreemindApp, label: &str| {
        let expected = expected_layout(app);
        assert_eq!(
            expected.boxes.len(),
            app.layout.boxes.len(),
            "{label}: 布局节点数不同"
        );
        for (id, eb) in &expected.boxes {
            let gb = app
                .layout
                .boxes
                .get(id)
                .unwrap_or_else(|| panic!("{label}: 缺少节点 {id}"));
            assert_eq!(eb.rect, gb.rect, "{label}: 节点 {id} 矩形不同");
            assert_eq!(eb.depth, gb.depth, "{label}: 节点 {id} depth 不同");
            assert_eq!(eb.side, gb.side, "{label}: 节点 {id} side 不同");
            assert_eq!(
                eb.hidden_children, gb.hidden_children,
                "{label}: 节点 {id} hidden_children 不同"
            );
            assert_eq!(eb.branch, gb.branch, "{label}: 节点 {id} branch 不同");
            assert_eq!(
                eb.subtree_bounds, gb.subtree_bounds,
                "{label}: 节点 {id} subtree_bounds 不同"
            );
        }
        assert_eq!(expected.bounds, app.layout.bounds, "{label}: bounds 不同");
    };

    let mut app = test_app();
    app.prefs.show_outline = true;
    app.view = View {
        pan: vec2(80.0, 60.0),
        zoom: 1.0,
    };
    let root = app.map.root.id;
    let a = app.map.add_child(root, "普通节点", None).unwrap();
    app.time_baseline = app.map.clone();
    app.map_rev += 1;
    app.undo.clear();
    app.redo.clear();
    app.dirty = false;
    app.select_only(a);
    assert!(frame(&mut app) > 0);
    assert_eq!(outline_cache_rows(&app), outline_expected(&app.map));
    let svg_before = app
        .export_dialog_bytes(&ExportDialogState::new(ExportKind::Svg), None)
        .unwrap();
    // 保留旧缓存克隆，避免旧 Arc/形状缓冲区释放后新分配复用同一地址导致断言偶发。
    let base_rows_held = app.outline_cache.as_ref().unwrap().rows.clone();
    let base_mini_held = app.minimap_cache.as_ref().unwrap().clone();
    let rows_ptr_base = std::sync::Arc::as_ptr(&base_rows_held) as usize;
    let mini_ptr_base = base_mini_held.shape_ptr();

    // T27：富文本标题/表格编辑（局部字体族）→ map_rev 增加，重测该富文本节点并与旧全量布局一致。
    let title_html = r##"<html><body><p><font face="SimSun">宋体标题</font> <b>粗体</b></p><table border="1"><tr><th>列一</th><th>列二</th></tr><tr><td>表格甲</td><td>表格乙</td></tr></table></body></html>"##;
    let rev_before_title = app.map_rev;
    app.apply_rich_edit(a, title_html, &ctx);
    assert!(app.map.find(a).unwrap().rich_html.is_some());
    assert!(app.map_rev > rev_before_title, "标题编辑应更新地图版本");
    let rev_title = app.map_rev;
    app.layout_cache.reset_measure_stats();
    assert!(frame(&mut app) > 0);
    let (hits, misses) = app.layout_cache.measure_stats();
    assert!(
        misses >= 1,
        "标题/表格尺寸变化应重测富文本节点（hits={hits}, misses={misses}）"
    );
    check_layout(&app, "标题表格编辑后");
    assert_eq!(outline_cache_rows(&app), outline_expected(&app.map));
    assert_eq!(app.outline_cache.as_ref().unwrap().map_rev, rev_title);
    assert_ne!(
        std::sync::Arc::as_ptr(&app.outline_cache.as_ref().unwrap().rows) as usize,
        rows_ptr_base,
        "标题编辑后大纲行缓存应重建"
    );
    let mini_title = app.minimap_cache.as_ref().expect("缩略图缓存应存在");
    assert_eq!(
        mini_title.cached_versions(),
        (app.layout_rev, app.map_rev, root, app.map.visible_nodes())
    );
    assert_ne!(
        mini_title.shape_ptr(),
        mini_ptr_base,
        "布局变化后缩略图应重建"
    );
    let svg_title = app
        .export_dialog_bytes(&ExportDialogState::new(ExportKind::Svg), None)
        .unwrap();
    assert_ne!(svg_title, svg_before, "标题/表格变更应反映到 SVG 导出");

    // 无变更帧：布局全命中、大纲复用、缩略图复用、导出稳定。
    let title_rows_held = app.outline_cache.as_ref().unwrap().rows.clone();
    let title_mini_held = app.minimap_cache.as_ref().unwrap().clone();
    let rows_ptr_title = std::sync::Arc::as_ptr(&title_rows_held) as usize;
    let mini_ptr_title = title_mini_held.shape_ptr();
    app.layout_cache.reset_measure_stats();
    assert!(frame(&mut app) > 0);
    assert_eq!(app.layout_cache.measure_stats(), (0, 0));
    assert_eq!(
        std::sync::Arc::as_ptr(&app.outline_cache.as_ref().unwrap().rows) as usize,
        rows_ptr_title
    );
    assert_eq!(
        app.minimap_cache.as_ref().unwrap().shape_ptr(),
        mini_ptr_title
    );
    assert_eq!(
        app.export_dialog_bytes(&ExportDialogState::new(ExportKind::Svg), None)
            .unwrap(),
        svg_title
    );

    // T28：备注面板未保存草稿只属于面板状态，不改地图/地图版本/节点布局/大纲/缩略图/导出。
    assert!(app.set_note_panel_draft(a, "<p>未保存<b>备注草稿</b></p>"));
    assert!(app.note_panel.has_dirty_for(&app.map));
    assert_eq!(app.map_rev, rev_title);
    app.layout_cache.reset_measure_stats();
    assert!(frame(&mut app) > 0);
    assert_eq!(
        app.layout_cache.measure_stats(),
        (0, 0),
        "纯备注草稿不应触发布局重测"
    );
    assert_eq!(
        std::sync::Arc::as_ptr(&app.outline_cache.as_ref().unwrap().rows) as usize,
        rows_ptr_title
    );
    assert_eq!(
        app.minimap_cache.as_ref().unwrap().shape_ptr(),
        mini_ptr_title
    );
    assert_eq!(
        app.export_dialog_bytes(&ExportDialogState::new(ExportKind::Svg), None)
            .unwrap(),
        svg_title
    );

    // T28：保存备注（新增备注/徽标占位）→ map_rev 增加，重测该节点、重建大纲/缩略图、导出更新。
    assert!(app.apply_note_panel_edit(a, "<p>正式备注 <i>内容</i></p>", &ctx));
    assert!(app.map.find(a).unwrap().note.is_some());
    assert!(app.map_rev > rev_title, "保存备注应更新地图版本");
    let rev_note = app.map_rev;
    app.layout_cache.reset_measure_stats();
    assert!(frame(&mut app) > 0);
    let (hits, misses) = app.layout_cache.measure_stats();
    assert!(
        misses >= 1,
        "备注占位/内容变化应使该节点重测（hits={hits}, misses={misses}）"
    );
    check_layout(&app, "备注保存后");
    assert_eq!(outline_cache_rows(&app), outline_expected(&app.map));
    assert_eq!(app.outline_cache.as_ref().unwrap().map_rev, rev_note);
    assert_ne!(
        std::sync::Arc::as_ptr(&app.outline_cache.as_ref().unwrap().rows) as usize,
        rows_ptr_title
    );
    let mini_note = app.minimap_cache.as_ref().unwrap();
    assert_eq!(
        mini_note.cached_versions(),
        (app.layout_rev, app.map_rev, root, app.map.visible_nodes())
    );
    assert_ne!(mini_note.shape_ptr(), mini_ptr_title);
    let svg_note = app
        .export_dialog_bytes(&ExportDialogState::new(ExportKind::Svg), None)
        .unwrap();
    assert_ne!(svg_note, svg_title, "备注变更应反映到导出");

    // T27：再次大改表格（标题尺寸/行列变化）→ 不命中旧富文本尺寸缓存，均匀重建并一致。
    let table2 = r##"<html><body><table><tr><td>更宽表格列一</td><td>更宽表格列二</td><td>表三</td></tr><tr><td>数据一</td><td>数据二</td><td>数据三</td></tr><tr><td>数据四</td><td>数据五</td><td>数据六</td></tr></table></body></html>"##;
    app.apply_rich_edit(a, table2, &ctx);
    assert!(app.map_rev > rev_note);
    app.layout_cache.reset_measure_stats();
    assert!(frame(&mut app) > 0);
    let (hits, misses) = app.layout_cache.measure_stats();
    assert!(
        misses >= 1,
        "表格再编辑应重测（hits={hits}, misses={misses}）"
    );
    check_layout(&app, "表格再编辑后");
    assert_eq!(outline_cache_rows(&app), outline_expected(&app.map));
    assert_eq!(
        app.minimap_cache.as_ref().unwrap().cached_versions(),
        (app.layout_rev, app.map_rev, root, app.map.visible_nodes())
    );

    // T71：字体版本变化（清空文字测量缓存/重装字体）→ 即使地图未变也重排并重测全部节点。
    let visible = app.map.visible_nodes();
    let font_mini_held = app.minimap_cache.as_ref().unwrap().clone();
    let mini_ptr_before_font = font_mini_held.shape_ptr();
    crate::text::clear_measure_cache(&ctx);
    app.layout_cache.reset_measure_stats();
    assert!(frame(&mut app) > 0);
    assert_eq!(
        app.layout_cache.measure_stats(),
        (0, visible as u64),
        "字体回退/定义版本变化应重测全部可见节点"
    );
    check_layout(&app, "字体版本变化后");
    assert_ne!(
        app.minimap_cache.as_ref().unwrap().shape_ptr(),
        mini_ptr_before_font,
        "字体版本变化应重建缩略图缓存"
    );
    // 再次强制走布局（内容仍相同）：新字体版本下的尺寸缓存应全部命中。
    app.layout_rev = app.layout_rev.wrapping_sub(1);
    app.layout_cache.reset_measure_stats();
    assert!(frame(&mut app) > 0);
    assert_eq!(app.layout_cache.measure_stats(), (visible as u64, 0));

    // T27/T28/T71：富文本/备注/局部字体族测量不得写入普通节点的文字尺寸缓存。
    crate::text::clear_measure_cache(&ctx);
    let before = crate::text::measure_cache_entry_count(&ctx);
    let plain = app.map.find(root).unwrap();
    let _ = crate::text::measure_node_text(&ctx, plain, 16.0, Some(120.0));
    let _ = crate::text::measure_node_text(&ctx, plain, 16.0, Some(121.0));
    assert_eq!(
        crate::text::measure_cache_entry_count(&ctx),
        before + 2,
        "不同折行宽度不得复用普通节点旧文字缓存"
    );
    let rich_node = app.map.find(a).unwrap();
    let _ = crate::rich::measure_node(&ctx, rich_node, 16.0, Some(120.0), None);
    assert_eq!(
        crate::text::measure_cache_entry_count(&ctx),
        before + 2,
        "富文本/表格/备注测量不得命中或写入普通节点旧缓存"
    );
}

fn t69_test_ctx() -> Context {
    let ctx = Context::default();
    crate::text::install_fonts(&ctx);
    ctx
}

fn t69_test_frame_full(ctx: &Context, app: &mut FreemindApp) -> eframe::egui::FullOutput {
    let input = eframe::egui::RawInput {
        screen_rect: Some(Rect::from_min_size(
            eframe::egui::pos2(0.0, 0.0),
            eframe::egui::vec2(1280.0, 820.0),
        )),
        ..Default::default()
    };
    let _ = crate::ui::take_outline_rendered_rows();
    ctx.run(input, |ctx| {
        app.refresh_view_projection();
        app.outline_panel(ctx);
        eframe::egui::CentralPanel::default().show(ctx, |ui| app.canvas_ui(ui, ctx));
    })
}

fn t69_test_frame(ctx: &Context, app: &mut FreemindApp) -> usize {
    t69_test_frame_full(ctx, app).shapes.len()
}

fn t69_test_expected_layout(ctx: &Context, app: &FreemindApp) -> Layout {
    let style = &app.style;
    crate::layout::layout(&app.map, style, |n, font| {
        let wrap_w = style.node_wrap_width(n);
        if n.rich_html.is_some() {
            let m = crate::rich::measure_node(ctx, n, font, wrap_w, None);
            if m.y > 0.0 {
                m
            } else {
                crate::text::measure_node_text(ctx, n, font, wrap_w)
            }
        } else {
            crate::text::measure_node_text(ctx, n, font, wrap_w)
        }
    })
}

fn t69_test_check_layout(ctx: &Context, app: &FreemindApp, label: &str) {
    let expected = t69_test_expected_layout(ctx, app);
    assert_eq!(
        expected.boxes.len(),
        app.layout.boxes.len(),
        "{label}: 布局节点数不同"
    );
    for (id, eb) in &expected.boxes {
        let gb = app
            .layout
            .boxes
            .get(id)
            .unwrap_or_else(|| panic!("{label}: 缺少节点 {id}"));
        assert_eq!(eb.rect, gb.rect, "{label}: 节点 {id} 矩形不同");
        assert_eq!(eb.depth, gb.depth, "{label}: 节点 {id} depth 不同");
        assert_eq!(eb.side, gb.side, "{label}: 节点 {id} side 不同");
        assert_eq!(
            eb.hidden_children, gb.hidden_children,
            "{label}: 节点 {id} hidden_children 不同"
        );
        assert_eq!(eb.branch, gb.branch, "{label}: 节点 {id} branch 不同");
        assert_eq!(
            eb.subtree_bounds, gb.subtree_bounds,
            "{label}: 节点 {id} subtree_bounds 不同"
        );
    }
    assert_eq!(expected.bounds, app.layout.bounds, "{label}: bounds 不同");
}

/// T69 + T33/T34/T37：格式刷（几何/纯外观）、导图主题/自定义调色板、自定义图标导入与
/// 缺失→出现时，布局/大纲/缩略图缓存与导出/绘制必须一致，且纯配色/外观/纹理变化不重排尺寸。
#[test]
fn t69_格式刷主题与自定义图标变更后缓存与导出一致() {
    let ctx = t69_test_ctx();
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join(format!("t69-icons-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let dir = base.join("map");
    std::fs::create_dir_all(&dir).unwrap();
    let src_png = base.join("badge.png");
    std::fs::write(&src_png, t37_png_fixture([10, 20, 30], 8)).unwrap();

    let mut app = test_app();
    app.prefs.show_outline = true;
    app.file_path = Some(dir.join("map.mm"));
    let root = app.map.root.id;
    let source = app.map.add_child(root, "格式源", None).unwrap();
    let target = app.map.add_child(root, "目标", None).unwrap();
    let target2 = app.map.add_child(root, "目标二", None).unwrap();
    let paint_source = app.map.add_child(root, "纯色源", None).unwrap();
    let paint_target = app.map.add_child(root, "纯色目标", None).unwrap();
    let icon_node = app.map.add_child(root, "图标节点", None).unwrap();
    let missing_node = app.map.add_child(root, "缺失图标节点", None).unwrap();
    styled_style_node(&mut app, source);
    {
        let n = app.map.find_mut(paint_source).unwrap();
        n.style = Some("bubble".into());
        n.background = Some("#eef2ff".into());
        n.border_color = Some("#123456".into());
        n.border_width = Some(3.0);
        n.border_dash = Some("DASHES".into());
        n.cloud = Some("#60a5fa".into());
        n.cloud_shape = Some("STAR".into());
    }
    app.time_baseline = app.map.clone();
    app.map_rev += 1;
    app.undo.clear();
    app.redo.clear();
    app.dirty = false;
    app.select_only(target);
    assert!(t69_test_frame(&ctx, &mut app) > 0);
    t69_test_check_layout(&ctx, &app, "初始");
    let visible = app.map.visible_nodes() as u64;
    let base_rows = app.outline_cache.as_ref().unwrap().rows.clone();
    let base_mini = app.minimap_cache.as_ref().unwrap().clone();
    let svg_base = app
        .export_dialog_bytes(&ExportDialogState::new(ExportKind::Svg), None)
        .unwrap();
    let target_rect_base = app.layout.boxes[&target].rect;

    // T33 几何字段（内边距/最大宽度/折行/字体）：仅目标两节点重测，几何与旧布局一致。
    assert!(app.copy_node_style(source, &ctx));
    app.select_only(target);
    app.toggle_select_node(target2);
    let rev = app.map_rev;
    assert_eq!(app.apply_style_to_selected(&ctx, false), 2);
    assert!(app.map_rev > rev);
    app.layout_cache.reset_measure_stats();
    assert!(t69_test_frame(&ctx, &mut app) > 0);
    let (hits, misses) = app.layout_cache.measure_stats();
    assert_eq!(misses, 2, "仅目标两节点因尺寸字段变化重测（hits={hits}）");
    t69_test_check_layout(&ctx, &app, "几何格式刷");
    assert_ne!(
        app.layout.boxes[&target].rect, target_rect_base,
        "格式刷应改变目标几何"
    );
    assert_eq!(app.outline_cache.as_ref().unwrap().map_rev, app.map_rev);
    assert_eq!(outline_cache_rows(&app), outline_expected(&app.map));
    assert_ne!(
        std::sync::Arc::as_ptr(&app.outline_cache.as_ref().unwrap().rows),
        std::sync::Arc::as_ptr(&base_rows)
    );
    assert_ne!(
        app.minimap_cache.as_ref().unwrap().shape_ptr(),
        base_mini.shape_ptr()
    );
    let svg_brush = app
        .export_dialog_bytes(&ExportDialogState::new(ExportKind::Svg), None)
        .unwrap();
    assert_ne!(svg_brush, svg_base);

    // 纯外观格式刷（仅形状/颜色/边框/云框）：地图版本增加但全部尺寸缓存命中、几何不变。
    app.clear_style_brush(&ctx);
    assert!(app.copy_node_style(paint_source, &ctx));
    app.select_only(paint_target);
    let paint_rect_base = app.layout.boxes[&paint_target].rect;
    assert_eq!(app.apply_style_to_selected(&ctx, false), 1);
    app.layout_cache.reset_measure_stats();
    assert!(t69_test_frame(&ctx, &mut app) > 0);
    assert_eq!(
        app.layout_cache.measure_stats(),
        (visible, 0),
        "纯外观变化应复用全部尺寸缓存"
    );
    t69_test_check_layout(&ctx, &app, "纯外观格式刷");
    assert_eq!(app.layout.boxes[&paint_target].rect, paint_rect_base);
    let svg_paint = app
        .export_dialog_bytes(&ExportDialogState::new(ExportKind::Svg), None)
        .unwrap();
    assert_ne!(svg_paint, svg_brush);

    // T34 导图主题/自定义调色板：只影响配色；布局尺寸缓存不重排，大纲复用，缩略图重建，导出更新。
    let rows_theme = app.outline_cache.as_ref().unwrap().rows.clone();
    let mini_theme = app.minimap_cache.as_ref().unwrap().shape_ptr();
    app.set_map_theme(&ctx, crate::theme::MapTheme::Business);
    app.layout_cache.reset_measure_stats();
    assert!(t69_test_frame(&ctx, &mut app) > 0);
    assert_eq!(app.layout_cache.measure_stats(), (0, 0));
    t69_test_check_layout(&ctx, &app, "商务主题");
    assert_eq!(
        std::sync::Arc::as_ptr(&app.outline_cache.as_ref().unwrap().rows),
        std::sync::Arc::as_ptr(&rows_theme),
        "导图主题变化不应重建大纲行缓存"
    );
    assert_ne!(
        app.minimap_cache.as_ref().unwrap().shape_ptr(),
        mini_theme,
        "调色板变化应重建缩略图"
    );
    let svg_business = app
        .export_dialog_bytes(&ExportDialogState::new(ExportKind::Svg), None)
        .unwrap();
    assert_ne!(svg_business, svg_paint);
    let mini_business = app.minimap_cache.as_ref().unwrap().shape_ptr();
    app.set_custom_map_colors(
        &ctx,
        eframe::egui::Color32::from_rgb(0x10, 0x20, 0x30),
        eframe::egui::Color32::from_rgb(0x40, 0x50, 0x60),
        eframe::egui::Color32::from_rgb(0xFF, 0x88, 0x00),
    );
    app.layout_cache.reset_measure_stats();
    assert!(t69_test_frame(&ctx, &mut app) > 0);
    assert_eq!(app.layout_cache.measure_stats(), (0, 0));
    t69_test_check_layout(&ctx, &app, "自定义主题");
    assert_ne!(
        app.minimap_cache.as_ref().unwrap().shape_ptr(),
        mini_business
    );
    assert_eq!(
        std::sync::Arc::as_ptr(&app.outline_cache.as_ref().unwrap().rows),
        std::sync::Arc::as_ptr(&rows_theme)
    );
    let svg_custom = app
        .export_dialog_bytes(&ExportDialogState::new(ExportKind::Svg), None)
        .unwrap();
    assert_ne!(svg_custom, svg_business);
    // 界面深浅独立于导图配色：缩略图/布局缓存不变。
    let mini_custom = app.minimap_cache.as_ref().unwrap().shape_ptr();
    app.prefs.theme = crate::theme::ThemeMode::Dark;
    app.layout_cache.reset_measure_stats();
    assert!(t69_test_frame(&ctx, &mut app) > 0);
    assert_eq!(app.layout_cache.measure_stats(), (0, 0));
    assert_eq!(app.minimap_cache.as_ref().unwrap().shape_ptr(), mini_custom);
    app.prefs.theme = crate::theme::ThemeMode::Light;

    // T37 自定义图标导入：图标数 0→1 改变节点尺寸并触发重测；缺失图标回退通用图形。
    let rows_before_icon = app.outline_cache.as_ref().unwrap().rows.clone();
    let mini_before_icon = app.minimap_cache.as_ref().unwrap().clone();
    let svg_before_icon = app
        .export_dialog_bytes(
            &ExportDialogState::new(ExportKind::Svg),
            Some(dir.as_path()),
        )
        .unwrap();
    let rect_icon_before = app.layout.boxes[&icon_node].rect;
    app.select_only(icon_node);
    let code = app
        .import_custom_icon_file(&src_png, &ctx)
        .expect("导入自定义图标应成功");
    assert!(code.starts_with("user:"));
    assert_eq!(app.map.find(icon_node).unwrap().icons, vec![code.clone()]);
    app.map.find_mut(missing_node).unwrap().icons = vec!["user:missing.png".into()];
    app.map_rev += 1;
    app.layout_cache.reset_measure_stats();
    let out_missing = t69_test_frame_full(&ctx, &mut app);
    let (hits, misses) = app.layout_cache.measure_stats();
    assert!(
        misses >= 1,
        "两个节点图标数 0→1 应重测（hits={hits}, misses={misses}）"
    );
    t69_test_check_layout(&ctx, &app, "导入图标后");
    assert_ne!(
        app.layout.boxes[&icon_node].rect, rect_icon_before,
        "新增图标应加宽节点"
    );
    assert_eq!(outline_cache_rows(&app), outline_expected(&app.map));
    assert_ne!(
        std::sync::Arc::as_ptr(&app.outline_cache.as_ref().unwrap().rows),
        std::sync::Arc::as_ptr(&rows_before_icon)
    );
    assert_ne!(
        app.minimap_cache.as_ref().unwrap().shape_ptr(),
        mini_before_icon.shape_ptr()
    );
    let svg_icon_missing = app
        .export_dialog_bytes(
            &ExportDialogState::new(ExportKind::Svg),
            Some(dir.as_path()),
        )
        .unwrap();
    assert_ne!(svg_icon_missing, svg_before_icon);
    let mesh_count = |out: &eframe::egui::FullOutput| {
        out.shapes
            .iter()
            .filter(|cs| matches!(cs.shape, eframe::egui::Shape::Mesh(_)))
            .count()
    };
    let meshes_missing = mesh_count(&out_missing);

    // 缺失图标文件稍后出现（地图/节点/图标代码均不变）：不重排布局、不重建大纲/缩略图，
    // 但下一帧画布直接读取新纹理、导出读取新文件，不能命中旧缺失回退。
    let rows_icon = app.outline_cache.as_ref().unwrap().rows.clone();
    let mini_icon = app.minimap_cache.as_ref().unwrap().shape_ptr();
    let rect_icon = app.layout.boxes[&icon_node].rect;
    let rect_missing = app.layout.boxes[&missing_node].rect;
    let rev = app.map_rev;
    std::fs::write(
        dir.join("icons/missing.png"),
        t37_png_fixture([200, 80, 20], 8),
    )
    .unwrap();
    app.layout_cache.reset_measure_stats();
    let out_present = t69_test_frame_full(&ctx, &mut app);
    assert_eq!(app.layout_cache.measure_stats(), (0, 0));
    t69_test_check_layout(&ctx, &app, "缺失图标出现后");
    assert_eq!(app.map_rev, rev);
    assert_eq!(
        std::sync::Arc::as_ptr(&app.outline_cache.as_ref().unwrap().rows),
        std::sync::Arc::as_ptr(&rows_icon)
    );
    assert_eq!(app.minimap_cache.as_ref().unwrap().shape_ptr(), mini_icon);
    assert_eq!(app.layout.boxes[&icon_node].rect, rect_icon);
    assert_eq!(app.layout.boxes[&missing_node].rect, rect_missing);
    assert!(
        mesh_count(&out_present) > meshes_missing,
        "缺失图标文件出现后下一帧应以位图纹理绘制而非继续旧回退（{meshes_missing} -> {}）",
        mesh_count(&out_present)
    );
    let svg_icon_present = app
        .export_dialog_bytes(
            &ExportDialogState::new(ExportKind::Svg),
            Some(dir.as_path()),
        )
        .unwrap();
    assert_ne!(svg_icon_present, svg_icon_missing);
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// T69 + T38/T39/T42：主链接/多链接、箭头编辑与克隆同步编辑后，布局/大纲/缩略图缓存、
/// 命中测试与导出保持一致；纯链接/箭头变更不串用旧几何尺寸，克隆同步后尺寸按新内容重排。
#[test]
fn t69_链接箭头与克隆同步变更后缓存与导出一致() {
    let ctx = t69_test_ctx();
    let mut app = test_app();
    app.prefs.show_outline = true;
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    let _c = app.map.add_child(root, "C", None).unwrap();
    app.time_baseline = app.map.clone();
    app.map_rev += 1;
    app.undo.clear();
    app.redo.clear();
    app.dirty = false;
    app.select_only(a);
    assert!(t69_test_frame(&ctx, &mut app) > 0);
    t69_test_check_layout(&ctx, &app, "链接初始");
    let visible = app.map.visible_nodes() as u64;
    let svg_base = app
        .export_dialog_bytes(&ExportDialogState::new(ExportKind::Svg), None)
        .unwrap();
    let rect_a = app.layout.boxes[&a].rect;
    // T38 主链接：新增链接徽标占位，尺寸变化仅重测该节点；大纲/缩略图/导出同步。
    assert!(app.add_node_link(a, "https://example.com/a", &ctx));
    app.layout_cache.reset_measure_stats();
    assert!(t69_test_frame(&ctx, &mut app) > 0);
    let (hits, misses) = app.layout_cache.measure_stats();
    assert!(
        misses >= 1,
        "主链接徽标应重测（hits={hits}, misses={misses}）"
    );
    t69_test_check_layout(&ctx, &app, "主链接后");
    assert_ne!(app.layout.boxes[&a].rect, rect_a);
    assert_eq!(outline_cache_rows(&app), outline_expected(&app.map));
    assert_eq!(
        app.minimap_cache.as_ref().unwrap().cached_versions(),
        (app.layout_rev, app.map_rev, root, app.map.visible_nodes())
    );
    let svg_link = app
        .export_dialog_bytes(&ExportDialogState::new(ExportKind::Svg), None)
        .unwrap();
    assert_ne!(svg_link, svg_base);

    // T38 多链接：额外链接不改节点尺寸，重排时全部命中尺寸缓存；导出/大纲仍更新。
    assert!(app.add_internal_link_to_node(a, b, &ctx));
    assert_eq!(app.map.find(a).unwrap().extra_links.len(), 1);
    app.layout_cache.reset_measure_stats();
    assert!(t69_test_frame(&ctx, &mut app) > 0);
    assert_eq!(
        app.layout_cache.measure_stats(),
        (visible, 0),
        "额外链接不改变盒子尺寸，应复用全部尺寸缓存"
    );
    t69_test_check_layout(&ctx, &app, "多链接后");
    assert_eq!(outline_cache_rows(&app), outline_expected(&app.map));
    let svg_extra_link = app
        .export_dialog_bytes(&ExportDialogState::new(ExportKind::Svg), None)
        .unwrap();

    // T39 箭头添加/编辑：箭头几何与颜色在绘制/导出更新；布局尺寸缓存全部命中。
    app.select_only(a);
    app.add_arrowlink(a, b, &ctx);
    app.open_arrow_editor(a, 0, &ctx);
    let mut state = app.arrow_editor.clone().expect("箭头编辑窗口应打开");
    state.start_arrow = "Default".into();
    state.end_arrow = "Default".into();
    state.color = "#ff0000".into();
    state.shape = "flow".into();
    assert!(
        app.apply_arrow_editor_form(&ctx, &state),
        "status={}",
        app.status
    );
    let arrow = app.map.find(a).unwrap().arrowlinks[0].clone();
    assert_eq!(arrow.target, Some(b));
    assert_eq!(arrow.color.as_deref(), Some("#ff0000"));
    app.layout_cache.reset_measure_stats();
    assert!(t69_test_frame(&ctx, &mut app) > 0);
    assert_eq!(
        app.layout_cache.measure_stats(),
        (visible, 0),
        "箭头不改变节点盒子尺寸，应复用全部尺寸缓存"
    );
    t69_test_check_layout(&ctx, &app, "箭头编辑后");
    assert_eq!(outline_cache_rows(&app), outline_expected(&app.map));
    assert_eq!(
        app.minimap_cache.as_ref().unwrap().cached_versions(),
        (app.layout_rev, app.map_rev, root, app.map.visible_nodes())
    );
    let svg_arrow = app
        .export_dialog_bytes(&ExportDialogState::new(ExportKind::Svg), None)
        .unwrap();
    assert_ne!(svg_arrow, svg_extra_link, "新增/编辑箭头应反映到导出");

    // T42 克隆：克隆源节点后在源上提交文字编辑，touch 同步到克隆并触发两节点按新内容重排。
    app.select_only(a);
    app.clone_selected_branch(&ctx);
    let clone = app.selected.expect("克隆后应选中新克隆");
    assert_eq!(app.map.clone_group_count(), 1);
    assert!(t69_test_frame(&ctx, &mut app) > 0);
    t69_test_check_layout(&ctx, &app, "克隆后");
    let clone_rect_before = app.layout.boxes[&clone].rect;
    app.select_only(a);
    app.start_edit(a, false, app.dirty);
    if let Some(ed) = app.editing.as_mut() {
        ed.buf = "克隆同步后的长文字节点内容".into();
    }
    app.commit_edit(&ctx);
    assert!(app.editing.is_none());
    assert_eq!(app.map.find(a).unwrap().text, "克隆同步后的长文字节点内容");
    assert_eq!(
        app.map.find(clone).unwrap().text,
        "克隆同步后的长文字节点内容",
        "touch 应同步克隆内容"
    );
    app.layout_cache.reset_measure_stats();
    assert!(t69_test_frame(&ctx, &mut app) > 0);
    let (hits, misses) = app.layout_cache.measure_stats();
    assert!(
        misses >= 1,
        "源/克隆的新文字尺寸至少测量一次（同键克隆共享测量结果，hits={hits}, misses={misses}）"
    );
    t69_test_check_layout(&ctx, &app, "克隆同步后");
    let size_a = app.layout.boxes[&a].rect.size();
    let size_clone = app.layout.boxes[&clone].rect.size();
    assert!(
        (size_a.x - size_clone.x).abs() < 0.01 && (size_a.y - size_clone.y).abs() < 0.01,
        "同步后的源与克隆尺寸应一致：{size_a:?} vs {size_clone:?}"
    );
    assert_ne!(
        app.layout.boxes[&clone].rect, clone_rect_before,
        "克隆同步后不得复用旧尺寸几何"
    );
    assert_eq!(outline_cache_rows(&app), outline_expected(&app.map));
    assert!(
        outline_cache_rows(&app)
            .iter()
            .filter(|r| r.4 == "克隆同步后的长文字节点内容")
            .count()
            >= 2
    );
    assert_eq!(
        app.minimap_cache.as_ref().unwrap().cached_versions(),
        (app.layout_rev, app.map_rev, root, app.map.visible_nodes())
    );
    let svg_clone = app
        .export_dialog_bytes(&ExportDialogState::new(ExportKind::Svg), None)
        .unwrap();
    assert_ne!(svg_clone, svg_arrow, "克隆同步编辑应反映到导出");
}

/// T61 测试辅助：在“输入框聚焦/未聚焦”上下文中注入一帧事件并调用快捷键处理。
pub(super) fn run_shortcuts_with_input(
    app: &mut FreemindApp,
    ctx: &Context,
    events: Vec<eframe::egui::Event>,
    modifiers: eframe::egui::Modifiers,
    input_focused: bool,
) {
    let raw = eframe::egui::RawInput {
        events,
        modifiers,
        focused: true,
        ..Default::default()
    };
    let input_id = eframe::egui::Id::new("t61-test-input");
    let _ = ctx.run(raw, |ctx| {
        if input_focused {
            ctx.memory_mut(|m| m.request_focus(input_id));
        } else if ctx.memory(|m| m.has_focus(input_id)) {
            ctx.memory_mut(|m| m.surrender_focus(input_id));
        }
        app.handle_shortcuts(ctx);
    });
}

/// T61 测试辅助：渲染一帧命令面板/首选项窗口（无头 egui，状态机冒烟）。
pub(super) fn run_ui_frame(
    ctx: &Context,
    events: Vec<eframe::egui::Event>,
    modifiers: eframe::egui::Modifiers,
    app: &mut FreemindApp,
    mut draw: impl FnMut(&mut FreemindApp, &Context),
) {
    let raw = eframe::egui::RawInput {
        events,
        modifiers,
        focused: true,
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 820.0))),
        ..Default::default()
    };
    let _ = ctx.run(raw, |ctx| draw(app, ctx));
}

#[test]
fn t61_快捷键经命令表分发与自定义覆盖可重置() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    // 默认方案：Enter 添加兄弟（Canvas 上下文）。
    app.select_only(a);
    run_shortcuts(
        &mut app,
        &ctx,
        vec![key_event(eframe::egui::Key::Enter)],
        eframe::egui::Modifiers::default(),
    );
    assert!(
        app.editing.as_ref().map(|e| e.is_new).unwrap_or(false),
        "默认 Enter 应添加兄弟节点"
    );
    app.cancel_edit(&ctx);

    // 覆盖 AddSibling 为 Ctrl+Shift+J：新组合生效，旧 Enter 不再触发。
    app.prefs.key_bindings.insert(
        commands::CommandId::AddSibling,
        commands::Shortcut::parse("Ctrl+Shift+J").unwrap(),
    );
    app.select_only(a);
    run_shortcuts(
        &mut app,
        &ctx,
        vec![key_event(eframe::egui::Key::Enter)],
        eframe::egui::Modifiers::default(),
    );
    assert!(app.editing.is_none(), "覆盖后旧快捷键不应再触发");
    run_shortcuts(
        &mut app,
        &ctx,
        vec![key_event(eframe::egui::Key::J)],
        eframe::egui::Modifiers {
            command: true,
            shift: true,
            ..Default::default()
        },
    );
    assert!(
        app.editing.is_some(),
        "自定义组合 Ctrl+Shift+J 应触发添加兄弟"
    );
    app.cancel_edit(&ctx);

    // 重置（清空覆盖）恢复 FreeMind 兼容方案。
    app.prefs.key_bindings.clear();
    app.select_only(a);
    run_shortcuts(
        &mut app,
        &ctx,
        vec![key_event(eframe::egui::Key::Enter)],
        eframe::egui::Modifiers::default(),
    );
    assert!(app.editing.is_some(), "重置后 Enter 应恢复");
    app.cancel_edit(&ctx);

    // F1（全局）打开帮助；帮助窗口打开时 Ctrl+F 仍可用（既有行为）。
    assert!(!app.show_help);
    run_shortcuts(
        &mut app,
        &ctx,
        vec![key_event(eframe::egui::Key::F1)],
        eframe::egui::Modifiers::default(),
    );
    assert!(app.show_help, "F1 应打开快捷键与操作帮助");
    run_shortcuts(
        &mut app,
        &ctx,
        vec![key_event(eframe::egui::Key::F)],
        eframe::egui::Modifiers {
            command: true,
            ..Default::default()
        },
    );
    assert!(app.search.open, "帮助窗口打开时 Ctrl+F 仍应打开搜索");
    app.close_search();
    app.show_help = false;
}

#[test]
fn t61_冲突绑定不执行且状态栏提示() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    app.select_only(a);
    let count_before = app.map.total_nodes();
    let xml_before = mm::to_xml(&app.map).unwrap();

    // 把“添加兄弟”改到 Ctrl+D（与“快速复制分支”冲突）。
    app.prefs.key_bindings.insert(
        commands::CommandId::AddSibling,
        commands::Shortcut::parse("Ctrl+D").unwrap(),
    );
    assert_eq!(app.prefs.conflicts().len(), 1);
    run_shortcuts(
        &mut app,
        &ctx,
        vec![key_event(eframe::egui::Key::D)],
        eframe::egui::Modifiers {
            command: true,
            ..Default::default()
        },
    );
    assert_eq!(
        mm::to_xml(&app.map).unwrap(),
        xml_before,
        "冲突组合不应执行任何命令"
    );
    assert_eq!(app.map.total_nodes(), count_before);
    assert!(app.editing.is_none());
    assert!(
        app.status.contains("快捷键冲突"),
        "状态栏应提示冲突，实际：{}",
        app.status
    );

    // 清空冲突后 Ctrl+D 恢复快速复制分支。
    app.prefs.key_bindings.clear();
    assert!(app.prefs.conflicts().is_empty());
    run_shortcuts(
        &mut app,
        &ctx,
        vec![key_event(eframe::egui::Key::D)],
        eframe::egui::Modifiers {
            command: true,
            ..Default::default()
        },
    );
    assert!(
        app.map.total_nodes() > count_before,
        "重置冲突后 Ctrl+D 应复制分支"
    );
    assert!(app.map.find(b).is_some());
}

#[test]
fn t61_输入框与画布快捷键上下文分离() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    app.select_only(a);
    let count_before = app.map.total_nodes();
    let ctrl = eframe::egui::Modifiers {
        command: true,
        ..Default::default()
    };
    let ctrl_shift = eframe::egui::Modifiers {
        command: true,
        shift: true,
        ..Default::default()
    };

    // 输入框聚焦：画布命令（Enter/Delete/直接键入）均不触发。
    run_shortcuts_with_input(
        &mut app,
        &ctx,
        vec![key_event(eframe::egui::Key::Enter)],
        eframe::egui::Modifiers::default(),
        true,
    );
    assert!(app.editing.is_none(), "输入框聚焦时 Enter 不应添加兄弟");
    run_shortcuts_with_input(
        &mut app,
        &ctx,
        vec![key_event(eframe::egui::Key::Delete)],
        eframe::egui::Modifiers::default(),
        true,
    );
    assert_eq!(app.map.total_nodes(), count_before);
    run_shortcuts_with_input(
        &mut app,
        &ctx,
        vec![eframe::egui::Event::Text("X".into())],
        eframe::egui::Modifiers::default(),
        true,
    );
    assert!(app.editing.is_none(), "输入框聚焦时直接键入应留给输入框");

    // 全局命令在输入框聚焦时仍可用。
    run_shortcuts_with_input(
        &mut app,
        &ctx,
        vec![key_event(eframe::egui::Key::F)],
        ctrl,
        true,
    );
    assert!(app.search.open, "输入框聚焦时 Ctrl+F 查找应可用");
    app.close_search();
    run_shortcuts_with_input(
        &mut app,
        &ctx,
        vec![key_event(eframe::egui::Key::Comma)],
        ctrl,
        true,
    );
    assert!(app.show_preferences, "输入框聚焦时 Ctrl+, 应打开首选项");
    app.show_preferences = false;
    app.prefs_edit = None;
    run_shortcuts_with_input(
        &mut app,
        &ctx,
        vec![key_event(eframe::egui::Key::P)],
        ctrl_shift,
        true,
    );
    assert!(
        app.palette.is_some(),
        "输入框聚焦时 Ctrl+Shift+P 应打开命令面板"
    );
    app.palette = None;

    // 帮助窗口打开时：全局查找可用，但画布 Enter 不触发。
    app.show_help = true;
    run_shortcuts(&mut app, &ctx, vec![key_event(eframe::egui::Key::F)], ctrl);
    assert!(app.search.open, "帮助窗口打开时全局查找仍可用");
    app.close_search();
    run_shortcuts(
        &mut app,
        &ctx,
        vec![key_event(eframe::egui::Key::Enter)],
        eframe::egui::Modifiers::default(),
    );
    assert!(app.editing.is_none(), "帮助窗口打开时画布 Enter 不应触发");
    app.show_help = false;

    // 释放输入焦点后画布 Enter 恢复。
    run_shortcuts_with_input(
        &mut app,
        &ctx,
        vec![key_event(eframe::egui::Key::Enter)],
        eframe::egui::Modifiers::default(),
        false,
    );
    assert!(app.editing.is_some(), "输入焦点释放后画布快捷键应恢复");
    app.cancel_edit(&ctx);
}

#[test]
fn t61_系统剪切复制事件按上下文处理() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    app.select_only(a);
    let before = mm::to_xml(&app.map).unwrap();

    // 真实窗口后端的 Ctrl+C 转成 Event::Copy：复制选中子树。
    run_shortcuts(
        &mut app,
        &ctx,
        vec![eframe::egui::Event::Copy],
        eframe::egui::Modifiers::default(),
    );
    assert_eq!(app.clipboard.len(), 1, "Copy 事件应填入内部剪贴板");

    // Ctrl+X 转成 Event::Cut：剪切并一次撤销。
    app.select_only(b);
    run_shortcuts(
        &mut app,
        &ctx,
        vec![eframe::egui::Event::Cut],
        eframe::egui::Modifiers::default(),
    );
    assert!(app.map.find(b).is_none(), "Cut 事件应移除选中节点");
    assert_eq!(app.undo.len(), 1);
    app.do_undo(&ctx);
    assert_eq!(mm::to_xml(&app.map).unwrap(), before);

    // Windows 后端把 Shift+Delete 也转成 Cut 事件：保持“删除但保留孩子”。
    let p = app.map.add_child(root, "P", None).unwrap();
    let c1 = app.map.add_child(p, "C1", None).unwrap();
    app.select_only(p);
    run_shortcuts(
        &mut app,
        &ctx,
        vec![eframe::egui::Event::Cut],
        eframe::egui::Modifiers {
            shift: true,
            ..Default::default()
        },
    );
    assert!(app.map.find(p).is_none(), "应删除 P");
    assert_eq!(
        app.map.parent_of(c1),
        Some(root),
        "Shift+Delete 应保留孩子并提升到原父节点"
    );
    app.do_undo(&ctx);
    assert!(app.map.find(p).is_some());
    assert_eq!(app.map.parent_of(c1), Some(p));
}

#[test]
fn t61_偏好配置往返与坏配置回退() {
    let mut prefs = AppPrefs {
        theme: ThemeMode::Dark,
        layout_mode: LayoutMode::LogicRight,
        auto_wrap: true,
        wrap_width: 360.0,
        node_font_size: 16.0,
        ui_font_size: 16.0,
        autosave_interval_secs: 30,
        show_outline: true,
        history_interval_secs: 45,
        history_limit: 8,
        map_theme: MapTheme::Custom,
        custom_map_theme: CustomMapTheme {
            background: "#112233".into(),
            root_fill: "#445566".into(),
            accent: "#778899".into(),
        },
        language: Language::En,
        ..AppPrefs::default()
    };
    prefs.recent_files.push(PathBuf::from("C:/样例/最近.mm"));
    prefs.favorite_files.push(PathBuf::from("C:/样例/收藏.mm"));
    let custom = commands::Shortcut::parse("Ctrl+Shift+J").unwrap();
    prefs
        .key_bindings
        .insert(commands::CommandId::AddSibling, custom);
    let text = prefs.to_text();
    let back = AppPrefs::from_text(&text);
    assert_eq!(back.theme, ThemeMode::Dark);
    assert_eq!(back.layout_mode, LayoutMode::LogicRight);
    assert_eq!(back.wrap_width, 360.0);
    assert_eq!(back.node_font_size, 16.0);
    assert_eq!(back.ui_font_size, 16.0);
    assert_eq!(back.autosave_interval_secs, 30);
    assert_eq!(back.history_interval_secs, 45);
    assert_eq!(back.history_limit, 8);
    assert!(back.show_outline);
    assert_eq!(back.map_theme, MapTheme::Custom);
    assert_eq!(back.custom_map_theme.background, "#112233");
    assert_eq!(back.custom_map_theme.root_fill, "#445566");
    assert_eq!(back.custom_map_theme.accent, "#778899");
    assert_eq!(back.language, Language::En);
    assert_eq!(back.recent_files, prefs.recent_files);
    assert_eq!(back.favorite_files, prefs.favorite_files);
    assert_eq!(
        back.key_bindings.get(&commands::CommandId::AddSibling),
        Some(&custom)
    );
    // 第二次保存保持稳定（不重复字段、不丢有效项）。
    assert_eq!(back.to_text(), text);
    // 布局样式由偏好推导：主节点 +5 / 一级分支 +1.5 / 折行宽度。
    let style = prefs.layout_style();
    assert_eq!(style.root_font, 21.0);
    assert_eq!(style.level1_font, 17.5);
    assert_eq!(style.node_font, 16.0);
    assert_eq!(style.max_text_w, Some(360.0));
    assert_eq!(style.map_theme, MapTheme::Custom);
    assert_eq!(style.custom_map_theme.background, "#112233");
    assert!(matches!(style.mode, LayoutMode::LogicRight));

    // 越界值钳制到允许范围（不视为坏配置）。
    let (clamped, issues) = AppPrefs::from_text_report(
        "node_font_size=100\nui_font_size=1\nwrap_width=9999\nautosave_interval_secs=0\n",
    );
    assert!(issues.is_empty(), "钳制不应报坏配置：{issues:?}");
    assert_eq!(clamped.node_font_size, 28.0);
    assert_eq!(clamped.ui_font_size, 11.0);
    assert_eq!(clamped.wrap_width, 1200.0);
    assert_eq!(clamped.autosave_interval_secs, 5);

    // 坏配置逐项回退默认，有效项保留，并报告问题。
    let (bad, issues) = AppPrefs::from_text_report(
            "theme=neon\nmap_theme=neon\nmap_custom_bg=zzz\nlayout=weird\nauto_wrap=yes\nshow_outline=maybe\n\
             history_interval_secs=abc\nhistory_limit=-3\nnode_font_size=abc\n\
             ui_font_size=NaN\nwrap_width=inf\nautosave_interval_secs=oops\n\
             keybind.file.save=Ctrl+???\nkeybind.no.such=Cmd+S\n\
             keybind.edit.undo=Ctrl+Shift+U\nnot a config line\n",
        );
    assert_eq!(bad.theme, ThemeMode::Light);
    assert_eq!(bad.map_theme, MapTheme::Classic);
    assert_eq!(bad.custom_map_theme.background, "#f5f6f8");
    assert_eq!(bad.layout_mode, LayoutMode::MindMap);
    assert!(bad.auto_wrap, "无效布尔值应保留默认 true");
    assert!(!bad.show_outline);
    assert_eq!(bad.history_interval_secs, 300);
    assert_eq!(bad.history_limit, 30);
    assert_eq!(bad.node_font_size, 13.0);
    assert_eq!(bad.ui_font_size, 14.0);
    assert_eq!(bad.wrap_width, 280.0);
    assert_eq!(bad.autosave_interval_secs, 120);
    assert_eq!(
        bad.key_bindings.get(&commands::CommandId::Undo),
        Some(&commands::Shortcut::parse("Ctrl+Shift+U").unwrap()),
        "有效快捷键覆盖应保留"
    );
    assert!(
        !bad.key_bindings.contains_key(&commands::CommandId::Save),
        "非法快捷键应回退默认"
    );
    assert!(issues.len() >= 10, "应逐项报告坏配置：{issues:?}");
    assert!(issues.iter().any(|i| i.contains("主题")));
    assert!(issues.iter().any(|i| i.contains("无法解析的配置行")));

    // 配置内冲突也报告（不影响其它配置项）。
    let (conf, conf_issues) = AppPrefs::from_text_report("keybind.edit.redo=Ctrl+S\n");
    assert!(
        conf_issues.iter().any(|i| i.contains("快捷键冲突")),
        "冲突应进入问题列表：{conf_issues:?}"
    );
    assert_eq!(conf.conflicts().len(), 1);
    assert_eq!(
        conf.conflicts()[0].commands,
        vec![commands::CommandId::Save, commands::CommandId::Redo]
    );
}

#[test]
fn t62_偏好文件持久化与坏文件回退() {
    let dir = t15_dir("t62-prefs");
    let path = dir.join("prefs.txt");
    let mut prefs = AppPrefs {
        theme: ThemeMode::Dark,
        node_font_size: 15.0,
        ui_font_size: 15.0,
        wrap_width: 320.0,
        autosave_interval_secs: 20,
        // 固定中文偏好，坏配置诊断文案不依赖宿主机语言。
        language: Language::ZhCn,
        ..AppPrefs::default()
    };
    prefs.key_bindings.insert(
        commands::CommandId::AddChild,
        commands::Shortcut::parse("Ctrl+Shift+Enter").unwrap(),
    );
    prefs.save_to(&path);
    let first = std::fs::read_to_string(&path).unwrap();
    let (loaded, issues) = AppPrefs::load_from(&path);
    assert!(issues.is_empty(), "写入后读取不应有问题：{issues:?}");
    assert_eq!(loaded.to_text(), first);
    assert_eq!(loaded.theme, ThemeMode::Dark);
    assert_eq!(loaded.node_font_size, 15.0);
    assert_eq!(loaded.wrap_width, 320.0);
    assert_eq!(loaded.autosave_interval_secs, 20);
    // 第二次保存仍稳定。
    loaded.save_to(&path);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), first);

    // 文本坏配置：回退默认并报告，其余有效项保留。
    std::fs::write(&path, "language=zh\ntheme=neon\nnode_font_size=20\n").unwrap();
    let (bad, issues) = AppPrefs::load_from(&path);
    assert_eq!(bad.theme, ThemeMode::Light);
    assert_eq!(bad.node_font_size, 20.0, "同文件中的有效项应保留");
    assert!(issues.iter().any(|i| i.contains("主题")));

    // 非 UTF-8 损坏文件：整体回退默认并报告读取问题。
    std::fs::write(&path, [0xff_u8, 0xfe, 0xfd]).unwrap();
    let (corrupt, issues) = AppPrefs::load_from(&path);
    assert_eq!(corrupt.to_text(), AppPrefs::default().to_text());
    assert!(
        issues.iter().any(|i| i.contains("无法读取偏好文件")),
        "应报告文件读取失败：{issues:?}"
    );

    // 不存在的文件静默使用默认值。
    let (missing, issues) = AppPrefs::load_from(&dir.join("does-not-exist.txt"));
    assert!(issues.is_empty());
    assert_eq!(missing.to_text(), AppPrefs::default().to_text());

    // 恢复默认设置保留最近/收藏与路径覆盖，仅重置可配置项。
    let mut reset = AppPrefs {
        theme: ThemeMode::Dark,
        node_font_size: 22.0,
        auto_wrap: false,
        config_path_override: Some(path.clone()),
        ..AppPrefs::default()
    };
    reset.recent_files.push(PathBuf::from("C:/样例/a.mm"));
    reset.favorite_files.push(PathBuf::from("C:/样例/b.mm"));
    reset.key_bindings.insert(
        commands::CommandId::Save,
        commands::Shortcut::parse("Ctrl+Shift+S").unwrap(),
    );
    reset.reset_configurable();
    assert_eq!(reset.theme, ThemeMode::Light);
    assert_eq!(reset.node_font_size, 13.0);
    assert!(reset.auto_wrap);
    assert!(reset.key_bindings.is_empty());
    assert_eq!(reset.recent_files, vec![PathBuf::from("C:/样例/a.mm")]);
    assert_eq!(reset.favorite_files, vec![PathBuf::from("C:/样例/b.mm")]);
    assert_eq!(reset.config_path_override, Some(path));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t62_首选项应用不改写用户内容并持久化() {
    let ctx = Context::default();
    let dir = t15_dir("t62-apply");
    let prefs_path = dir.join("prefs.txt");
    let mut app = test_app();
    app.prefs.config_path_override = Some(prefs_path.clone());
    let root = app.map.root.id;
    let a = app.map.add_child(root, "中文 😀 名称", None).unwrap();
    if let Some(node) = app.map.find_mut(a) {
        node.note = Some("备注 <b>原始内容</b>".into());
        node.link = Some("https://example.com/原样".into());
    }
    let xml_before = mm::to_xml(&app.map).unwrap();
    let title_before = app.map.find(a).unwrap().text.clone();
    let note_before = app.map.find(a).unwrap().note.clone();
    let dirty_before = app.dirty;

    let mut draft = app.prefs.clone();
    draft.theme = ThemeMode::Dark;
    draft.node_font_size = 16.0;
    draft.ui_font_size = 16.0;
    draft.wrap_width = 360.0;
    draft.auto_wrap = true;
    draft.layout_mode = LayoutMode::LogicRight;
    draft.show_outline = true;
    draft.show_inspector = true;
    draft.show_minimap = false;
    draft.history_interval_secs = 45;
    draft.history_limit = 8;
    draft.autosave_interval_secs = 30;
    let custom = commands::Shortcut::parse("Ctrl+Shift+O").unwrap();
    draft
        .key_bindings
        .insert(commands::CommandId::ToggleOutline, custom);
    app.open_preferences();
    app.apply_prefs_draft(&ctx, draft);

    assert!(!app.show_preferences);
    assert_eq!(app.prefs.theme, ThemeMode::Dark);
    assert_eq!(app.prefs.node_font_size, 16.0);
    assert_eq!(app.prefs.ui_font_size, 16.0);
    assert_eq!(app.prefs.wrap_width, 360.0);
    assert_eq!(app.prefs.history_interval_secs, 45);
    assert_eq!(app.prefs.history_limit, 8);
    assert_eq!(app.prefs.autosave_interval_secs, 30);
    assert!(app.prefs.show_outline && app.prefs.show_inspector);
    assert!(!app.prefs.show_minimap);
    assert_eq!(
        app.prefs
            .key_bindings
            .get(&commands::CommandId::ToggleOutline),
        Some(&custom)
    );
    // 布局样式与字号/折行/模式联动。
    assert_eq!(app.style.root_font, 21.0);
    assert_eq!(app.style.level1_font, 17.5);
    assert_eq!(app.style.node_font, 16.0);
    assert_eq!(app.style.max_text_w, Some(360.0));
    assert!(matches!(app.style.mode, LayoutMode::LogicRight));
    // 界面/主题/字体/折行切换不改写用户内容，不置脏。
    assert_eq!(mm::to_xml(&app.map).unwrap(), xml_before);
    assert_eq!(app.map.find(a).unwrap().text, title_before);
    assert_eq!(app.map.find(a).unwrap().note, note_before);
    assert_eq!(app.dirty, dirty_before);
    // 偏好已持久化到覆盖路径，可重新读取且二次保存稳定。
    let saved = std::fs::read_to_string(&prefs_path).unwrap();
    let (loaded, issues) = AppPrefs::from_text_report(&saved);
    assert!(issues.is_empty(), "保存后的配置应无问题：{issues:?}");
    assert_eq!(loaded.theme, ThemeMode::Dark);
    assert_eq!(loaded.node_font_size, 16.0);
    assert_eq!(loaded.wrap_width, 360.0);
    assert_eq!(loaded.autosave_interval_secs, 30);
    assert_eq!(
        loaded.key_bindings.get(&commands::CommandId::ToggleOutline),
        Some(&custom)
    );
    assert_eq!(loaded.to_text(), saved);

    // 再次切换主题/折行仍不改写文档内容。
    app.set_theme(&ctx, ThemeMode::Light);
    assert_eq!(mm::to_xml(&app.map).unwrap(), xml_before);
    assert_eq!(app.dirty, dirty_before);
    let mut draft2 = app.prefs.clone();
    draft2.auto_wrap = false;
    draft2.wrap_width = 420.0;
    app.apply_prefs_draft(&ctx, draft2);
    assert_eq!(app.style.max_text_w, None);
    assert_eq!(mm::to_xml(&app.map).unwrap(), xml_before);
    // 重新开启折行时使用偏好中的宽度（而非硬编码 280）。
    app.toggle_auto_wrap(&ctx);
    assert!(app.prefs.auto_wrap);
    assert_eq!(app.style.max_text_w, Some(420.0));
    assert_eq!(mm::to_xml(&app.map).unwrap(), xml_before);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t62_命令面板与首选项窗口行为() {
    let ctx = Context::default();
    let dir = t15_dir("t62-panels");
    let mut app = test_app();
    app.prefs.config_path_override = Some(dir.join("prefs.txt"));
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    let ctrl = eframe::egui::Modifiers {
        command: true,
        ..Default::default()
    };
    let ctrl_shift = eframe::egui::Modifiers {
        command: true,
        shift: true,
        ..Default::default()
    };

    // 禁用原因：撤销/重做/恢复标签页/切换标签页/根节点复制/无链接。
    app.select_only(root);
    assert!(app
        .command_disabled_reason(commands::CommandId::Undo)
        .unwrap()
        .contains("撤销"));
    assert!(app
        .command_disabled_reason(commands::CommandId::Redo)
        .unwrap()
        .contains("重做"));
    assert!(app
        .command_disabled_reason(commands::CommandId::ReopenTab)
        .is_some());
    assert!(app
        .command_disabled_reason(commands::CommandId::NextTab)
        .is_some());
    assert!(app
        .command_disabled_reason(commands::CommandId::Duplicate)
        .unwrap()
        .contains("根节点"));
    assert!(app
        .command_disabled_reason(commands::CommandId::OpenLink)
        .unwrap()
        .contains("没有链接"));
    assert!(app
        .command_disabled_reason(commands::CommandId::Paste)
        .unwrap()
        .contains("剪贴板为空"));
    app.select_only(a);
    assert!(app
        .command_disabled_reason(commands::CommandId::Duplicate)
        .is_none());
    app.clipboard.push(app.map.find(b).unwrap().clone());
    assert!(app
        .command_disabled_reason(commands::CommandId::Paste)
        .is_none());
    app.map.find_mut(a).unwrap().link = Some("https://example.com".into());
    assert!(app
        .command_disabled_reason(commands::CommandId::OpenLink)
        .is_none());
    // 有编辑状态时替换禁用并说明原因。
    let prev_dirty = app.dirty;
    app.start_edit(a, false, prev_dirty);
    assert!(app
        .command_disabled_reason(commands::CommandId::Replace)
        .unwrap()
        .contains("编辑"));
    app.cancel_edit(&ctx);

    // Ctrl+, 打开首选项；打开期间屏蔽画布与全局快捷键。
    run_shortcuts(
        &mut app,
        &ctx,
        vec![key_event(eframe::egui::Key::Comma)],
        ctrl,
    );
    assert!(app.show_preferences);
    assert!(app.prefs_edit.is_some());
    let count_before = app.map.total_nodes();
    run_shortcuts(
        &mut app,
        &ctx,
        vec![key_event(eframe::egui::Key::Enter)],
        eframe::egui::Modifiers::default(),
    );
    assert!(app.editing.is_none(), "首选项打开时画布快捷键应被屏蔽");
    run_shortcuts(
        &mut app,
        &ctx,
        vec![key_event(eframe::egui::Key::P)],
        ctrl_shift,
    );
    assert!(app.palette.is_none(), "首选项打开时不应再打开命令面板");
    assert_eq!(app.map.total_nodes(), count_before);

    // 首选项窗口渲染：草稿编辑不写回，取消/关闭不修改偏好。
    let prefs_before = app.prefs.to_text();
    app.prefs_edit.as_mut().unwrap().theme = ThemeMode::Dark;
    run_ui_frame(
        &ctx,
        Vec::new(),
        eframe::egui::Modifiers::default(),
        &mut app,
        |app, ctx| app.preferences_window(ctx),
    );
    assert!(app.show_preferences);
    assert_eq!(
        app.prefs.to_text(),
        prefs_before,
        "首选项草稿未应用前不应写回偏好"
    );
    assert_eq!(
        app.prefs_edit.as_ref().unwrap().theme,
        ThemeMode::Dark,
        "草稿修改应在窗口帧之间保留"
    );
    app.show_preferences = false;
    app.prefs_edit = None;
    app.prefs_msg.clear();
    assert_eq!(app.prefs.to_text(), prefs_before);

    // Ctrl+Shift+P 打开命令面板。
    run_shortcuts(
        &mut app,
        &ctx,
        vec![key_event(eframe::egui::Key::P)],
        ctrl_shift,
    );
    assert!(app.palette.is_some(), "Ctrl+Shift+P 应打开命令面板");
    app.palette = None;

    // 命令面板：过滤后 Enter 执行并关闭面板。
    let mut state = PaletteState {
        query: "隐藏左侧大纲".into(),
        selected: 0,
        focus_pending: false,
        notice: String::new(),
    };
    assert!(!app.prefs.show_outline);
    app.palette = Some(state.clone());
    run_ui_frame(
        &ctx,
        vec![key_event(eframe::egui::Key::Enter)],
        eframe::egui::Modifiers::default(),
        &mut app,
        |app, ctx| app.command_palette_window(ctx),
    );
    assert!(app.palette.is_none(), "执行命令后面板应关闭");
    assert!(app.prefs.show_outline, "应执行“显示/隐藏左侧大纲面板”");
    assert!(app.status.contains("左侧大纲"));

    // 命令面板：选中禁用命令时 Enter 不执行，提示不可用原因并保持打开。
    state.query = "重做".into();
    state.selected = 0;
    app.palette = Some(state);
    let status_before = app.status.clone();
    run_ui_frame(
        &ctx,
        vec![key_event(eframe::egui::Key::Enter)],
        eframe::egui::Modifiers::default(),
        &mut app,
        |app, ctx| app.command_palette_window(ctx),
    );
    let open_state = app.palette.as_ref().expect("禁用命令不应关闭面板");
    assert!(
        open_state.notice.contains("不可用") && open_state.notice.contains("没有可重做"),
        "禁用项应显示原因：{}",
        open_state.notice
    );
    assert_eq!(app.status, status_before, "禁用命令不应执行");
    // Esc 关闭命令面板。
    run_ui_frame(
        &ctx,
        vec![key_event(eframe::egui::Key::Escape)],
        eframe::egui::Modifiers::default(),
        &mut app,
        |app, ctx| app.command_palette_window(ctx),
    );
    assert!(app.palette.is_none(), "Esc 应关闭命令面板");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t73_多语言命令面板首选项与语言切换不改写文档和快捷键() {
    let ctx = Context::default();
    let dir = t15_dir("t73-i18n-t61t62");
    let prefs_path = dir.join("prefs.txt");
    let mut app = test_app();
    app.prefs.config_path_override = Some(prefs_path.clone());
    let root = app.map.root.id;
    let a = app.map.add_child(root, "Alpha 中文名称", None).unwrap();
    if let Some(node) = app.map.find_mut(a) {
        node.note = Some("备注原文 unchanged".into());
    }
    let xml_before = mm::to_xml(&app.map).unwrap();
    let text_before = app.map.find(a).unwrap().text.clone();
    let note_before = app.map.find(a).unwrap().note.clone();
    let dirty_before = app.dirty;
    let ctrl = eframe::egui::Modifiers {
        command: true,
        ..Default::default()
    };
    let ctrl_shift = eframe::egui::Modifiers {
        command: true,
        shift: true,
        ..Default::default()
    };

    // 切换界面语言：命令名称/禁用原因/提示翻译为英文，中文原文仍可检索。
    app.set_ui_language(Language::En);
    assert_eq!(app.ui_lang(), UiLocale::En);
    assert_eq!(commands::CommandId::Save.label_lang(app.ui_lang()), "Save");
    app.select_only(root);
    assert!(app
        .command_disabled_reason(commands::CommandId::Undo)
        .unwrap()
        .contains("Nothing to undo"));
    assert!(app
        .command_disabled_reason(commands::CommandId::Delete)
        .unwrap()
        .contains("Root node cannot be deleted"));

    // 英文界面下既有快捷键仍按 CommandId 工作：Enter 添加兄弟、输入框守卫不变。
    app.select_only(a);
    run_shortcuts(
        &mut app,
        &ctx,
        vec![key_event(eframe::egui::Key::Enter)],
        eframe::egui::Modifiers::default(),
    );
    assert!(app.editing.as_ref().map(|e| e.is_new).unwrap_or(false));
    app.cancel_edit(&ctx);
    run_shortcuts_with_input(
        &mut app,
        &ctx,
        vec![key_event(eframe::egui::Key::Delete)],
        eframe::egui::Modifiers::default(),
        true,
    );
    assert!(app.map.find(a).is_some(), "输入框聚焦时画布删除不触发");
    run_shortcuts_with_input(
        &mut app,
        &ctx,
        vec![key_event(eframe::egui::Key::F)],
        ctrl,
        true,
    );
    assert!(app.search.open, "英文界面下全局查找仍可用");
    app.close_search();
    run_shortcuts_with_input(
        &mut app,
        &ctx,
        vec![key_event(eframe::egui::Key::P)],
        ctrl_shift,
        true,
    );
    assert!(app.palette.is_some());
    app.palette = None;
    // 释放此前模拟的输入框焦点，后续测试画布快捷键路径。
    ctx.memory_mut(|m| {
        let id = eframe::egui::Id::new("t61-test-input");
        if m.has_focus(id) {
            m.surrender_focus(id);
        }
    });

    // 英文命令面板：英文标签可执行，状态栏提示本地化。
    app.palette = Some(PaletteState {
        query: "outline panel".into(),
        selected: 0,
        focus_pending: false,
        notice: String::new(),
    });
    assert!(!app.prefs.show_outline);
    run_ui_frame(
        &ctx,
        vec![key_event(eframe::egui::Key::Enter)],
        eframe::egui::Modifiers::default(),
        &mut app,
        |app, ctx| app.command_palette_window(ctx),
    );
    assert!(app.palette.is_none());
    assert!(
        app.prefs.show_outline,
        "英文标签应执行同一 ToggleOutline 命令"
    );
    assert!(app.status.contains("Outline panel shown"));

    // 禁用项的英文原因显示在面板提示中，且不执行命令。
    app.palette = Some(PaletteState {
        query: "redo".into(),
        selected: 0,
        focus_pending: false,
        notice: String::new(),
    });
    let status_before = app.status.clone();
    run_ui_frame(
        &ctx,
        vec![key_event(eframe::egui::Key::Enter)],
        eframe::egui::Modifiers::default(),
        &mut app,
        |app, ctx| app.command_palette_window(ctx),
    );
    let open_state = app.palette.as_ref().expect("禁用命令不应关闭面板");
    assert!(
        open_state.notice.contains("unavailable") && open_state.notice.contains("Nothing to redo"),
        "英文禁用原因：{}",
        open_state.notice
    );
    assert_eq!(app.status, status_before);
    run_ui_frame(
        &ctx,
        vec![key_event(eframe::egui::Key::Escape)],
        eframe::egui::Modifiers::default(),
        &mut app,
        |app, ctx| app.command_palette_window(ctx),
    );
    assert!(app.palette.is_none());

    // 首选项窗口在英文下渲染与草稿隔离。
    let prefs_before = app.prefs.to_text();
    app.open_preferences();
    run_ui_frame(
        &ctx,
        Vec::new(),
        eframe::egui::Modifiers::default(),
        &mut app,
        |app, ctx| app.preferences_window(ctx),
    );
    assert!(app.show_preferences);
    assert_eq!(app.prefs.to_text(), prefs_before);
    app.show_preferences = false;
    app.prefs_edit = None;
    app.prefs_msg.clear();

    // 应用英文偏好 + 自定义快捷键 + 备注面板开关：持久化语言，快捷键解析不变。
    let mut draft = app.prefs.clone();
    draft.language = Language::En;
    draft.show_notes_panel = true;
    draft.node_font_size = 15.0;
    draft.key_bindings.insert(
        commands::CommandId::AddSibling,
        commands::Shortcut::parse("Ctrl+Shift+J").unwrap(),
    );
    app.open_preferences();
    app.apply_prefs_draft(&ctx, draft);
    assert_eq!(app.prefs.language, Language::En);
    assert!(app.prefs.show_notes_panel);
    assert_eq!(app.style.node_font, 15.0);
    let saved = std::fs::read_to_string(&prefs_path).unwrap();
    assert!(saved.contains("language=en"));
    let (loaded, issues) = AppPrefs::from_text_report(&saved);
    assert!(issues.is_empty(), "{issues:?}");
    assert_eq!(loaded.language, Language::En);
    assert!(loaded.show_notes_panel);
    assert_eq!(
        loaded.key_bindings.get(&commands::CommandId::AddSibling),
        Some(&commands::Shortcut::parse("Ctrl+Shift+J").unwrap())
    );
    // 自定义组合在英文界面仍按 ID 触发；Enter 旧绑定已被覆盖。
    app.select_only(a);
    run_shortcuts(
        &mut app,
        &ctx,
        vec![key_event(eframe::egui::Key::Enter)],
        eframe::egui::Modifiers::default(),
    );
    assert!(app.editing.is_none());
    run_shortcuts(
        &mut app,
        &ctx,
        vec![key_event(eframe::egui::Key::J)],
        ctrl_shift,
    );
    assert!(app.editing.is_some(), "英文界面下自定义快捷键仍应触发");
    app.cancel_edit(&ctx);

    // 切回中文不改写文档内容/脏标记，禁用原因回到中文，快捷键仍有效。
    app.set_ui_language(Language::ZhCn);
    assert_eq!(app.ui_lang(), UiLocale::ZhCn);
    assert!(app
        .command_disabled_reason(commands::CommandId::Undo)
        .unwrap()
        .contains("没有可撤销"));
    assert_eq!(mm::to_xml(&app.map).unwrap(), xml_before);
    assert_eq!(app.map.find(a).unwrap().text, text_before);
    assert_eq!(app.map.find(a).unwrap().note, note_before);
    assert_eq!(app.dirty, dirty_before);
    app.select_only(a);
    run_shortcuts(
        &mut app,
        &ctx,
        vec![key_event(eframe::egui::Key::J)],
        ctrl_shift,
    );
    assert!(app.editing.is_some());
    app.cancel_edit(&ctx);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t61_新功能命令表覆盖主题模板格式刷图标与语言() {
    let ctx = Context::default();
    let dir = t15_dir("t61-new-commands");
    let mut app = test_app();
    app.prefs.config_path_override = Some(dir.join("prefs.txt"));
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    app.map.find_mut(a).unwrap().background = Some("#ffeeaa".into());
    app.select_only(a);

    // T33 格式刷：未复制前不可套用；复制后套用到另一个选中节点并一次撤销。
    assert!(app
        .command_disabled_reason(commands::CommandId::StyleBrushApply)
        .unwrap()
        .contains("尚未复制节点样式"));
    assert!(app
        .command_disabled_reason(commands::CommandId::StyleBrushCancel)
        .unwrap()
        .contains("没有活动的格式刷"));
    app.execute_command(commands::CommandId::StyleBrushCopy, &ctx);
    assert!(app.style_brush.is_some());
    app.select_only(b);
    assert!(app
        .command_disabled_reason(commands::CommandId::StyleBrushApply)
        .is_none());
    app.execute_command(commands::CommandId::StyleBrushApply, &ctx);
    assert!(!app.undo.is_empty(), "格式刷套用应可一次撤销");
    assert_eq!(
        app.map.find(b).unwrap().background.as_deref(),
        Some("#ffeeaa")
    );
    app.execute_command(commands::CommandId::StyleBrushCancel, &ctx);
    assert!(app.style_brush.is_none());

    // T34 导图主题：命令切换主题并同步到布局样式（不改界面主题与文档内容）。
    let xml_before = mm::to_xml(&app.map).unwrap();
    app.execute_command(commands::CommandId::MapThemeBusiness, &ctx);
    assert_eq!(app.prefs.map_theme, MapTheme::Business);
    assert_eq!(app.style.map_theme, MapTheme::Business);
    app.execute_command(commands::CommandId::MapThemeClassic, &ctx);
    assert_eq!(app.prefs.map_theme, MapTheme::Classic);
    assert_eq!(app.style.map_theme, MapTheme::Classic);
    // 主题/模板/语言命令不翻译或改写用户内容。
    assert_eq!(app.map.find(a).unwrap().text, "A");
    assert_eq!(app.map.find(b).unwrap().text, "B");
    assert_eq!(mm::to_xml(&app.map).unwrap(), xml_before);

    // T47/T28：视图命令切换只读、备注面板与独占大纲；只读下编辑命令禁用。
    app.execute_command(commands::CommandId::ToggleNotesPanel, &ctx);
    assert!(app.prefs.show_notes_panel);
    app.execute_command(commands::CommandId::ToggleNotesPanel, &ctx);
    assert!(!app.prefs.show_notes_panel);
    app.execute_command(commands::CommandId::ToggleReadOnly, &ctx);
    assert!(app.prefs.read_only);
    assert!(app
        .command_disabled_reason(commands::CommandId::Delete)
        .unwrap()
        .contains("只读模式"));
    app.execute_command(commands::CommandId::ToggleReadOnly, &ctx);
    assert!(!app.prefs.read_only);
    app.execute_command(commands::CommandId::ToggleOutlineMode, &ctx);
    assert!(app.outline_mode);
    app.execute_command(commands::CommandId::ToggleOutlineMode, &ctx);
    assert!(!app.outline_mode);

    // T73 语言切换命令：仅改偏好，不改写文档与快捷键解析。
    app.execute_command(commands::CommandId::LanguageEn, &ctx);
    assert_eq!(app.prefs.language, Language::En);
    assert_eq!(app.ui_lang(), UiLocale::En);
    assert_eq!(
        commands::CommandId::MapThemeBusiness.label_lang(app.ui_lang()),
        "Map Theme: Business"
    );
    assert!(
        commands::search_commands("business", &app.prefs.bindings(), false, app.ui_lang())
            .contains(&commands::CommandId::MapThemeBusiness)
    );
    assert_eq!(mm::to_xml(&app.map).unwrap(), xml_before);
    app.execute_command(commands::CommandId::LanguageZhCn, &ctx);
    assert_eq!(app.prefs.language, Language::ZhCn);
    app.execute_command(commands::CommandId::LanguageSystem, &ctx);
    assert_eq!(app.prefs.language, Language::System);

    // T37 自定义图标导入入口命令存在且可在面板搜索到（不弹出真实文件对话框时只验证可用性）。
    assert!(app
        .command_disabled_reason(commands::CommandId::ImportCustomIcon)
        .is_none());
    assert!(
        commands::search_commands("custom icon", &app.prefs.bindings(), false, UiLocale::En)
            .contains(&commands::CommandId::ImportCustomIcon)
    );

    // T34 模板命令：从内置模板新建副本（替换空白/新标签页，不改模板）。
    let before_tab_count = app.tabs.entries.len();
    app.execute_command(commands::CommandId::NewTemplateMeeting, &ctx);
    assert_eq!(app.map.root.text, "会议纪要");
    assert!(app.dirty);
    assert!(
        app.tabs.entries.len() >= before_tab_count,
        "模板在新标签页或复用空白页"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t61_克隆链接箭头命令快捷键与只读禁用原因() {
    let ctx = Context::default();
    let dir = t15_dir("t61-clone-link-arrow");
    let mut app = test_app();
    app.prefs.config_path_override = Some(dir.join("prefs.txt"));
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    let ctrl_shift = eframe::egui::Modifiers {
        command: true,
        shift: true,
        ..Default::default()
    };

    // 命令表纳入 T38/T42 快捷键：克隆 Ctrl+Shift+D、链接后退/前进 Ctrl+Shift+←/→。
    let bindings = app.prefs.bindings();
    assert_eq!(
        commands::resolve(
            &bindings,
            commands::Shortcut::parse("Ctrl+Shift+D").unwrap(),
            CommandContext::Canvas
        ),
        Resolve::One(commands::CommandId::CloneBranch)
    );
    assert_eq!(
        commands::resolve(
            &bindings,
            commands::Shortcut::parse("Ctrl+Shift+Left").unwrap(),
            CommandContext::Canvas
        ),
        Resolve::One(commands::CommandId::LinkBack)
    );
    assert_eq!(
        commands::resolve(
            &bindings,
            commands::Shortcut::parse("Ctrl+Shift+Right").unwrap(),
            CommandContext::Canvas
        ),
        Resolve::One(commands::CommandId::LinkForward)
    );
    assert!(commands::conflicts(&bindings).is_empty());

    // Ctrl+Shift+D 经命令表创建克隆，可解除克隆关系。
    app.select_only(a);
    run_shortcuts(
        &mut app,
        &ctx,
        vec![key_event(eframe::egui::Key::D)],
        ctrl_shift,
    );
    assert_eq!(app.map.clone_group_count(), 1);
    let clone = app.selected.expect("克隆后应选中新节点");
    assert!(app.map.is_clone_member(clone));
    assert!(app
        .command_disabled_reason(commands::CommandId::DetachClone)
        .is_none());
    app.execute_command(commands::CommandId::DetachClone, &ctx);
    assert!(!app.map.is_clone_member(clone));
    assert!(app
        .command_disabled_reason(commands::CommandId::DetachClone)
        .unwrap()
        .contains("不是克隆成员"));

    // 只读模式下克隆被禁用并提示只读原因。
    app.prefs.read_only = true;
    assert!(app
        .command_disabled_reason(commands::CommandId::CloneBranch)
        .unwrap()
        .contains("只读模式"));
    app.prefs.read_only = false;

    // 空历史：前进/后退显示禁用原因，执行给出提示且不改文档。
    assert!(app
        .command_disabled_reason(commands::CommandId::LinkBack)
        .unwrap()
        .contains("没有可后退"));
    assert!(app
        .command_disabled_reason(commands::CommandId::LinkForward)
        .unwrap()
        .contains("没有可前进"));
    let xml_before = mm::to_xml(&app.map).unwrap();
    run_shortcuts(
        &mut app,
        &ctx,
        vec![key_event(eframe::egui::Key::ArrowLeft)],
        ctrl_shift,
    );
    assert!(app.status.contains("没有可后退"));
    run_shortcuts(
        &mut app,
        &ctx,
        vec![key_event(eframe::egui::Key::ArrowRight)],
        ctrl_shift,
    );
    assert!(app.status.contains("没有可前进"));
    assert_eq!(mm::to_xml(&app.map).unwrap(), xml_before);

    // 链接管理窗口与链接复制命令（当前地图/跨地图）。
    app.select_only(b);
    app.execute_command(commands::CommandId::LinkManager, &ctx);
    assert!(app.link_editor.is_some());
    app.close_link_editor();
    app.execute_command(commands::CommandId::CopyNodeLinkLocal, &ctx);
    assert!(app
        .clipboard_text
        .as_deref()
        .map(|s| s.starts_with('#'))
        .unwrap_or(false));
    // 未保存文档不能生成跨图相对链接；保存路径存在时可生成。
    app.file_path = None;
    assert!(app
        .command_disabled_reason(commands::CommandId::CopyNodeLinkCrossMap)
        .unwrap()
        .contains("尚未保存"));
    app.file_path = Some(dir.join("demo.mm"));
    assert!(app
        .command_disabled_reason(commands::CommandId::CopyNodeLinkCrossMap)
        .is_none());
    app.execute_command(commands::CommandId::CopyNodeLinkCrossMap, &ctx);
    assert!(app
        .clipboard_text
        .as_deref()
        .map(|s| s.starts_with("demo.mm#"))
        .unwrap_or(false));

    // 只读时目标节点未分配链接 ID：复制当前地图链接返回只读原因。
    let d = app.map.add_child(root, "D", None).unwrap();
    app.select_only(d);
    app.prefs.read_only = true;
    assert!(app
        .command_disabled_reason(commands::CommandId::CopyNodeLinkLocal)
        .unwrap()
        .contains("只读模式"));
    app.prefs.read_only = false;

    // 箭头编辑命令：无箭头时禁用并说明；添加箭头后可打开编辑器。
    assert!(app
        .command_disabled_reason(commands::CommandId::ArrowEditor)
        .unwrap()
        .contains("没有可编辑的箭头"));
    app.add_arrowlink(a, b, &ctx);
    app.select_only(a);
    assert!(app
        .command_disabled_reason(commands::CommandId::ArrowEditor)
        .is_none());
    app.execute_command(commands::CommandId::ArrowEditor, &ctx);
    let editor = app.arrow_editor.as_ref().expect("应打开箭头编辑窗口");
    assert_eq!(editor.from, a);
    assert_eq!(editor.index, 0);
    app.close_arrow_editor();
    let _ = std::fs::remove_dir_all(&dir);
}
