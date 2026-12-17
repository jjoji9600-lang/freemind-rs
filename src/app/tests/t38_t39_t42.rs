//! 测试分组：T38 链接导航 / T39 箭头编辑 / T42 克隆节点

use super::key_event;
use super::run_shortcuts;
use super::t24_t25::tabs_dir;
use super::test_app;
use super::*;

// -----------------------------------------------------------------------
// T38 链接导航 / T39 箭头编辑 / T42 克隆节点
// -----------------------------------------------------------------------

#[test]
fn t38_链接解析分类与本地资源确认() {
    let base = PathBuf::from("base-dir");
    match classify_link("#ID_a", None) {
        LinkTarget::LocalNode { file_id } => assert_eq!(file_id, "ID_a"),
        other => panic!("unexpected: {other:?}"),
    }
    assert!(matches!(
        classify_link("https://example.com/a#b", None),
        LinkTarget::Url(u) if u == "https://example.com/a#b"
    ));
    assert!(matches!(
        classify_link("mailto:a@b.c", None),
        LinkTarget::Url(_)
    ));
    assert!(matches!(
        classify_link("javascript:alert(1)", None),
        LinkTarget::Unsafe { .. }
    ));
    assert!(matches!(
        classify_link("ftp://example.com/x", None),
        LinkTarget::Unsafe { .. }
    ));
    assert!(matches!(
        classify_link("   ", None),
        LinkTarget::Invalid { .. }
    ));
    assert!(matches!(
        classify_link("#", None),
        LinkTarget::Invalid { .. }
    ));
    assert!(matches!(
        classify_link("https://a\nb", None),
        LinkTarget::Invalid { .. }
    ));
    // 相对路径 .mm#ID 与相对文件/目录
    match classify_link("sub/leaf.mm#ID_leaf", Some(&base)) {
        LinkTarget::CrossMapNode { path, file_id } => {
            assert_eq!(path, base.join("sub/leaf.mm"));
            assert_eq!(file_id, "ID_leaf");
        }
        other => panic!("unexpected: {other:?}"),
    }
    assert!(matches!(
        classify_link("sub/leaf.mm", Some(&base)),
        LinkTarget::MapFile { path } if path == base.join("sub/leaf.mm")
    ));
    assert!(matches!(
        classify_link("docs/说明.txt", Some(&base)),
        LinkTarget::LocalPath { path } if path == base.join("docs/说明.txt")
    ));
    assert!(matches!(
        classify_link("docs", Some(&base)),
        LinkTarget::LocalPath { path } if path == base.join("docs")
    ));
    // 未保存文档无法解析相对路径（给出提示而不是按当前工作目录乱找）
    assert!(matches!(
        classify_link("sub/leaf.mm#ID_x", None),
        LinkTarget::RelativeWithoutBase { .. }
    ));
    assert!(matches!(
        classify_link("docs/a.txt", None),
        LinkTarget::RelativeWithoutBase { .. }
    ));
    // 含 '#' 的非 .mm 本地文件名不被拆成片段
    assert!(matches!(
        classify_link("docs/a#b.txt", Some(&base)),
        LinkTarget::LocalPath { path } if path == base.join("docs/a#b.txt")
    ));
    // 绝对路径保持不变
    let abs = std::env::temp_dir().join("t38-abs").join("file.mm");
    assert!(matches!(
        classify_link(abs.to_str().unwrap(), Some(Path::new("other"))),
        LinkTarget::MapFile { path } if path == abs
    ));
    #[cfg(windows)]
    {
        assert!(matches!(
            classify_link("file:///C:/data/a.txt", None),
            LinkTarget::LocalPath { path } if path == Path::new("C:/data/a.txt")
        ));
        assert!(matches!(
            classify_link("C:\\data\\a.txt", None),
            LinkTarget::LocalPath { path } if path == Path::new("C:\\data\\a.txt")
        ));
    }
}

#[test]
fn t38_多链接编辑目标选择与外部资源确认() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "甲", None).unwrap();
    let b = app.map.add_child(root, "乙", None).unwrap();
    let c = app.map.add_child(root, "丙", None).unwrap();
    app.select_only(a);
    assert!(app.add_node_link(a, "https://example.com/a", &ctx));
    assert_eq!(
        app.map.find(a).unwrap().link.as_deref(),
        Some("https://example.com/a")
    );
    assert!(!app.add_node_link(a, "https://example.com/a", &ctx));
    // 目标选择：为乙分配唯一 ID 并添加 #ID 链接；甲已有主链接 -> 存为额外链接
    assert!(app.add_internal_link_to_node(a, b, &ctx));
    let b_fid = app
        .map
        .find(b)
        .unwrap()
        .file_id
        .clone()
        .expect("目标节点应获得文件内 ID");
    let link_b = format!("#{b_fid}");
    assert_eq!(
        app.map.find(a).unwrap().link.as_deref(),
        Some("https://example.com/a")
    );
    assert_eq!(app.map.find(a).unwrap().extra_links, vec![link_b.clone()]);
    // 重复添加与自链接拒绝且不新增撤销
    let undo_before = app.undo.len();
    assert!(!app.add_internal_link_to_node(a, b, &ctx));
    assert!(!app.add_internal_link_to_node(a, a, &ctx));
    assert_eq!(app.undo.len(), undo_before);
    // 无主链接节点：目标链接成为主 LINK
    assert!(app.add_internal_link_to_node(c, b, &ctx));
    assert_eq!(
        app.map.find(c).unwrap().link.as_deref(),
        Some(link_b.as_str())
    );
    // 提升第二链接为主链接；删除主链接后额外链接自动提升
    assert!(app.promote_node_link(a, 1, &ctx));
    assert_eq!(
        app.map.find(a).unwrap().link.as_deref(),
        Some(link_b.as_str())
    );
    assert_eq!(
        app.map.find(a).unwrap().extra_links,
        vec!["https://example.com/a".to_string()]
    );
    assert!(!app.promote_node_link(a, 0, &ctx));
    assert!(app.remove_node_link(a, 0, &ctx));
    assert_eq!(
        app.map.find(a).unwrap().link.as_deref(),
        Some("https://example.com/a")
    );
    assert!(app.map.find(a).unwrap().extra_links.is_empty());
    // 撤销/重做共享一次操作一条记录
    app.do_undo(&ctx);
    assert_eq!(
        app.map.find(a).unwrap().link.as_deref(),
        Some(link_b.as_str())
    );
    app.do_redo(&ctx);
    assert_eq!(
        app.map.find(a).unwrap().link.as_deref(),
        Some("https://example.com/a")
    );
    // 复制节点链接（图内）：已有 ID 直接使用，不改文档/不产生撤销
    app.select_only(b);
    let undo_copy = app.undo.len();
    app.copy_node_link_local(&ctx);
    assert_eq!(app.clipboard_text.as_deref(), Some(link_b.as_str()));
    assert_eq!(app.undo.len(), undo_copy);
    // 未保存文档：跨图相对链接拒绝并提示
    assert!(app.file_path.is_none());
    app.copy_node_link_cross_map(&ctx);
    assert!(app.status.contains("尚未保存"));
    // 未分配 ID 的节点：复制节点链接前补唯一 ID（可撤销）
    let d = app.map.add_child(root, "丁", None).unwrap();
    app.select_only(d);
    assert!(app.map.find(d).unwrap().file_id.is_none());
    let undo_d = app.undo.len();
    app.copy_node_link_local(&ctx);
    let d_fid = app
        .map
        .find(d)
        .unwrap()
        .file_id
        .clone()
        .expect("复制节点链接应为目标补 ID");
    assert_eq!(
        app.clipboard_text.as_deref(),
        Some(format!("#{d_fid}").as_str())
    );
    assert_eq!(app.undo.len(), undo_d + 1);
    app.do_undo(&ctx);
    assert!(app.map.find(d).unwrap().file_id.is_none());
    // 备注编辑只改主 LINK，不清空额外链接
    app.map.find_mut(a).unwrap().extra_links = vec!["docs/a.txt".into()];
    assert!(app.apply_note_edit(a, "备注", "https://example.com/new", true, &ctx));
    assert_eq!(
        app.map.find(a).unwrap().link.as_deref(),
        Some("https://example.com/new")
    );
    assert_eq!(
        app.map.find(a).unwrap().extra_links,
        vec!["docs/a.txt".to_string()]
    );
    // 多链接保存后重读：主链接 + 额外链接完整往返
    let xml = mm::to_xml(&app.map).unwrap();
    let back = mm::parse(xml.as_bytes()).unwrap();
    let an = back.root.children.iter().find(|n| n.text == "甲").unwrap();
    assert_eq!(an.link.as_deref(), Some("https://example.com/new"));
    assert_eq!(an.extra_links, vec!["docs/a.txt".to_string()]);
    assert!(back.save_risks().is_empty());

    // 外部 URL 打开前先确认：只进入等待确认状态，不直接打开/不改链接
    app.map.find_mut(a).unwrap().link = Some("https://example.com/open".into());
    app.select_only(a);
    app.open_link(&ctx);
    let pending = app.pending_link_open.clone().expect("外部 URL 应先确认");
    assert_eq!(pending.kind, LinkOpenKind::Url);
    assert_eq!(pending.target, "https://example.com/open");
    assert_eq!(
        app.map.find(a).unwrap().link.as_deref(),
        Some("https://example.com/open")
    );
    app.cancel_link_open(&ctx);
    assert!(app.pending_link_open.is_none());
    assert!(app.status.contains("已取消"));
    // 本地目录同样先确认，取消后不启动外部程序
    let dir = tabs_dir("t38-local");
    app.file_path = Some(dir.join("map.mm"));
    let sub = dir.join("子目录");
    std::fs::create_dir_all(&sub).unwrap();
    app.map.find_mut(a).unwrap().link = Some("子目录".into());
    app.open_link(&ctx);
    match app.pending_link_open.clone() {
        Some(p) => {
            assert_eq!(p.kind, LinkOpenKind::LocalPath);
            assert_eq!(p.path.as_deref(), Some(sub.as_path()));
        }
        None => panic!("本地目录应先确认"),
    }
    app.cancel_link_open(&ctx);
    assert!(app.pending_link_open.is_none());
    // 跨图相对链接复制（已保存文档）
    app.select_only(b);
    app.copy_node_link_cross_map(&ctx);
    assert_eq!(
        app.clipboard_text.as_deref(),
        Some(format!("map.mm#{b_fid}").as_str())
    );
    // 缺失目标：提示且链接保留、不进入确认
    app.map.find_mut(a).unwrap().link = Some("#ID_missing".into());
    app.select_only(a);
    app.open_link(&ctx);
    assert!(app
        .link_notice
        .as_deref()
        .unwrap_or("")
        .contains("找不到节点 ID"));
    assert_eq!(
        app.map.find(a).unwrap().link.as_deref(),
        Some("#ID_missing")
    );
    assert!(app.pending_link_open.is_none());
    app.dismiss_link_notice();
    // 未保存文档的相对路径链接：提示且不打开
    app.file_path = None;
    app.map.find_mut(a).unwrap().link = Some("docs/a.txt".into());
    app.open_link(&ctx);
    assert!(app
        .link_notice
        .as_deref()
        .unwrap_or("")
        .contains("尚未保存"));
    app.dismiss_link_notice();
    // 危险协议拒绝打开且不进入确认
    app.map.find_mut(a).unwrap().link = Some("javascript:alert(1)".into());
    app.open_link(&ctx);
    assert!(app.link_notice.is_some());
    assert!(app.pending_link_open.is_none());
    assert_eq!(
        app.map.find(a).unwrap().link.as_deref(),
        Some("javascript:alert(1)")
    );
    app.dismiss_link_notice();
    // 确认路径：资源不存在时不会启动系统程序，只提示
    app.pending_link_open = Some(PendingLinkOpen {
        kind: LinkOpenKind::LocalPath,
        raw: "missing.bin".into(),
        target: "missing.bin".into(),
        path: Some(dir.join("不存在.bin")),
    });
    app.confirm_link_open(&ctx);
    assert!(app.pending_link_open.is_none());
    assert!(app
        .link_notice
        .as_deref()
        .unwrap_or("")
        .contains("资源不存在"));
    app.reset_transient_state();
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t38_图内与跨图跳转及历史前进后退() {
    let ctx = Context::default();
    let dir = tabs_dir("t38-nav");
    let app_dir = dir.join("app");
    let sub = app_dir.join("sub");
    std::fs::create_dir_all(&sub).unwrap();
    write_file_atomic(
        &sub.join("leaf.mm"),
        r#"<map version="1.0.1"><node TEXT="叶根"><node TEXT="叶目标" ID="ID_leaf"/></node></map>"#
            .as_bytes(),
    )
    .unwrap();
    let main_path = app_dir.join("main.mm");
    write_file_atomic(
        &main_path,
        r#"<map version="1.0.1"><node TEXT="主根"/></map>"#.as_bytes(),
    )
    .unwrap();
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));
    app.file_path = Some(main_path.clone());
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    app.map.find_mut(a).unwrap().file_id = Some("ID_A".into());
    app.map.find_mut(b).unwrap().file_id = Some("ID_B".into());
    app.map.find_mut(a).unwrap().link = Some("#ID_B".into());
    app.map.find_mut(b).unwrap().link = Some("#ID_A".into());
    // 图内跳转与后退/前进
    app.select_only(a);
    app.open_link(&ctx);
    assert_eq!(app.selected, Some(b), "图内链接应跳到目标节点");
    assert_eq!(app.link_history.back.len(), 1);
    app.link_back(&ctx);
    assert_eq!(app.selected, Some(a));
    assert_eq!(app.link_history.forward.len(), 1);
    app.link_forward(&ctx);
    assert_eq!(app.selected, Some(b));
    // 跨图跳转：新开标签页并选中目标节点
    app.select_only(b);
    app.map.find_mut(b).unwrap().link = Some("sub/leaf.mm#ID_leaf".into());
    app.open_link(&ctx);
    assert_eq!(app.tabs.entries.len(), 2, "跨图链接应打开目标导图标签页");
    assert_eq!(app.tabs.active, 1);
    assert_eq!(
        app.file_path.as_deref(),
        Some(sub.join("leaf.mm").as_path())
    );
    let leaf = app
        .map
        .find_by_file_id("ID_leaf")
        .expect("应定位到跨图节点");
    assert_eq!(app.selected, Some(leaf));
    // 后退回到原图原节点（跨标签页历史）
    app.link_back(&ctx);
    assert_eq!(app.tabs.active, 0);
    assert_eq!(app.file_path.as_deref(), Some(main_path.as_path()));
    assert_eq!(app.selected, Some(b));
    // 前进回到目标图节点
    app.link_forward(&ctx);
    assert_eq!(app.tabs.active, 1);
    let leaf_again = app.map.find_by_file_id("ID_leaf").unwrap();
    assert_eq!(app.selected, Some(leaf_again));
    // 目标节点缺失：不打开新标签页、提示、链接保留
    app.link_history = LinkHistory::default();
    app.switch_tab(0, &ctx);
    app.select_only(b);
    app.map.find_mut(b).unwrap().link = Some("sub/leaf.mm#ID_missing".into());
    let tabs_before = app.tabs.entries.len();
    app.open_link(&ctx);
    assert_eq!(app.tabs.entries.len(), tabs_before);
    assert!(app
        .link_notice
        .as_deref()
        .unwrap_or("")
        .contains("找不到节点 ID"));
    assert_eq!(
        app.map.find(b).unwrap().link.as_deref(),
        Some("sub/leaf.mm#ID_missing")
    );
    app.dismiss_link_notice();
    // 目标文件缺失
    app.map.find_mut(b).unwrap().link = Some("sub/none.mm#ID_x".into());
    app.open_link(&ctx);
    assert!(app.link_notice.as_deref().unwrap_or("").contains("不存在"));
    app.dismiss_link_notice();
    // 整体移动目录后：相对跨图链接仍可跳转
    let moved = dir.join("moved");
    std::fs::rename(&app_dir, &moved).unwrap();
    app.file_path = Some(moved.join("main.mm"));
    app.map.find_mut(b).unwrap().link = Some("sub/leaf.mm#ID_leaf".into());
    let tabs_before = app.tabs.entries.len();
    app.open_link(&ctx);
    assert_eq!(app.tabs.entries.len(), tabs_before + 1);
    let moved_leaf = moved.join("sub").join("leaf.mm");
    assert!(paths_same(app.file_path.as_deref().unwrap(), &moved_leaf));
    assert!(app.map.find_by_file_id("ID_leaf").is_some());
    // 已打开的同文件标签页：跨图跳转复用标签页而不是重复打开
    app.link_history = LinkHistory::default();
    app.switch_tab(0, &ctx);
    app.select_only(b);
    app.map.find_mut(b).unwrap().link = Some("sub/leaf.mm#ID_leaf".into());
    let tabs_before = app.tabs.entries.len();
    app.open_link(&ctx);
    assert_eq!(
        app.tabs.entries.len(),
        tabs_before,
        "已打开目标应切换而非新开"
    );
    assert_eq!(app.tabs.active, 2);
    assert_eq!(app.file_path.as_deref(), Some(moved_leaf.as_path()));
    assert_eq!(app.selected, app.map.find_by_file_id("ID_leaf"));
    // 后退目标已关闭/不存在时保留历史并提示
    app.link_history = LinkHistory::default();
    app.link_back(&ctx);
    assert!(app.status.contains("没有可后退"));
    app.reset_transient_state();
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t39_箭头编辑回读与失效目标保留() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    app.select_only(a);
    app.add_arrowlink(a, b, &ctx);
    assert_eq!(app.map.find(a).unwrap().arrowlinks.len(), 1);
    let arrow0 = app.map.find(a).unwrap().arrowlinks[0].clone();
    assert_eq!(arrow0.target, Some(b));
    assert_eq!(arrow0.start_arrow.as_deref(), Some("None"));
    assert_eq!(arrow0.end_arrow.as_deref(), Some("Default"));
    assert!(
        arrow0.destination.starts_with("ID_"),
        "箭头目标应有稳定文件内 ID：{}",
        arrow0.destination
    );
    // 打开编辑窗口：预填当前属性
    app.open_arrow_editor(a, 0, &ctx);
    let mut state = app.arrow_editor.clone().expect("箭头编辑窗口应打开");
    assert_eq!(state.start_arrow, "None");
    assert_eq!(state.end_arrow, "Default");
    // 预置未知扩展属性，编辑时不得丢失
    {
        let arrow = &mut app.map.find_mut(a).unwrap().arrowlinks[0];
        arrow
            .extra_attrs
            .push(("ID".into(), "Arrow_ID_keep".into()));
        arrow.extra_attrs.push(("CUSTOM".into(), "v".into()));
    }
    app.open_arrow_editor(a, 0, &ctx);
    state = app.arrow_editor.clone().unwrap();
    state.start_arrow = "Default".into();
    state.end_arrow = "Default".into();
    state.color = "#FF0000".into();
    state.shape = "flow".into();
    state.start_inclination = "120;30".into();
    state.end_inclination = "-80;-20;".into();
    assert!(
        app.apply_arrow_editor_form(&ctx, &state),
        "status={}",
        app.status
    );
    let arrow = app.map.find(a).unwrap().arrowlinks[0].clone();
    assert_eq!(
        crate::model::ArrowDirection::from_link(&arrow),
        Some(crate::model::ArrowDirection::Both)
    );
    assert_eq!(arrow.color.as_deref(), Some("#ff0000"));
    assert_eq!(arrow.shape(), Some("FLOW"));
    assert_eq!(arrow.start_inclination(), Some((120.0, 30.0)));
    assert_eq!(arrow.end_inclination(), Some((-80.0, -20.0)));
    assert_eq!(arrow.extra_value("ID"), Some("Arrow_ID_keep"));
    assert_eq!(arrow.extra_value("CUSTOM"), Some("v"));
    assert_eq!(arrow.target, Some(b));
    assert!(arrow.destination.starts_with("ID_"));
    assert!(app.arrow_editor.is_none(), "保存成功后应关闭编辑窗口");
    // 保存并重新解析：方向/颜色/形状/控制点/未知属性回读一致
    let xml = mm::to_xml(&app.map).unwrap();
    let again = mm::parse(xml.as_bytes()).unwrap();
    let an = again.root.children.iter().find(|n| n.text == "A").unwrap();
    let arrow2 = &an.arrowlinks[0];
    assert_eq!(arrow2.start_arrow.as_deref(), Some("Default"));
    assert_eq!(arrow2.end_arrow.as_deref(), Some("Default"));
    assert_eq!(arrow2.color.as_deref(), Some("#ff0000"));
    assert_eq!(arrow2.shape(), Some("FLOW"));
    assert_eq!(arrow2.start_inclination(), Some((120.0, 30.0)));
    assert_eq!(arrow2.end_inclination(), Some((-80.0, -20.0)));
    assert_eq!(arrow2.extra_value("ID"), Some("Arrow_ID_keep"));
    assert_eq!(arrow2.extra_value("CUSTOM"), Some("v"));
    assert!(arrow2.target.is_some());
    assert!(again.save_risks().is_empty(), "{:?}", again.save_risks());
    // 非法输入：不修改、不产生撤销，保留窗口并给出提示
    app.open_arrow_editor(a, 0, &ctx);
    let undo_before = app.undo.len();
    let mut bad = app.arrow_editor.clone().unwrap();
    bad.color = "not-a-color".into();
    assert!(!app.apply_arrow_editor_form(&ctx, &bad));
    assert_eq!(app.undo.len(), undo_before);
    assert_eq!(
        app.map.find(a).unwrap().arrowlinks[0].color.as_deref(),
        Some("#ff0000")
    );
    assert!(app.arrow_editor.as_ref().unwrap().status.contains("颜色"));
    bad.color = "#ff0000".into();
    bad.start_inclination = "bad".into();
    assert!(!app.apply_arrow_editor_form(&ctx, &bad));
    assert!(app.arrow_editor.as_ref().unwrap().status.contains("控制点"));
    assert_eq!(
        app.map.find(a).unwrap().arrowlinks[0].start_inclination(),
        Some((120.0, 30.0))
    );
    // 无变化保存：不产生撤销
    app.open_arrow_editor(a, 0, &ctx);
    let same = app.arrow_editor.clone().unwrap();
    let undo_same = app.undo.len();
    assert!(!app.apply_arrow_editor_form(&ctx, &same));
    assert_eq!(app.undo.len(), undo_same);
    app.close_arrow_editor();
    // 失效目标：保留原 DESTINATION 与未知属性，计入保存风险（交 T04）
    let c = app.map.add_child(root, "C", None).unwrap();
    app.map.find_mut(c).unwrap().arrowlinks.push(ArrowLink {
        destination: "ID_gone".into(),
        target: None,
        start_arrow: Some("None".into()),
        end_arrow: Some("Default".into()),
        color: None,
        extra_attrs: vec![("ID".into(), "Arrow_ID_gone".into())],
    });
    let edit = ArrowLinkEdit {
        start_arrow: Some("Default".into()),
        end_arrow: Some("None".into()),
        color: Some("#00ff00".into()),
        shape: Some("LINE".into()),
        start_inclination: Some("10;0;".into()),
        end_inclination: None,
    };
    let undo_gone = app.undo.len();
    assert!(app.apply_arrowlink_edit(c, 0, &edit, &ctx));
    assert_eq!(app.undo.len(), undo_gone + 1);
    let gone = app.map.find(c).unwrap().arrowlinks[0].clone();
    assert_eq!(gone.target, None);
    assert_eq!(gone.destination, "ID_gone");
    assert_eq!(gone.extra_value("ID"), Some("Arrow_ID_gone"));
    assert_eq!(
        crate::model::ArrowDirection::from_link(&gone),
        Some(crate::model::ArrowDirection::Backward)
    );
    let risks = app.map.save_risks();
    assert!(risks
        .iter()
        .any(|r| r.what.contains("无法解析目标的 arrowlink") && r.count == 1));
    let xml = mm::to_xml(&app.map).unwrap();
    assert!(xml.contains("<arrowlink DESTINATION=\"ID_gone\""));
    assert!(xml.contains("SHAPE=\"LINE\""));
    assert!(xml.contains("ID=\"Arrow_ID_gone\""));
    // 撤销回到编辑前，失效目标仍在
    app.do_undo(&ctx);
    let restored = &app.map.find(c).unwrap().arrowlinks[0];
    assert_eq!(restored.end_arrow.as_deref(), Some("Default"));
    assert_eq!(restored.destination, "ID_gone");
}

#[test]
fn t42_克隆命令双向同步解除与普通复制分离() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let a1 = app.map.add_child(a, "A1", None).unwrap();
    app.select_only(a);
    // 普通 Ctrl+D 复制不建立克隆关系
    app.duplicate_selected_branch(&ctx);
    assert_eq!(app.map.root.children.len(), 2);
    assert_eq!(app.map.clone_group_count(), 0);
    assert!(!app
        .map
        .is_clone_member(app.selected.expect("复制后应选中副本")));
    // 克隆：一次撤销，选中新克隆
    app.select_only(a);
    app.map.find_mut(a).unwrap().file_id = Some("ID_A".into());
    let undo_before = app.undo.len();
    app.clone_selected_branch(&ctx);
    assert_eq!(app.map.clone_group_count(), 1);
    let clone = app.selected.expect("应选中新克隆");
    assert!(app.map.is_clone_member(clone));
    assert_eq!(app.map.clone_members_of(a).unwrap(), vec![a, clone]);
    assert_eq!(app.undo.len(), undo_before + 1);
    assert_eq!(app.map.find(clone).unwrap().children.len(), 1);
    assert_ne!(
        app.map.find(a).unwrap().file_id,
        app.map.find(clone).unwrap().file_id
    );
    // 普通复制/粘贴克隆节点：副本独立，不带克隆关系
    app.select_only(clone);
    app.copy_selected(&ctx);
    app.select_only(root);
    app.paste_into_selected(&ctx, None);
    let pasted = app.selected.expect("粘贴后应选中新节点");
    assert_ne!(pasted, clone);
    assert!(
        !app.map.is_clone_member(pasted),
        "普通复制/粘贴不应产生克隆成员"
    );
    assert_eq!(app.map.clone_group_count(), 1);
    // 编辑源子树：经 touch 自动同步到克隆
    app.select_only(a1);
    app.start_edit(a1, false, app.dirty);
    if let Some(ed) = app.editing.as_mut() {
        ed.buf = "A1改".into();
    }
    app.commit_edit(&ctx);
    assert_eq!(app.map.find(a1).unwrap().text, "A1改");
    let clone_child = app.map.find(clone).unwrap().children[0].id;
    assert_eq!(app.map.find(clone_child).unwrap().text, "A1改");
    // 编辑克隆子树：反向同步回源
    app.start_edit(clone_child, false, app.dirty);
    if let Some(ed) = app.editing.as_mut() {
        ed.buf = "克隆改".into();
    }
    app.commit_edit(&ctx);
    assert_eq!(app.map.find(clone_child).unwrap().text, "克隆改");
    assert_eq!(app.map.find(a1).unwrap().text, "克隆改");
    // 源子树新增子节点并提交：同步到克隆对应子树
    app.select_only(a1);
    app.add_child_node(&ctx);
    let new_id = app.editing.as_ref().expect("新增节点应进入编辑").id;
    if let Some(ed) = app.editing.as_mut() {
        ed.buf = "新增".into();
    }
    app.commit_edit(&ctx);
    assert_eq!(app.map.find(new_id).unwrap().text, "新增");
    let clone_node_child = app.map.find(clone).unwrap().children[0].id;
    assert_eq!(clone_node_child, clone_child, "同步保留既有成员子节点 ID");
    assert_eq!(app.map.find(clone_child).unwrap().children.len(), 1);
    assert_eq!(app.map.find(clone_child).unwrap().children[0].text, "新增");
    // 解除克隆：克隆成为独立节点，互不再同步
    app.select_only(clone);
    let undo_detach = app.undo.len();
    app.detach_clone_selected(&ctx);
    assert_eq!(app.map.clone_group_count(), 0);
    assert_eq!(app.undo.len(), undo_detach + 1);
    assert!(!app.map.is_clone_member(clone));
    app.start_edit(clone_child, false, app.dirty);
    if let Some(ed) = app.editing.as_mut() {
        ed.buf = "独立".into();
    }
    app.commit_edit(&ctx);
    assert_eq!(app.map.find(clone_child).unwrap().text, "独立");
    assert_eq!(app.map.find(a1).unwrap().text, "克隆改", "解除后不应再同步");
    // 根节点克隆失败：不保留撤销记录、不修改文档
    app.select_only(root);
    let undo_root = app.undo.len();
    let total_before = app.map.total_nodes();
    app.clone_selected_branch(&ctx);
    assert_eq!(app.undo.len(), undo_root);
    assert_eq!(app.map.total_nodes(), total_before);
    assert!(app.status.contains("根节点不能创建克隆节点"));
    // 重新建立克隆；组内成员/后代/包含成员的分支再次克隆均拒绝
    app.select_only(a);
    app.clone_selected_branch(&ctx);
    let clone2 = app.selected.expect("应选中第二克隆");
    assert_eq!(app.map.clone_group_count(), 1);
    let total_before = app.map.total_nodes();
    for id in [clone2, a1] {
        app.select_only(id);
        let undo_nested = app.undo.len();
        app.clone_selected_branch(&ctx);
        assert_eq!(app.undo.len(), undo_nested, "嵌套克隆失败不应保留撤销");
        assert_eq!(app.map.total_nodes(), total_before);
        assert_eq!(app.map.clone_group_count(), 1);
    }
    // 多成员同时被改为不同内容：touch 时解除克隆并保留各自数据，不伪装同步成功
    let c2_child = app.map.find(clone2).unwrap().children[0].id;
    app.map.find_mut(a1).unwrap().text = "左侧独立".into();
    app.map.find_mut(c2_child).unwrap().text = "右侧独立".into();
    app.touch();
    assert_eq!(app.map.clone_group_count(), 0);
    assert!(app.clone_notice.as_deref().unwrap_or("").contains("解除"));
    assert_eq!(app.map.find(a1).unwrap().text, "左侧独立");
    assert_eq!(app.map.find(c2_child).unwrap().text, "右侧独立");
    // 保存后重开：克隆关系不持久化，但每个成员都保留完整独立数据
    let xml = mm::to_xml(&app.map).unwrap();
    assert!(!xml.to_ascii_lowercase().contains("clone"));
    let reopened = mm::parse(xml.as_bytes()).unwrap();
    assert_eq!(reopened.clone_group_count(), 0);
    // 源 A 及其子树与克隆 A 的子树都完整写出（按文档顺序：源、克隆、后续副本/粘贴）
    assert_eq!(reopened.root.children[0].children[0].text, "左侧独立");
    assert_eq!(reopened.root.children[1].children[0].text, "右侧独立");
    assert_eq!(
        reopened.root.children[1].children[0].children[0].text,
        "新增"
    );
}

#[test]
fn t42_克隆同步一次撤销并保留克隆关系() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let a1 = app.map.add_child(a, "A1", None).unwrap();
    app.select_only(a);
    app.clone_selected_branch(&ctx);
    let clone = app.selected.unwrap();
    let clone_child = app.map.find(clone).unwrap().children[0].id;
    // 编辑源子节点并提交（一次撤销记录；自动同步到克隆）
    app.start_edit(a1, false, app.dirty);
    if let Some(ed) = app.editing.as_mut() {
        ed.buf = "第一次".into();
    }
    let undo_before = app.undo.len();
    app.commit_edit(&ctx);
    assert_eq!(app.undo.len(), undo_before + 1);
    assert_eq!(app.map.find(a1).unwrap().text, "第一次");
    assert_eq!(app.map.find(clone_child).unwrap().text, "第一次");
    // 一次撤销：源与克隆都恢复，克隆组与成员保持不变
    app.do_undo(&ctx);
    assert_eq!(app.map.find(a1).unwrap().text, "A1");
    assert_eq!(app.map.find(clone_child).unwrap().text, "A1");
    assert_eq!(app.map.clone_group_count(), 1);
    assert_eq!(app.map.clone_members_of(a).unwrap(), vec![a, clone]);
    // 撤销后再次编辑仍能同步（基线一致）
    app.start_edit(a1, false, app.dirty);
    if let Some(ed) = app.editing.as_mut() {
        ed.buf = "第二次".into();
    }
    app.commit_edit(&ctx);
    assert_eq!(app.map.find(clone_child).unwrap().text, "第二次");
    // 重做/撤销来回切换不破坏克隆组
    app.do_undo(&ctx);
    app.do_redo(&ctx);
    assert_eq!(app.map.find(a1).unwrap().text, "第二次");
    assert_eq!(app.map.find(clone_child).unwrap().text, "第二次");
    assert_eq!(app.map.clone_group_count(), 1);
}

#[test]
fn t38_t39_链接确认链接管理与箭头编辑窗口可渲染() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    app.map.find_mut(a).unwrap().link = Some("https://example.com/x".into());
    app.map.find_mut(a).unwrap().extra_links = vec!["#ID_B".into()];
    app.map.find_mut(b).unwrap().file_id = Some("ID_B".into());
    app.map.find_mut(a).unwrap().arrowlinks.push(ArrowLink {
        destination: "ID_B".into(),
        target: Some(b),
        start_arrow: Some("None".into()),
        end_arrow: Some("Default".into()),
        color: Some("#2563eb".into()),
        extra_attrs: vec![("SHAPE".into(), "CUBIC_CURVE".into())],
    });
    app.select_only(a);
    let input = || eframe::egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 700.0))),
        ..Default::default()
    };
    // 1) 外部链接确认窗口
    app.open_link(&ctx);
    assert!(app.pending_link_open.is_some());
    let out = ctx.run(input(), |ctx| app.link_windows(ctx));
    assert!(!out.shapes.is_empty(), "外部资源确认窗口应产生绘制内容");
    app.cancel_link_open(&ctx);
    // 2) 链接管理窗口
    app.open_link_editor(&ctx);
    let out = ctx.run(input(), |ctx| app.link_windows(ctx));
    assert!(!out.shapes.is_empty(), "链接管理窗口应产生绘制内容");
    app.close_link_editor();
    // 3) 箭头编辑窗口
    app.open_arrow_editor(a, 0, &ctx);
    let out = ctx.run(input(), |ctx| app.link_windows(ctx));
    assert!(!out.shapes.is_empty(), "箭头编辑窗口应产生绘制内容");
    app.close_arrow_editor();
    // 4) 缺失目标提示窗口
    app.link_notice = Some("当前导图中找不到节点 ID「ID_missing」".into());
    let out = ctx.run(input(), |ctx| app.link_windows(ctx));
    assert!(!out.shapes.is_empty(), "链接提示窗口应产生绘制内容");
    app.dismiss_link_notice();
}

#[test]
fn t38_t42_链接后退与克隆快捷键() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    app.map.find_mut(a).unwrap().file_id = Some("ID_A".into());
    app.map.find_mut(b).unwrap().file_id = Some("ID_B".into());
    app.map.find_mut(a).unwrap().link = Some("#ID_B".into());
    app.select_only(a);
    app.open_link(&ctx);
    assert_eq!(app.selected, Some(b));
    let ctrl_shift = eframe::egui::Modifiers {
        command: true,
        shift: true,
        ..Default::default()
    };
    // Ctrl+Shift+← / → 链接后退 / 前进
    run_shortcuts(
        &mut app,
        &ctx,
        vec![key_event(eframe::egui::Key::ArrowLeft)],
        ctrl_shift,
    );
    assert_eq!(app.selected, Some(a));
    run_shortcuts(
        &mut app,
        &ctx,
        vec![key_event(eframe::egui::Key::ArrowRight)],
        ctrl_shift,
    );
    assert_eq!(app.selected, Some(b));
    // Ctrl+Shift+D 创建克隆；Ctrl+D 仍为普通复制（不建立克隆关系）
    app.select_only(a);
    run_shortcuts(
        &mut app,
        &ctx,
        vec![key_event(eframe::egui::Key::D)],
        ctrl_shift,
    );
    assert_eq!(app.map.clone_group_count(), 1);
    assert!(app
        .map
        .is_clone_member(app.selected.expect("克隆后应选中新节点")));
    app.select_only(a);
    let ctrl = eframe::egui::Modifiers {
        command: true,
        ..Default::default()
    };
    run_shortcuts(&mut app, &ctx, vec![key_event(eframe::egui::Key::D)], ctrl);
    assert_eq!(app.map.clone_group_count(), 1);
    assert!(!app
        .map
        .is_clone_member(app.selected.expect("普通复制后应选中副本")));
}
