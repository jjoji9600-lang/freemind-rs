//! app.rs 的测试模块（由原 app.rs 内联测试迁出，按功能拆分见子模块）。

use super::*;

fn test_app() -> FreemindApp {
    let map = MindMap::with_root_text("根");
    let total = map.total_nodes();
    let visible = map.visible_nodes();
    FreemindApp {
        time_baseline: map.clone(),
        map,
        style: LayoutStyle::default(),
        layout: Layout::default(),
        layout_cache: LayoutCache::default(),
        minimap_cache: None,
        outline_cache: None,
        layout_rev: 0,
        map_rev: 1,
        layout_editing: None,
        layout_font_epoch: 0,
        view: View {
            pan: Vec2::ZERO,
            zoom: 1.0,
        },
        selected: Some(1),
        multi_selected: vec![1],
        selection_anchor: Some(1),
        editing: None,
        drag: None,
        marquee: None,
        touch_gesture_suppress: false,
        drop_target: None,
        linking_from: None,
        clipboard: Vec::new(),
        clipboard_text: None,
        undo: UndoStack::new(),
        redo: UndoStack::new(),
        file_path: None,
        dirty: false,
        status: String::new(),
        status_until: 0.0,
        show_help: false,
        show_about: false,
        show_close_dialog: false,
        show_icon_picker: false,
        allow_close: false,
        export_dialog: None,
        print_dialog: None,
        pending_png: None,
        png_need_frame: false,
        note_editor: None,
        rich_editor: None,
        attr_editor: AttributeEditor::default(),
        image_viewer: None,
        show_resources: false,
        pending_cleanup: None,
        note_panel: NotePanelState::default(),
        pending_save: None,
        backup_root: None,
        draft_recovery: None,
        history_view: None,
        drafts_scanned: false,
        disk_state: None,
        doc_lock: None,
        other_instance: false,
        pending_conflict: None,
        pending_keep_delete: None,
        pending_merge: None,
        search: SearchState::default(),
        filter: FilterState::default(),
        link_history: LinkHistory::default(),
        link_editor: None,
        pending_link_open: None,
        link_notice: None,
        arrow_editor: None,
        clone_notice: None,
        // 测试默认固定简体中文界面，状态栏/提示断言不依赖宿主机语言；
        // 系统语言识别与界面语言切换由 T73 专门用例显式覆盖。
        prefs: AppPrefs {
            language: Language::ZhCn,
            ..AppPrefs::default()
        },
        color_inputs: StyleColorInputs::default(),
        style_brush: None,
        show_preferences: false,
        prefs_edit: None,
        prefs_issues: Vec::new(),
        prefs_msg: String::new(),
        prefs_shortcut_target: CommandId::OpenPreferences,
        prefs_shortcut_input: String::new(),
        palette: None,
        canvas: Rect::NOTHING,
        fit_pending: false,
        ensure_visible_pending: None,
        center_node_pending: None,
        font_loaded: None,
        cached_title: String::new(),
        cached_total_nodes: total,
        cached_visible_nodes: visible,
        last_autosave_time: 0.0,
        last_autosave_rev: 1,
        last_history_time: 0.0,
        last_history_rev: 1,
        // 测试默认把会话文件写到 target 目录，避免覆盖真实用户会话。
        tabs: Tabs {
            session_path_override: Some(
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("target")
                    .join(format!("session-test-{}.json", std::process::id())),
            ),
            ..Tabs::default()
        },
        async_tasks: AsyncTasks::new(),
        initial_path: None,
        focus_root: None,
        focus_view_backup: None,
        path_only: None,
        fold_restore: None,
        fullscreen: false,
        view_projection: None,
        view_projection_key: None,
        outline_mode: false,
        outline_pending_focus: None,
        outline_batch_note_open: false,
        outline_batch_note: String::new(),
    }
}

#[test]
fn 围绕触点的缩放保持交点并限幅() {
    use eframe::egui::{pos2, vec2};

    let mut app = test_app();
    let canvas = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0));
    app.view = View {
        pan: vec2(37.0, -19.0),
        zoom: 1.0,
    };
    let pointer = pos2(610.0, 140.0);
    let before = app.view.to_world(canvas, pointer);
    app.zoom_about(pointer, canvas, 1.5);
    assert!((app.view.zoom - 1.5).abs() < 1e-5);
    let after = app.view.to_world(canvas, pointer);
    assert!(
        (after - before).length() < 1e-3,
        "缩放应围绕双指中心保持世界坐标不动：before={before:?} after={after:?}"
    );

    // 缩放上下限与非法倍率不应破坏视图。
    app.zoom_about(pointer, canvas, 100.0);
    assert!((app.view.zoom - 4.0).abs() < 1e-5);
    app.zoom_about(pointer, canvas, 0.001);
    assert!((app.view.zoom - 0.15).abs() < 1e-5);
    let zoom = app.view.zoom;
    let pan = app.view.pan;
    app.zoom_about(pointer, canvas, f32::NAN);
    app.zoom_about(pointer, canvas, 0.0);
    app.zoom_about(pointer, canvas, -1.0);
    assert_eq!(app.view.zoom, zoom);
    assert_eq!(app.view.pan, pan);
}

#[test]
fn 富文本保存与降级为纯文本() {
    let ctx = Context::default();
    let mut app = test_app();
    let id = app.map.root.id;
    app.apply_rich_edit(
        id,
        "<b>粗体</b> 和 <font color=\"#ff0000\">红字</font>",
        &ctx,
    );
    let n = app.map.find(id).unwrap();
    assert_eq!(n.text, "粗体 和 红字");
    let html = n.rich_html.as_deref().unwrap();
    assert!(html.starts_with("<html><head></head><body>"));
    assert!(html.contains("<b>粗体</b>"));
    assert_eq!(app.undo.len(), 1);
    assert!(app.dirty);
    // 无格式内容应降级为纯文本
    app.apply_rich_edit(id, "普通文字", &ctx);
    let n = app.map.find(id).unwrap();
    assert_eq!(n.text, "普通文字");
    assert!(n.rich_html.is_none());
    assert_eq!(app.undo.len(), 2);
    // 已经是纯文本时转为纯文本不应新增撤销
    app.convert_rich_to_plain(id, &ctx);
    assert_eq!(app.undo.len(), 2);
}

#[test]
fn 插入富文本图片会复制到images目录() {
    let mut app = test_app();
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join(format!("rich-copy-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let map_dir = base.join("map");
    std::fs::create_dir_all(&map_dir).unwrap();
    let src = base.join("photo.png");
    std::fs::write(&src, b"fake-png-bytes").unwrap();
    // 未保存的地图（T29）：图片暂存在内存，返回待保存引用（保存时生成相对路径）
    let abs = app.rich_image_src(&src).unwrap();
    assert!(abs.starts_with(crate::media::PENDING_PREFIX));
    assert!(crate::media::pending_image_bytes(&abs).is_some());
    // 已保存的地图：复制到 images/ 并返回相对路径
    app.file_path = Some(map_dir.join("demo.mm"));
    let rel = app.rich_image_src(&src).unwrap();
    assert_eq!(rel, "images/photo.png");
    assert_eq!(
        std::fs::read(map_dir.join("images/photo.png")).unwrap(),
        b"fake-png-bytes"
    );
    // 重名自动加序号
    let rel2 = app.rich_image_src(&src).unwrap();
    assert_eq!(rel2, "images/photo-1.png");
    assert!(map_dir.join("images/photo-1.png").exists());
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn t02_备注编辑需确认且不覆盖标题富文本() {
    let ctx = Context::default();
    let mut app = test_app();
    let id = app.map.root.id;
    app.map.root.text = "标题".into();
    app.map.root.rich_html = Some(
            "<html><head><style>p { color: red; }</style></head><body class=\"b\"><p><b>标题</b></p></body></html>"
                .into(),
        );
    app.map.root.note = Some("第一条".into());
    app.map.root.note_html = Some(
            "<html><head><style>p{color:red}</style></head><body><ul><li>第一条</li></ul></body></html>"
                .into(),
        );
    assert!(app.note_edit_loses_formatting(id, "改后的备注"));
    assert!(!app.note_edit_loses_formatting(id, "第一条"));
    // 未确认：不修改任何内容，也不产生撤销记录
    assert!(!app.apply_note_edit(id, "改后的备注", "https://example.com", false, &ctx));
    assert_eq!(app.map.root.note.as_deref(), Some("第一条"));
    assert!(app.map.root.note_html.as_deref().unwrap().contains("<ul>"));
    assert!(app
        .map
        .root
        .rich_html
        .as_deref()
        .unwrap()
        .contains("<b>标题</b>"));
    assert_eq!(app.undo.len(), 0);
    // 确认后：备注更新，保留 head，正文重新生成；标题富文本不受影响
    assert!(app.apply_note_edit(id, "改后的备注", "https://example.com", true, &ctx));
    let n = app.map.find(id).unwrap();
    assert_eq!(n.note.as_deref(), Some("改后的备注"));
    let note_html = n.note_html.as_deref().unwrap();
    assert!(note_html.contains("<style>p{color:red}</style>"));
    assert!(note_html.contains("<p>改后的备注</p>"));
    assert!(!note_html.contains("<ul>"));
    assert_eq!(n.link.as_deref(), Some("https://example.com"));
    assert!(n.rich_html.as_deref().unwrap().contains("<b>标题</b>"));
    assert_eq!(app.undo.len(), 1);
    // 改标题富文本：保留 head，不动备注
    app.apply_rich_edit(id, "<p><i>新标题</i></p>", &ctx);
    let n = app.map.find(id).unwrap();
    let node_html = n.rich_html.as_deref().unwrap();
    assert!(node_html.contains("<style>p { color: red; }</style>"));
    assert!(node_html.contains("<body class=\"b\">"));
    assert!(node_html.contains("<i>新标题</i>"));
    assert_eq!(n.note.as_deref(), Some("改后的备注"));
    assert!(n
        .note_html
        .as_deref()
        .unwrap()
        .contains("<p>改后的备注</p>"));
}

#[test]
fn t04_有损保存默认拦截且可取消或另存副本() {
    let ctx = Context::default();
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join(format!("save-risk-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("demo.mm");
    let risky_xml = r####"<map version="1.0.1"><node TEXT="根"><font COLOR="#ff0000"/><arrowlink DESTINATION="ID_missing"/></node></map>"####;
    let mut app = test_app();
    app.map = mm::parse(risky_xml.as_bytes()).unwrap();
    app.selected = Some(app.map.root.id);
    app.file_path = Some(path.clone());
    std::fs::write(&path, b"ORIGINAL").unwrap();
    app.dirty = true;

    // 有风险：进入待确认，不写文件，脏状态不变
    assert!(!app.save_document(&ctx));
    assert!(app.pending_save.is_some());
    assert_eq!(app.pending_save.as_ref().unwrap().risks.len(), 2);
    assert_eq!(std::fs::read(&path).unwrap(), b"ORIGINAL");
    assert!(app.dirty);
    // 取消：原文件字节不变，脏状态保留
    app.cancel_pending_save(&ctx);
    assert!(app.pending_save.is_none());
    assert_eq!(std::fs::read(&path).unwrap(), b"ORIGINAL");
    assert!(app.dirty);
    // 另存副本：原文件不动，当前文档切换到副本
    assert!(!app.save_document(&ctx));
    let copy = dir.join("copy.mm");
    // 不允许把“副本”写回同一路径（应保留待确认状态）
    assert!(!app.confirm_pending_save_as(&path, &ctx));
    assert!(app.pending_save.is_some());
    assert!(app.confirm_pending_save_as(&copy, &ctx));
    assert_eq!(std::fs::read(&path).unwrap(), b"ORIGINAL");
    let copy_text = std::fs::read_to_string(&copy).unwrap();
    assert!(copy_text.contains("TEXT=\"根\""));
    assert!(copy_text.contains("<arrowlink DESTINATION=\"ID_missing\""));
    assert_eq!(app.file_path.as_deref(), Some(copy.as_path()));
    assert!(!app.dirty);
    // 无法解析的箭头仍会提示；解析阶段的 font 未知属性风险已随写入清除
    let risks = app.map.save_risks();
    assert!(!risks.iter().any(|r| r.what.contains("font 的未知属性")));
    assert!(risks
        .iter()
        .any(|r| r.what.contains("无法解析目标的 arrowlink")));
    // 明确确认覆盖：写入副本路径
    assert!(!app.save_document(&ctx));
    assert!(app.pending_save.is_some());
    assert!(app.confirm_pending_save(&ctx));
    assert!(app.pending_save.is_none());
    // 无风险文件照常直接保存
    let clean_xml = r#"<map version="1.0.1"><node TEXT="干净"/></map>"#;
    app.map = mm::parse(clean_xml.as_bytes()).unwrap();
    app.file_path = Some(path.clone());
    app.dirty = true;
    std::fs::write(&path, b"OLD").unwrap();
    assert!(app.save_document(&ctx));
    assert!(app.pending_save.is_none());
    assert!(std::fs::read_to_string(&path).unwrap().contains("干净"));
    assert!(!app.dirty);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn 链接协议白名单校验() {
    assert!(is_safe_link("https://example.com/path?a=1"));
    assert!(is_safe_link("HTTP://example.com"));
    assert!(is_safe_link("mailto:user@example.com"));
    assert!(!is_safe_link("file:///C:/Windows/System32/calc.exe"));
    assert!(!is_safe_link("calc.exe"));
    assert!(!is_safe_link("javascript:alert(1)"));
    assert!(!is_safe_link("https://example.com\nfoo"));
    assert!(!is_safe_link("   "));
}

#[test]
fn 新建节点提交只产生一条撤销记录且取消不污染状态() {
    let ctx = Context::default();
    let mut app = test_app();

    app.add_child_node(&ctx);
    assert_eq!(app.map.total_nodes(), 2);
    assert_eq!(app.undo.len(), 1);
    app.cancel_edit(&ctx);
    assert_eq!(app.map.total_nodes(), 1);
    assert_eq!(app.undo.len(), 0);
    assert!(!app.dirty);

    app.add_child_node(&ctx);
    if let Some(ed) = app.editing.as_mut() {
        ed.buf = "新节点".to_string();
    }
    app.commit_edit(&ctx);
    assert_eq!(app.map.total_nodes(), 2);
    assert_eq!(app.undo.len(), 1);
    assert!(app.dirty);

    app.do_undo(&ctx);
    assert_eq!(app.map.total_nodes(), 1);
    assert_eq!(app.undo.len(), 0);
}

#[test]
fn 兄弟排序与子树粘贴和搜索跳转() {
    let ctx = Context::default();
    let mut app = test_app();
    let a = app.map.add_child(1, "甲", None).unwrap();
    let b = app.map.add_child(1, "乙", None).unwrap();
    let a1 = app.map.add_child(a, "关键子项", None).unwrap();
    app.map.find_mut(a).unwrap().folded = true;

    // 兄弟上移：乙 -> 甲 之前
    app.selected = Some(b);
    app.move_selected_sibling(&ctx, -1);
    let order: Vec<&str> = app
        .map
        .root
        .children
        .iter()
        .map(|c| c.text.as_str())
        .collect();
    assert_eq!(order, vec!["乙", "甲"]);

    // 内部复制子树并粘贴到乙下面
    app.selected = Some(a);
    app.copy_selected(&ctx);
    app.selected = Some(b);
    app.paste_into_selected(&ctx, None);
    assert_eq!(app.map.find(b).unwrap().children.len(), 1);
    assert_eq!(
        app.map.find(b).unwrap().children[0].children[0].text,
        "关键子项"
    );

    // 外部缩进大纲粘贴
    app.selected = Some(b);
    app.paste_into_selected(&ctx, Some("- 外来1\n  - 外来1.1"));
    assert_eq!(app.map.find(b).unwrap().children.len(), 2);

    // 搜索并跳转展开折叠祖先
    app.search.query = "关键".into();
    app.refresh_search(true);
    assert!(!app.search.matches.is_empty());
    app.jump_to_node(a1);
    assert!(!app.map.find(a).unwrap().folded);
    assert_eq!(app.selected, Some(a1));
}

#[test]
fn 原子写文件覆盖成功且不留临时文件() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join(format!("test-atomic-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("test.mm");
    write_file_atomic(&file, b"v1").unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), b"v1");
    write_file_atomic(&file, b"v2-updated").unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), b"v2-updated");
    let entries: Vec<_> = std::fs::read_dir(&dir).unwrap().collect();
    assert_eq!(entries.len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t07_层级命令产生单次撤销且无效操作不产生撤销() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    let b1 = app.map.add_child(b, "B1", None).unwrap();
    app.map.find_mut(b).unwrap().file_id = Some("ID_b".into());
    let before = mm::to_xml(&app.map).unwrap();

    // 根节点上的三个层级命令都无效，不产生撤销
    app.selected = Some(root);
    app.promote_selected(&ctx);
    app.demote_selected(&ctx);
    app.insert_parent_node(&ctx);
    assert!(app.undo.is_empty());
    assert!(app.editing.is_none());
    assert_eq!(mm::to_xml(&app.map).unwrap(), before);

    // 根的直接子节点不能升一级
    app.selected = Some(a);
    app.promote_selected(&ctx);
    assert!(app.undo.is_empty());

    // 降一级：B 挂到 A 下；一次撤销恢复
    app.selected = Some(b);
    app.demote_selected(&ctx);
    assert_eq!(app.undo.len(), 1);
    assert_eq!(app.map.root.children.len(), 1);
    assert_eq!(app.map.root.children[0].children.len(), 1);
    assert_eq!(app.map.find(b).unwrap().file_id.as_deref(), Some("ID_b"));
    app.do_undo(&ctx);
    assert!(app.undo.is_empty());
    assert_eq!(mm::to_xml(&app.map).unwrap(), before);

    // 升一级：B1 成为根的兄弟（排在父节点 B 之后）
    app.selected = Some(b1);
    app.promote_selected(&ctx);
    assert_eq!(app.undo.len(), 1);
    assert!(app.map.find(b).unwrap().children.is_empty());
    assert_eq!(app.map.parent_of(b1), Some(root));
    app.do_undo(&ctx);
    assert_eq!(mm::to_xml(&app.map).unwrap(), before);

    // 插入父节点：提交编辑后只占一条撤销；节点 ID 保留
    app.selected = Some(b);
    app.undo.clear();
    app.redo.clear();
    app.dirty = false;
    app.insert_parent_node(&ctx);
    assert_eq!(app.undo.len(), 1);
    assert!(app.editing.is_some());
    let wrapper_id = app.editing.as_ref().unwrap().id;
    assert_eq!(app.map.parent_of(b), Some(wrapper_id));
    assert_eq!(app.map.find(wrapper_id).unwrap().text, "");
    app.editing.as_mut().unwrap().buf = "新父".into();
    app.commit_edit(&ctx);
    assert!(app.editing.is_none());
    assert_eq!(app.map.find(wrapper_id).unwrap().text, "新父");
    assert_eq!(app.map.find(b).unwrap().file_id.as_deref(), Some("ID_b"));
    assert_eq!(app.undo.len(), 1);
    app.do_undo(&ctx);
    assert_eq!(mm::to_xml(&app.map).unwrap(), before);
}

#[test]
fn t07_插入父节点取消编辑回滚且不污染状态() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let before = mm::to_xml(&app.map).unwrap();
    let dirty_before = app.dirty;
    app.selected = Some(a);
    app.insert_parent_node(&ctx);
    assert!(app.editing.is_some());
    assert_eq!(app.undo.len(), 1);
    assert!(app.dirty);
    app.cancel_edit(&ctx);
    assert!(app.editing.is_none());
    assert!(app.undo.is_empty());
    assert_eq!(app.dirty, dirty_before);
    assert_eq!(mm::to_xml(&app.map).unwrap(), before);
    assert_eq!(app.selected, Some(root));
    assert_eq!(app.map.root.children.len(), 1);
    assert_eq!(app.map.root.children[0].id, a);
}

/// 测试辅助：给节点设置显式文件内 ID（历史对比/复制/保序测试共用）。
fn set_file_id(app: &mut FreemindApp, id: crate::model::NodeId, file_id: &str) {
    app.map.find_mut(id).unwrap().file_id = Some(file_id.to_string());
}

/// 测试辅助：构造单键按下事件（T16 快捷键测试）。
fn key_event(key: eframe::egui::Key) -> eframe::egui::Event {
    eframe::egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: eframe::egui::Modifiers::default(),
    }
}

/// 测试辅助：注入一帧输入事件并调用全局快捷键处理（T16）。
fn run_shortcuts(
    app: &mut FreemindApp,
    ctx: &Context,
    events: Vec<eframe::egui::Event>,
    modifiers: eframe::egui::Modifiers,
) {
    let raw = eframe::egui::RawInput {
        events,
        modifiers,
        focused: true,
        ..Default::default()
    };
    let _ = ctx.run(raw, |ctx| app.handle_shortcuts(ctx));
}

fn t15_dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join(format!("t15-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// 列出测试备份目录下的 .mm 文件（忽略 locks 子目录与 .meta 元数据）。
fn backup_mm_files(dir: &std::path::Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(dir.join("backups")) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().and_then(|s| s.to_str()) == Some("mm"))
        .collect();
    files.sort();
    files
}

#[test]
fn t15_替换失败保留旧内容并清理临时文件() {
    let dir = t15_dir("replace-fail");
    let target = dir.join("demo.mm");
    // 目标位置被目录占据时 rename 一定失败，用来模拟“替换失败”。
    std::fs::create_dir(&target).unwrap();
    std::fs::write(target.join("keep.txt"), b"old-content").unwrap();
    assert!(write_file_atomic(&target, b"NEW").is_err());
    assert!(target.is_dir());
    assert_eq!(
        std::fs::read(target.join("keep.txt")).unwrap(),
        b"old-content"
    );
    assert_eq!(
        std::fs::read_dir(&dir).unwrap().count(),
        1,
        "失败后应清理临时文件"
    );
    std::fs::remove_dir_all(&target).unwrap();
    write_file_atomic(&target, b"NEW").unwrap();
    assert_eq!(std::fs::read(&target).unwrap(), b"NEW");
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(windows)]
#[test]
fn t15_替换权限被占用时旧文件不被直接覆盖且可重试() {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_SHARE_READ: u32 = 0x1;
    const FILE_SHARE_WRITE: u32 = 0x2;
    let dir = t15_dir("replace-locked");
    let target = dir.join("demo.mm");
    write_file_atomic(&target, b"OLD").unwrap();
    // 打开的句柄允许读写但不允许删除/改名，使 rename 替换失败。
    let held = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .open(&target)
        .unwrap();
    let res = write_file_atomic(&target, b"NEW");
    assert!(res.is_err(), "目标被占用时替换应失败");
    drop(held);
    assert_eq!(std::fs::read(&target).unwrap(), b"OLD");
    assert_eq!(
        std::fs::read_dir(&dir).unwrap().count(),
        1,
        "失败后应清理临时文件"
    );
    write_file_atomic(&target, b"NEW").unwrap();
    assert_eq!(std::fs::read(&target).unwrap(), b"NEW");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(windows)]
#[allow(clippy::permissions_set_readonly_false)] // Windows 测试中用于恢复只读属性，不涉及 Unix 权限放宽
#[test]
fn t15_只读目标失败后保持原文件且可重试() {
    let dir = t15_dir("readonly");
    let target = dir.join("demo.mm");
    write_file_atomic(&target, b"OLD").unwrap();
    let mut perms = std::fs::metadata(&target).unwrap().permissions();
    perms.set_readonly(true);
    std::fs::set_permissions(&target, perms).unwrap();
    let res = write_file_atomic(&target, b"NEW");
    assert!(res.is_err(), "只读目标应替换失败");
    assert_eq!(std::fs::read(&target).unwrap(), b"OLD");
    assert_eq!(
        std::fs::read_dir(&dir).unwrap().count(),
        1,
        "失败后应清理临时文件"
    );
    let mut perms = std::fs::metadata(&target).unwrap().permissions();
    perms.set_readonly(false);
    std::fs::set_permissions(&target, perms).unwrap();
    write_file_atomic(&target, b"NEW").unwrap();
    assert_eq!(std::fs::read(&target).unwrap(), b"NEW");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t15_写入失败保持脏状态并可重试() {
    let ctx = Context::default();
    let dir = t15_dir("save-fail");
    let mut app = test_app();
    let missing = dir.join("不存在的目录").join("demo.mm");
    app.file_path = Some(missing.clone());
    app.map.root.text = "待保存内容".into();
    app.dirty = true;
    assert!(!app.save_document(&ctx));
    assert!(app.dirty, "写入失败后必须保持未保存状态");
    assert!(app.pending_save.is_none());
    assert!(app.status.contains("写入失败"));
    assert!(!missing.exists());
    let ok_path = dir.join("demo.mm");
    app.file_path = Some(ok_path.clone());
    assert!(app.save_document(&ctx));
    assert!(!app.dirty);
    assert!(app.status.contains("已保存"));
    let saved = std::fs::read_to_string(&ok_path).unwrap();
    assert!(saved.contains("待保存内容"));
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t15_切换文件保留旧文件并加载新文件() {
    let ctx = Context::default();
    let dir = t15_dir("switch");
    let a = dir.join("a.mm");
    let b = dir.join("b.mm");
    let a_xml = r#"<map version="1.0.1"><node TEXT="旧文件"/></map>"#;
    let b_xml = r#"<map version="1.0.1"><node TEXT="新文件"/></map>"#;
    write_file_atomic(&a, a_xml.as_bytes()).unwrap();
    write_file_atomic(&b, b_xml.as_bytes()).unwrap();
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.file_path = Some(a.clone());
    app.map.root.text = "未保存修改".into();
    app.dirty = true;
    app.open_path_with_backup(&b, &ctx);
    // 切换文件不修改两个磁盘文件；新文件加载成功
    assert_eq!(std::fs::read_to_string(&a).unwrap(), a_xml);
    assert_eq!(std::fs::read_to_string(&b).unwrap(), b_xml);
    assert_eq!(app.file_path.as_deref(), Some(b.as_path()));
    assert_eq!(app.map.root.text, "新文件");
    assert!(!app.dirty);
    // 切换前备份未保存内容；备份目录通过 backup_root 指向可写测试目录
    let marker = "旧内容备份到 ";
    let start = app.status.find(marker).expect("切换时应提示旧内容备份路径") + marker.len();
    let backup_path = PathBuf::from(app.status[start..].trim_end_matches('）'));
    assert!(backup_path.starts_with(dir.join("backups")));
    let backup_xml = std::fs::read_to_string(&backup_path).expect("备份文件应可读");
    assert!(backup_xml.contains("未保存修改"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t15_临时文件名可识别() {
    let dir = t15_dir("temp-name");
    let target = dir.join("demo.mm");
    let tmp = atomic_temp_path(&target);
    let name = tmp
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    assert_eq!(tmp.parent(), Some(dir.as_path()));
    assert!(
        name.starts_with(".demo.mm.tmp-"),
        "临时文件名应可识别：{name}"
    );
    assert!(
        name.contains(&format!("-{}-", std::process::id())),
        "临时文件名应带进程号：{name}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t15_关闭取消与保存失败都不会关闭窗口() {
    let ctx = Context::default();
    let dir = t15_dir("close-cancel");
    let path = dir.join("demo.mm");
    let original = r#"<map version="1.0.1"><node TEXT="磁盘原内容"/></map>"#;
    write_file_atomic(&path, original.as_bytes()).unwrap();
    let mut app = test_app();
    app.file_path = Some(path.clone());
    app.map.root.text = "未保存修改".into();
    app.dirty = true;

    // 取消退出：窗口保持打开，脏状态与磁盘文件不变
    app.show_close_dialog = true;
    app.cancel_close_dialog(&ctx);
    assert!(!app.show_close_dialog);
    assert!(!app.allow_close);
    assert!(app.dirty);
    assert_eq!(app.status, "已取消退出，未保存修改仍在");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), original);

    // 保存并退出但写入失败：窗口不关闭，仍保持脏状态
    app.file_path = Some(dir.join("不存在的目录").join("demo.mm"));
    app.show_close_dialog = true;
    assert!(!app.close_after_save(&ctx));
    assert!(!app.allow_close);
    assert!(app.show_close_dialog);
    assert!(app.dirty);
    assert!(app.status.contains("写入失败"));

    // 改到有效路径后保存并退出成功
    app.file_path = Some(path.clone());
    assert!(app.close_after_save(&ctx));
    assert!(app.allow_close);
    assert!(!app.show_close_dialog);
    assert!(!app.dirty);
    let saved = std::fs::read_to_string(&path).unwrap();
    assert!(saved.contains("未保存修改"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t13_时间格式化为utc() {
    let at = |secs: u64| std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs);
    assert_eq!(format_system_time_utc(at(0)), "1970-01-01 00:00:00 UTC");
    assert_eq!(
        format_system_time_utc(at(1_700_000_000)),
        "2023-11-14 22:13:20 UTC"
    );
    assert_eq!(
        format_system_time_utc(at(1_709_164_800)),
        "2024-02-29 00:00:00 UTC"
    );
}

#[test]
fn t13_草稿扫描区分已命名未命名与旧备份() {
    let ctx = Context::default();
    let dir = t15_dir("draft-sources");
    let backups = dir.join("backups");
    let named_path = dir.join("named.mm");
    let mut writer = test_app();
    writer.backup_root = Some(backups.clone());
    writer.file_path = Some(named_path.clone());
    writer.map.root.text = "命名草稿根".into();
    writer.dirty = true;
    let named_backup = writer.backup_current(&ctx).unwrap();

    let mut unnamed = test_app();
    unnamed.backup_root = Some(backups.clone());
    unnamed.map.root.text = "未命名草稿根".into();
    unnamed.dirty = true;
    let unnamed_backup = unnamed.backup_current(&ctx).unwrap();
    assert_ne!(named_backup, unnamed_backup);

    // 旧版备份没有元数据，仍应被列出，来源标记为未知
    let legacy = backups.join("autosave.mm");
    std::fs::write(
        &legacy,
        r#"<map version="1.0.1"><node TEXT="旧备份根"/></map>"#,
    )
    .unwrap();

    let entries = writer.scan_drafts();
    assert_eq!(entries.len(), 3);
    let named_entry = entries
        .iter()
        .find(|e| e.path == named_backup)
        .expect("应列出已命名文档草稿");
    assert_eq!(named_entry.source, DraftSource::Named(named_path.clone()));
    assert_eq!(named_entry.source.short_label(), "named.mm");
    assert!(named_entry.source_label().contains("named.mm"));
    assert!(named_entry.preview.contains("命名草稿根"));
    assert!(named_entry.valid);
    assert_eq!(named_entry.nodes, 1);
    assert!(named_entry.modified_label.ends_with("UTC"));
    let unnamed_entry = entries
        .iter()
        .find(|e| e.path == unnamed_backup)
        .expect("应列出未命名文档草稿");
    assert_eq!(unnamed_entry.source, DraftSource::Unnamed);
    assert_eq!(unnamed_entry.source.short_label(), "未命名文档");
    assert!(unnamed_entry.preview.contains("未命名草稿根"));
    let legacy_entry = entries
        .iter()
        .find(|e| e.path == legacy)
        .expect("应列出旧备份");
    assert_eq!(legacy_entry.source, DraftSource::Unknown);
    assert!(legacy_entry.source.detail_label().contains("旧备份"));
    assert!(legacy_entry.preview.contains("旧备份根"));
    // 元数据文件本身不会作为草稿被列出
    assert!(backup_meta_path(&named_backup).exists());
    assert_eq!(entries.iter().filter(|e| e.valid).count(), 3);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t13_启动列出草稿并按副本恢复不覆盖原文件() {
    let ctx = Context::default();
    let dir = t15_dir("draft-restore");
    let backups = dir.join("backups");
    let original = dir.join("original.mm");
    let original_xml = r#"<map version="1.0.1"><node TEXT="原文件内容" ID="ID_root"/></map>"#;
    write_file_atomic(&original, original_xml.as_bytes()).unwrap();

    let mut writer = test_app();
    writer.backup_root = Some(backups.clone());
    writer.file_path = Some(original.clone());
    writer.map.root.text = "未保存草稿根".into();
    writer.dirty = true;
    let draft = writer.backup_current(&ctx).unwrap();
    let draft_before = std::fs::read(&draft).unwrap();
    let original_before = std::fs::read(&original).unwrap();

    // 模拟重启：新实例启动时扫描备份目录并列出草稿
    let mut app = test_app();
    app.backup_root = Some(backups.clone());
    assert!(app.draft_recovery.is_none());
    app.check_startup_drafts();
    {
        let rec = app.draft_recovery.as_ref().expect("启动时应发现草稿");
        assert_eq!(rec.entries.len(), 1);
        assert_eq!(rec.selected, 0);
        let entry = &rec.entries[0];
        assert_eq!(entry.path, draft);
        assert_eq!(entry.source, DraftSource::Named(original.clone()));
        assert!(entry.valid);
        assert!(entry.preview.contains("未保存草稿根"));
        assert!(entry.modified_label.ends_with("UTC"));
        assert_eq!(entry.nodes, 1);
    }
    assert!(app.restore_draft(0, &ctx));
    assert!(app.draft_recovery.is_none());
    assert!(app.dirty, "恢复副本应为未保存状态");
    assert!(app.file_path.is_none(), "恢复副本不应绑定原文件路径");
    assert_eq!(app.map.root.text, "未保存草稿根");
    assert_eq!(app.selected, Some(app.map.root.id));
    assert!(app.status.contains("按副本恢复"));
    // 原文件与草稿文件均未被修改
    assert_eq!(std::fs::read(&original).unwrap(), original_before);
    assert_eq!(std::fs::read(&draft).unwrap(), draft_before);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t13_损坏草稿拒绝恢复且不删除备份() {
    let ctx = Context::default();
    let dir = t15_dir("draft-corrupt");
    let backups = dir.join("backups");
    std::fs::create_dir_all(&backups).unwrap();
    let bad = backups.join("backup-bad.mm");
    std::fs::write(&bad, b"<map version=\"1.0.1\"><node TEXT=\"broken").unwrap();
    let mut app = test_app();
    app.backup_root = Some(backups.clone());
    let before_map = mm::to_xml(&app.map).unwrap();
    app.check_startup_drafts();
    {
        let rec = app.draft_recovery.as_ref().expect("损坏备份也应列出");
        assert_eq!(rec.entries.len(), 1);
        assert!(!rec.entries[0].valid);
        assert!(rec.entries[0].preview.contains("无法解析"));
    }
    assert!(!app.restore_draft(0, &ctx));
    assert!(app.draft_recovery.is_some(), "失败后恢复窗口应保留");
    assert!(app.status.contains("备份文件保留"));
    assert!(bad.exists(), "拒绝恢复不得删除备份文件");
    assert_eq!(mm::to_xml(&app.map).unwrap(), before_map);
    app.dismiss_draft_recovery();
    assert!(app.draft_recovery.is_none());
    assert!(bad.exists(), "稍后处理不得删除备份文件");
    // 本进程内已扫描过，关闭窗口后不会再次弹出
    app.check_startup_drafts();
    assert!(app.draft_recovery.is_none());
    // 用户可手动从“文件 → 恢复草稿…”重新打开恢复窗口
    assert!(app.reopen_draft_recovery());
    assert!(app.draft_recovery.is_some());
    app.dismiss_draft_recovery();
    assert!(bad.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t13_恢复前备份当前未保存修改() {
    let ctx = Context::default();
    let dir = t15_dir("draft-safety");
    let backups = dir.join("backups");
    let mut writer = test_app();
    writer.backup_root = Some(backups.clone());
    writer.map.root.text = "草稿内容".into();
    writer.dirty = true;
    let draft = writer.backup_current(&ctx).unwrap();
    let draft_before = std::fs::read(&draft).unwrap();

    let mut app = test_app();
    app.backup_root = Some(backups.clone());
    let current = dir.join("current.mm");
    app.file_path = Some(current.clone());
    app.map.root.text = "当前未保存修改".into();
    app.dirty = true;
    app.check_startup_drafts();
    assert!(app.draft_recovery.is_some());
    let mm_count_before = std::fs::read_dir(&backups)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("mm"))
        .count();
    assert!(app.restore_draft(0, &ctx));
    let mm_files: Vec<_> = std::fs::read_dir(&backups)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("mm"))
        .collect();
    assert_eq!(mm_files.len(), mm_count_before + 1);
    let safety = mm_files
        .iter()
        .find(|p| **p != draft)
        .expect("应生成恢复前的安全备份");
    let safety_xml = std::fs::read_to_string(safety).unwrap();
    assert!(safety_xml.contains("当前未保存修改"));
    assert!(app.status.contains("恢复前的未保存修改已备份到"));
    assert_eq!(app.map.root.text, "草稿内容");
    assert!(!current.exists(), "安全备份不应写入原文档路径");
    assert_eq!(std::fs::read(&draft).unwrap(), draft_before);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t12_外部改写时保存被拦截并可重新加载() {
    let ctx = Context::default();
    let dir = t15_dir("t12-changed");
    let path = dir.join("demo.mm");
    let original = r#"<map version="1.0.1"><node TEXT="原始内容" ID="ID_root"/></map>"#;
    write_file_atomic(&path, original.as_bytes()).unwrap();
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    assert!(app.load_file(&path, &ctx));
    assert!(!app.dirty);
    assert!(app.disk_state.is_some());
    assert!(app.doc_lock.is_some());
    assert!(!app.other_instance);

    // 当前文档有未保存修改；同时外部把文件改写成新内容
    app.map.root.text = "我的未保存修改".into();
    app.dirty = true;
    let external = r#"<map version="1.0.1"><node TEXT="外部新内容" ID="ID_root"/></map>"#;
    write_file_atomic(&path, external.as_bytes()).unwrap();

    // 保存被拦截，外部文件不被覆盖
    assert!(!app.save_document(&ctx));
    assert!(app.pending_save.is_none());
    {
        let conflict = app.pending_conflict.as_ref().expect("应进入保存冲突状态");
        assert!(conflict.changed, "应检测到内容变化");
        assert!(!conflict.deleted);
        assert!(!conflict.other_instance);
    }
    assert_eq!(std::fs::read_to_string(&path).unwrap(), external);
    assert!(app.dirty);

    // 取消：不写入、脏状态保留
    app.cancel_conflict(&ctx);
    assert!(app.pending_conflict.is_none());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), external);
    assert!(app.dirty);

    // 再次保存仍被拦截；选择重新加载：先备份未保存修改，再载入外部内容
    assert!(!app.save_document(&ctx));
    assert!(app.pending_conflict.is_some());
    let backups_before = backup_mm_files(&dir).len();
    assert!(app.reload_conflicted_file(&ctx));
    let backups_after = backup_mm_files(&dir);
    assert_eq!(backups_after.len(), backups_before + 1);
    assert!(app.pending_conflict.is_none());
    assert!(!app.dirty);
    assert_eq!(app.map.root.text, "外部新内容");
    assert!(app.status.contains("重载前的未保存修改已备份到"));
    let backup = backups_after.last().unwrap();
    assert!(std::fs::read_to_string(backup)
        .unwrap()
        .contains("我的未保存修改"));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), external);

    // 重载后基线更新，再次编辑保存成功
    app.map.root.text = "重载后修改".into();
    app.dirty = true;
    assert!(app.save_document(&ctx));
    assert!(!app.dirty);
    assert!(std::fs::read_to_string(&path)
        .unwrap()
        .contains("重载后修改"));
    app.reset_transient_state();
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t12_外部删除时保存被拦截且不重建() {
    let ctx = Context::default();
    let dir = t15_dir("t12-deleted");
    let path = dir.join("demo.mm");
    let original = r#"<map version="1.0.1"><node TEXT="原始内容"/></map>"#;
    write_file_atomic(&path, original.as_bytes()).unwrap();
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    assert!(app.load_file(&path, &ctx));
    app.map.root.text = "未保存修改".into();
    app.dirty = true;
    std::fs::remove_file(&path).unwrap();

    assert!(!app.save_document(&ctx));
    {
        let conflict = app.pending_conflict.as_ref().expect("应进入保存冲突状态");
        assert!(conflict.deleted);
        assert!(!conflict.changed);
        assert!(!conflict.other_instance);
    }
    assert!(!path.exists(), "确认前不得重建原文件");
    assert!(app.dirty);

    // 删除场景不能重新加载，冲突窗口与当前文档保留
    assert!(!app.reload_conflicted_file(&ctx));
    assert!(app.pending_conflict.is_some());
    assert!(!path.exists());
    app.cancel_conflict(&ctx);
    assert!(!path.exists());

    // 模拟冲突窗口“另存为…”选中新路径后的写入：新文件成功，原路径保持删除
    let copy = dir.join("copy.mm");
    assert!(app.save_as_path(&copy, &ctx));
    assert!(std::fs::read_to_string(&copy)
        .unwrap()
        .contains("未保存修改"));
    assert!(!path.exists());
    assert_eq!(app.file_path.as_deref(), Some(copy.as_path()));
    assert!(!app.dirty);
    app.reset_transient_state();
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t12_第二实例编辑时拦截且释放锁后可保存() {
    let ctx = Context::default();
    let dir = t15_dir("t12-lock");
    let backup_root = dir.join("backups");
    let path = dir.join("demo.mm");
    let xml = r#"<map version="1.0.1"><node TEXT="原始内容"/></map>"#;
    write_file_atomic(&path, xml.as_bytes()).unwrap();

    let mut first = test_app();
    first.backup_root = Some(backup_root.clone());
    assert!(first.load_file(&path, &ctx));
    assert!(first.doc_lock.is_some());
    assert!(!first.other_instance);

    let mut second = test_app();
    second.backup_root = Some(backup_root.clone());
    assert!(second.load_file(&path, &ctx));
    assert!(second.other_instance, "第二实例应检测到文件被占用");
    assert!(second.doc_lock.is_none());
    assert!(second.status.contains("另一实例正在编辑"));

    second.map.root.text = "第二实例修改".into();
    second.dirty = true;
    assert!(!second.save_document(&ctx));
    {
        let conflict = second
            .pending_conflict
            .as_ref()
            .expect("应进入保存冲突状态");
        assert!(conflict.other_instance);
        assert!(!conflict.changed);
        assert!(!conflict.deleted);
    }
    assert_eq!(std::fs::read_to_string(&path).unwrap(), xml);
    assert!(second.dirty);
    second.cancel_conflict(&ctx);

    // 第一实例仍持有锁 → 再次保存仍被拦截
    assert!(!second.save_document(&ctx));
    assert!(second.pending_conflict.is_some());
    second.cancel_conflict(&ctx);

    // 第一实例退出释放锁：第二实例重新获取锁并成功保存
    first.reset_transient_state();
    assert!(second.save_document(&ctx));
    assert!(second.doc_lock.is_some());
    assert!(!second.other_instance);
    assert!(!second.dirty);
    assert!(std::fs::read_to_string(&path)
        .unwrap()
        .contains("第二实例修改"));
    second.reset_transient_state();
    drop(first);
    drop(second);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t12_同路径再次打开沿用当前文档() {
    let ctx = Context::default();
    let dir = t15_dir("t12-reuse");
    let path = dir.join("demo.mm");
    let xml = r#"<map version="1.0.1"><node TEXT="磁盘内容"/></map>"#;
    write_file_atomic(&path, xml.as_bytes()).unwrap();
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    assert!(app.load_file(&path, &ctx));
    app.map.root.text = "我的修改".into();
    app.dirty = true;
    let before = backup_mm_files(&dir).len();
    app.open_path_with_backup(&path, &ctx);
    assert_eq!(app.map.root.text, "我的修改", "同路径打开应沿用当前文档");
    assert!(app.dirty);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), xml);
    assert_eq!(backup_mm_files(&dir).len(), before);
    assert!(app.status.contains("沿用当前文档"));
    app.reset_transient_state();
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t08_ctrl点选与shift同父连续选择及单选恢复() {
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    let c = app.map.add_child(root, "C", None).unwrap();
    let d = app.map.add_child(root, "D", None).unwrap();
    let a1 = app.map.add_child(a, "A1", None).unwrap();

    app.select_only(b);
    assert_eq!(app.selected_ids(), vec![b]);

    // Ctrl 增加/移除；新增节点成为主选区
    app.toggle_select_node(d);
    let ids = app.selected_ids();
    assert_eq!(ids.len(), 2);
    assert!(ids.contains(&b) && ids.contains(&d));
    assert_eq!(app.selected, Some(d));
    app.toggle_select_node(b);
    assert_eq!(app.selected_ids(), vec![d]);

    // Ctrl 移除主选区后，剩余选区节点成为主选区
    app.toggle_select_node(a);
    assert_eq!(app.selected, Some(a));
    app.toggle_select_node(a);
    assert_eq!(app.selected_ids(), vec![d]);
    assert_eq!(app.selected, Some(d));

    // Ctrl 取消最后一个节点后选区为空
    app.toggle_select_node(d);
    assert!(app.selected_ids().is_empty());
    assert!(app.selected.is_none());

    // Shift 选择同父连续节点
    app.select_only(b);
    app.select_range_to(d);
    let ids = app.selected_ids();
    assert_eq!(app.selected, Some(d));
    assert_eq!(ids.len(), 3);
    assert!(ids.contains(&b) && ids.contains(&c) && ids.contains(&d));

    // 同一锚点继续 Shift，范围收缩为 A..B
    app.select_range_to(a);
    let ids = app.selected_ids();
    assert_eq!(app.selected, Some(a));
    assert!(ids.contains(&a) && ids.contains(&b) && !ids.contains(&d));
    assert_eq!(ids.len(), 2);

    // Shift 跨父节点退化为单选
    app.select_only(b);
    app.select_range_to(a1);
    assert_eq!(app.selected_ids(), vec![a1]);

    // 根节点没有同父兄弟，Shift 到根也退化为单选
    app.select_only(root);
    app.select_range_to(b);
    assert_eq!(app.selected_ids(), vec![b]);
}

#[test]
fn t08_多选时普通编辑仍作用于主选区() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    app.select_only(a);
    app.toggle_select_node(b); // 多选，主选区 B
    assert_eq!(app.selected_ids().len(), 2);
    app.edit_node(b, &ctx);
    assert_eq!(app.editing.as_ref().map(|e| e.id), Some(b));
    assert_eq!(app.selected, Some(b));
    assert_eq!(app.selected_ids().len(), 2, "编辑主节点不应破坏多选");
    app.cancel_edit(&ctx);
    assert_eq!(app.selected_ids().len(), 2);
    assert_eq!(app.selected, Some(b));

    // Tab 新建子节点仍作用于主选区，并自然转到新节点单选
    app.add_child_node(&ctx);
    let new_id = app.editing.as_ref().expect("应进入新节点编辑").id;
    assert_eq!(app.map.parent_of(new_id), Some(b));
    app.editing.as_mut().unwrap().buf = "新子".into();
    app.commit_edit(&ctx);
    assert_eq!(app.map.find(new_id).unwrap().text, "新子");
    assert_eq!(app.selected_ids(), vec![new_id]);
}

#[test]
fn e01_多选外观批量修改保留主选一次撤销且仅更新时间受影响节点() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    let c = app.map.add_child(root, "C", None).unwrap();
    const OLD_CREATED: &str = "1000000000";
    const OLD_MODIFIED: &str = "1000000000000";
    for id in [root, a, b, c] {
        let n = app.map.find_mut(id).unwrap();
        n.created = Some(OLD_CREATED.into());
        n.modified = Some(OLD_MODIFIED.into());
    }
    // 初始混合外观：A 是气泡，B 只有背景，C 是未选中的对照节点
    app.map.find_mut(a).unwrap().style = Some("bubble".into());
    app.map.find_mut(a).unwrap().color = Some("#111111".into());
    app.map.find_mut(b).unwrap().background = Some("#222222".into());
    app.map.find_mut(c).unwrap().background = Some("#333333".into());
    app.time_baseline = app.map.clone();

    // 明确多选：先选 A 再 Ctrl 点选 B，主选为 B
    app.select_only(a);
    app.toggle_select_node(b);
    assert_eq!(app.selected, Some(b));
    let selected_before = app.selected_ids();
    assert_eq!(selected_before, vec![b, a]);
    let undo_before = app.undo.len();

    fn full_look(n: &mut Node) {
        n.style = Some("bubble".into());
        n.color = Some("#112233".into());
        n.background = Some("#eef2ff".into());
        n.border_color = Some("#ff0000".into());
        n.border_width = Some(2.0);
        n.border_dash = Some("DASHES".into());
        n.max_width = Some(160.0);
        n.wrap = Some(false);
        n.padding_x = Some(12.0);
        n.padding_y = Some(7.0);
        n.cloud = Some("#60a5fa".into());
        n.cloud_shape = Some("STAR".into());
        n.edge = Some(EdgeStyle {
            color: Some("#00aa00".into()),
            style: Some("horizontal".into()),
            width: Some(2.5),
            dash: Some("DASHES".into()),
        });
        let f = n.font.get_or_insert_with(NodeFont::default);
        f.name = Some("Microsoft YaHei".into());
        f.size = Some(16.0);
        f.bold = true;
        f.italic = true;
    }

    // 一次面板式外观修改：对全部明确选中节点生效，主选/选区保持，一次撤销
    let rev_before = app.map_rev;
    app.dirty = false;
    app.update_node_look(b, "批量外观", &ctx, full_look);
    assert_eq!(app.undo.len(), undo_before + 1, "多节点修改只应一条撤销");
    assert_eq!(
        app.map_rev,
        rev_before + 1,
        "一次批量操作只应触发一次地图版本/缓存失效"
    );
    assert!(app.dirty, "有实际修改应置脏");
    assert_eq!(app.selected, Some(b), "主选节点应保持为 B");
    assert_eq!(app.selected_ids(), selected_before);
    for id in [a, b] {
        let n = app.map.find(id).unwrap();
        assert_eq!(n.style.as_deref(), Some("bubble"), "节点 {id} 形状");
        assert_eq!(n.color.as_deref(), Some("#112233"), "节点 {id} 文字色");
        assert_eq!(n.background.as_deref(), Some("#eef2ff"), "节点 {id} 背景");
        assert_eq!(n.border_color.as_deref(), Some("#ff0000"));
        assert_eq!(n.border_width, Some(2.0));
        assert_eq!(n.border_dash.as_deref(), Some("DASHES"));
        assert_eq!(n.max_width, Some(160.0));
        assert_eq!(n.wrap, Some(false));
        assert_eq!(n.padding_x, Some(12.0));
        assert_eq!(n.padding_y, Some(7.0));
        assert_eq!(n.cloud.as_deref(), Some("#60a5fa"));
        assert_eq!(n.cloud_shape.as_deref(), Some("STAR"));
        let e = n.edge.as_ref().unwrap();
        assert_eq!(e.color.as_deref(), Some("#00aa00"));
        assert_eq!(e.style.as_deref(), Some("horizontal"));
        assert_eq!(e.width, Some(2.5));
        assert_eq!(e.dash.as_deref(), Some("DASHES"));
        let f = n.font.as_ref().unwrap();
        assert_eq!(f.name.as_deref(), Some("Microsoft YaHei"));
        assert_eq!(f.size, Some(16.0));
        assert!(f.bold && f.italic);
        assert_eq!(n.created.as_deref(), Some(OLD_CREATED));
        assert_ne!(
            n.modified.as_deref(),
            Some(OLD_MODIFIED),
            "被修改节点应更新 MODIFIED"
        );
    }
    let c_after = app.map.find(c).unwrap();
    assert_eq!(c_after.style, None, "未选中的 C 不应被批量修改");
    assert_eq!(c_after.color, None);
    assert_eq!(c_after.background.as_deref(), Some("#333333"));
    assert_eq!(c_after.padding_x, None);
    assert_eq!(c_after.font, None);
    assert_eq!(c_after.modified.as_deref(), Some(OLD_MODIFIED));
    assert_eq!(
        app.map.find(root).unwrap().modified.as_deref(),
        Some(OLD_MODIFIED),
        "父节点时间不应被批量修改波及"
    );
    assert!(
        app.status.contains("2"),
        "多选状态提示应显示数量：{}",
        app.status
    );

    // 重复同样外观修改：无变化不写撤销、不改时间、不清空重做
    let a_mod = app.map.find(a).unwrap().modified.clone();
    let b_mod = app.map.find(b).unwrap().modified.clone();
    let undo_after_change = app.undo.len();
    app.dirty = false;
    app.update_node_look(b, "重复外观", &ctx, full_look);
    assert_eq!(app.undo.len(), undo_after_change);
    assert!(!app.dirty, "无变化不应置脏");
    assert_eq!(app.map.find(a).unwrap().modified, a_mod);
    assert_eq!(app.map.find(b).unwrap().modified, b_mod);
    assert!(app.status.contains("未变化"), "{}", app.status);

    // 撤销恢复全部节点与旧外观/时间；无变化操作不得清空重做栈
    app.do_undo(&ctx);
    assert_eq!(app.undo.len(), undo_before);
    assert_eq!(app.redo.len(), 1);
    let na = app.map.find(a).unwrap();
    assert_eq!(na.style.as_deref(), Some("bubble"), "撤销应恢复 A 原形状");
    assert_eq!(na.color.as_deref(), Some("#111111"));
    assert_eq!(na.padding_x, None);
    assert_eq!(na.cloud, None);
    assert_eq!(na.modified.as_deref(), Some(OLD_MODIFIED));
    let nb = app.map.find(b).unwrap();
    assert_eq!(nb.style, None, "撤销应恢复 B 原形状");
    assert_eq!(nb.background.as_deref(), Some("#222222"));
    assert_eq!(nb.padding_x, None);
    assert_eq!(nb.cloud, None);
    assert_eq!(nb.modified.as_deref(), Some(OLD_MODIFIED));
    app.update_node_look(b, "无操作", &ctx, |_n| {});
    assert_eq!(app.redo.len(), 1, "无变化不应清空重做栈");
    assert_eq!(app.undo.len(), undo_before);
    app.do_redo(&ctx);
    assert_eq!(app.map.find(a).unwrap().style.as_deref(), Some("bubble"));
    assert_eq!(app.map.find(b).unwrap().style.as_deref(), Some("bubble"));
    assert_eq!(app.map.find(a).unwrap().padding_x, Some(12.0));

    // 字体/连线专项入口：同样对全部选中节点生效，一次撤销
    let undo_font = app.undo.len();
    app.update_node_font(
        b,
        |f| {
            f.size = Some(20.0);
            f.bold = false;
        },
        &ctx,
    );
    assert_eq!(app.undo.len(), undo_font + 1);
    for id in [a, b] {
        let f = app.map.find(id).unwrap().font.clone().unwrap();
        assert_eq!(f.size, Some(20.0));
        assert!(!f.bold);
        assert!(f.italic, "未由闭包修改的斜体应保留");
        assert_eq!(f.name.as_deref(), Some("Microsoft YaHei"));
    }
    assert_eq!(app.map.find(c).unwrap().font, None);
    let undo_edge = app.undo.len();
    app.update_node_edge(
        b,
        |e| {
            e.width = Some(4.0);
            e.dash = Some("DOTS".into());
        },
        &ctx,
    );
    assert_eq!(app.undo.len(), undo_edge + 1);
    for id in [a, b] {
        let e = app.map.find(id).unwrap().edge.clone().unwrap();
        assert_eq!(e.width, Some(4.0));
        assert_eq!(e.dash.as_deref(), Some("DOTS"));
        assert_eq!(e.color.as_deref(), Some("#00aa00"), "未改颜色应保留");
    }
    assert_eq!(app.map.find(c).unwrap().edge, None);
    // 清除字体/连线：多选各一条撤销，可恢复；未选节点不变
    app.clear_node_font(b, &ctx);
    assert!(app.map.find(a).unwrap().font.is_none());
    assert!(app.map.find(b).unwrap().font.is_none());
    app.do_undo(&ctx);
    assert_eq!(
        app.map.find(a).unwrap().font.as_ref().unwrap().size,
        Some(20.0)
    );
    assert_eq!(
        app.map.find(b).unwrap().font.as_ref().unwrap().size,
        Some(20.0)
    );
    app.clear_node_edge(b, &ctx);
    assert!(app.map.find(a).unwrap().edge.is_none());
    assert!(app.map.find(b).unwrap().edge.is_none());
    app.do_undo(&ctx);
    assert_eq!(
        app.map.find(a).unwrap().edge.as_ref().unwrap().width,
        Some(4.0)
    );
    assert_eq!(
        app.map.find(b).unwrap().edge.as_ref().unwrap().width,
        Some(4.0)
    );
    assert!(app.map.find(c).unwrap().font.is_none());
    assert!(app.map.find(c).unwrap().edge.is_none());
}

#[test]
fn e01_多选背景文字云框与根节点重置混合状态安全() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    let c = app.map.add_child(root, "C", None).unwrap();
    {
        let n = app.map.find_mut(a).unwrap();
        n.style = Some("bubble".into());
        n.cloud = Some("#60a5fa".into());
        n.cloud_shape = Some("STAR".into());
        n.attributes = vec![("标签".into(), "保留".into())];
        n.icons = vec!["idea".into()];
        n.note = Some("备注".into());
        n.link = Some("https://example.com/a".into());
    }
    {
        let n = app.map.find_mut(c).unwrap();
        n.cloud = Some("#fbbf24".into());
        n.cloud_shape = Some("RECT".into());
        n.style = Some("fork".into());
    }
    app.time_baseline = app.map.clone();
    app.select_only(a);
    app.toggle_select_node(b); // 主选 B，选区 [B, A]
    assert_eq!(app.selected, Some(b));
    assert_eq!(app.selected_ids().len(), 2);

    // 面板“开启云框”（主选 B 无云框）：只为缺少云框的节点补默认云框，保留 A 的蓝星云框
    let undo_cloud = app.undo.len();
    app.update_node_look(b, "开启云框", &ctx, |n| {
        if n.cloud.is_none() {
            n.cloud = Some(String::new());
        }
    });
    assert_eq!(app.undo.len(), undo_cloud + 1);
    assert_eq!(app.map.find(a).unwrap().cloud.as_deref(), Some("#60a5fa"));
    assert_eq!(
        app.map.find(a).unwrap().cloud_shape.as_deref(),
        Some("STAR")
    );
    assert_eq!(app.map.find(b).unwrap().cloud.as_deref(), Some(""));
    assert_eq!(app.map.find(c).unwrap().cloud.as_deref(), Some("#fbbf24"));
    assert_eq!(
        app.map.find(c).unwrap().cloud_shape.as_deref(),
        Some("RECT")
    );
    assert_eq!(app.map.find(c).unwrap().modified, None);

    // 面板“关闭云框”（主选 B 已有云框）：全部选中节点统一关闭云框与形状；C 不变
    app.update_node_look(b, "关闭云框", &ctx, |n| {
        n.cloud = None;
        n.cloud_shape = None;
    });
    assert_eq!(app.map.find(a).unwrap().cloud, None);
    assert_eq!(app.map.find(a).unwrap().cloud_shape, None);
    assert_eq!(app.map.find(b).unwrap().cloud, None);
    assert_eq!(app.map.find(c).unwrap().cloud.as_deref(), Some("#fbbf24"));
    assert_eq!(
        app.map.find(c).unwrap().cloud_shape.as_deref(),
        Some("RECT")
    );
    app.do_undo(&ctx);
    assert_eq!(app.map.find(a).unwrap().cloud.as_deref(), Some("#60a5fa"));
    assert_eq!(app.map.find(b).unwrap().cloud.as_deref(), Some(""));
    app.do_undo(&ctx);
    assert_eq!(app.map.find(a).unwrap().cloud.as_deref(), Some("#60a5fa"));
    assert_eq!(app.map.find(b).unwrap().cloud, None);

    // 直接云框设置：统一颜色/关闭均作用于全部选中节点，保留其它节点云框形状
    let undo_set_cloud = app.undo.len();
    app.set_node_cloud(a, Some("#123456".into()), &ctx);
    assert_eq!(app.undo.len(), undo_set_cloud + 1);
    for id in [a, b] {
        assert_eq!(app.map.find(id).unwrap().cloud.as_deref(), Some("#123456"));
    }
    assert_eq!(
        app.map.find(a).unwrap().cloud_shape.as_deref(),
        Some("STAR")
    );
    assert_eq!(app.map.find(c).unwrap().cloud.as_deref(), Some("#fbbf24"));
    app.set_node_cloud(a, None, &ctx);
    for id in [a, b] {
        assert_eq!(app.map.find(id).unwrap().cloud, None);
        assert_eq!(app.map.find(id).unwrap().cloud_shape, None);
    }
    assert_eq!(app.map.find(c).unwrap().cloud.as_deref(), Some("#fbbf24"));
    app.do_undo(&ctx);
    assert_eq!(app.map.find(a).unwrap().cloud.as_deref(), Some("#123456"));
    assert_eq!(app.map.find(b).unwrap().cloud.as_deref(), Some("#123456"));

    // 背景色/文字色：批量只改明确选中的 A/B，未选中的 C 不变，一次撤销
    let undo_bg = app.undo.len();
    app.set_node_background(a, Some("#abcdef"), &ctx);
    assert_eq!(app.undo.len(), undo_bg + 1);
    assert_eq!(
        app.map.find(a).unwrap().background.as_deref(),
        Some("#abcdef")
    );
    assert_eq!(
        app.map.find(b).unwrap().background.as_deref(),
        Some("#abcdef")
    );
    assert_eq!(app.map.find(c).unwrap().background, None);
    assert!(app.status.contains("2"), "{}", app.status);
    let undo_fg = app.undo.len();
    app.set_node_color(a, Some("#0f0f0f"), &ctx);
    assert_eq!(app.undo.len(), undo_fg + 1);
    assert_eq!(app.map.find(a).unwrap().color.as_deref(), Some("#0f0f0f"));
    assert_eq!(app.map.find(b).unwrap().color.as_deref(), Some("#0f0f0f"));
    assert_eq!(app.map.find(c).unwrap().color, None);
    app.do_undo(&ctx);
    assert_eq!(app.map.find(a).unwrap().color, None);
    app.do_undo(&ctx);
    assert_eq!(app.map.find(a).unwrap().background, None);

    // 一键重置：清空 A/B 全部外观，保留内容/属性/图标/备注/链接；未选 C 不变
    {
        let n = app.map.find_mut(b).unwrap();
        n.style = Some("fork".into());
        n.background = Some("#fef3c7".into());
        n.font = Some(NodeFont {
            name: Some("Arial".into()),
            size: Some(18.0),
            bold: true,
            italic: false,
        });
        n.edge = Some(EdgeStyle {
            color: Some("#ff0000".into()),
            style: Some("linear".into()),
            width: Some(2.0),
            dash: None,
        });
    }
    app.time_baseline = app.map.clone();
    let undo_reset = app.undo.len();
    app.reset_node_appearance(a, &ctx);
    assert_eq!(app.undo.len(), undo_reset + 1);
    for id in [a, b] {
        let n = app.map.find(id).unwrap();
        assert_eq!(n.style, None);
        assert_eq!(n.background, None);
        assert_eq!(n.font, None);
        assert_eq!(n.edge, None);
        assert_eq!(n.cloud, None);
        assert_eq!(n.border_color, None);
    }
    let a_after_reset = app.map.find(a).unwrap();
    assert_eq!(a_after_reset.text, "A");
    assert_eq!(
        a_after_reset.attributes,
        vec![("标签".to_string(), "保留".to_string())]
    );
    assert_eq!(a_after_reset.icons, vec!["idea".to_string()]);
    assert_eq!(a_after_reset.note.as_deref(), Some("备注"));
    assert_eq!(a_after_reset.link.as_deref(), Some("https://example.com/a"));
    assert_eq!(app.map.find(c).unwrap().style.as_deref(), Some("fork"));
    assert_eq!(app.map.find(c).unwrap().cloud.as_deref(), Some("#fbbf24"));
    assert!(app.status.contains("2"), "{}", app.status);
    app.do_undo(&ctx);
    assert_eq!(app.map.find(a).unwrap().style.as_deref(), Some("bubble"));
    assert_eq!(app.map.find(a).unwrap().cloud.as_deref(), Some("#123456"));
    assert_eq!(app.map.find(b).unwrap().style.as_deref(), Some("fork"));
    assert_eq!(
        app.map.find(b).unwrap().font.as_ref().unwrap().size,
        Some(18.0)
    );
    app.reset_node_appearance(a, &ctx);
    let undo_after_reset = app.undo.len();
    app.reset_node_appearance(a, &ctx);
    assert_eq!(
        app.undo.len(),
        undo_after_reset,
        "已默认外观再次重置不写撤销"
    );
    app.do_undo(&ctx);
    assert_eq!(app.map.find(b).unwrap().style.as_deref(), Some("fork"));

    // 选区包含根节点：外观/图标同样批量作用于根与选中子节点；分支方向安全跳过根
    app.select_only(root);
    app.toggle_select_node(a); // 主选 A，选区 [A, 根]
    assert_eq!(app.selected, Some(a));
    let b_bg_before_root_edit = app.map.find(b).unwrap().background.clone();
    let undo_root_look = app.undo.len();
    app.update_node_look(a, "含根外观", &ctx, |n| {
        n.background = Some("#fde68a".into());
        n.style = Some("bubble".into());
    });
    assert_eq!(app.undo.len(), undo_root_look + 1);
    assert_eq!(
        app.map.find(root).unwrap().background.as_deref(),
        Some("#fde68a")
    );
    assert_eq!(app.map.find(root).unwrap().style.as_deref(), Some("bubble"));
    assert_eq!(
        app.map.find(a).unwrap().background.as_deref(),
        Some("#fde68a")
    );
    assert_eq!(
        app.map.find(b).unwrap().background,
        b_bg_before_root_edit,
        "未选中的 B 不应被含根选区修改"
    );
    app.toggle_node_icon(a, "star", &ctx);
    assert!(app
        .map
        .find(root)
        .unwrap()
        .icons
        .iter()
        .any(|x| x == "star"));
    assert!(app.map.find(a).unwrap().icons.iter().any(|x| x == "star"));
    assert!(!app.map.find(b).unwrap().icons.iter().any(|x| x == "star"));
    let undo_side = app.undo.len();
    app.set_branch_side(a, "left", &ctx);
    assert_eq!(app.undo.len(), undo_side + 1);
    assert_eq!(app.map.find(a).unwrap().position.as_deref(), Some("left"));
    assert_eq!(
        app.map.find(root).unwrap().position,
        None,
        "根节点不参与分支方向"
    );
    assert_eq!(app.selected, Some(a));
    // 重置包含根节点的选区：根与 A 清空，B/C 不动
    app.reset_node_appearance(a, &ctx);
    assert_eq!(app.map.find(root).unwrap().style, None);
    assert_eq!(app.map.find(root).unwrap().background, None);
    assert_eq!(app.map.find(a).unwrap().style, None);
    assert_eq!(app.map.find(a).unwrap().background, None);
    assert_eq!(app.map.find(b).unwrap().style.as_deref(), Some("fork"));
    assert!(app
        .map
        .find(root)
        .unwrap()
        .icons
        .iter()
        .any(|x| x == "star"));
    assert_eq!(app.selected_ids(), vec![a, root]);

    // 混合层级选区：分支方向只作用于一级子节点，二级节点安全跳过
    let a1 = app.map.add_child(a, "A1", None).unwrap();
    app.select_only(a);
    app.toggle_select_node(a1); // 主选 A1，选区 [A1, A]
    let undo_level_side = app.undo.len();
    app.set_branch_side(a, "right", &ctx);
    assert_eq!(app.undo.len(), undo_level_side + 1);
    assert_eq!(app.map.find(a).unwrap().position.as_deref(), Some("right"));
    assert_eq!(
        app.map.find(a1).unwrap().position,
        None,
        "二级节点不改分支方向"
    );
    assert_eq!(app.selected, Some(a1), "主选应保持为 A1");
    assert!(app.status.contains("1"), "{}", app.status);
}

#[test]
fn e01_多选图标批量切换移除排序清空与混合列表安全() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    let c = app.map.add_child(root, "C", None).unwrap();
    app.map.find_mut(a).unwrap().icons = vec!["idea".into()];
    app.map.find_mut(b).unwrap().icons = vec!["star".into(), "custom-other".into()];
    app.map.find_mut(c).unwrap().icons = vec!["idea".into(), "star".into()];
    app.select_only(a);
    app.toggle_select_node(b); // 主选 B，选区 [B, A]
    app.time_baseline = app.map.clone();

    // 混合状态切换：A 缺 star、B 已有 → 只为缺少者添加，B 顺序不动、C 不变
    let undo0 = app.undo.len();
    app.toggle_node_icon(b, "star", &ctx);
    assert_eq!(app.undo.len(), undo0 + 1);
    assert_eq!(
        app.map.find(a).unwrap().icons,
        vec!["idea".to_string(), "star".to_string()]
    );
    assert_eq!(
        app.map.find(b).unwrap().icons,
        vec!["star".to_string(), "custom-other".to_string()]
    );
    assert_eq!(
        app.map.find(c).unwrap().icons,
        vec!["idea".to_string(), "star".to_string()]
    );
    assert_eq!(
        app.map.find(b).unwrap().modified,
        None,
        "未变化的 B 不更新时间"
    );
    assert!(
        app.map.find(a).unwrap().modified.is_some(),
        "实际添加的 A 更新时间"
    );
    assert!(app.status.contains("1"), "{}", app.status);

    // 现在两个选中节点都已有 star：再次点击应统一移除（只影响选中节点）
    let undo1 = app.undo.len();
    app.toggle_node_icon(b, "star", &ctx);
    assert_eq!(app.undo.len(), undo1 + 1);
    assert_eq!(app.map.find(a).unwrap().icons, vec!["idea".to_string()]);
    assert_eq!(
        app.map.find(b).unwrap().icons,
        vec!["custom-other".to_string()]
    );
    assert_eq!(
        app.map.find(c).unwrap().icons,
        vec!["idea".to_string(), "star".to_string()]
    );
    assert!(app.status.contains("2"), "{}", app.status);
    // 逐步撤销：先恢复添加后的状态，再恢复初始状态
    app.do_undo(&ctx);
    assert_eq!(
        app.map.find(a).unwrap().icons,
        vec!["idea".to_string(), "star".to_string()]
    );
    assert_eq!(
        app.map.find(b).unwrap().icons,
        vec!["star".to_string(), "custom-other".to_string()]
    );
    app.do_undo(&ctx);
    assert_eq!(app.map.find(a).unwrap().icons, vec!["idea".to_string()]);
    assert_eq!(
        app.map.find(b).unwrap().icons,
        vec!["star".to_string(), "custom-other".to_string()]
    );

    // 未知图标只按原名匹配：A 缺 custom-other、B 有 → 添加给 A；再次点击统一移除
    app.select_only(a);
    app.toggle_select_node(b);
    app.time_baseline = app.map.clone();
    assert_eq!(app.map.find(a).unwrap().icons, vec!["idea".to_string()]);
    let undo_unknown = app.undo.len();
    app.toggle_node_icon(b, "custom-other", &ctx);
    assert_eq!(app.undo.len(), undo_unknown + 1);
    assert_eq!(
        app.map.find(a).unwrap().icons,
        vec!["idea".to_string(), "custom-other".to_string()]
    );
    assert_eq!(
        app.map.find(b).unwrap().icons,
        vec!["star".to_string(), "custom-other".to_string()]
    );
    app.toggle_node_icon(b, "custom-other", &ctx);
    assert_eq!(app.map.find(b).unwrap().icons, vec!["star".to_string()]);
    assert_eq!(app.map.find(a).unwrap().icons, vec!["idea".to_string()]);
    app.do_undo(&ctx);
    assert_eq!(
        app.map.find(a).unwrap().icons,
        vec!["idea".to_string(), "custom-other".to_string()]
    );
    app.do_undo(&ctx);
    assert_eq!(app.map.find(a).unwrap().icons, vec!["idea".to_string()]);

    // 移除/排序按主选节点的图标标识同步到选中节点中同名图标，不误删不同名图标
    app.map.find_mut(a).unwrap().icons = vec!["idea".into(), "star".into(), "custom-a".into()];
    app.map.find_mut(b).unwrap().icons = vec!["star".into(), "custom-other".into()];
    app.map.find_mut(c).unwrap().icons = vec!["star".into()];
    app.time_baseline = app.map.clone();
    app.select_only(a);
    app.toggle_select_node(b);
    let undo_remove = app.undo.len();
    app.remove_node_icon_at(a, 1, &ctx);
    assert_eq!(app.undo.len(), undo_remove + 1);
    assert_eq!(
        app.map.find(a).unwrap().icons,
        vec!["idea".to_string(), "custom-a".to_string()]
    );
    assert_eq!(
        app.map.find(b).unwrap().icons,
        vec!["custom-other".to_string()],
        "B 同下标的 star 被移除，custom-other 保留"
    );
    assert_eq!(app.map.find(c).unwrap().icons, vec!["star".to_string()]);
    assert!(app.status.contains("2"), "{}", app.status);
    app.do_undo(&ctx);
    assert_eq!(
        app.map.find(a).unwrap().icons,
        vec![
            "idea".to_string(),
            "star".to_string(),
            "custom-a".to_string()
        ]
    );
    assert_eq!(
        app.map.find(b).unwrap().icons,
        vec!["star".to_string(), "custom-other".to_string()]
    );

    // 排序：A 的 star 左移；B 的 star 已在最左安全跳过；不存在的 custom-a 在 B 中跳过
    app.move_node_icon(a, 1, -1, &ctx);
    assert_eq!(
        app.map.find(a).unwrap().icons,
        vec![
            "star".to_string(),
            "idea".to_string(),
            "custom-a".to_string()
        ]
    );
    assert_eq!(
        app.map.find(b).unwrap().icons,
        vec!["star".to_string(), "custom-other".to_string()]
    );
    assert!(app.status.contains("1"), "{}", app.status);
    app.do_undo(&ctx);
    assert_eq!(
        app.map.find(a).unwrap().icons,
        vec![
            "idea".to_string(),
            "star".to_string(),
            "custom-a".to_string()
        ]
    );
    // 越界移动（A 的 custom-a 在 B 中不存在）安全跳过；越界下标不产生撤销
    let undo_oob = app.undo.len();
    app.move_node_icon(a, 99, -1, &ctx);
    assert_eq!(app.undo.len(), undo_oob);
    // 以 B 的 star 为标识移动：B 自身已在最左越界跳过，A 的 star 仍在位置 1 可左移
    let undo_mixed_move = app.undo.len();
    app.move_node_icon(b, 0, -1, &ctx);
    assert_eq!(app.undo.len(), undo_mixed_move + 1);
    assert_eq!(
        app.map.find(a).unwrap().icons,
        vec![
            "star".to_string(),
            "idea".to_string(),
            "custom-a".to_string()
        ]
    );
    assert_eq!(
        app.map.find(b).unwrap().icons,
        vec!["star".to_string(), "custom-other".to_string()],
        "B 在边缘安全跳过"
    );
    assert!(app.status.contains("1"), "{}", app.status);
    app.do_undo(&ctx);
    assert_eq!(
        app.map.find(a).unwrap().icons,
        vec![
            "idea".to_string(),
            "star".to_string(),
            "custom-a".to_string()
        ]
    );
    app.move_node_icon(a, 2, -1, &ctx);
    assert_eq!(
        app.map.find(a).unwrap().icons,
        vec![
            "idea".to_string(),
            "custom-a".to_string(),
            "star".to_string()
        ]
    );
    assert_eq!(
        app.map.find(b).unwrap().icons,
        vec!["star".to_string(), "custom-other".to_string()],
        "B 不含 custom-a 应安全跳过"
    );
    assert!(app.status.contains("1"), "{}", app.status);
    app.do_undo(&ctx);

    // 清空：只清有图标的选中节点，空节点跳过；再次清空不写撤销/不改时间
    app.map.find_mut(a).unwrap().icons = vec!["idea".into()];
    app.map.find_mut(b).unwrap().icons.clear();
    app.map.find_mut(c).unwrap().icons = vec!["star".into()];
    app.time_baseline = app.map.clone();
    app.select_only(a);
    app.toggle_select_node(b);
    let undo_clear = app.undo.len();
    app.clear_node_icons(a, &ctx);
    assert_eq!(app.undo.len(), undo_clear + 1);
    assert!(app.map.find(a).unwrap().icons.is_empty());
    assert!(app.map.find(b).unwrap().icons.is_empty());
    assert_eq!(app.map.find(c).unwrap().icons, vec!["star".to_string()]);
    assert!(app.status.contains("1"), "{}", app.status);
    let a_mod = app.map.find(a).unwrap().modified.clone();
    let undo_after_clear = app.undo.len();
    app.dirty = false;
    app.clear_node_icons(a, &ctx);
    assert_eq!(app.undo.len(), undo_after_clear);
    assert!(!app.dirty, "无变化清空图标不应置脏");
    assert_eq!(app.map.find(a).unwrap().modified, a_mod);
    assert!(app.status.contains("均无图标"), "{}", app.status);
    app.do_undo(&ctx);
    assert_eq!(app.map.find(a).unwrap().icons, vec!["idea".to_string()]);
}

#[test]
fn e01_多选自定义图标导入只添加到缺失节点且一次撤销() {
    let ctx = Context::default();
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join(format!("e01-app-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let dir = base.join("a");
    std::fs::create_dir_all(&dir).unwrap();
    let src = base.join("badge.png");
    std::fs::write(&src, t37_png_fixture([10, 20, 30], 8)).unwrap();

    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    let c = app.map.add_child(root, "C", None).unwrap();
    app.file_path = Some(dir.join("map.mm"));
    app.time_baseline = app.map.clone();
    app.select_only(a);
    let code = app
        .import_custom_icon_file(&src, &ctx)
        .expect("单节点导入成功");
    assert_eq!(code, "user:badge.png");
    assert_eq!(app.map.find(a).unwrap().icons, vec![code.clone()]);
    assert!(app.map.find(b).unwrap().icons.is_empty());

    // 多选 A/B（主选 B）：B 缺失、A 已有同名同内容图标 → 只添加到 B，一次撤销
    app.select_only(a);
    app.toggle_select_node(b);
    assert_eq!(app.selected, Some(b));
    let undo_before = app.undo.len();
    let a_mod_before = app.map.find(a).unwrap().modified.clone();
    let b_mod_before = app.map.find(b).unwrap().modified.clone();
    let code2 = app
        .import_custom_icon_file(&src, &ctx)
        .expect("批量导入复用同一图标");
    assert_eq!(code2, code);
    assert_eq!(app.undo.len(), undo_before + 1, "批量导入只一条撤销");
    assert_eq!(app.map.find(a).unwrap().icons, vec![code.clone()]);
    assert_eq!(app.map.find(b).unwrap().icons, vec![code.clone()]);
    assert!(app.map.find(c).unwrap().icons.is_empty(), "未选中的 C 不变");
    assert_eq!(
        app.map.find(a).unwrap().modified,
        a_mod_before,
        "已有图标的 A 不改时间"
    );
    assert_ne!(
        app.map.find(b).unwrap().modified,
        b_mod_before,
        "新增图标的 B 更新时间"
    );
    assert!(app.status.contains("1"), "{}", app.status);

    // 选区均已有此图标：不再写撤销、不改时间，提示已有
    let undo_all = app.undo.len();
    let b_mod = app.map.find(b).unwrap().modified.clone();
    let code3 = app
        .import_custom_icon_file(&src, &ctx)
        .expect("重复导入返回同一图标");
    assert_eq!(code3, code);
    assert_eq!(app.undo.len(), undo_all);
    assert_eq!(app.map.find(a).unwrap().icons, vec![code.clone()]);
    assert_eq!(app.map.find(b).unwrap().icons, vec![code.clone()]);
    assert_eq!(app.map.find(b).unwrap().modified, b_mod);
    assert!(app.status.contains("已有此图标"), "{}", app.status);
    app.do_undo(&ctx);
    assert!(app.map.find(b).unwrap().icons.is_empty());
    assert_eq!(app.map.find(a).unwrap().icons, vec![code.clone()]);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn e01_多选过滤隐藏节点不被批量修改且匹配与选区即时刷新() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    let c = app.map.add_child(root, "C", None).unwrap();
    app.map.find_mut(a).unwrap().background = Some("#ff0000".into());
    app.map.find_mut(b).unwrap().background = Some("#ff0000".into());
    app.map.find_mut(c).unwrap().background = Some("#000000".into());
    app.time_baseline = app.map.clone();
    app.select_only(a);
    app.toggle_select_node(b); // 主选 B，选区 [B, A]
    app.filter.logic = FilterLogic::And;
    app.filter.conditions = vec![FilterCondition::Color {
        field: crate::model::FilterColorField::Background,
        hex: "#ff0000".into(),
    }];
    let count = app.apply_filter(&ctx);
    assert_eq!(count, 2);
    assert!(app.filter.active);
    assert!(!app.map.find(a).unwrap().filter_hidden);
    assert!(!app.map.find(b).unwrap().filter_hidden);
    assert!(app.map.find(c).unwrap().filter_hidden, "C 不匹配应隐藏");
    assert_eq!(app.selected_ids(), vec![b, a], "选区位于匹配结果内应保留");
    let c_mod_before = app.map.find(c).unwrap().modified.clone();
    let c_xml_before = {
        let n = app.map.find(c).unwrap();
        format!(
            "{:?}|{:?}|{:?}|{:?}|{:?}|{:?}",
            n.text, n.background, n.color, n.style, n.icons, n.modified
        )
    };

    // 批量外观只作用于选中的 A/B；过滤隐藏的 C 不受影响，匹配保持
    let undo_look = app.undo.len();
    app.update_node_look(b, "过滤下批量外观", &ctx, |n| {
        n.color = Some("#0000ff".into());
        n.style = Some("bubble".into());
    });
    assert_eq!(app.undo.len(), undo_look + 1);
    assert_eq!(app.map.find(a).unwrap().color.as_deref(), Some("#0000ff"));
    assert_eq!(app.map.find(b).unwrap().color.as_deref(), Some("#0000ff"));
    assert_eq!(app.map.find(a).unwrap().style.as_deref(), Some("bubble"));
    assert_eq!(app.map.find(b).unwrap().style.as_deref(), Some("bubble"));
    assert_eq!(app.map.find(c).unwrap().color, None);
    assert_eq!(app.map.find(c).unwrap().style, None);
    assert_eq!(app.map.find(c).unwrap().modified, c_mod_before);
    assert!(app.map.find(c).unwrap().filter_hidden);
    assert_eq!(app.filter.matches.len(), 2);
    assert!(app.filter.matches.contains(&a) && app.filter.matches.contains(&b));

    // 批量添加图标：选中节点添加，C 不变，过滤匹配仍为 A/B
    app.toggle_node_icon(b, "idea", &ctx);
    for id in [a, b] {
        assert_eq!(app.map.find(id).unwrap().icons, vec!["idea".to_string()]);
    }
    assert!(app.map.find(c).unwrap().icons.is_empty());
    assert!(app.map.find(c).unwrap().filter_hidden);

    // 切换为按图标过滤后，批量移除图标会使 A/B 不再匹配并隐藏，选区被裁剪
    app.filter.conditions = vec![FilterCondition::Icon {
        icon: "idea".into(),
    }];
    assert_eq!(app.apply_filter(&ctx), 2);
    assert_eq!(app.selected_ids(), vec![b, a]);
    app.toggle_node_icon(b, "idea", &ctx);
    assert!(app.map.find(a).unwrap().icons.is_empty());
    assert!(app.map.find(b).unwrap().icons.is_empty());
    assert!(
        app.filter.matches.is_empty(),
        "批量移除图标后过滤结果应即时刷新"
    );
    assert!(app.map.find(a).unwrap().filter_hidden);
    assert!(app.map.find(b).unwrap().filter_hidden);
    assert!(app.selected_ids().is_empty(), "隐藏后的节点应从选区裁剪");
    assert!(app.map.find(c).unwrap().icons.is_empty());
    assert_eq!(app.map.find(c).unwrap().modified, c_mod_before);
    let c_xml_after = {
        let n = app.map.find(c).unwrap();
        format!(
            "{:?}|{:?}|{:?}|{:?}|{:?}|{:?}",
            n.text, n.background, n.color, n.style, n.icons, n.modified
        )
    };
    assert_eq!(c_xml_after, c_xml_before, "过滤隐藏的 C 文档字段不应变化");
    assert!(app.map.find(c).unwrap().filter_hidden);

    // 撤销恢复选中节点图标，过滤结果随之重新匹配 A/B（C 仍隐藏）
    app.do_undo(&ctx);
    assert_eq!(app.map.find(a).unwrap().icons, vec!["idea".to_string()]);
    assert_eq!(app.map.find(b).unwrap().icons, vec!["idea".to_string()]);
    assert!(app.filter.matches.contains(&a) && app.filter.matches.contains(&b));
    assert_eq!(app.filter.matches.len(), 2);
    assert!(app.map.find(c).unwrap().filter_hidden);
    assert_eq!(app.map.find(c).unwrap().modified, c_mod_before);
}

#[test]
fn e01_多选只读阻止全部批量样式图标写入与撤销重做但保留选区导出() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    {
        let n = app.map.find_mut(a).unwrap();
        n.style = Some("bubble".into());
        n.background = Some("#eef2ff".into());
        n.cloud = Some("#60a5fa".into());
        n.cloud_shape = Some("STAR".into());
        n.icons = vec!["idea".into(), "star".into()];
        n.font = Some(NodeFont {
            name: Some("Arial".into()),
            size: Some(16.0),
            bold: true,
            italic: false,
        });
        n.edge = Some(EdgeStyle {
            color: Some("#00aa00".into()),
            style: Some("horizontal".into()),
            width: Some(2.0),
            dash: Some("DASHES".into()),
        });
    }
    {
        let n = app.map.find_mut(b).unwrap();
        n.style = Some("fork".into());
        n.icons = vec!["idea".into()];
    }
    app.time_baseline = app.map.clone();
    app.select_only(a);
    app.toggle_select_node(b); // 主选 B，选区 [B, A]
                               // 正常状态先留一条撤销记录供只读撤销/重做拦截核对
    app.update_node_font(a, |f| f.size = Some(15.0), &ctx);
    assert_eq!(app.undo.len(), 1);
    let before_xml = mm::to_xml(&app.map).unwrap();
    let before_undo = app.undo.len();
    let before_redo = app.redo.len();
    let before_selected = app.selected_ids();
    let before_mod_a = app.map.find(a).unwrap().modified.clone();
    let before_mod_b = app.map.find(b).unwrap().modified.clone();
    let before_icons_a = app.map.find(a).unwrap().icons.clone();
    let before_icons_b = app.map.find(b).unwrap().icons.clone();

    app.prefs.read_only = true;
    app.update_node_look(b, "只读批量外观", &ctx, |n| {
        n.background = Some("#ff0000".into());
        n.style = Some("bubble".into());
        n.padding_x = Some(30.0);
    });
    assert!(app.status.contains("只读模式"), "{}", app.status);
    app.update_node_font(b, |f| f.bold = false, &ctx);
    app.clear_node_font(b, &ctx);
    app.update_node_edge(b, |e| e.width = Some(5.0), &ctx);
    app.clear_node_edge(b, &ctx);
    app.set_node_background(b, Some("#00ff00"), &ctx);
    app.set_selected_background(Some("#00ff00"), &ctx);
    app.set_node_color(b, Some("#00ff00"), &ctx);
    app.set_node_cloud(b, Some("#123456".into()), &ctx);
    app.set_node_cloud(b, None, &ctx);
    app.reset_node_appearance(b, &ctx);
    app.toggle_node_icon(b, "idea", &ctx);
    app.remove_node_icon_at(b, 0, &ctx);
    app.move_node_icon(b, 0, 1, &ctx);
    app.clear_node_icons(b, &ctx);
    app.set_branch_side(b, "left", &ctx);
    assert!(app
        .import_custom_icon_file(Path::new("target/does-not-exist.png"), &ctx)
        .is_none());
    app.do_undo(&ctx);
    app.do_redo(&ctx);

    assert_eq!(
        mm::to_xml(&app.map).unwrap(),
        before_xml,
        "只读下全部批量样式/图标/云框/连线/分支写入与撤销重做必须被拒绝"
    );
    assert_eq!(app.undo.len(), before_undo);
    assert_eq!(app.redo.len(), before_redo);
    assert_eq!(app.selected_ids(), before_selected);
    assert_eq!(app.map.find(a).unwrap().modified, before_mod_a);
    assert_eq!(app.map.find(b).unwrap().modified, before_mod_b);
    assert_eq!(app.map.find(a).unwrap().icons, before_icons_a);
    assert_eq!(app.map.find(b).unwrap().icons, before_icons_b);
    assert_eq!(app.selected, Some(b), "只读拒绝不应改变主选");

    // 只读仍允许查看/选择与导出（导出保留已保存样式）
    app.select_only(a);
    assert_eq!(app.selected, Some(a));
    let state = ExportDialogState::new(ExportKind::Svg);
    let svg = String::from_utf8(app.export_dialog_bytes(&state, None).unwrap()).unwrap();
    assert!(svg.contains("A") && svg.contains("B"));
    assert!(svg.contains("fill=\"#eef2ff\""));
    assert!(svg.contains("fill=\"#60a5fa\" fill-opacity=\"0.18\""));
    assert_eq!(mm::to_xml(&app.map).unwrap(), before_xml);

    // 关闭只读后恢复批量写入：一次撤销同步修改全部选中节点
    app.prefs.read_only = false;
    app.select_only(a);
    app.toggle_select_node(b);
    let undo_resume = app.undo.len();
    app.update_node_look(b, "恢复批量", &ctx, |n| {
        n.background = Some("#abcdef".into());
    });
    assert_eq!(app.undo.len(), undo_resume + 1);
    assert_eq!(
        app.map.find(a).unwrap().background.as_deref(),
        Some("#abcdef")
    );
    assert_eq!(
        app.map.find(b).unwrap().background.as_deref(),
        Some("#abcdef")
    );
}

#[test]
fn t09_批量删除只删最上层且只产生一次撤销() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let a1 = app.map.add_child(a, "A1", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    let _b1 = app.map.add_child(b, "B1", None).unwrap();
    let c = app.map.add_child(root, "C", None).unwrap();
    let d = app.map.add_child(root, "D", None).unwrap();

    // 只选根节点时无删除、无撤销
    app.select_only(root);
    app.delete_selected(&ctx);
    assert!(app.undo.is_empty());
    assert!(app.map.find(root).is_some());
    assert!(app.status.contains("根节点不能删除"));

    // 根 + A + A1 + B + C：根忽略，A1 被祖先 A 覆盖，只删除 A/B/C
    app.select_only(a);
    app.toggle_select_node(a1);
    app.toggle_select_node(b);
    app.toggle_select_node(c);
    app.toggle_select_node(root);
    app.delete_selected(&ctx);
    assert_eq!(app.undo.len(), 1, "批量删除只应产生一次撤销记录");
    assert!(app.map.find(root).is_some(), "根节点不能被删除");
    assert_eq!(app.map.root.children.len(), 1);
    assert_eq!(app.map.root.children[0].id, d);
    assert!(app.map.find(a).is_none());
    assert!(app.map.find(a1).is_none());
    assert!(app.map.find(b).is_none());
    assert!(app.map.find(c).is_none());
    assert!(app.status.contains("已删除 3 个节点"));

    // 一次撤销恢复整棵树
    app.do_undo(&ctx);
    assert!(app.undo.is_empty());
    assert_eq!(app.map.root.children.len(), 4);
    assert!(app.map.find(a1).is_some());
    assert!(app.map.find(b).is_some());
}

#[test]
fn t09_批量改色只产生一次撤销并保留其他节点() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    let c = app.map.add_child(root, "C", None).unwrap();
    app.map.find_mut(c).unwrap().background = Some("#123456".into());
    app.select_only(a);
    app.toggle_select_node(b);
    app.set_selected_background(Some("#ffcc00"), &ctx);
    assert_eq!(
        app.map.find(a).unwrap().background.as_deref(),
        Some("#ffcc00")
    );
    assert_eq!(
        app.map.find(b).unwrap().background.as_deref(),
        Some("#ffcc00")
    );
    assert_eq!(
        app.map.find(c).unwrap().background.as_deref(),
        Some("#123456")
    );
    assert_eq!(app.undo.len(), 1);
    assert_eq!(app.selected_ids().len(), 2, "批量改色应保留多选");
    app.do_undo(&ctx);
    assert_eq!(app.map.find(a).unwrap().background, None);
    assert_eq!(app.map.find(b).unwrap().background, None);
    assert_eq!(
        app.map.find(c).unwrap().background.as_deref(),
        Some("#123456")
    );
    assert!(app.undo.is_empty());
}

#[test]
fn t32_节点外观修改与一键重置可撤销() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    {
        let node = app.map.find_mut(a).unwrap();
        node.icons = vec!["idea".into(), "custom-x".into()];
        node.link = Some("https://example.com".into());
        node.note = Some("备注".into());
        node.attributes.push(("k".into(), "v".into()));
    }
    app.update_node_look(a, "测试外观", &ctx, |n| {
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
        n.font = Some(crate::model::NodeFont {
            name: Some("Microsoft YaHei".into()),
            size: Some(16.0),
            bold: true,
            italic: true,
        });
        n.cloud = Some("#60a5fa".into());
        n.cloud_shape = Some("STAR".into());
        n.edge = Some(crate::model::EdgeStyle {
            color: Some("#00aa00".into()),
            style: Some("horizontal".into()),
            width: Some(3.0),
            dash: Some("DASHES".into()),
        });
    });
    assert_eq!(app.undo.len(), 1, "同一帧外观修改合并为一条撤销记录");
    app.reset_node_appearance(a, &ctx);
    assert_eq!(app.undo.len(), 2);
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
        // 一键重置只清外观，不动内容、链接、备注、属性、图标与顺序
        assert_eq!(n.text, "A");
        assert_eq!(n.link.as_deref(), Some("https://example.com"));
        assert_eq!(n.note.as_deref(), Some("备注"));
        assert_eq!(n.attributes, vec![("k".to_string(), "v".to_string())]);
        assert_eq!(n.icons, vec!["idea".to_string(), "custom-x".to_string()]);
    }
    // 撤销恢复全部外观字段；重做再次清空
    app.do_undo(&ctx);
    {
        let n = app.map.find(a).unwrap();
        assert_eq!(n.style.as_deref(), Some("bubble"));
        assert_eq!(n.max_width, Some(160.0));
        assert_eq!(n.wrap, Some(false));
        assert_eq!(n.padding_x, Some(18.0));
        assert_eq!(n.padding_y, Some(9.0));
        assert_eq!(n.border_color.as_deref(), Some("#ff0000"));
        assert_eq!(n.border_width, Some(2.5));
        assert_eq!(n.border_dash.as_deref(), Some("DASHES"));
        assert_eq!(
            n.font.as_ref().and_then(|f| f.name.as_deref()),
            Some("Microsoft YaHei")
        );
        assert_eq!(n.cloud.as_deref(), Some("#60a5fa"));
        assert_eq!(n.cloud_shape.as_deref(), Some("STAR"));
        assert_eq!(
            n.edge.as_ref().and_then(|e| e.style.as_deref()),
            Some("horizontal")
        );
        assert_eq!(
            n.edge.as_ref().and_then(|e| e.dash.as_deref()),
            Some("DASHES")
        );
    }
    app.do_redo(&ctx);
    assert_eq!(app.map.find(a).unwrap().style, None);
}

/// 构造带完整外观与内容字段的节点，供 T33 格式刷测试使用。
fn styled_style_node(app: &mut FreemindApp, id: NodeId) {
    let node = app.map.find_mut(id).unwrap();
    node.style = Some("bubble".into());
    node.color = Some("#112233".into());
    node.background = Some("#eef2ff".into());
    node.max_width = Some(160.0);
    node.wrap = Some(false);
    node.padding_x = Some(18.0);
    node.padding_y = Some(9.0);
    node.border_color = Some("#ff0000".into());
    node.border_width = Some(2.5);
    node.border_dash = Some("DASHES".into());
    node.font = Some(NodeFont {
        name: Some("Microsoft YaHei".into()),
        size: Some(16.0),
        bold: true,
        italic: true,
    });
    node.cloud = Some("#60a5fa".into());
    node.cloud_shape = Some("STAR".into());
    node.edge = Some(EdgeStyle {
        color: Some("#00aa00".into()),
        style: Some("horizontal".into()),
        width: Some(3.0),
        dash: Some("DASHES".into()),
    });
}

#[test]
fn t33_格式刷复制套用按层级与批量清除均一步撤销且不改内容() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "来源", None).unwrap();
    let b = app.map.add_child(root, "目标B", None).unwrap();
    let c = app.map.add_child(root, "目标C", None).unwrap();
    let a1 = app.map.add_child(a, "来源子节点", None).unwrap();
    let b1 = app.map.add_child(b, "目标B子节点", None).unwrap();
    styled_style_node(&mut app, a);
    app.map.find_mut(b).unwrap().background = Some("#ffffff".into());
    app.map.find_mut(c).unwrap().text = "保留文字".into();
    app.map.find_mut(c).unwrap().link = Some("https://example.com/c".into());
    app.map.find_mut(c).unwrap().note = Some("保留备注".into());
    app.map.find_mut(c).unwrap().note_html = Some("<html><body>保留备注</body></html>".into());
    app.map.find_mut(c).unwrap().icons = vec!["idea".into(), "custom-x".into()];
    app.map.find_mut(c).unwrap().attributes = vec![("键".into(), "值".into())];
    app.time_baseline = app.map.clone();
    // 来源与未选中节点使用旧时间戳，便于验证只更新时间戳真正变化的节点。
    for id in [root, a, b, c, a1, b1] {
        if let Some(n) = app.map.find_mut(id) {
            n.created = Some("100".into());
            n.modified = Some("200".into());
        }
    }
    app.time_baseline = app.map.clone();

    // 1) 复制样式：不修改文档、不产生撤销；只读下也允许。
    app.prefs.read_only = true;
    app.select_only(a);
    assert!(app.copy_node_style(a, &ctx));
    assert!(app.style_brush.is_some());
    assert!(app.undo.is_empty());
    app.prefs.read_only = false;
    assert_eq!(app.style_brush_targets(false), vec![a]);

    // 2) 套用到明确选区（b、c），一次撤销；a 自己未被修改。
    app.select_only(b);
    app.toggle_select_node(c);
    // 选区不含来源 a，也不含未选中的 a1/b1/root。
    let mut targets = app.style_brush_targets(false);
    targets.sort();
    assert_eq!(targets, vec![b, c]);
    assert_eq!(app.apply_style_to_selected(&ctx, false), 2);
    assert_eq!(app.undo.len(), 1, "一次批量套用只产生一条撤销记录");
    let source_appearance = NodeAppearance::capture(app.map.find(a).unwrap());
    for id in [b, c] {
        assert_eq!(
            NodeAppearance::capture(app.map.find(id).unwrap()),
            source_appearance,
            "目标节点外观应与来源完全一致（包括覆盖旧样式）"
        );
    }
    // 内容、链接、备注、富文本、属性、图标、创建时间不变；修改时间更新。
    {
        let n = app.map.find(c).unwrap();
        assert_eq!(n.text, "保留文字");
        assert_eq!(n.link.as_deref(), Some("https://example.com/c"));
        assert_eq!(n.note.as_deref(), Some("保留备注"));
        assert_eq!(
            n.note_html.as_deref(),
            Some("<html><body>保留备注</body></html>")
        );
        assert_eq!(n.attributes, vec![("键".to_string(), "值".to_string())]);
        assert_eq!(n.icons, vec!["idea".to_string(), "custom-x".to_string()]);
        assert_eq!(n.created.as_deref(), Some("100"));
        assert_ne!(
            n.modified.as_deref(),
            Some("200"),
            "外观修改应更新 MODIFIED"
        );
    }
    // 未选中节点与来源的时间戳/外观保持不变。
    for id in [root, a, a1, b1] {
        let n = app.map.find(id).unwrap();
        assert_eq!(n.modified.as_deref(), Some("200"), "未编辑节点不应更新时间");
    }
    assert_eq!(app.map.find(a1).unwrap().background, None);
    assert_eq!(app.map.find(b1).unwrap().background, None);
    // 撤销恢复 b/c 的旧外观与时间戳；来源不变。
    app.do_undo(&ctx);
    assert_eq!(
        app.map.find(b).unwrap().background.as_deref(),
        Some("#ffffff")
    );
    assert_eq!(app.map.find(c).unwrap().style, None);
    assert_eq!(app.map.find(c).unwrap().modified.as_deref(), Some("200"));
    assert_eq!(app.map.find(b).unwrap().modified.as_deref(), Some("200"));
    app.do_redo(&ctx);
    assert_eq!(app.map.find(b).unwrap().style.as_deref(), Some("bubble"));

    // 3) 按层级套用：只作用于选中节点中与来源同层（depth=1）的节点。
    app.select_only(root);
    app.toggle_select_node(c);
    app.toggle_select_node(b1);
    // root=0、c=1、b1=2；来源 a 为第 1 层（depth=1）。
    assert_eq!(app.style_brush_targets(true), vec![c]);
    let undo_before = app.undo.len();
    // c 已与来源一致，因此没有真实变化：不写撤销、不改时间。
    assert_eq!(app.apply_style_to_selected(&ctx, true), 0);
    assert_eq!(app.undo.len(), undo_before);
    // 让 c 的外观不同再测试真实变化。
    app.map.find_mut(c).unwrap().background = Some("#123456".into());
    let c_before = NodeAppearance::capture(app.map.find(c).unwrap());
    app.time_baseline = app.map.clone();
    app.select_only(root);
    app.toggle_select_node(c);
    app.toggle_select_node(b1);
    assert_eq!(app.apply_style_to_selected(&ctx, true), 1);
    assert_eq!(app.undo.len(), undo_before + 1);
    assert_ne!(NodeAppearance::capture(app.map.find(c).unwrap()), c_before);
    assert_eq!(
        NodeAppearance::capture(app.map.find(c).unwrap()),
        source_appearance
    );
    assert_eq!(
        app.map.find(root).unwrap().style,
        None,
        "根节点层级不同不应被套用"
    );
    assert_eq!(
        app.map.find(b1).unwrap().style,
        None,
        "后代层级不同不应被套用"
    );

    // 4) 批量清除选中外观：只清选中节点，保留内容；一步撤销。
    app.map.find_mut(c).unwrap().link = Some("https://example.com/keep".into());
    app.select_only(b);
    app.toggle_select_node(c);
    let undo_before = app.undo.len();
    assert_eq!(app.clear_selected_appearance(&ctx), 2);
    assert_eq!(app.undo.len(), undo_before + 1);
    for id in [b, c] {
        assert_eq!(
            NodeAppearance::capture(app.map.find(id).unwrap()),
            NodeAppearance::default()
        );
    }
    assert_eq!(app.map.find(c).unwrap().text, "保留文字");
    assert_eq!(
        app.map.find(c).unwrap().link.as_deref(),
        Some("https://example.com/keep")
    );
    assert_eq!(
        app.map.find(c).unwrap().icons,
        vec!["idea".to_string(), "custom-x".to_string()]
    );
    assert_eq!(app.map.find(a).unwrap().style.as_deref(), Some("bubble"));
    app.do_undo(&ctx);
    assert_eq!(app.map.find(b).unwrap().style.as_deref(), Some("bubble"));
    assert_eq!(
        app.map.find(c).unwrap().background.as_deref(),
        Some("#eef2ff")
    );

    // 5) 已清理后再次清除：无变化不写撤销。
    app.select_only(b);
    app.toggle_select_node(c);
    app.clear_selected_appearance(&ctx);
    let undo_before = app.undo.len();
    assert_eq!(app.clear_selected_appearance(&ctx), 0);
    assert_eq!(app.undo.len(), undo_before);
}

#[test]
fn t33_只读阻止格式刷与批量清除且取消格式刷不改文档() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    styled_style_node(&mut app, a);
    app.select_only(a);
    assert!(app.copy_node_style(a, &ctx));
    app.prefs.read_only = true;
    app.select_only(b);
    let before = mm::to_xml(&app.map).unwrap();
    assert_eq!(app.apply_style_to_selected(&ctx, false), 0);
    assert_eq!(app.apply_style_to_selected(&ctx, true), 0);
    assert_eq!(app.clear_selected_appearance(&ctx), 0);
    assert!(app.undo.is_empty(), "只读拒绝不应产生撤销记录");
    assert_eq!(mm::to_xml(&app.map).unwrap(), before, "只读拒绝不应改文档");
    assert!(
        app.status.contains("只读模式"),
        "应告知只读拦截：{}",
        app.status
    );
    // 取消格式刷只清临时状态，不改文档、不产生撤销。
    app.prefs.read_only = false;
    app.clear_style_brush(&ctx);
    assert!(app.style_brush.is_none());
    assert!(app.undo.is_empty());
    assert_eq!(mm::to_xml(&app.map).unwrap(), before);
    // 无格式刷时套用：提示且不改文档。
    assert_eq!(app.apply_style_to_selected(&ctx, false), 0);
    assert!(app.undo.is_empty());
    // 批量清除没有选中节点时同样不写撤销。
    app.clear_selection();
    assert_eq!(app.clear_selected_appearance(&ctx), 0);
    assert!(app.undo.is_empty());
}

#[test]
fn t34_界面深浅与导图主题分离且自定义主题持久化() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "分支", None).unwrap();
    let _a1 = app.map.add_child(a, "子节点", None).unwrap();
    app.map.find_mut(a).unwrap().created = Some("100".into());
    app.map.find_mut(a).unwrap().modified = Some("200".into());
    app.time_baseline = app.map.clone();
    let before = mm::to_xml(&app.map).unwrap();
    assert!(!app.dirty);
    assert!(app.undo.is_empty());
    let classic = app.style.map_palette();
    // 界面深浅独立：切换界面深浅不改变导图主题调色板。
    app.prefs.theme = ThemeMode::Dark;
    assert_eq!(app.style.map_palette(), classic);
    assert_eq!(app.style.map_theme, MapTheme::Classic);
    app.prefs.theme = ThemeMode::Light;
    assert_eq!(app.style.map_palette(), classic);

    // 切换导图主题：不改文档、不产生撤销、不标记脏、不更新时间戳。
    app.set_map_theme(&ctx, MapTheme::Business);
    assert_eq!(app.style.map_theme, MapTheme::Business);
    assert_eq!(app.prefs.map_theme, MapTheme::Business);
    let business = app.style.map_palette();
    assert_ne!(business, classic);
    assert_eq!(
        business.canvas_bg,
        egui::Color32::from_rgb(0xF8, 0xFA, 0xFC)
    );
    assert_eq!(
        business.branch_color(0),
        egui::Color32::from_rgb(0x2B, 0x6C, 0xB0)
    );
    assert!(app.undo.is_empty());
    assert!(!app.dirty);
    assert_eq!(mm::to_xml(&app.map).unwrap(), before);
    assert_eq!(app.map.find(a).unwrap().modified.as_deref(), Some("200"));
    // 界面深浅改变后导图主题仍保持不变。
    app.prefs.theme = ThemeMode::Dark;
    assert_eq!(app.style.map_palette(), business);
    app.prefs.theme = ThemeMode::Light;
    assert_eq!(app.style.map_palette(), business);

    // 只读模式下切换导图主题（视图/偏好）允许，且仍不改文档。
    app.prefs.read_only = true;
    app.set_map_theme(&ctx, MapTheme::Print);
    assert_eq!(app.style.map_theme, MapTheme::Print);
    assert_eq!(
        app.style.map_palette().canvas_bg,
        egui::Color32::WHITE,
        "打印主题应为白底"
    );
    assert!(app.undo.is_empty());
    assert_eq!(mm::to_xml(&app.map).unwrap(), before);
    app.prefs.read_only = false;

    // 自定义主题：背景/根节点/主色进入调色板；其余分支色由主色派生且互不相同。
    app.set_custom_map_colors(
        &ctx,
        egui::Color32::from_rgb(0x10, 0x20, 0x30),
        egui::Color32::from_rgb(0x40, 0x50, 0x60),
        egui::Color32::from_rgb(0xFF, 0x88, 0x00),
    );
    assert_eq!(app.style.map_theme, MapTheme::Custom);
    assert_eq!(app.prefs.map_theme, MapTheme::Custom);
    let custom = app.style.map_palette();
    assert_eq!(custom.canvas_bg, egui::Color32::from_rgb(0x10, 0x20, 0x30));
    assert_eq!(custom.root_fill, egui::Color32::from_rgb(0x40, 0x50, 0x60));
    assert_eq!(
        custom.branch_color(0),
        egui::Color32::from_rgb(0xFF, 0x88, 0x00)
    );
    assert!(custom.dark);
    for i in 1..8 {
        assert_ne!(
            custom.branch_color(i),
            custom.branch_color(0),
            "派生分支色应不同"
        );
    }
    assert_eq!(mm::to_xml(&app.map).unwrap(), before);
    // 偏好往返保留主题与自定义颜色。
    let text = app.prefs.to_text();
    let back = AppPrefs::from_text(&text);
    assert_eq!(back.map_theme, MapTheme::Custom);
    assert_eq!(back.custom_map_theme, app.prefs.custom_map_theme);
    assert_eq!(back.custom_map_theme.background, "#102030");
    assert_eq!(back.custom_map_theme.root_fill, "#405060");
    assert_eq!(back.custom_map_theme.accent, "#ff8800");
    assert_eq!(back.theme, ThemeMode::Light);

    // 非法/缺失配置回退默认；合法 RGB/HEX 输入规范化。
    let bad = AppPrefs::from_text(
            "map_theme=weird\nmap_custom_bg=not-a-color\nmap_custom_root=#12\nmap_custom_accent=rgb(999,0,0)\n",
        );
    assert_eq!(bad.map_theme, MapTheme::Classic);
    assert_eq!(bad.custom_map_theme, CustomMapTheme::default());
    let good = AppPrefs::from_text(
            "map_theme=custom\nmap_custom_bg=rgb(10, 20, 30)\nmap_custom_root=#abc\nmap_custom_accent=#FF8800\ntheme=dark\n",
        );
    assert_eq!(good.map_theme, MapTheme::Custom);
    assert_eq!(good.theme, ThemeMode::Dark);
    assert_eq!(good.custom_map_theme.background, "#0a141e");
    assert_eq!(good.custom_map_theme.root_fill, "#aabbcc");
    assert_eq!(good.custom_map_theme.accent, "#ff8800");
    // 自定义主题的非法颜色在调色板中回退经典默认，不 panic。
    let fallback = theme::map_palette(
        MapTheme::Custom,
        &CustomMapTheme {
            background: "not-a-color".into(),
            root_fill: "not-a-color".into(),
            accent: "not-a-color".into(),
        },
    );
    assert_eq!(fallback.canvas_bg, theme::CANVAS_BG);
    assert_eq!(fallback.root_fill, theme::ROOT_FILL);
    assert_eq!(fallback.branch_color(0), theme::BRANCH_COLORS[0]);
}

#[test]
fn t34_从模板新建副本不改模板且保留其它标签页() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    // 当前文档有内容修改，不能被模板覆盖。
    let own = app.map.add_child(root, "原有事项", None).unwrap();
    app.map.find_mut(own).unwrap().note = Some("原备注".into());
    app.dirty = true;
    // 从会议模板新建：当前不是空白页，应新开标签页。
    app.action_new_from_template(TemplateKind::Meeting, &ctx);
    assert_eq!(app.tabs.entries.len(), 2);
    assert_eq!(app.map.root.text, "会议纪要");
    assert!(app.dirty, "模板内容未保存，应标记未保存");
    assert!(app.file_path.is_none());
    assert!(app.undo.is_empty());
    assert!(app.status.contains("会议纪要"), "{}", app.status);
    assert!(app.tabs.entries[0]
        .doc
        .map
        .find(own)
        .is_some_and(|n| n.note.as_deref() == Some("原备注")));
    assert_eq!(app.tabs.entries[0].doc.map.root.text, "根");
    // 编辑当前副本：再建项目模板时不得复用被改过的副本内容。
    app.map.root.text = "被我改过的会议副本".into();
    app.action_new_from_template(TemplateKind::Project, &ctx);
    assert_eq!(app.tabs.entries.len(), 3);
    assert_eq!(app.map.root.text, "项目计划");
    assert_eq!(
        app.tabs.entries[1].doc.map.root.text, "被我改过的会议副本",
        "上一标签页的编辑应保留"
    );
    // 模板定义本身不受用户修改影响（重新构建仍是原始结构）。
    let fresh = templates::build(TemplateKind::Meeting);
    assert_eq!(fresh.root.text, "会议纪要");
    assert!(fresh.root.children.iter().any(|c| c.text == "会议信息"));
    // 新建后撤销栈为空（模板副本是全新文档）。
    assert!(app.undo.is_empty());
    // 空白未命名标签页可直接复用，不额外开标签页。
    let mut blank = test_app();
    blank.action_new_from_template(TemplateKind::Swot, &ctx);
    assert_eq!(blank.tabs.entries.len(), 1);
    assert_eq!(blank.map.root.text, "SWOT 分析");
    assert!(blank
        .map
        .root
        .children
        .iter()
        .any(|c| c.text.contains("Strengths")));
    assert!(blank.dirty);
    assert!(blank.file_path.is_none());
}

fn t37_png_fixture(color: [u8; 3], size: u32) -> Vec<u8> {
    let img =
        image::RgbaImage::from_pixel(size, size, image::Rgba([color[0], color[1], color[2], 255]));
    let mut out = Vec::new();
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .unwrap();
    out
}

#[test]
fn t37_自定义图标导入保存迁移缺失回退与打包() {
    let ctx = Context::default();
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join(format!("t37-app-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let dir = base.join("a");
    std::fs::create_dir_all(&dir).unwrap();
    let src = base.join("badge.png");
    std::fs::write(&src, t37_png_fixture([10, 20, 30], 8)).unwrap();

    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    app.select_only(a);
    app.file_path = Some(dir.join("map.mm"));
    app.map.find_mut(a).unwrap().created = Some("100".into());
    app.map.find_mut(a).unwrap().modified = Some("200".into());
    app.time_baseline = app.map.clone();
    let code = app
        .import_custom_icon_file(&src, &ctx)
        .expect("导入自定义图标应成功");
    assert_eq!(code, "user:badge.png");
    assert_eq!(app.map.find(a).unwrap().icons, vec![code.clone()]);
    assert!(
        dir.join("icons/badge.png").is_file(),
        "已保存地图应写入 icons/"
    );
    assert!(src.is_file(), "不移动/删除用户原件");
    assert_eq!(app.undo.len(), 1, "导入并附加图标只产生一次撤销");
    {
        let n = app.map.find(a).unwrap();
        assert_eq!(n.text, "A");
        assert_eq!(n.created.as_deref(), Some("100"));
        assert_ne!(
            n.modified.as_deref(),
            Some("200"),
            "新增图标应更新 MODIFIED"
        );
    }
    // 只读模式拒绝导入：不改图标/撤销/文档。
    app.prefs.read_only = true;
    let before = mm::to_xml(&app.map).unwrap();
    assert!(app.import_custom_icon_file(&src, &ctx).is_none());
    assert_eq!(app.undo.len(), 1);
    assert_eq!(mm::to_xml(&app.map).unwrap(), before);
    assert!(app.status.contains("只读模式"), "{}", app.status);
    app.prefs.read_only = false;

    // 保存到地图目录：图标代码与顺序写回，重新解析仍保留。
    let map_path = dir.join("map.mm");
    assert!(app.save_as_path(&map_path, &ctx));
    let parsed = mm::parse(&std::fs::read(&map_path).unwrap()).unwrap();
    assert_eq!(parsed.root.children[0].icons, vec![code.clone()]);

    // 缺失图标 + 未知图标：另存到新目录时迁移已有图标、保留缺失引用与原顺序，不阻塞保存。
    let dir2 = base.join("b");
    std::fs::create_dir_all(&dir2).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    app.map.find_mut(b).unwrap().icons = vec![
        "user:gone.png".into(),
        "idea".into(),
        "custom-unknown".into(),
    ];
    app.select_only(b);
    let map2_path = dir2.join("map2.mm");
    assert!(app.save_as_path(&map2_path, &ctx));
    assert!(
        dir2.join("icons/badge.png").is_file(),
        "另存应复制自定义图标"
    );
    assert!(!dir2.join("icons/gone.png").exists());
    assert!(
        app.status.contains("自定义图标缺失"),
        "保存状态应提示缺失图标：{}",
        app.status
    );
    let parsed2 = mm::parse(&std::fs::read(&map2_path).unwrap()).unwrap();
    let b2 = parsed2
        .root
        .children
        .iter()
        .find(|n| n.text == "B")
        .unwrap();
    assert_eq!(
        b2.icons,
        vec![
            "user:gone.png".to_string(),
            "idea".to_string(),
            "custom-unknown".to_string()
        ],
        "缺失自定义图标与未知图标保留名称与顺序"
    );
    // 无图标文件时仍能重新打开并再次保存。
    let mut reopened = test_app();
    assert!(reopened.load_file(&map2_path, &ctx));
    let tmp_path = dir2.join("again.mm");
    assert!(reopened.save_as_path(&tmp_path, &ctx));
    assert!(tmp_path.is_file());

    // ZIP 打包/解包：自定义图标随 T31 资源一起进入压缩包并可离线打开。
    let (zip, summary) =
        crate::media::pack_map_zip(&reopened.map, Some(dir2.as_path()), "map2.mm").unwrap();
    assert!(summary.entry_count >= 2, "ZIP 应包含 .mm 与图标");
    assert!(
        summary.missing.iter().any(|s| s.contains("gone.png")),
        "打包摘要应列出缺失图标：{:?}",
        summary.missing
    );
    let unpack_dir = base.join("unpacked");
    let result = crate::media::unpack_zip_bytes(&zip, &unpack_dir).unwrap();
    assert!(
        result.files.iter().any(|f| f == "icons/badge.png"),
        "解包文件：{:?}",
        result.files
    );
    let unpacked_mm = result
        .mm_files
        .iter()
        .find(|f| !f.contains('/'))
        .cloned()
        .expect("ZIP 应包含 .mm");
    let unpacked_map = mm::parse(&std::fs::read(unpack_dir.join(unpacked_mm)).unwrap()).unwrap();
    assert!(unpacked_map
        .root
        .children
        .iter()
        .any(|n| n.icons.iter().any(|i| i == "user:badge.png")));

    // 未命名地图：导入先暂存，首次保存时物化到 icons/ 并改写引用。
    let mut blank = test_app();
    blank.select_only(blank.map.root.id);
    let pending = blank
        .import_custom_icon_file(&src, &ctx)
        .expect("未命名地图导入应暂存");
    assert!(pending.starts_with(crate::icons::PENDING_ICON_PREFIX));
    assert!(blank.map.root.icons[0].starts_with("pending-icon://"));
    let dir3 = base.join("c");
    std::fs::create_dir_all(&dir3).unwrap();
    let pending_path = dir3.join("pending.mm");
    assert!(blank.save_as_path(&pending_path, &ctx));
    let saved_icons = &blank.map.root.icons;
    assert_eq!(saved_icons.len(), 1);
    assert!(saved_icons[0].starts_with("user:"), "{:?}", saved_icons);
    assert!(dir3
        .join("icons")
        .join(saved_icons[0].trim_start_matches("user:"))
        .is_file());
    assert!(
        crate::icons::pending_icon_bytes(&pending).is_none(),
        "保存成功后暂存应清理"
    );
    let parsed3 = mm::parse(&std::fs::read(&pending_path).unwrap()).unwrap();
    assert_eq!(parsed3.root.icons, *saved_icons);
}

#[test]
fn t36_图标按别名切换并可排序移除且未知图标原样保留() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    app.map.find_mut(a).unwrap().icons = vec![
        "idea".into(),
        "custom-unknown".into(),
        "Mail".into(),
        "star".into(),
    ];
    // 按别名 `mail` 移除规范写法 `Mail`，不触碰未知图标
    app.toggle_node_icon(a, "mail", &ctx);
    assert_eq!(
        app.map.find(a).unwrap().icons,
        vec![
            "idea".to_string(),
            "custom-unknown".to_string(),
            "star".to_string()
        ]
    );
    // 未知图标只按原名精确匹配；不同未知名称不会被误判为同一个
    app.toggle_node_icon(a, "custom-other", &ctx);
    assert_eq!(app.map.find(a).unwrap().icons.len(), 4);
    app.toggle_node_icon(a, "custom-other", &ctx);
    assert_eq!(
        app.map.find(a).unwrap().icons,
        vec![
            "idea".to_string(),
            "custom-unknown".to_string(),
            "star".to_string()
        ]
    );
    // 排序：未知图标同样参与移动，名称不变
    app.move_node_icon(a, 1, -1, &ctx);
    assert_eq!(
        app.map.find(a).unwrap().icons,
        vec![
            "custom-unknown".to_string(),
            "idea".to_string(),
            "star".to_string()
        ]
    );
    app.move_node_icon(a, 2, 1, &ctx);
    assert_eq!(
        app.map.find(a).unwrap().icons,
        vec![
            "custom-unknown".to_string(),
            "idea".to_string(),
            "star".to_string()
        ],
        "越界移动不改变顺序"
    );
    app.move_node_icon(a, 0, 1, &ctx);
    assert_eq!(
        app.map.find(a).unwrap().icons,
        vec![
            "idea".to_string(),
            "custom-unknown".to_string(),
            "star".to_string()
        ]
    );
    // 单个移除
    app.remove_node_icon_at(a, 1, &ctx);
    assert_eq!(
        app.map.find(a).unwrap().icons,
        vec!["idea".to_string(), "star".to_string()]
    );
    app.remove_node_icon_at(a, 99, &ctx);
    assert_eq!(
        app.map.find(a).unwrap().icons,
        vec!["idea".to_string(), "star".to_string()]
    );
    // 撤销逐步恢复；清除全部也保持原名
    app.do_undo(&ctx);
    assert_eq!(
        app.map.find(a).unwrap().icons,
        vec![
            "idea".to_string(),
            "custom-unknown".to_string(),
            "star".to_string()
        ]
    );
    app.clear_node_icons(a, &ctx);
    assert!(app.map.find(a).unwrap().icons.is_empty());
    app.do_undo(&ctx);
    assert_eq!(
        app.map.find(a).unwrap().icons,
        vec![
            "idea".to_string(),
            "custom-unknown".to_string(),
            "star".to_string()
        ]
    );
}

#[test]
fn t32_颜色输入缓冲保留未提交输入并跟随即时改动() {
    let mut node = Node::new(1, "x");
    node.background = Some("#eef2ff".into());
    let mut inputs = StyleColorInputs::default();
    inputs.sync(&node);
    assert_eq!(inputs.bg, "#eef2ff");
    // 正在输入但尚未提交：节点未变化，缓冲文本保持不变
    inputs.bg = "rgb(1,2,3".into();
    inputs.sync(&node);
    assert_eq!(inputs.bg, "rgb(1,2,3");
    // 节点值变化（提交/色板/撤销）后，输入框同步为规范值
    node.background = Some("#010203".into());
    inputs.sync(&node);
    assert_eq!(inputs.bg, "#010203");
    node.color = Some("#ffffff".into());
    inputs.sync(&node);
    assert_eq!(inputs.fg, "#ffffff");
    node.cloud = Some("#60a5fa".into());
    inputs.sync(&node);
    assert_eq!(inputs.cloud, "#60a5fa");
    node.border_color = Some("#ff0000".into());
    inputs.sync(&node);
    assert_eq!(inputs.border, "#ff0000");
    node.edge = Some(crate::model::EdgeStyle {
        color: Some("#00aa00".into()),
        ..Default::default()
    });
    inputs.sync(&node);
    assert_eq!(inputs.edge, "#00aa00");
    // 切换到另一个节点：全部缓冲按新节点重置
    let other = Node::new(2, "y");
    inputs.bg_err = true;
    inputs.sync(&other);
    assert_eq!(inputs.node, Some(2));
    assert_eq!(inputs.bg, "");
    assert_eq!(inputs.fg, "");
    assert!(!inputs.bg_err);
}

/// T32/T35/T40/T41 集成：外观修改真实变化才产生撤销与 MODIFIED 更新；
/// 无变化不写撤销/不清空重做/不改时间；重置保留 T40 属性、T05 箭头扩展属性、时间、图标与备注/链接。
#[test]
fn t32_t35_t41_外观编辑与重置仅真实变化才更新时间并保留属性时间链接() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    const OLD_CREATED: &str = "1000000000";
    const OLD_MODIFIED: &str = "1000000000000";
    {
        let n = app.map.find_mut(a).unwrap();
        n.created = Some(OLD_CREATED.into());
        n.modified = Some(OLD_MODIFIED.into());
        n.attributes = vec![
            ("优先级".into(), "高".into()),
            ("标签".into(), "x".into()),
            ("优先级".into(), "低".into()),
        ];
        n.link = Some("https://example.com/a".into());
        n.note = Some("备注".into());
        n.icons = vec!["idea".into(), "custom-unknown".into()];
        n.arrowlinks.push(ArrowLink {
            destination: "ID_root".into(),
            target: Some(root),
            start_arrow: Some("None".into()),
            end_arrow: Some("Default".into()),
            color: Some("#00aa00".into()),
            extra_attrs: vec![
                ("ID".into(), "ID_arrow_1".into()),
                ("STARTINCLINATION".into(), "10;20;".into()),
                ("ENDINCLINATION".into(), "30;40;".into()),
            ],
        });
    }
    {
        let root_node = app.map.find_mut(root).unwrap();
        root_node.created = Some(OLD_CREATED.into());
        root_node.modified = Some(OLD_MODIFIED.into());
    }
    app.time_baseline = app.map.clone();

    // 真实外观修改：一次撤销、仅该节点 MODIFIED 更新，CREATED/根节点时间不变
    app.update_node_look(a, "设置外观", &ctx, |n| {
        n.style = Some("bubble".into());
        n.background = Some("#eef2ff".into());
        n.border_color = Some("#ff0000".into());
        n.border_width = Some(2.0);
        n.border_dash = Some("DASHES".into());
        n.max_width = Some(140.0);
        n.wrap = Some(false);
        n.padding_x = Some(16.0);
        n.padding_y = Some(8.0);
        n.cloud = Some("#60a5fa".into());
        n.cloud_shape = Some("STAR".into());
        n.edge = Some(crate::model::EdgeStyle {
            color: Some("#123456".into()),
            style: Some("horizontal".into()),
            width: Some(2.5),
            dash: Some("DASHES".into()),
        });
    });
    assert_eq!(app.undo.len(), 1);
    let modified_after = app.map.find(a).unwrap().modified.clone().unwrap();
    assert_ne!(modified_after, OLD_MODIFIED);
    assert_eq!(
        app.map.find(a).unwrap().created.as_deref(),
        Some(OLD_CREATED)
    );
    assert_eq!(
        app.map.find(root).unwrap().modified.as_deref(),
        Some(OLD_MODIFIED),
        "只改子节点外观不应改写父节点时间"
    );

    // 重复设置相同外观：不产生撤销、不改时间、状态栏提示未变化
    app.update_node_look(a, "设置外观", &ctx, |n| {
        n.style = Some("bubble".into());
        n.border_color = Some("#ff0000".into());
    });
    assert_eq!(app.undo.len(), 1, "无变化不应新增撤销");
    assert_eq!(
        app.map.find(a).unwrap().modified.as_deref(),
        Some(modified_after.as_str()),
        "无变化不应改写 MODIFIED"
    );
    assert!(app.status.contains("未变化"), "状态：{}", app.status);

    // 撤销后保留重做；无变化外观修改不得清空重做栈
    app.do_undo(&ctx);
    assert_eq!(app.redo.len(), 1);
    app.update_node_look(a, "无操作", &ctx, |_n| {});
    assert_eq!(app.redo.len(), 1, "无变化不应清空重做栈");
    assert_eq!(app.undo.len(), 0);
    app.do_redo(&ctx);
    assert_eq!(app.map.find(a).unwrap().style.as_deref(), Some("bubble"));
    assert_eq!(
        app.map.find(a).unwrap().modified.as_deref(),
        Some(modified_after.as_str())
    );

    // 一键重置：清空外观，保留 T40 属性、T41 时间、T05 箭头扩展属性、图标/备注/链接
    let before_reset = mm::to_xml(&app.map).unwrap();
    let undo_before = app.undo.len();
    app.reset_node_appearance(a, &ctx);
    assert_eq!(app.undo.len(), undo_before + 1);
    {
        let n = app.map.find(a).unwrap();
        assert!(n.style.is_none() && n.background.is_none() && n.cloud.is_none());
        assert!(n.cloud_shape.is_none() && n.edge.is_none() && n.border_color.is_none());
        assert!(n.max_width.is_none() && n.wrap.is_none());
        assert!(n.padding_x.is_none() && n.padding_y.is_none());
        assert_eq!(n.created.as_deref(), Some(OLD_CREATED));
        assert_ne!(n.modified.as_deref(), Some(OLD_MODIFIED));
        // 重置与上次外观修改可能落在同一毫秒，时间只要求不回退且已重新写入
        let reset_ms = crate::model::parse_node_timestamp(n.modified.as_deref().unwrap()).unwrap();
        let after_ms = crate::model::parse_node_timestamp(&modified_after).unwrap();
        assert!(reset_ms >= after_ms, "重置后 MODIFIED 不应早于上次修改");
        assert_eq!(
            n.attributes,
            vec![
                ("优先级".to_string(), "高".to_string()),
                ("标签".to_string(), "x".to_string()),
                ("优先级".to_string(), "低".to_string()),
            ]
        );
        assert_eq!(n.link.as_deref(), Some("https://example.com/a"));
        assert_eq!(n.note.as_deref(), Some("备注"));
        assert_eq!(
            n.icons,
            vec!["idea".to_string(), "custom-unknown".to_string()]
        );
        assert_eq!(n.arrowlinks.len(), 1);
        assert_eq!(
            n.arrowlinks[0].extra_attrs,
            vec![
                ("ID".to_string(), "ID_arrow_1".to_string()),
                ("STARTINCLINATION".to_string(), "10;20;".to_string()),
                ("ENDINCLINATION".to_string(), "30;40;".to_string()),
            ]
        );
    }
    assert_ne!(before_reset, mm::to_xml(&app.map).unwrap());

    // 已是默认外观时再次重置：不产生撤销、不改时间、不丢属性/时间
    let modified_reset = app.map.find(a).unwrap().modified.clone();
    let undo_now = app.undo.len();
    app.reset_node_appearance(a, &ctx);
    assert_eq!(app.undo.len(), undo_now);
    assert_eq!(app.map.find(a).unwrap().modified, modified_reset);
    assert!(app.status.contains("无需重置"), "状态：{}", app.status);

    // 清理后的地图写回再解析：属性、重复键、时间、箭头扩展属性仍完整保留
    let xml = mm::to_xml(&app.map).unwrap();
    let reparsed = mm::parse(xml.as_bytes()).unwrap();
    let again = reparsed.find(a).unwrap();
    assert_eq!(again.created.as_deref(), Some(OLD_CREATED));
    assert_eq!(again.attributes.len(), 3);
    assert_eq!(again.arrowlinks[0].extra_attrs.len(), 3);
    assert_eq!(
        again.icons,
        vec!["idea".to_string(), "custom-unknown".to_string()]
    );
    assert!(reparsed.save_risks().is_empty());
}

/// T23/T32/T36 集成：通过外观面板修改颜色或图标后，活动过滤立即重新匹配并更新隐藏状态。
#[test]
fn t23_t32_t36_颜色与图标修改后过滤结果即时刷新() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    app.time_baseline = app.map.clone();

    // 按背景色过滤：初始无匹配（仅根可见，A/B 隐藏）
    app.filter.logic = FilterLogic::And;
    app.filter.conditions = vec![FilterCondition::Color {
        field: crate::model::FilterColorField::Background,
        hex: "#ff0000".into(),
    }];
    let count = app.apply_filter(&ctx);
    assert_eq!(count, 0);
    assert!(app.filter.active);
    assert!(app.map.find(a).unwrap().filter_hidden);
    assert!(app.map.find(b).unwrap().filter_hidden);

    // 外观面板改背景色为匹配值：过滤结果立即包含 A，并刷新隐藏标记
    app.update_node_look(a, "设置背景", &ctx, |n| {
        n.background = Some("#FF0000".into());
        n.style = Some("bubble".into());
    });
    assert_eq!(app.filter.matches, vec![a]);
    assert!(!app.map.find(a).unwrap().filter_hidden);
    assert!(app.map.find(b).unwrap().filter_hidden);
    assert!(app.filter.active, "样式修改不应清除过滤视图");

    // 再改回不匹配颜色：A 立即隐藏
    app.update_node_look(a, "清除匹配", &ctx, |n| {
        n.background = Some("#00ff00".into());
    });
    assert!(app.filter.matches.is_empty());
    assert!(app.map.find(a).unwrap().filter_hidden);

    // 按图标过滤：点击图标后面板动作走 toggle_node_icon，过滤即时刷新
    app.filter.conditions = vec![FilterCondition::Icon {
        icon: "idea".into(),
    }];
    assert_eq!(app.apply_filter(&ctx), 0);
    app.toggle_node_icon(a, "idea", &ctx);
    assert_eq!(app.filter.matches, vec![a]);
    assert!(!app.map.find(a).unwrap().filter_hidden);
    assert!(app.map.find(b).unwrap().filter_hidden);
    // 排序/移除图标同样触发过滤刷新
    app.map.find_mut(a).unwrap().icons.push("star".into());
    app.move_node_icon(a, 0, 1, &ctx);
    assert_eq!(app.filter.matches, vec![a]);
    app.remove_node_icon_at(a, 0, &ctx);
    assert_eq!(app.filter.matches, vec![a]);
    app.toggle_node_icon(a, "idea", &ctx);
    assert!(app.filter.matches.is_empty());
    assert!(app.map.find(a).unwrap().filter_hidden);
}

#[test]
fn t47_t32_t35_t36_只读阻止样式写入与撤销重做但允许查看导出() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    app.time_baseline = app.map.clone();
    // 正常状态写入样式与图标，再撤销一步以同时保留可撤销/可重做栈
    app.update_node_look(a, "设置外观", &ctx, |n| {
        n.style = Some("bubble".into());
        n.background = Some("#eef2ff".into());
        n.color = Some("#112233".into());
        n.border_color = Some("#ff0000".into());
        n.font = Some(crate::model::NodeFont {
            name: Some("SansSerif".into()),
            size: Some(15.0),
            bold: true,
            italic: false,
        });
        n.cloud = Some("#60a5fa".into());
        n.cloud_shape = Some("STAR".into());
        n.edge = Some(crate::model::EdgeStyle {
            color: Some("#00aa00".into()),
            style: Some("horizontal".into()),
            width: Some(2.0),
            dash: Some("DASHES".into()),
        });
        n.icons = vec!["idea".into(), "custom-unknown".into(), "Mail".into()];
    });
    app.toggle_node_icon(a, "star", &ctx);
    app.do_undo(&ctx);
    assert!(!app.undo.is_empty() && !app.redo.is_empty());

    app.select_only(a);
    app.dirty = true;
    let before_xml = mm::to_xml(&app.map).unwrap();
    let before_undo = app.undo.len();
    let before_redo = app.redo.len();
    let before_modified = app.map.find(a).unwrap().modified.clone();
    let before_icons = app.map.find(a).unwrap().icons.clone();
    app.prefs.read_only = true;

    // 只读：背景/文字色、连续开关、字体（含清空）、连线（含清除）、图标（切换/排序/移除/清空）、
    // 通用外观修改与一键重置、箭头与分支方向、撤销重做，全部在方法级被拒绝。
    app.set_node_background(a, Some("#ffcc00"), &ctx);
    assert!(app.status.contains("只读模式"));
    app.set_selected_background(Some("#ffcc00"), &ctx);
    app.set_node_color(a, Some("#ff0000"), &ctx);
    app.set_node_cloud(a, Some("#123456".into()), &ctx);
    app.update_node_font(
        a,
        |f| {
            f.bold = !f.bold;
            f.size = Some(22.0);
        },
        &ctx,
    );
    app.clear_node_font(a, &ctx);
    app.update_node_edge(
        a,
        |e| {
            e.width = Some(4.0);
        },
        &ctx,
    );
    app.clear_node_edge(a, &ctx);
    app.toggle_node_icon(a, "star", &ctx);
    app.remove_node_icon_at(a, 0, &ctx);
    app.move_node_icon(a, 0, 1, &ctx);
    app.clear_node_icons(a, &ctx);
    app.update_node_look(a, "改外观", &ctx, |n| {
        n.style = Some("fork".into());
        n.border_width = Some(5.0);
        n.background = None;
    });
    app.reset_node_appearance(a, &ctx);
    app.add_arrowlink(a, b, &ctx);
    app.remove_arrowlink(a, 0, &ctx);
    app.set_branch_side(a, "right", &ctx);
    app.do_undo(&ctx);
    app.do_redo(&ctx);

    assert_eq!(
        mm::to_xml(&app.map).unwrap(),
        before_xml,
        "只读下所有样式/图标/箭头/分支方向写入与撤销重做不得改动地图"
    );
    assert_eq!(app.undo.len(), before_undo);
    assert_eq!(app.redo.len(), before_redo);
    assert_eq!(app.map.find(a).unwrap().modified, before_modified);
    assert_eq!(app.map.find(a).unwrap().icons, before_icons);
    assert!(app.dirty);

    // 只读允许选择/查看与导出，导出仍渲染已保存的样式（只读只阻止写入）
    app.select_only(b);
    assert_eq!(app.selected, Some(b));
    let state = ExportDialogState::new(ExportKind::Svg);
    let svg = String::from_utf8(app.export_dialog_bytes(&state, None).unwrap()).unwrap();
    assert!(svg.contains("A") && svg.contains("B"));
    assert!(svg.contains("fill=\"#eef2ff\""));
    assert!(svg.contains("fill=\"#60a5fa\" fill-opacity=\"0.18\""));
    assert!(svg.contains("fill=\"#112233\""));
    assert!(svg.contains("stroke=\"#ff0000\""));
    assert_eq!(mm::to_xml(&app.map).unwrap(), before_xml);

    // 关闭只读后恢复写入、撤销与时间更新；重复相同值不写撤销（T41）
    app.prefs.read_only = false;
    app.select_only(a);
    let undo_now = app.undo.len();
    app.update_node_look(a, "修改边框", &ctx, |n| {
        n.border_width = Some(3.0);
    });
    assert_eq!(app.undo.len(), undo_now + 1);
    assert_eq!(app.map.find(a).unwrap().border_width, Some(3.0));
    let modified_now = app.map.find(a).unwrap().modified.clone();
    app.update_node_look(a, "重复", &ctx, |n| {
        n.border_width = Some(3.0);
    });
    assert_eq!(app.undo.len(), undo_now + 1);
    assert_eq!(app.map.find(a).unwrap().modified, modified_now);
    app.do_undo(&ctx);
    assert_ne!(app.map.find(a).unwrap().border_width, Some(3.0));
    // 旧样式写入入口（保留用于只读守卫校验）在可写时生效并更新撤销栈；
    // 已是默认时再次清除不写撤销/时间。
    let undo_after_undo = app.undo.len();
    app.clear_node_edge(a, &ctx);
    assert!(app.map.find(a).unwrap().edge.is_none());
    assert_eq!(app.undo.len(), undo_after_undo + 1);
    let modified_cleared = app.map.find(a).unwrap().modified.clone();
    app.clear_node_edge(a, &ctx);
    assert_eq!(app.undo.len(), undo_after_undo + 1);
    assert_eq!(app.map.find(a).unwrap().modified, modified_cleared);
    app.do_undo(&ctx);
    assert!(app.map.find(a).unwrap().edge.is_some());
}

/// T46/T47/T23 × T32/T35/T36：专注根/仅路径投影与过滤隐藏下，布局仅包含可见投影节点，
/// 投影副本保留外观字段；整图导出按 T47/T23/T55 语义包含全部节点并输出样式。
#[test]
fn t46_t47_t23_t32_投影与过滤下样式保留且布局仅投影导出完整() {
    let ctx = Context::default();
    // 真实字体测量需要先安装字体并跑过一帧（与画布/导出不头测量一致）
    crate::text::install_fonts(&ctx);
    let _ = ctx.run(egui::RawInput::default(), |_| {});
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A分支", None).unwrap();
    let a1 = app.map.add_child(a, "A1子节点", None).unwrap();
    let b = app.map.add_child(root, "B分支", None).unwrap();
    let b1 = app.map.add_child(b, "B1子节点", None).unwrap();
    {
        let n = app.map.find_mut(a).unwrap();
        n.style = Some("bubble".into());
        n.background = Some("#eef2ff".into());
        n.border_color = Some("#ff0000".into());
        n.border_width = Some(2.0);
        n.cloud = Some("#60a5fa".into());
        n.cloud_shape = Some("STAR".into());
        n.font = Some(crate::model::NodeFont {
            name: Some("Microsoft YaHei".into()),
            size: Some(16.0),
            bold: true,
            italic: false,
        });
        n.icons = vec!["idea".into(), "custom-unknown".into()];
        n.note = Some("A 的备注".into());
    }
    {
        let n = app.map.find_mut(a1).unwrap();
        n.style = Some("fork".into());
        n.border_color = Some("#16a34a".into());
        n.border_dash = Some("DISTANT_DOTS".into());
        n.cloud = Some("#fbbf24".into());
        n.cloud_shape = Some("ROUND_RECT".into());
        n.max_width = Some(90.0);
        n.padding_x = Some(14.0);
        n.padding_y = Some(6.0);
        n.edge = Some(crate::model::EdgeStyle {
            color: Some("#2e86ab".into()),
            style: Some("horizontal".into()),
            width: Some(2.5),
            dash: Some("DOTS_AND_DASHES".into()),
        });
    }
    app.map.find_mut(b).unwrap().background = Some("#fef3c7".into());
    app.map.find_mut(b1).unwrap().style = Some("fork".into());
    app.time_baseline = app.map.clone();
    let style = app.style.clone();
    let measure = |n: &Node, f: f32| {
        let wrap = style.node_wrap_width(n);
        crate::text::measure_node_text(&ctx, n, f, wrap)
    };

    // T47 专注：投影临时根为 A，只包含 A 子树；节点外观/云框/字体保留
    app.select_only(a);
    app.enter_focus(&ctx);
    assert_eq!(app.focus_root, Some(a));
    app.refresh_view_projection();
    let focused = app.display_map().clone();
    assert_eq!(focused.root.id, a);
    assert_eq!(focused.root.style.as_deref(), Some("bubble"));
    assert_eq!(focused.root.background.as_deref(), Some("#eef2ff"));
    assert_eq!(focused.root.cloud_shape.as_deref(), Some("STAR"));
    assert_eq!(
        focused.root.icons,
        vec!["idea".to_string(), "custom-unknown".to_string()]
    );
    assert!(focused.find(a1).is_some());
    assert!(focused.find(b).is_none() && focused.find(b1).is_none());
    let lay_focus = crate::layout::layout(&focused, &style, measure);
    assert!(lay_focus.boxes.contains_key(&a) && lay_focus.boxes.contains_key(&a1));
    assert!(!lay_focus.boxes.contains_key(&b) && !lay_focus.boxes.contains_key(&b1));
    // 投影布局中 A1 仍套用节点级内边距/最大宽度
    let na1 = focused.find(a1).unwrap();
    let font_a1 = style.node_font_size(na1, 1);
    assert_eq!(
        lay_focus.rect_of(a1).unwrap().size(),
        style.node_size_for(na1, measure(na1, font_a1))
    );
    app.exit_focus(&ctx);
    assert!(app.focus_root.is_none());

    // T46 仅路径：只投影根→A→A1，B/B1 不参与布局；样式字段完整保留
    app.path_only = Some(a1);
    app.refresh_view_projection();
    let path_map = app.display_map().clone();
    assert!(path_map.find(a).is_some() && path_map.find(a1).is_some());
    assert!(path_map.find(b).is_none() && path_map.find(b1).is_none());
    assert_eq!(path_map.find(a1).unwrap().style.as_deref(), Some("fork"));
    assert_eq!(
        path_map.find(a1).unwrap().cloud_shape.as_deref(),
        Some("ROUND_RECT")
    );
    assert_eq!(path_map.find(a1).unwrap().max_width, Some(90.0));
    let lay_path = crate::layout::layout(&path_map, &style, measure);
    assert!(!lay_path.boxes.contains_key(&b) && !lay_path.boxes.contains_key(&b1));

    // T23 过滤隐藏（B/B1 隐藏）与仅路径共存：投影/布局不出现被隐藏或排除节点
    app.path_only = None;
    app.map.find_mut(b).unwrap().filter_hidden = true;
    app.map.find_mut(b1).unwrap().filter_hidden = true;
    app.refresh_view_projection();
    let lay_filter = crate::layout::layout(&app.map, &style, measure);
    assert!(!lay_filter.boxes.contains_key(&b) && !lay_filter.boxes.contains_key(&b1));
    assert!(lay_filter.boxes.contains_key(&a) && lay_filter.boxes.contains_key(&a1));

    // T55/T56/T47：整图导出忽略专注/仅路径/过滤（派生清除 filter_hidden），保留全部节点与样式
    let state = ExportDialogState::new(ExportKind::Svg);
    let svg = String::from_utf8(app.export_dialog_bytes(&state, None).unwrap()).unwrap();
    for name in ["A分支", "A1子节点", "B分支", "B1子节点"] {
        assert!(svg.contains(name), "导出应包含全部节点：{name}");
    }
    assert!(svg.contains("fill=\"#eef2ff\""));
    assert!(svg.contains("fill=\"#60a5fa\" fill-opacity=\"0.18\""));
    assert!(svg.contains("stroke=\"#ff0000\" stroke-width=\"2.0\""));
    assert!(svg.contains("stroke=\"#16a34a\""));
    assert!(svg.contains("fill=\"#fbbf24\" fill-opacity=\"0.18\""));
    assert!(svg.contains("font-family=\"&quot;Microsoft YaHei&quot;, sans-serif\""));
    assert!(svg.contains("notes-appendix") && svg.contains("A 的备注"));
    assert_eq!(mm::to_xml(&app.map).unwrap(), {
        // 导出不改地图；过滤隐藏标记仅视图状态，本就不写入文件
        let mut expected = app.map.clone();
        let _ = expected.clear_filter_visibility();
        mm::to_xml(&expected).unwrap()
    });
    assert!(
        app.map.find(b).unwrap().filter_hidden,
        "导出不应清除原图过滤隐藏标记"
    );
    assert!(app.map.find(root).is_some());
}

#[test]
fn t21_多选剪切按文档顺序批量移除并可撤销() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    let c = app.map.add_child(root, "C", None).unwrap();
    app.select_only(a);
    app.toggle_select_node(b); // 多选 A、B，主选区 B
    app.cut_selected(&ctx);
    assert!(app.map.find(a).is_none());
    assert!(app.map.find(b).is_none());
    assert!(app.map.find(c).is_some());
    assert_eq!(
        app.clipboard
            .iter()
            .map(|n| n.text.as_str())
            .collect::<Vec<_>>(),
        vec!["A", "B"],
        "批量剪切应按文档顺序保存顶层子树"
    );
    assert_eq!(app.selected, Some(root));
    assert_eq!(app.undo.len(), 1);
    app.do_undo(&ctx);
    assert!(app.map.find(a).is_some());
    assert!(app.map.find(b).is_some());
}

#[test]
fn t14_历史配置偏好序列化往返与钳制() {
    let mut prefs = AppPrefs::default();
    assert_eq!(prefs.history_interval_secs, 300);
    assert_eq!(prefs.history_limit, 30);
    prefs.history_interval_secs = 45;
    prefs.history_limit = 7;
    prefs.show_outline = true;
    let text = prefs.to_text();
    let back = AppPrefs::from_text(&text);
    assert_eq!(back.history_interval_secs, 45);
    assert_eq!(back.history_limit, 7);
    assert!(back.show_outline);
    let clamped = AppPrefs::from_text("history_interval_secs=0\nhistory_limit=9999\n");
    assert_eq!(clamped.history_interval_secs, 1);
    assert_eq!(clamped.history_limit, 200);
    let invalid = AppPrefs::from_text("history_interval_secs=abc\nhistory_limit=-3\n");
    assert_eq!(invalid.history_interval_secs, 300);
    assert_eq!(invalid.history_limit, 30);
}

#[test]
fn t14_历史快照按来源保留且不清理非本应用文件() {
    let dir = t15_dir("t14-capture");
    let backup = dir.join("backups");
    let file = dir.join("doc.mm");
    let mut app = test_app();
    app.backup_root = Some(backup.clone());
    app.file_path = Some(file.clone());
    app.prefs.history_limit = 2;
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    assert!(app.capture_history_version().is_some());
    assert!(
        app.capture_history_version().is_none(),
        "内容未变不应新增历史版本"
    );
    assert_eq!(app.list_history_versions(&file).len(), 1);
    app.map.find_mut(a).unwrap().text = "A2".into();
    assert!(app.capture_history_version().is_some());
    app.map.find_mut(a).unwrap().text = "A3".into();
    assert!(app.capture_history_version().is_some());
    let versions = app.list_history_versions(&file);
    assert_eq!(versions.len(), 2, "保留上限应为 2");
    assert!(versions.iter().all(|v| v.valid));

    // 外来无元数据文件、其它来源历史版本与草稿备份都不能被当前来源清理误删
    let history_dir = backup.join("history");
    let foreign = history_dir.join("foreign.mm");
    std::fs::write(&foreign, b"foreign").unwrap();
    let other_source = dir.join("other.mm");
    let other_snapshot = history_dir.join("other-source.mm");
    let other_map = MindMap::with_root_text("外部来源");
    std::fs::write(&other_snapshot, mm::to_xml(&other_map).unwrap()).unwrap();
    std::fs::write(
        backup_meta_path(&other_snapshot),
        format!(
            "version=1\nkind=history\nsource={}\n",
            other_source.display()
        ),
    )
    .unwrap();
    let draft = backup.join("draft.mm");
    std::fs::write(&draft, b"draft").unwrap();
    write_backup_meta(&draft, &DraftSource::Named(file.clone()));
    assert_eq!(app.list_history_versions(&other_source).len(), 1);

    app.prefs.history_limit = 1;
    app.prune_current_history();
    assert_eq!(app.list_history_versions(&file).len(), 1);
    assert!(foreign.exists(), "无历史元数据的文件不能被清理");
    assert!(
        other_snapshot.exists(),
        "其它来源的历史版本不能被当前来源清理"
    );
    assert!(draft.exists(), "草稿备份不能被历史清理");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t14_按id对比新增删除修改移动并刷新窗口() {
    let ctx = Context::default();
    let dir = t15_dir("t14-diff");
    let file = dir.join("doc.mm");
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.file_path = Some(file.clone());
    let root = app.map.root.id;
    set_file_id(&mut app, root, "ID_ROOT");
    let a = app.map.add_child(root, "A", None).unwrap();
    set_file_id(&mut app, a, "ID_A");
    let b = app.map.add_child(root, "B", None).unwrap();
    set_file_id(&mut app, b, "ID_B");
    let c = app.map.add_child(root, "C", None).unwrap();
    set_file_id(&mut app, c, "ID_C");
    let d = app.map.add_child(root, "D", None).unwrap();
    set_file_id(&mut app, d, "ID_D");
    assert!(app.capture_history_version().is_some());
    app.open_history_view(&ctx);
    let view = app.history_view.as_ref().expect("历史窗口应打开");
    assert_eq!(view.source, Some(file.clone()));
    assert_eq!(view.versions.len(), 1);
    assert!(view.versions[0].valid);
    assert!(view.changes.is_empty());
    let version_path = view.versions[0].path.clone();

    app.map.find_mut(b).unwrap().text = "B 新".into();
    app.map.move_node(c, b, 0);
    app.map.remove_node(d);
    let e = app.map.add_child(root, "E", None).unwrap();
    set_file_id(&mut app, e, "ID_E");
    app.touch();
    app.refresh_history_diff_if_stale();

    let changes = app
        .history_view
        .as_ref()
        .expect("历史窗口应仍打开")
        .changes
        .clone();
    assert_eq!(
        changes.len(),
        4,
        "应恰好为修改/移动/删除/新增各一项：{:?}",
        changes
    );
    let has = |kind: HistoryKind, id: &str| changes.iter().any(|c| c.kind == kind && c.id == id);
    assert!(has(HistoryKind::Modified, "ID_B"));
    assert!(has(HistoryKind::Moved, "ID_C"));
    assert!(has(HistoryKind::Deleted, "ID_D"));
    assert!(has(HistoryKind::Added, "ID_E"));
    assert!(!changes.iter().find(|c| c.id == "ID_E").unwrap().restorable);
    assert!(changes.iter().find(|c| c.id == "ID_D").unwrap().restorable);
    assert!(changes.iter().find(|c| c.id == "ID_C").unwrap().restorable);
    // 新增节点不可从旧版本恢复；根节点不支持按分支恢复
    let nodes_before = app.map.total_nodes();
    assert!(app
        .restore_history_branch(&version_path, "ID_E", &ctx)
        .is_err());
    assert!(app
        .restore_history_branch(&version_path, "ID_ROOT", &ctx)
        .is_err());
    assert!(app.undo.is_empty());
    assert_eq!(app.map.total_nodes(), nodes_before);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t14_恢复单分支恢复内容位置并可撤销() {
    let ctx = Context::default();
    let dir = t15_dir("t14-restore");
    let file = dir.join("doc.mm");
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.file_path = Some(file.clone());
    let root = app.map.root.id;
    set_file_id(&mut app, root, "ID_ROOT");
    let a = app.map.add_child(root, "A", None).unwrap();
    set_file_id(&mut app, a, "ID_A");
    let a1 = app.map.add_child(a, "A1", None).unwrap();
    set_file_id(&mut app, a1, "ID_A1");
    let b = app.map.add_child(root, "B", None).unwrap();
    set_file_id(&mut app, b, "ID_B");
    let b1 = app.map.add_child(b, "B1", None).unwrap();
    set_file_id(&mut app, b1, "ID_B1");
    assert!(app.capture_history_version().is_some());
    let version = app.list_history_versions(&file)[0].path.clone();

    // 当前文档：修改 A/A1，删除 B 分支
    app.map.find_mut(a).unwrap().text = "A 新".into();
    app.map.find_mut(a1).unwrap().text = "A1 新".into();
    app.map.remove_node(b);
    assert!(app.map.find(b).is_none());

    // 恢复 A 分支（当前存在目标）：子树内容回旧版，B 保持删除
    app.restore_history_branch(&version, "ID_A", &ctx).unwrap();
    assert_eq!(app.undo.len(), 1);
    let ids = mm::all_ids(&app.map);
    let new_a = *ids
        .iter()
        .find_map(|(rt, fid)| (fid == "ID_A").then_some(rt))
        .expect("恢复后应存在 ID_A");
    assert_ne!(new_a, a, "恢复应分配新的运行期 ID");
    let restored_a = app.map.find(new_a).unwrap();
    assert_eq!(restored_a.text, "A");
    assert_eq!(restored_a.children[0].text, "A1");
    assert!(app.map.find(b).is_none(), "恢复 A 不应恢复其它分支");
    assert_eq!(app.selected, Some(new_a));

    // 一次撤销回到恢复前状态
    app.do_undo(&ctx);
    assert!(app.undo.is_empty());
    assert_eq!(app.map.find(a).unwrap().text, "A 新");
    assert!(app.map.find(b).is_none());

    // 恢复已删除的 B 分支：按旧位置插回根下第 2 个位置，A 保持当前内容
    app.restore_history_branch(&version, "ID_B", &ctx).unwrap();
    assert_eq!(app.undo.len(), 1);
    let ids2 = mm::all_ids(&app.map);
    let new_b = *ids2
        .iter()
        .find_map(|(rt, fid)| (fid == "ID_B").then_some(rt))
        .expect("恢复后应存在 ID_B");
    assert_eq!(app.map.find(new_b).unwrap().text, "B");
    assert_eq!(app.map.find(new_b).unwrap().children[0].text, "B1");
    assert_eq!(app.map.parent_of(new_b), Some(root));
    assert_eq!(app.map.index_of(root, new_b), Some(1));
    assert_eq!(app.map.find(a).unwrap().text, "A 新");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t14_恢复分支时稳定id冲突被拒绝() {
    let ctx = Context::default();
    let dir = t15_dir("t14-conflict");
    let file = dir.join("doc.mm");
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.file_path = Some(file.clone());
    let root = app.map.root.id;
    set_file_id(&mut app, root, "ID_ROOT");
    let a = app.map.add_child(root, "A", None).unwrap();
    set_file_id(&mut app, a, "ID_A");
    let x = app.map.add_child(a, "X", None).unwrap();
    set_file_id(&mut app, x, "ID_X");
    let b = app.map.add_child(root, "B", None).unwrap();
    set_file_id(&mut app, b, "ID_B");
    assert!(app.capture_history_version().is_some());
    let version = app.list_history_versions(&file)[0].path.clone();
    // 当前：X 被移到根下（不再属于 A 子树），A 文本也被修改
    app.map.move_node(x, root, 2);
    app.map.find_mut(a).unwrap().text = "A 改".into();
    assert_eq!(app.map.parent_of(x), Some(root));
    let err = app
        .restore_history_branch(&version, "ID_A", &ctx)
        .unwrap_err();
    assert!(err.contains("恢复冲突"), "应为 ID 冲突：{err}");
    assert!(err.contains("ID_X"), "应指出冲突 ID：{err}");
    assert!(app.undo.is_empty(), "拒绝恢复不应产生撤销记录");
    assert_eq!(app.map.find(a).unwrap().text, "A 改");
    assert_eq!(app.map.parent_of(x), Some(root));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t14_恢复分支重映射外部箭头与撤销() {
    let ctx = Context::default();
    let dir = t15_dir("t14-arrows");
    let file = dir.join("doc.mm");
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.file_path = Some(file.clone());
    let root = app.map.root.id;
    set_file_id(&mut app, root, "ID_ROOT");
    let s = app.map.add_child(root, "S", None).unwrap();
    set_file_id(&mut app, s, "ID_S");
    let t = app.map.add_child(root, "T", None).unwrap();
    set_file_id(&mut app, t, "ID_T");
    let u = app.map.add_child(t, "U", None).unwrap();
    set_file_id(&mut app, u, "ID_U");
    app.map.find_mut(s).unwrap().arrowlinks.push(ArrowLink {
        destination: "ID_T".into(),
        target: Some(t),
        start_arrow: None,
        end_arrow: None,
        color: None,
        extra_attrs: Vec::new(),
    });
    app.map.find_mut(t).unwrap().arrowlinks.push(ArrowLink {
        destination: "ID_U".into(),
        target: Some(u),
        start_arrow: None,
        end_arrow: None,
        color: None,
        extra_attrs: Vec::new(),
    });
    assert!(app.capture_history_version().is_some());
    let version = app.list_history_versions(&file)[0].path.clone();
    app.map.find_mut(t).unwrap().text = "T 新".into();
    app.restore_history_branch(&version, "ID_T", &ctx).unwrap();
    let ids = mm::all_ids(&app.map);
    let new_t = *ids
        .iter()
        .find_map(|(rt, fid)| (fid == "ID_T").then_some(rt))
        .unwrap();
    let new_u = *ids
        .iter()
        .find_map(|(rt, fid)| (fid == "ID_U").then_some(rt))
        .unwrap();
    assert_ne!(new_t, t);
    assert_ne!(new_u, u);
    assert_eq!(app.map.find(new_t).unwrap().text, "T");
    assert_eq!(app.map.find(new_u).unwrap().text, "U");
    assert_eq!(app.map.parent_of(new_u), Some(new_t));
    let restored_t_arrows = &app.map.find(new_t).unwrap().arrowlinks;
    assert_eq!(restored_t_arrows.len(), 1);
    assert_eq!(restored_t_arrows[0].target, Some(new_u));
    assert_eq!(restored_t_arrows[0].destination, "ID_U");
    let arrows = &app.map.find(s).unwrap().arrowlinks;
    assert_eq!(arrows.len(), 1);
    assert_eq!(arrows[0].target, Some(new_t));
    assert_eq!(arrows[0].destination, "ID_T");
    // 一次撤销把内外部箭头都恢复指向原运行期目标
    app.do_undo(&ctx);
    assert_eq!(app.map.find(t).unwrap().text, "T 新");
    assert_eq!(app.map.find(s).unwrap().arrowlinks[0].target, Some(t));
    assert_eq!(app.map.find(t).unwrap().arrowlinks[0].target, Some(u));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t14_同父相对顺序变化判定为移动() {
    let dir = t15_dir("t14-reorder");
    let file = dir.join("doc.mm");
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.file_path = Some(file.clone());
    let root = app.map.root.id;
    set_file_id(&mut app, root, "ID_ROOT");
    let a = app.map.add_child(root, "A", None).unwrap();
    set_file_id(&mut app, a, "ID_A");
    let b = app.map.add_child(root, "B", None).unwrap();
    set_file_id(&mut app, b, "ID_B");
    let c = app.map.add_child(root, "C", None).unwrap();
    set_file_id(&mut app, c, "ID_C");
    assert!(app.capture_history_version().is_some());
    let version = app.list_history_versions(&file)[0].path.clone();
    app.map.move_node(b, root, 0); // 根子节点顺序 A,B,C → B,A,C
    let changes = app.diff_history_version(&version).unwrap();
    assert_eq!(
        changes.len(),
        2,
        "应只将相对顺序变化的 A/B 判为移动：{:?}",
        changes
    );
    assert!(changes.iter().all(|c| c.kind == HistoryKind::Moved));
    assert!(changes.iter().any(|c| c.id == "ID_A"));
    assert!(changes.iter().any(|c| c.id == "ID_B"));
    assert!(!changes.iter().any(|c| c.id == "ID_C"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t14_定时历史快照遵循间隔配置() {
    let ctx = Context::default();
    let dir = t15_dir("t14-tick");
    let file = dir.join("doc.mm");
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.file_path = Some(file.clone());
    app.prefs.history_interval_secs = 10;
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    app.dirty = true;
    app.map_rev = 2;
    app.last_history_rev = 0;
    let now = ctx.input(|i| i.time);
    app.last_history_time = now - 100.0;
    app.tick_history(&ctx);
    assert_eq!(app.list_history_versions(&file).len(), 1);
    // 间隔未到：即使内容已变也不记录
    app.map.find_mut(a).unwrap().text = "A2".into();
    app.map_rev = 3;
    app.tick_history(&ctx);
    assert_eq!(app.list_history_versions(&file).len(), 1);
    // 模拟间隔到达后再记录一版
    app.last_history_time = now - 100.0;
    app.tick_history(&ctx);
    assert_eq!(app.list_history_versions(&file).len(), 2);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t18_删除但保留孩子重要引用先确认并可撤销() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    set_file_id(&mut app, root, "ID_ROOT");
    let p = app.map.add_child(root, "P", None).unwrap();
    set_file_id(&mut app, p, "ID_P");
    let p1 = app.map.add_child(p, "P1", None).unwrap();
    set_file_id(&mut app, p1, "ID_P1");
    let p2 = app.map.add_child(p, "P2", None).unwrap();
    set_file_id(&mut app, p2, "ID_P2");
    let q = app.map.add_child(root, "Q", None).unwrap();
    set_file_id(&mut app, q, "ID_Q");
    app.map.find_mut(p).unwrap().arrowlinks.push(ArrowLink {
        destination: "ID_Q".into(),
        target: Some(q),
        ..Default::default()
    });
    app.map.find_mut(q).unwrap().arrowlinks.push(ArrowLink {
        destination: "ID_P".into(),
        target: Some(p),
        ..Default::default()
    });
    app.map.find_mut(q).unwrap().link = Some("#ID_P".into());

    app.select_only(p);
    app.delete_selected_keep_children(&ctx);
    let pending = app.pending_keep_delete.as_ref().expect("有引用时应先确认");
    assert_eq!(pending.incoming_arrows, 1);
    assert_eq!(pending.outgoing_arrows, 1);
    assert_eq!(pending.link_refs, 1);
    assert!(app.undo.is_empty(), "确认前不应修改地图");
    app.cancel_keep_delete(&ctx);
    assert!(app.pending_keep_delete.is_none());
    assert!(app.map.find(p).is_some());
    assert!(app.status.contains("取消"));

    app.select_only(p);
    app.delete_selected_keep_children(&ctx);
    app.confirm_keep_delete(&ctx);
    assert!(app.pending_keep_delete.is_none());
    assert!(app.map.find(p).is_none());
    assert_eq!(app.map.parent_of(p1), Some(root));
    assert_eq!(app.map.parent_of(p2), Some(root));
    assert_eq!(app.map.index_of(root, p1), Some(0));
    assert_eq!(app.map.index_of(root, p2), Some(1));
    assert_eq!(app.map.parent_of(q), Some(root));
    assert!(app.map.find(q).unwrap().arrowlinks.is_empty());
    assert_eq!(app.map.find(q).unwrap().link.as_deref(), Some("#ID_P"));
    assert_eq!(app.undo.len(), 1);
    assert_eq!(app.selected, Some(p1));
    assert!(app.status.contains("保留 2 个孩子"));

    app.do_undo(&ctx);
    assert!(app.map.find(p).is_some());
    assert_eq!(app.map.parent_of(p1), Some(p));
    assert_eq!(app.map.parent_of(p2), Some(p));
    assert_eq!(app.map.find(q).unwrap().arrowlinks.len(), 1);
    assert_eq!(app.map.find(p).unwrap().arrowlinks.len(), 1);
    assert_eq!(
        app.map
            .root
            .children
            .iter()
            .map(|n| n.id)
            .collect::<Vec<_>>(),
        vec![p, q]
    );
}

#[test]
fn t18_无引用直接删除保留孩子且根节点禁用() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let p = app.map.add_child(root, "P", None).unwrap();
    let p1 = app.map.add_child(p, "P1", None).unwrap();
    let p2 = app.map.add_child(p, "P2", None).unwrap();
    let q = app.map.add_child(root, "Q", None).unwrap();

    app.select_only(root);
    app.delete_selected_keep_children(&ctx);
    assert!(app.pending_keep_delete.is_none());
    assert!(app.undo.is_empty());
    assert!(app.status.contains("根节点不能删除"));
    assert!(app.map.find(root).is_some());

    app.select_only(p);
    app.delete_selected_keep_children(&ctx);
    assert!(app.pending_keep_delete.is_none(), "无引用不应弹出确认");
    assert!(app.map.find(p).is_none());
    assert_eq!(
        app.map
            .root
            .children
            .iter()
            .map(|n| n.id)
            .collect::<Vec<_>>(),
        vec![p1, p2, q]
    );
    assert_eq!(app.undo.len(), 1);
    assert_eq!(app.selected, Some(p1));
    assert!(app.status.contains("保留 2 个孩子"));
    app.do_undo(&ctx);
    assert!(app.map.find(p).is_some());
    assert_eq!(app.map.parent_of(p1), Some(p));
    assert_eq!(app.map.parent_of(p2), Some(p));
}

#[test]
fn t19_快速复制与ctrl拖动复制保持id唯一可撤销() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    set_file_id(&mut app, root, "ID_ROOT");
    let a = app.map.add_child(root, "A", None).unwrap();
    set_file_id(&mut app, a, "ID_A");
    let a1 = app.map.add_child(a, "A1", None).unwrap();
    set_file_id(&mut app, a1, "ID_A1");
    let b = app.map.add_child(root, "B", None).unwrap();
    set_file_id(&mut app, b, "ID_B");

    app.select_only(a);
    app.duplicate_selected_branch(&ctx);
    assert_eq!(app.undo.len(), 1);
    let copy_id = app.map.root.children[1].id;
    assert_ne!(copy_id, a);
    assert_eq!(
        app.map
            .root
            .children
            .iter()
            .map(|n| n.id)
            .collect::<Vec<_>>(),
        vec![a, copy_id, b]
    );
    assert_eq!(app.map.find(copy_id).unwrap().text, "A");
    assert_eq!(app.map.find(copy_id).unwrap().children[0].text, "A1");
    let copy_child = app.map.find(copy_id).unwrap().children[0].id;
    assert_ne!(copy_child, a1);
    assert!(app.map.find(copy_id).unwrap().file_id.is_none());
    assert!(app.map.find(copy_child).unwrap().file_id.is_none());
    let xml = mm::to_xml(&app.map).unwrap();
    assert_eq!(xml.matches("ID=\"ID_A\"").count(), 1, "复制不得产生重复 ID");
    assert_eq!(xml.matches("ID=\"ID_A1\"").count(), 1);
    assert_eq!(app.selected, Some(copy_id));
    assert_eq!(mm::all_ids(&app.map).len(), app.map.total_nodes());
    app.do_undo(&ctx);
    assert_eq!(
        app.map
            .root
            .children
            .iter()
            .map(|n| n.id)
            .collect::<Vec<_>>(),
        vec![a, b]
    );

    // Ctrl 拖动到 B 之后：插入副本而非移动，父与孩子都获得新 ID
    app.drag = Some(Dragging {
        id: a,
        pointer: Pos2::ZERO,
        copy: true,
    });
    app.drop_target = Some(DropTarget {
        node_id: b,
        zone: DropZone::After,
    });
    app.finish_drag(&ctx);
    assert_eq!(app.undo.len(), 1);
    assert_eq!(app.map.root.children.len(), 3);
    assert_eq!(app.map.root.children[0].id, a, "原分支应保留");
    assert_eq!(app.map.root.children[1].id, b);
    let dragged_copy = app.map.root.children[2].id;
    assert_ne!(dragged_copy, a);
    assert_eq!(app.map.find(dragged_copy).unwrap().text, "A");
    assert_eq!(app.map.find(dragged_copy).unwrap().children[0].text, "A1");
    assert_ne!(app.map.find(dragged_copy).unwrap().children[0].id, a1);
    assert!(app.map.find(dragged_copy).unwrap().file_id.is_none());
    assert_eq!(app.selected, Some(dragged_copy));
    assert!(app.status.contains("Ctrl 拖动"));
    app.do_undo(&ctx);
    assert_eq!(
        app.map
            .root
            .children
            .iter()
            .map(|n| n.id)
            .collect::<Vec<_>>(),
        vec![a, b]
    );
}

#[test]
fn t19_复制纯文字替换剪贴板且不改文档() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "节点文字", None).unwrap();
    app.clipboard = vec![Node::new(1, "旧内部子树")];
    app.clipboard_text = Some("旧内部子树".into());
    app.select_only(a);
    app.copy_selected_text(&ctx);
    assert!(app.clipboard.is_empty(), "纯文字复制应替换内部子树剪贴板");
    assert_eq!(app.clipboard_text.as_deref(), Some("节点文字"));
    assert!(app.undo.is_empty());
    assert!(!app.dirty);
    assert!(app.status.contains("纯文字"));
    // 即使外部文本与上次复制文本相同，也不能误用已清掉的旧内部子树
    app.paste_into_selected(&ctx, Some("节点文字"));
    let pasted = app.map.find(a).unwrap().children.last().unwrap().clone();
    assert_eq!(pasted.text, "节点文字");
    let mut has_old_clipboard = false;
    app.map.for_each(|n| {
        if n.text == "旧内部子树" {
            has_old_clipboard = true;
        }
    });
    assert!(!has_old_clipboard);
}

#[test]
fn t19_同级与子节点排序一次撤销并保持选择() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a10 = app.map.add_child(root, "A10", None).unwrap();
    let a2 = app.map.add_child(root, "A2", None).unwrap();
    let a1 = app.map.add_child(root, "A1", None).unwrap();
    app.select_only(a10);
    app.sort_siblings(ChildSort::Natural, &ctx);
    assert_eq!(
        app.map
            .root
            .children
            .iter()
            .map(|n| n.id)
            .collect::<Vec<_>>(),
        vec![a1, a2, a10]
    );
    assert_eq!(app.selected, Some(a10));
    assert_eq!(app.undo.len(), 1);
    assert!(app.status.contains("自然数"));
    app.do_undo(&ctx);
    assert_eq!(
        app.map
            .root
            .children
            .iter()
            .map(|n| n.id)
            .collect::<Vec<_>>(),
        vec![a10, a2, a1]
    );

    let parent = app.map.add_child(root, "日期父节点", None).unwrap();
    let may2 = app.map.add_child(parent, "项目 2024-05-02", None).unwrap();
    let missing = app.map.add_child(parent, "无日期", None).unwrap();
    let apr30 = app
        .map
        .add_child(parent, "会议 2024年4月30日", None)
        .unwrap();
    app.select_only(parent);
    app.sort_selected_children(ChildSort::Date, &ctx);
    assert_eq!(
        app.map
            .find(parent)
            .unwrap()
            .children
            .iter()
            .map(|n| n.id)
            .collect::<Vec<_>>(),
        vec![apr30, may2, missing]
    );
    assert_eq!(app.selected, Some(parent));
    assert_eq!(app.undo.len(), 1);
    // 已排序再排不留下额外撤销记录
    app.sort_selected_children(ChildSort::Date, &ctx);
    assert_eq!(app.undo.len(), 1);
    app.do_undo(&ctx);
    assert_eq!(
        app.map
            .find(parent)
            .unwrap()
            .children
            .iter()
            .map(|n| n.id)
            .collect::<Vec<_>>(),
        vec![may2, missing, apr30]
    );
}

#[test]
fn t16_上方兄弟insert加子与中文候选不创建节点() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    let shift = eframe::egui::Modifiers {
        shift: true,
        ..Default::default()
    };
    app.select_only(b);
    run_shortcuts(
        &mut app,
        &ctx,
        vec![key_event(eframe::egui::Key::Enter)],
        shift,
    );
    assert!(app.editing.as_ref().map(|e| e.is_new).unwrap_or(false));
    let inserted = app.editing.as_ref().unwrap().id;
    assert_eq!(
        app.map
            .root
            .children
            .iter()
            .map(|n| n.id)
            .collect::<Vec<_>>(),
        vec![a, inserted, b]
    );
    app.cancel_edit(&ctx);
    assert_eq!(
        app.map
            .root
            .children
            .iter()
            .map(|n| n.id)
            .collect::<Vec<_>>(),
        vec![a, b]
    );
    assert!(app.undo.is_empty(), "Esc/取消不应留下空节点或撤销");

    // Insert 加子
    app.select_only(a);
    run_shortcuts(
        &mut app,
        &ctx,
        vec![key_event(eframe::egui::Key::Insert)],
        eframe::egui::Modifiers::default(),
    );
    let child = app.editing.as_ref().unwrap().id;
    assert_eq!(app.map.parent_of(child), Some(a));
    app.cancel_edit(&ctx);
    assert!(app.map.find(child).is_none());

    // IME 候选组合期间按 Enter：不得被全局快捷键当成“添加兄弟/子节点”
    app.select_only(b);
    run_shortcuts(
        &mut app,
        &ctx,
        vec![
            eframe::egui::Event::Ime(eframe::egui::ImeEvent::Preedit("hou".into())),
            key_event(eframe::egui::Key::Enter),
        ],
        eframe::egui::Modifiers::default(),
    );
    assert!(app.editing.is_none());
    assert_eq!(
        app.map
            .root
            .children
            .iter()
            .map(|n| n.id)
            .collect::<Vec<_>>(),
        vec![a, b]
    );
    assert!(app.undo.is_empty());

    // IME 提交文本：直接进入编辑并把提交文本追加到主选节点
    app.select_only(a);
    run_shortcuts(
        &mut app,
        &ctx,
        vec![eframe::egui::Event::Ime(eframe::egui::ImeEvent::Commit(
            "中文".into(),
        ))],
        eframe::egui::Modifiers::default(),
    );
    assert_eq!(app.editing.as_ref().unwrap().id, a);
    assert_eq!(app.editing.as_ref().unwrap().buf, "A中文");
    app.cancel_edit(&ctx);
    assert_eq!(app.map.find(a).unwrap().text, "A");
}

#[test]
fn t16_直接键入编辑与esc取消及插入时间() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "旧", None).unwrap();
    app.select_only(a);
    // “f” 不再触发适应窗口，而是直接编辑
    app.fit_pending = false;
    run_shortcuts(
        &mut app,
        &ctx,
        vec![eframe::egui::Event::Text("f".into())],
        eframe::egui::Modifiers::default(),
    );
    assert!(app.editing.is_some());
    assert!(!app.fit_pending);
    assert_eq!(app.editing.as_ref().unwrap().buf, "旧f");
    app.cancel_edit(&ctx);
    assert_eq!(app.map.find(a).unwrap().text, "旧");

    // 直接键入“新”并提交，一次撤销
    app.select_only(a);
    run_shortcuts(
        &mut app,
        &ctx,
        vec![eframe::egui::Event::Text("新".into())],
        eframe::egui::Modifiers::default(),
    );
    assert_eq!(app.editing.as_ref().unwrap().buf, "旧新");
    app.commit_edit(&ctx);
    assert_eq!(app.map.find(a).unwrap().text, "旧新");
    assert_eq!(app.undo.len(), 1);
    app.do_undo(&ctx);
    assert_eq!(app.map.find(a).unwrap().text, "旧");

    // 适应窗口改由 Ctrl+Shift+F；Ctrl+F 搜索不受影响
    let search_mods = eframe::egui::Modifiers {
        command: true,
        ..Default::default()
    };
    app.search.open = false;
    run_shortcuts(
        &mut app,
        &ctx,
        vec![key_event(eframe::egui::Key::F)],
        search_mods,
    );
    assert!(app.search.open, "Ctrl+F 仍应打开搜索");
    let fit_mods = eframe::egui::Modifiers {
        command: true,
        shift: true,
        ..Default::default()
    };
    app.fit_pending = false;
    run_shortcuts(
        &mut app,
        &ctx,
        vec![key_event(eframe::egui::Key::F)],
        fit_mods,
    );
    assert!(app.fit_pending);

    // 插入当前 UTC 时间（非编辑）并一次撤销
    app.select_only(a);
    app.insert_current_time(&ctx);
    let stamped = app.map.find(a).unwrap().text.clone();
    assert!(stamped.starts_with("旧 "));
    assert!(stamped.contains(" UTC"));
    assert_eq!(app.undo.len(), 1);
    app.do_undo(&ctx);
    assert_eq!(app.map.find(a).unwrap().text, "旧");
    // 编辑中插入时间只改缓冲区，Esc/取消不写入
    app.select_only(a);
    let prev_dirty = app.dirty;
    app.start_edit(a, false, prev_dirty);
    app.insert_current_time(&ctx);
    let buf = app.editing.as_ref().unwrap().buf.clone();
    assert!(buf.starts_with("旧 "));
    assert!(buf.contains(" UTC"));
    app.cancel_edit(&ctx);
    assert_eq!(app.map.find(a).unwrap().text, "旧");
    // 新的空节点取消后不留空节点
    app.select_only(root);
    app.add_child_node(&ctx);
    let new_child = app.editing.as_ref().unwrap().id;
    app.cancel_edit(&ctx);
    assert!(app.map.find(new_child).is_none());
}

#[test]
fn t17_按光标拆分保留子树样式与emoji边界() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let n = app.map.add_child(root, "旧文字", None).unwrap();
    let n1 = app.map.add_child(n, "子1", None).unwrap();
    let n2 = app.map.add_child(n, "子2", None).unwrap();
    let after = app.map.add_child(root, "后", None).unwrap();
    set_file_id(&mut app, n, "ID_N");
    {
        let node = app.map.find_mut(n).unwrap();
        node.position = Some("left".into());
        node.color = Some("#112233".into());
        node.style = Some("bubble".into());
        node.icons = vec!["idea".into()];
        node.note = Some("原备注".into());
        node.link = Some("#ID_N".into());
    }
    let prev_dirty = app.dirty;
    app.start_edit(n, false, prev_dirty);
    app.editing.as_mut().unwrap().buf = "中文😀尾巴".into();
    assert!(app.split_editing_at(3, &ctx));
    assert!(app.editing.is_none());
    let new_id = app.selected.expect("拆分后应选中新节点");
    assert_ne!(new_id, n);
    assert_eq!(
        app.map
            .root
            .children
            .iter()
            .map(|c| c.id)
            .collect::<Vec<_>>(),
        vec![n, new_id, after]
    );
    {
        let original = app.map.find(n).unwrap();
        assert_eq!(original.text, "中文😀");
        assert_eq!(
            original.children.iter().map(|c| c.id).collect::<Vec<_>>(),
            vec![n1, n2]
        );
        assert_eq!(original.note.as_deref(), Some("原备注"));
        assert_eq!(original.file_id.as_deref(), Some("ID_N"));
        assert_eq!(original.link.as_deref(), Some("#ID_N"));
        let split = app.map.find(new_id).unwrap();
        assert_eq!(split.text, "尾巴");
        assert!(split.children.is_empty());
        assert_eq!(split.position.as_deref(), Some("left"));
        assert_eq!(split.color.as_deref(), Some("#112233"));
        assert_eq!(split.style.as_deref(), Some("bubble"));
        assert_eq!(split.icons, vec!["idea".to_string()]);
        assert_eq!(split.file_id, None);
        assert_eq!(split.note, None);
        assert_eq!(split.link, None);
    }
    assert_eq!(app.undo.len(), 1);
    app.do_undo(&ctx);
    assert_eq!(
        app.map
            .root
            .children
            .iter()
            .map(|c| c.id)
            .collect::<Vec<_>>(),
        vec![n, after]
    );
    assert_eq!(app.map.find(n).unwrap().text, "旧文字");
    assert_eq!(app.map.find(n).unwrap().children.len(), 2);

    // 光标在文字边界时拒绝拆分，仍留在编辑状态。
    let prev_dirty = app.dirty;
    app.start_edit(n, false, prev_dirty);
    app.editing.as_mut().unwrap().buf = "AB".into();
    assert!(!app.split_editing_at(0, &ctx));
    assert!(!app.split_editing_at(2, &ctx));
    assert!(app.editing.is_some());
    app.cancel_edit(&ctx);

    // ZWJ 家庭 emoji 内部的光标位置应向前对齐到完整序列之后，不截断序列。
    let z = app.map.add_child(root, "A👨‍👩‍👧B", None).unwrap();
    let prev_dirty = app.dirty;
    app.start_edit(z, false, prev_dirty);
    assert!(app.split_editing_at(2, &ctx));
    let z2 = app.selected.expect("拆分后应选中新节点");
    let first = app.map.find(z).unwrap().text.clone();
    let second = app.map.find(z2).unwrap().text.clone();
    assert_eq!(first, "A👨‍👩‍👧");
    assert_eq!(second, "B");
    assert_eq!(format!("{first}{second}"), "A👨‍👩‍👧B");

    // 根节点不支持拆分。
    let prev_dirty = app.dirty;
    app.start_edit(root, false, prev_dirty);
    app.editing.as_mut().unwrap().buf = "AB".into();
    assert!(!app.split_editing_at(1, &ctx));
    assert!(app.editing.is_some());
    app.cancel_edit(&ctx);
}

#[test]
fn t17_合并备注冲突先预览并重映射引用() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let a1 = app.map.add_child(a, "A1", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    let b1 = app.map.add_child(b, "B1", None).unwrap();
    let c = app.map.add_child(root, "C", None).unwrap();
    set_file_id(&mut app, a, "ID_A");
    set_file_id(&mut app, b, "ID_B");
    set_file_id(&mut app, c, "ID_C");
    {
        let node = app.map.find_mut(a).unwrap();
        node.note = Some("备注 A".into());
        node.note_html = Some(
                "<html><head><style>p{color:red}</style></head><body><p><b>备注 A</b></p></body></html>"
                    .into(),
            );
        node.icons = vec!["idea".into()];
    }
    {
        let node = app.map.find_mut(b).unwrap();
        node.note = Some("备注 B".into());
        node.note_html = Some(
                "<html><head><style>p{color:red}</style></head><body><p><i>备注 B</i></p></body></html>"
                    .into(),
            );
        node.icons = vec!["idea".into(), "star".into()];
        node.arrowlinks.push(ArrowLink {
            destination: "ID_C".into(),
            target: Some(c),
            start_arrow: None,
            end_arrow: None,
            color: None,
            extra_attrs: Vec::new(),
        });
    }
    {
        let node = app.map.find_mut(c).unwrap();
        node.link = Some("#ID_B".into());
        node.arrowlinks.push(ArrowLink {
            destination: "ID_B".into(),
            target: Some(b),
            start_arrow: None,
            end_arrow: None,
            color: None,
            extra_attrs: Vec::new(),
        });
    }
    app.select_only(a);
    app.toggle_select_node(b);
    app.merge_selected_siblings(&ctx);
    let pending = app.pending_merge.as_ref().expect("两个备注应先预览");
    assert_eq!(pending.run, vec![a, b]);
    assert_eq!(pending.text, "A\nB");
    assert_eq!(pending.note.as_deref(), Some("备注 A\n\n备注 B"));
    assert_eq!(pending.note_sources, 2);
    assert!(pending.note_formatting_lost);
    assert_eq!(pending.children_added, 1);
    // 预览期间树与撤销栈不变。
    assert_eq!(app.map.root.children.len(), 3);
    assert_eq!(app.map.find(a).unwrap().text, "A");
    assert!(app.map.find(b).is_some());
    assert!(app.undo.is_empty());
    app.cancel_merge(&ctx);
    assert!(app.pending_merge.is_none());
    assert_eq!(app.map.root.children.len(), 3);

    app.merge_selected_siblings(&ctx);
    assert!(app.pending_merge.is_some());
    app.confirm_merge(&ctx);
    assert!(app.pending_merge.is_none());
    {
        let merged = app.map.find(a).expect("保留第一个节点");
        assert_eq!(merged.text, "A\nB");
        assert_eq!(merged.note.as_deref(), Some("备注 A\n\n备注 B"));
        assert_eq!(merged.note_html, None);
        assert_eq!(merged.file_id.as_deref(), Some("ID_A"));
        assert_eq!(merged.icons, vec!["idea".to_string(), "star".to_string()]);
        assert_eq!(
            merged.children.iter().map(|n| n.id).collect::<Vec<_>>(),
            vec![a1, b1]
        );
        assert_eq!(merged.arrowlinks.len(), 1);
        assert_eq!(merged.arrowlinks[0].target, Some(c));
    }
    assert!(app.map.find(b).is_none());
    assert!(app.map.find(b1).is_some());
    assert_eq!(app.map.parent_of(a1), Some(a));
    assert_eq!(app.map.parent_of(b1), Some(a));
    {
        let node = app.map.find(c).unwrap();
        assert_eq!(node.link.as_deref(), Some("#ID_A"));
        assert_eq!(node.arrowlinks[0].target, Some(a));
        assert_eq!(node.arrowlinks[0].destination, "ID_A");
    }
    assert_eq!(app.selected, Some(a));
    assert_eq!(app.undo.len(), 1);
    app.do_undo(&ctx);
    assert_eq!(app.map.find(a).unwrap().text, "A");
    assert_eq!(app.map.find(a).unwrap().children.len(), 1);
    assert_eq!(app.map.find(b).unwrap().children[0].id, b1);
    assert_eq!(app.map.find(c).unwrap().arrowlinks[0].target, Some(b));
    assert_eq!(app.map.find(c).unwrap().link.as_deref(), Some("#ID_B"));
}

#[test]
fn t17_合并无备注直接执行_采纳id并拒绝非相邻() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    let b1 = app.map.add_child(b, "B1", None).unwrap();
    let c = app.map.add_child(root, "C", None).unwrap();
    set_file_id(&mut app, b, "ID_B");
    set_file_id(&mut app, c, "ID_C");
    {
        let node = app.map.find_mut(c).unwrap();
        node.link = Some("#ID_B".into());
        node.arrowlinks.push(ArrowLink {
            destination: "ID_B".into(),
            target: Some(b),
            start_arrow: None,
            end_arrow: None,
            color: None,
            extra_attrs: Vec::new(),
        });
    }
    // 单选与下一个同级合并；两个节点都没有备注，不需要预览。
    app.select_only(a);
    app.merge_selected_siblings(&ctx);
    assert!(app.pending_merge.is_none());
    {
        let merged = app.map.find(a).unwrap();
        assert_eq!(merged.text, "A\nB");
        assert_eq!(merged.file_id.as_deref(), Some("ID_B"));
        assert_eq!(
            merged.children.iter().map(|n| n.id).collect::<Vec<_>>(),
            vec![b1]
        );
        assert!(app.map.find(b).is_none());
        assert_eq!(
            app.map
                .root
                .children
                .iter()
                .map(|n| n.id)
                .collect::<Vec<_>>(),
            vec![a, c]
        );
    }
    {
        let node = app.map.find(c).unwrap();
        assert_eq!(node.link.as_deref(), Some("#ID_B"));
        assert_eq!(node.arrowlinks[0].target, Some(a));
        assert_eq!(node.arrowlinks[0].destination, "ID_B");
    }
    assert_eq!(app.undo.len(), 1);
    app.do_undo(&ctx);
    assert!(app.map.find(b).is_some());
    assert_eq!(app.map.find(b).unwrap().children[0].id, b1);

    // 多选非相邻的同级节点：拒绝且不改变树。
    app.select_only(a);
    app.toggle_select_node(c);
    app.merge_selected_siblings(&ctx);
    assert!(app.pending_merge.is_none());
    assert_eq!(app.map.root.children.len(), 3);
    assert_eq!(app.map.find(a).unwrap().text, "A");
    assert!(app.undo.is_empty());

    // 多个不同 LINK 无法无损保留：拒绝。
    app.map.find_mut(a).unwrap().link = Some("https://a.example".into());
    app.map.find_mut(b).unwrap().link = Some("https://b.example".into());
    app.select_only(a);
    app.merge_selected_siblings(&ctx);
    assert!(app.pending_merge.is_none());
    assert_eq!(app.map.root.children.len(), 3);
    assert_eq!(app.map.find(a).unwrap().text, "A");
    assert!(app.undo.is_empty());
}

#[test]
fn t20_范围命令明确区分全选同级孩子与整分支() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    let a1 = app.map.add_child(a, "A1", None).unwrap();
    let a2 = app.map.add_child(a, "A2", None).unwrap();
    let a1a = app.map.add_child(a1, "A1a", None).unwrap();
    let b1 = app.map.add_child(b, "B1", None).unwrap();

    app.select_only(a);
    app.select_siblings(&ctx);
    assert_eq!(app.selected, Some(a));
    assert_eq!(app.selected_ids(), vec![a, b]);
    assert!(!app.selected_ids().contains(&root));

    app.select_only(a);
    app.select_direct_children(&ctx);
    assert_eq!(app.selected, Some(a1));
    assert_eq!(app.selected_ids(), vec![a1, a2]);
    assert!(!app.selected_ids().contains(&a1a));
    assert!(!app.selected_ids().contains(&a));

    app.select_only(a);
    app.select_branch(&ctx);
    assert_eq!(app.selected, Some(a));
    assert_eq!(app.selected_ids(), vec![a, a1, a1a, a2]);
    assert!(!app.selected_ids().contains(&b));

    app.select_only(b1);
    app.select_all_nodes(&ctx);
    assert_eq!(app.selected, Some(b1));
    let all = app.selected_ids();
    assert_eq!(all.len(), app.map.total_nodes());
    for id in [root, a, b, a1, a2, a1a, b1] {
        assert!(all.contains(&id), "全选应包含 {id}");
    }

    app.select_only(root);
    app.select_siblings(&ctx);
    assert_eq!(app.selected, Some(root));
    assert_eq!(app.selected_ids(), vec![root]);
    app.select_only(a1a);
    app.select_direct_children(&ctx);
    assert_eq!(app.selected, Some(a1a));
    assert_eq!(app.selected_ids(), vec![a1a]);
    assert!(app.undo.is_empty(), "范围选择不应产生撤销记录");
}

#[test]
fn t20_框选按屏幕矩形命中且缩放平移后仍准确() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let a1 = app.map.add_child(a, "A1", None).unwrap();
    let a1a = app.map.add_child(a1, "A1a", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    let b1 = app.map.add_child(b, "B1", None).unwrap();
    let canvas = Rect::from_min_size(
        eframe::egui::pos2(0.0, 0.0),
        eframe::egui::vec2(2000.0, 1500.0),
    );
    app.canvas = canvas;
    app.layout = crate::layout::layout(&app.map, &app.style, |n, f| {
        eframe::egui::vec2(n.text.chars().count() as f32 * f * 0.6, f * 1.2)
    });
    let leaf = a1a;
    let screen = |app: &FreemindApp, id: NodeId| {
        app.view
            .rect_to_screen(app.canvas, app.layout.boxes.get(&id).unwrap().rect)
    };

    // 初始缩放/平移。
    app.view.zoom = 1.0;
    app.view.pan = Vec2::ZERO;
    let leaf_screen = screen(&app, leaf);
    app.marquee = Some(Marquee {
        start: leaf_screen.min,
        current: leaf_screen.max,
    });
    app.finish_marquee(&ctx, canvas);
    assert!(app.marquee.is_none());
    assert_eq!(app.selected, Some(leaf));
    assert_eq!(app.selected_ids(), vec![leaf]);

    // 改变缩放与平移后，以新屏幕坐标框选同一节点仍然准确。
    app.clear_selection();
    app.view.zoom = 1.75;
    app.view.pan = Vec2::new(140.0, -85.0);
    let leaf_screen = screen(&app, leaf);
    app.marquee = Some(Marquee {
        start: eframe::egui::pos2(leaf_screen.max.x, leaf_screen.max.y),
        current: eframe::egui::pos2(leaf_screen.min.x, leaf_screen.min.y),
    });
    app.finish_marquee(&ctx, canvas);
    assert_eq!(app.selected, Some(leaf));
    assert_eq!(app.selected_ids(), vec![leaf]);

    let b1_screen = screen(&app, b1);
    app.marquee = Some(Marquee {
        start: b1_screen.min,
        current: b1_screen.max,
    });
    app.finish_marquee(&ctx, canvas);
    assert_eq!(app.selected, Some(b1));
    assert_eq!(app.selected_ids(), vec![b1]);

    // Ctrl/Cmd + 框选追加到原选区，主选保持不变。
    app.select_only(root);
    let leaf_screen = screen(&app, leaf);
    let mut raw = eframe::egui::RawInput::default();
    raw.modifiers.command = true;
    raw.focused = true;
    let _ = ctx.run(raw, |ctx| {
        app.marquee = Some(Marquee {
            start: leaf_screen.min,
            current: leaf_screen.max,
        });
        app.finish_marquee(ctx, canvas);
    });
    assert_eq!(app.selected, Some(root));
    let ids = app.selected_ids();
    assert_eq!(ids.len(), 2);
    assert!(ids.contains(&root) && ids.contains(&leaf));
}

#[test]
fn t21_批量复制去重祖先并按文档顺序粘贴() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    let c = app.map.add_child(root, "C", None).unwrap();
    let a1 = app.map.add_child(a, "A1", None).unwrap();
    let _a2 = app.map.add_child(a, "A2", None).unwrap();
    let b1 = app.map.add_child(b, "B1", None).unwrap();
    set_file_id(&mut app, a, "ID_A");
    set_file_id(&mut app, a1, "ID_A1");

    app.select_only(c);
    app.toggle_select_node(b1);
    app.toggle_select_node(a1);
    app.toggle_select_node(a);
    app.copy_selected(&ctx);
    assert_eq!(
        app.clipboard
            .iter()
            .map(|n| n.text.as_str())
            .collect::<Vec<_>>(),
        vec!["A", "B1", "C"],
        "批量复制应去重祖先（A1 被 A 覆盖）并按文档顺序保存"
    );
    assert_eq!(
        app.clipboard[0]
            .children
            .iter()
            .map(|n| n.text.as_str())
            .collect::<Vec<_>>(),
        vec!["A1", "A2"]
    );
    assert!(app.undo.is_empty());
    assert!(app.status.contains("3 个顶层节点"));

    app.select_only(b);
    app.paste_into_selected(&ctx, None);
    let b_children = app.map.find(b).unwrap().children.clone();
    assert_eq!(
        b_children
            .iter()
            .map(|n| n.text.as_str())
            .collect::<Vec<_>>(),
        vec!["B1", "A", "B1", "C"]
    );
    let new_ids: Vec<NodeId> = b_children[1..].iter().map(|n| n.id).collect();
    assert_eq!(app.selected_ids(), new_ids);
    assert_eq!(app.undo.len(), 1);
    assert!(app.status.contains("3 个顶层子树"));
    let new_a = app.map.find(new_ids[0]).unwrap();
    assert!(new_a.file_id.is_none());
    assert!(new_a.children[0].file_id.is_none());
    assert_ne!(new_a.children[0].id, a1);
    assert_eq!(mm::all_ids(&app.map).len(), app.map.total_nodes());
    app.do_undo(&ctx);
    assert_eq!(
        app.map
            .find(b)
            .unwrap()
            .children
            .iter()
            .map(|n| n.text.as_str())
            .collect::<Vec<_>>(),
        vec!["B1"]
    );

    // 根节点参与多选时不复制根；其后代仍按祖先去重。
    app.select_only(root);
    app.toggle_select_node(a);
    app.toggle_select_node(a1);
    app.copy_selected(&ctx);
    assert_eq!(
        app.clipboard
            .iter()
            .map(|n| n.text.as_str())
            .collect::<Vec<_>>(),
        vec!["A"]
    );
}

#[test]
fn t21_批量剪切忽略根去重祖先并一次撤销() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    let c = app.map.add_child(root, "C", None).unwrap();
    let a1 = app.map.add_child(a, "A1", None).unwrap();
    let _b1 = app.map.add_child(b, "B1", None).unwrap();

    app.select_only(root);
    app.toggle_select_node(a);
    app.toggle_select_node(a1);
    app.toggle_select_node(b);
    app.cut_selected(&ctx);
    assert!(app.map.find(a).is_none());
    assert!(app.map.find(a1).is_none());
    assert!(app.map.find(b).is_none());
    assert!(app.map.find(root).is_some());
    assert!(app.map.find(c).is_some());
    assert_eq!(
        app.clipboard
            .iter()
            .map(|n| n.text.as_str())
            .collect::<Vec<_>>(),
        vec!["A", "B"]
    );
    assert_eq!(
        app.clipboard[0]
            .children
            .iter()
            .map(|n| n.text.as_str())
            .collect::<Vec<_>>(),
        vec!["A1"]
    );
    assert_eq!(app.selected, Some(root));
    assert_eq!(app.undo.len(), 1);
    assert!(app.status.contains("2 个顶层节点"));
    app.do_undo(&ctx);
    assert!(app.map.find(a).is_some());
    assert!(app.map.find(a1).is_some());
    assert!(app.map.find(b).is_some());

    // 只选根：拒绝且不产生撤销/不改文档。
    app.select_only(root);
    let before = mm::to_xml(&app.map).unwrap();
    app.cut_selected(&ctx);
    assert_eq!(mm::to_xml(&app.map).unwrap(), before);
    assert!(app.undo.is_empty());
    assert!(app.status.contains("根节点不能剪切"));
}

#[test]
fn t21_批量插入共同父节点按位置归组并可取消() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    let c = app.map.add_child(root, "C", None).unwrap();
    let a1 = app.map.add_child(a, "A1", None).unwrap();
    let _a2 = app.map.add_child(a, "A2", None).unwrap();
    let b1 = app.map.add_child(b, "B1", None).unwrap();
    app.map.find_mut(a).unwrap().position = Some("left".into());
    app.map.find_mut(b).unwrap().position = Some("right".into());
    set_file_id(&mut app, a, "ID_A");

    app.select_only(a);
    app.toggle_select_node(a1);
    app.toggle_select_node(b1);
    assert_eq!(app.batch_top_level_selected(), vec![a, b1]);
    let total_before = app.map.total_nodes();
    app.insert_parent_node(&ctx);
    let new_id = app.editing.as_ref().expect("应进入共同父节点编辑").id;
    assert!(app.editing.as_ref().unwrap().is_new);
    assert_eq!(app.selected, Some(new_id));
    assert_eq!(app.undo.len(), 1);
    assert_eq!(app.map.total_nodes(), total_before + 1);
    let root_children: Vec<NodeId> = app
        .map
        .find(root)
        .unwrap()
        .children
        .iter()
        .map(|n| n.id)
        .collect();
    assert_eq!(root_children, vec![new_id, b, c]);
    let parent = app.map.find(new_id).unwrap();
    assert_eq!(
        parent
            .children
            .iter()
            .map(|n| n.text.as_str())
            .collect::<Vec<_>>(),
        vec!["A", "B1"]
    );
    assert_eq!(parent.position.as_deref(), Some("left"));
    assert_eq!(
        app.map
            .find(a)
            .unwrap()
            .children
            .iter()
            .map(|n| n.text.as_str())
            .collect::<Vec<_>>(),
        vec!["A1", "A2"]
    );
    assert!(app.map.find(b).unwrap().children.is_empty());
    assert_eq!(app.map.find(a).unwrap().position, None);
    assert_eq!(app.map.find(b1).unwrap().position, None);
    assert_eq!(app.map.find(a).unwrap().file_id.as_deref(), Some("ID_A"));
    assert!(app.status.contains("共同父节点"));

    app.cancel_edit(&ctx);
    assert!(app.editing.is_none());
    assert!(app.map.find(new_id).is_none());
    assert_eq!(app.map.total_nodes(), total_before);
    let root_children: Vec<NodeId> = app
        .map
        .find(root)
        .unwrap()
        .children
        .iter()
        .map(|n| n.id)
        .collect();
    assert_eq!(root_children, vec![a, b, c]);
    assert_eq!(app.map.find(b).unwrap().children[0].id, b1);
    assert_eq!(app.map.find(a).unwrap().position.as_deref(), Some("left"));
    assert!(app.undo.is_empty());
    assert!(!app.dirty);

    app.select_only(root);
    let before = mm::to_xml(&app.map).unwrap();
    app.insert_parent_node(&ctx);
    assert!(app.editing.is_none());
    assert_eq!(mm::to_xml(&app.map).unwrap(), before);
    assert!(app.undo.is_empty());
    assert!(app.status.contains("根节点不能插入父节点"));
}

#[test]
fn t21_多选拖拽按文档顺序移动去重祖先并阻止循环() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    let c = app.map.add_child(root, "C", None).unwrap();
    let a1 = app.map.add_child(a, "A1", None).unwrap();
    let _a2 = app.map.add_child(a, "A2", None).unwrap();
    let b1 = app.map.add_child(b, "B1", None).unwrap();
    let _c1 = app.map.add_child(c, "C1", None).unwrap();

    // 选中 A、A1（后代应去重）、B，主选是 B；拖到 C 之后。
    app.select_only(a);
    app.toggle_select_node(a1);
    app.toggle_select_node(b);
    assert_eq!(app.drag_group_for(b), vec![a, b]);
    app.drag = Some(Dragging {
        id: b,
        pointer: Pos2::ZERO,
        copy: false,
    });
    app.drop_target = Some(DropTarget {
        node_id: c,
        zone: DropZone::After,
    });
    app.finish_drag(&ctx);
    assert_eq!(
        app.map
            .find(root)
            .unwrap()
            .children
            .iter()
            .map(|n| n.id)
            .collect::<Vec<_>>(),
        vec![c, a, b],
        "整组按文档顺序插入，A1 不应被单独移动"
    );
    assert_eq!(app.selected, Some(b));
    assert_eq!(app.selected_ids(), vec![b, a]);
    assert_eq!(app.undo.len(), 1);
    assert!(app.status.contains("已移动 2 个节点"));
    assert_eq!(
        app.map
            .find(a)
            .unwrap()
            .children
            .iter()
            .map(|n| n.text.as_str())
            .collect::<Vec<_>>(),
        vec!["A1", "A2"]
    );
    assert_eq!(app.map.find(b).unwrap().children[0].id, b1);
    app.do_undo(&ctx);
    assert_eq!(
        app.map
            .find(root)
            .unwrap()
            .children
            .iter()
            .map(|n| n.id)
            .collect::<Vec<_>>(),
        vec![a, b, c]
    );

    // 失败路径：把 A、B 拖进 A 的后代 A1，必须整组拒绝、无撤销/无文档变化。
    app.select_only(a);
    app.toggle_select_node(b);
    let before = mm::to_xml(&app.map).unwrap();
    let redo_before = app.redo.len();
    app.drag = Some(Dragging {
        id: b,
        pointer: Pos2::ZERO,
        copy: false,
    });
    app.drop_target = Some(DropTarget {
        node_id: a1,
        zone: DropZone::Into,
    });
    app.finish_drag(&ctx);
    assert_eq!(mm::to_xml(&app.map).unwrap(), before);
    assert!(app.undo.is_empty());
    assert_eq!(app.redo.len(), redo_before, "失败操作不得丢失重做栈");
    assert!(app.status.contains("不能把选中的节点移动"));
    assert_eq!(app.selected_ids(), vec![b, a]);
    assert!(app.drag.is_none() && app.drop_target.is_none());
}

#[test]
fn t21_多选拖拽复制保持源节点并按文档顺序插入() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    let c = app.map.add_child(root, "C", None).unwrap();
    let _a1 = app.map.add_child(a, "A1", None).unwrap();
    let b1 = app.map.add_child(b, "B1", None).unwrap();
    let c1 = app.map.add_child(c, "C1", None).unwrap();
    set_file_id(&mut app, a, "ID_A");
    set_file_id(&mut app, b1, "ID_B1");

    app.select_only(a);
    app.toggle_select_node(b1);
    assert_eq!(app.drag_group_for(b1), vec![a, b1]);
    app.drag = Some(Dragging {
        id: b1,
        pointer: Pos2::ZERO,
        copy: true,
    });
    app.drop_target = Some(DropTarget {
        node_id: c,
        zone: DropZone::Into,
    });
    app.finish_drag(&ctx);
    assert_eq!(
        app.map
            .find(root)
            .unwrap()
            .children
            .iter()
            .map(|n| n.id)
            .collect::<Vec<_>>(),
        vec![a, b, c],
        "复制不得删除源节点"
    );
    assert!(app.map.find(b).unwrap().children.iter().any(|n| n.id == b1));
    let c_children = app.map.find(c).unwrap().children.clone();
    assert_eq!(
        c_children
            .iter()
            .map(|n| n.text.as_str())
            .collect::<Vec<_>>(),
        vec!["C1", "A", "B1"]
    );
    let new_ids: Vec<NodeId> = c_children[1..].iter().map(|n| n.id).collect();
    assert_ne!(new_ids[0], a);
    assert_ne!(new_ids[1], b1);
    assert_eq!(c_children[0].id, c1);
    assert_eq!(app.selected, Some(new_ids[1]));
    assert_eq!(app.selected_ids(), vec![new_ids[1], new_ids[0]]);
    assert!(app.status.contains("已复制 2 个节点（Ctrl 拖动）"));
    assert_eq!(app.undo.len(), 1);
    assert!(app.map.find(new_ids[0]).unwrap().file_id.is_none());
    assert!(app.map.find(new_ids[1]).unwrap().file_id.is_none());
    assert_eq!(mm::all_ids(&app.map).len(), app.map.total_nodes());
    app.do_undo(&ctx);
    assert_eq!(
        app.map
            .find(c)
            .unwrap()
            .children
            .iter()
            .map(|n| n.id)
            .collect::<Vec<_>>(),
        vec![c1]
    );
}

#[test]
fn t21_批量剪贴板换行差异仍按内部子树粘贴() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    let a1 = app.map.add_child(a, "A1", None).unwrap();
    let b1 = app.map.add_child(b, "B1", None).unwrap();
    app.map.find_mut(a).unwrap().note = Some("备注保留".into());
    app.select_only(a);
    app.toggle_select_node(b1);
    app.copy_selected(&ctx);
    let saved = app.clipboard_text.clone().unwrap();
    let crlf = saved.replace('\n', "\r\n");
    app.select_only(b);
    app.paste_into_selected(&ctx, Some(&crlf));
    let children = app.map.find(b).unwrap().children.clone();
    assert_eq!(children.len(), 3);
    let pasted_a = &children[1];
    assert_eq!(pasted_a.text, "A");
    assert_eq!(
        pasted_a.note.as_deref(),
        Some("备注保留"),
        "CRLF 不应让内部批量剪贴板退化为纯文本解析"
    );
    assert_eq!(pasted_a.children[0].text, "A1");
    assert_ne!(pasted_a.id, a);
    assert_ne!(pasted_a.children[0].id, a1);
    assert_eq!(app.undo.len(), 1);
}

#[test]
fn t06_搜索范围与命中计数() {
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "Alpha 标题", None).unwrap();
    app.map.find_mut(a).unwrap().note = Some("alpha 备注".into());
    let b = app.map.add_child(root, "beta", None).unwrap();
    app.map.find_mut(b).unwrap().note = Some("ALPHA 备注".into());
    let _c = app.map.add_child(root, "gamma", None).unwrap();
    let d = app.map.add_child(root, "旧文本", None).unwrap();
    app.map.find_mut(d).unwrap().rich_html = Some(
        "<html><head><style>p{margin:0}</style></head><body><p><b>Alpha</b></p></body></html>"
            .into(),
    );

    app.search.open = true;
    app.search.query = "alpha".into();
    app.search.scope = SearchScope::Title;
    app.refresh_search(false);
    assert_eq!(app.search.matches, vec![a, d]);
    assert_eq!(app.search.occurrences, 2);
    assert_eq!(
        app.map.search("alpha").len(),
        3,
        "默认 search 保持标题+备注兼容"
    );

    app.search.scope = SearchScope::Note;
    app.refresh_search(false);
    assert_eq!(app.search.matches, vec![a, b]);
    assert_eq!(app.search.occurrences, 2);

    app.search.scope = SearchScope::Both;
    app.refresh_search(false);
    assert_eq!(app.search.matches, vec![a, b, d]);
    assert_eq!(app.search.occurrences, 4);

    app.search.query = "ALPHA".into();
    app.search.scope = SearchScope::Title;
    app.refresh_search(false);
    assert_eq!(app.search.matches, vec![a, d], "匹配不区分大小写");
    assert_eq!(app.search.occurrences, 2);

    app.search.query = "   ".into();
    app.refresh_search(false);
    assert!(app.search.matches.is_empty());
    assert_eq!(app.search.occurrences, 0);
}

#[test]
fn t06_单个替换按标题优先且每次只替换一处() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "Alpha alpha", None).unwrap();
    app.map.find_mut(a).unwrap().note = Some("alpha note".into());
    let b = app.map.add_child(root, "ALPHA", None).unwrap();
    let _c = app.map.add_child(root, "gamma", None).unwrap();

    app.search.open = true;
    app.search.query = "alpha".into();
    app.search.replace = "X".into();
    app.search.scope = SearchScope::Both;
    app.refresh_search(false);
    assert_eq!(app.search.matches, vec![a, b]);
    assert_eq!(app.search.occurrences, 4);

    app.replace_current(&ctx, false);
    assert_eq!(app.map.find(a).unwrap().text, "X alpha");
    assert_eq!(app.map.find(a).unwrap().note.as_deref(), Some("alpha note"));
    assert_eq!(app.map.find(b).unwrap().text, "ALPHA");
    assert_eq!(app.undo.len(), 1);
    assert_eq!(app.search.matches, vec![a, b]);
    assert_eq!(app.search.occurrences, 3);
    assert_eq!(app.selected, Some(a), "单个替换后定位到当前命中");
    assert!(app.status.contains("剩余 3 处"));

    app.replace_current(&ctx, false);
    assert_eq!(app.map.find(a).unwrap().text, "X X");
    assert_eq!(app.search.occurrences, 2);
    assert_eq!(app.undo.len(), 2);

    app.replace_current(&ctx, false);
    assert_eq!(app.map.find(a).unwrap().note.as_deref(), Some("X note"));
    assert_eq!(app.map.find(b).unwrap().text, "ALPHA");
    assert_eq!(app.search.matches, vec![b]);
    assert_eq!(app.search.occurrences, 1);
    assert_eq!(app.selected, Some(b), "当前节点替换完后跳到下一命中");
    assert_eq!(app.undo.len(), 3);

    app.replace_current(&ctx, false);
    assert_eq!(app.map.find(b).unwrap().text, "X");
    assert!(app.search.matches.is_empty());
    assert_eq!(app.search.occurrences, 0);
    assert_eq!(app.undo.len(), 4);
}

#[test]
fn t06_全部替换不区分大小写并一次撤销() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "Alpha alpha", None).unwrap();
    app.map.find_mut(a).unwrap().note = Some("alpha note".into());
    let b = app.map.add_child(root, "ALPHA title", None).unwrap();
    app.map.find_mut(b).unwrap().note = Some("Alpha note".into());
    let c = app.map.add_child(root, "gamma", None).unwrap();

    app.search.open = true;
    app.search.query = "alpha".into();
    app.search.replace = "X".into();
    app.search.scope = SearchScope::Both;
    app.refresh_search(false);
    assert_eq!(app.search.matches, vec![a, b]);
    assert_eq!(app.search.occurrences, 5);
    let before = mm::to_xml(&app.map).unwrap();

    app.replace_all(&ctx, false);
    assert_eq!(app.map.find(a).unwrap().text, "X X");
    assert_eq!(app.map.find(a).unwrap().note.as_deref(), Some("X note"));
    assert_eq!(app.map.find(b).unwrap().text, "X title");
    assert_eq!(app.map.find(b).unwrap().note.as_deref(), Some("X note"));
    assert_eq!(app.map.find(c).unwrap().text, "gamma");
    assert_eq!(app.undo.len(), 1);
    assert!(app.search.matches.is_empty());
    assert_eq!(app.search.occurrences, 0);
    assert!(app.status.contains("已替换 5 处（2 个节点）"));

    app.do_undo(&ctx);
    assert_eq!(mm::to_xml(&app.map).unwrap(), before);
}

#[test]
fn t06_替换范围与空查询安全() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "alpha title", None).unwrap();
    app.map.find_mut(a).unwrap().note = Some("alpha note".into());
    let b = app.map.add_child(root, "beta", None).unwrap();
    app.map.find_mut(b).unwrap().note = Some("alpha note".into());

    app.search.open = true;
    app.search.query = "alpha".into();
    app.search.replace = "Z".into();
    app.search.scope = SearchScope::Title;
    app.refresh_search(false);
    app.replace_all(&ctx, false);
    assert_eq!(app.map.find(a).unwrap().text, "Z title");
    assert_eq!(app.map.find(a).unwrap().note.as_deref(), Some("alpha note"));
    assert_eq!(app.map.find(b).unwrap().text, "beta");
    assert_eq!(app.undo.len(), 1);
    app.do_undo(&ctx);

    app.search.scope = SearchScope::Note;
    app.refresh_search(false);
    app.replace_all(&ctx, false);
    assert_eq!(app.map.find(a).unwrap().text, "alpha title");
    assert_eq!(app.map.find(a).unwrap().note.as_deref(), Some("Z note"));
    assert_eq!(app.map.find(b).unwrap().text, "beta");
    assert_eq!(app.map.find(b).unwrap().note.as_deref(), Some("Z note"));
    assert_eq!(app.undo.len(), 1);
    app.do_undo(&ctx);

    // 空查询：单个与全部替换都不修改文档、不产生撤销。
    app.search.query.clear();
    app.search.scope = SearchScope::Both;
    app.refresh_search(false);
    let before = mm::to_xml(&app.map).unwrap();
    app.replace_current(&ctx, false);
    app.replace_all(&ctx, false);
    assert_eq!(mm::to_xml(&app.map).unwrap(), before);
    assert!(app.undo.is_empty());
    assert!(app.search.matches.is_empty());
    assert_eq!(app.search.occurrences, 0);
    assert!(app.status.contains("空"));

    // 替换文本与原文相同：不修改文档、不产生撤销。
    app.search.query = "alpha".into();
    app.search.replace = "alpha".into();
    app.refresh_search(false);
    let before = mm::to_xml(&app.map).unwrap();
    app.replace_all(&ctx, false);
    app.replace_current(&ctx, false);
    assert_eq!(mm::to_xml(&app.map).unwrap(), before);
    assert!(app.undo.is_empty());
    assert!(app.status.contains("未修改"));

    // 活动节点编辑中禁止替换，避免覆盖尚未提交的编辑缓冲。
    app.search.query = "alpha".into();
    app.search.replace = "X".into();
    app.search.scope = SearchScope::Title;
    app.refresh_search(false);
    let before = mm::to_xml(&app.map).unwrap();
    let prev_dirty = app.dirty;
    app.start_edit(a, false, prev_dirty);
    app.replace_all(&ctx, false);
    assert_eq!(mm::to_xml(&app.map).unwrap(), before);
    assert!(app.undo.is_empty());
    assert!(app.status.contains("请先完成当前编辑"));
    app.cancel_edit(&ctx);
}

#[test]
fn t06_ctrl_h打开替换与ctrl_f切换查找() {
    let ctx = Context::default();
    let mut app = test_app();
    let mods = eframe::egui::Modifiers {
        command: true,
        ..Default::default()
    };

    run_shortcuts(&mut app, &ctx, vec![key_event(eframe::egui::Key::H)], mods);
    assert!(app.search.open);
    assert!(app.search.replace_open);
    assert!(app.search.focus_input);

    run_shortcuts(&mut app, &ctx, vec![key_event(eframe::egui::Key::F)], mods);
    assert!(app.search.open);
    assert!(!app.search.replace_open, "Ctrl+F 切回仅查找");
    assert!(app.undo.is_empty());
}

#[test]
fn t06_富文本替换需确认且不越界覆盖另一字段() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let r = app.map.add_child(root, "占位", None).unwrap();
    let title_html =
            "<html><head><style>p { color: red; }</style></head><body><p><b>Alpha</b> 标题</p></body></html>";
    let note_html =
            "<html><head><style>ul { color: blue; }</style></head><body><ul><li><b>Alpha</b> 备注</li></ul></body></html>";
    {
        let node = app.map.find_mut(r).unwrap();
        node.text = "Alpha 标题".into();
        node.rich_html = Some(title_html.into());
        node.note = Some("Alpha 备注".into());
        node.note_html = Some(note_html.into());
    }

    app.search.open = true;
    app.search.query = "Alpha".into();
    app.search.replace = "Beta".into();
    app.search.scope = SearchScope::Title;
    app.refresh_search(false);
    assert_eq!(app.search.matches, vec![r]);
    let before = mm::to_xml(&app.map).unwrap();

    // 单个替换与全部替换在未确认时都不得写入或产生撤销。
    app.replace_current(&ctx, false);
    assert_eq!(mm::to_xml(&app.map).unwrap(), before);
    assert!(app.undo.is_empty());
    assert!(app.search.confirm_lossy);
    assert!(app.status.contains("富文本"));

    app.replace_all(&ctx, false);
    assert_eq!(mm::to_xml(&app.map).unwrap(), before);
    assert!(app.undo.is_empty());
    assert!(app.search.confirm_lossy);

    app.replace_all(&ctx, true);
    assert_eq!(app.undo.len(), 1);
    assert!(!app.search.confirm_lossy);
    let node = app.map.find(r).unwrap();
    assert_eq!(node.text, "Beta 标题");
    let title_now = node.rich_html.as_deref().unwrap();
    assert!(title_now.contains("<style>p { color: red; }</style>"));
    assert!(title_now.contains("Beta 标题"));
    assert!(!title_now.contains("<b>"), "确认后标题格式降级为纯文本正文");
    assert_eq!(node.note.as_deref(), Some("Alpha 备注"));
    assert_eq!(node.note_html.as_deref(), Some(note_html));
    assert!(app.search.matches.is_empty());
    assert_eq!(app.search.occurrences, 0);

    // 撤销恢复标题富文本，再对带格式备注做替换：同样先确认。
    app.do_undo(&ctx);
    assert_eq!(mm::to_xml(&app.map).unwrap(), before);
    app.search.scope = SearchScope::Note;
    app.refresh_search(false);
    assert_eq!(app.search.matches, vec![r]);
    assert_eq!(app.search.occurrences, 1);
    app.replace_all(&ctx, false);
    assert_eq!(mm::to_xml(&app.map).unwrap(), before);
    assert!(app.undo.is_empty());
    assert!(app.search.confirm_lossy);

    app.replace_all(&ctx, true);
    assert_eq!(app.undo.len(), 1);
    let node = app.map.find(r).unwrap();
    assert_eq!(node.note.as_deref(), Some("Beta 备注"));
    let note_now = node.note_html.as_deref().unwrap();
    assert!(note_now.contains("<style>ul { color: blue; }</style>"));
    assert!(note_now.contains("Beta 备注"));
    assert!(!note_now.contains("<ul>"), "确认后备注格式降级为纯文本正文");
    assert_eq!(
        node.rich_html.as_deref(),
        Some(title_html),
        "替换备注不得覆盖标题富文本"
    );
    assert_eq!(node.text, "Alpha 标题");

    app.do_undo(&ctx);
    assert_eq!(mm::to_xml(&app.map).unwrap(), before);
}

/// T22：默认选项保持 T06 行为；当前分支包含折叠隐藏后代；主选变化自动刷新；无效主选回退整图。
#[test]
fn t22_默认行为兼容与分支范围含隐藏后代() {
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "Alpha 分支", None).unwrap();
    let a1 = app.map.add_child(a, "隐藏 alpha 后代", None).unwrap();
    let a2 = app.map.add_child(a1, "更深 alpha", None).unwrap();
    let b = app.map.add_child(root, "beta", None).unwrap();
    let b1 = app.map.add_child(b, "alpha 其他分支", None).unwrap();
    app.map.find_mut(a).unwrap().folded = true;
    // 富文本标题以显示纯文本匹配（T02）
    let rich = app.map.add_child(root, "旧文本", None).unwrap();
    app.map.find_mut(rich).unwrap().rich_html =
        Some("<html><head></head><body><p><b>Alpha</b> 富文本</p></body></html>".into());

    // 默认：整图、不区分大小写、字面量、标题+备注
    assert_eq!(app.search.range, SearchRange::WholeMap);
    assert!(!app.search.case_sensitive);
    assert!(!app.search.regex);
    assert_eq!(app.search.scope, SearchScope::Both);
    app.open_search();
    app.search.query = "alpha".into();
    app.refresh_search(false);
    assert_eq!(app.search.matches, vec![a, a1, a2, b1, rich]);
    assert_eq!(app.search.occurrences, 5);
    assert!(app.search.error.is_none());
    assert_eq!(app.map.search("alpha").len(), 5, "旧搜索接口保持兼容");
    assert!(app.map.find(a).unwrap().folded, "整图查找不展开折叠节点");
    assert_eq!(app.search.labels.len(), 5);
    assert_eq!(app.search.note_only.len(), 5);

    // 当前分支：主选变化后自动刷新，且包含折叠节点下的隐藏后代
    app.search.range = SearchRange::Branch;
    app.select_only(a);
    assert_eq!(app.search.branch_root, Some(a));
    assert_eq!(app.search.matches, vec![a, a1, a2]);
    assert_eq!(app.search.occurrences, 3);
    assert!(app.map.find(a).unwrap().folded, "刷新分支结果不改变折叠");
    app.select_only(b);
    assert_eq!(app.search.branch_root, Some(b));
    assert_eq!(app.search.matches, vec![b1]);
    // 根作为分支 = 整图
    app.select_only(root);
    assert_eq!(app.search.matches, vec![a, a1, a2, b1, rich]);

    // 跳转命中节点不改变“当前分支”根，命中集不漂移
    app.select_only(a);
    assert_eq!(app.search.matches, vec![a, a1, a2]);
    app.search_step(true);
    assert_eq!(app.selected, Some(a1));
    app.map.find_mut(a).unwrap().folded = true;
    app.sync_search_selection();
    assert_eq!(app.search.branch_root, Some(a));
    assert_eq!(app.search.matches, vec![a, a1, a2]);

    // 无有效主选：回退整图
    app.clear_selection();
    assert_eq!(app.search.branch_root, None);
    assert_eq!(app.search.matches, vec![a, a1, a2, b1, rich]);
    // 主选指向已不存在的节点：同样回退整图
    app.selected = Some(999_999);
    app.refresh_search(false);
    assert_eq!(app.search.branch_root, None);
    assert_eq!(app.search.matches, vec![a, a1, a2, b1, rich]);

    // 高级模式（当前分支）下替换禁用：不写文档、不产生撤销
    let ctx = Context::default();
    app.search.query = "alpha".into();
    app.select_only(a);
    app.search.replace = "X".into();
    let before = mm::to_xml(&app.map).unwrap();
    app.replace_current(&ctx, false);
    app.replace_all(&ctx, false);
    assert_eq!(mm::to_xml(&app.map).unwrap(), before);
    assert!(app.undo.is_empty());
    assert!(app.status.contains("高级查找"));
}

/// T22：区分大小写、正则匹配、非法表达式提示与修正后恢复。
#[test]
fn t22_区分大小写与正则错误恢复() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "Alpha alpha", None).unwrap();
    app.map.find_mut(a).unwrap().note = Some("note Alpha".into());
    let b = app.map.add_child(root, "报告2024", None).unwrap();

    app.open_search();
    app.search.query = "Alpha".into();
    app.refresh_search(false);
    assert_eq!(app.search.matches, vec![a]);
    assert_eq!(app.search.occurrences, 3, "标题 2 处 + 备注 1 处");

    // 区分大小写：标题 "Alpha" + 备注 "Alpha"
    app.search.case_sensitive = true;
    app.refresh_search(false);
    assert_eq!(app.search.matches, vec![a]);
    assert_eq!(app.search.occurrences, 2);

    // 正则：默认不区分大小写
    app.search.case_sensitive = false;
    app.search.regex = true;
    app.search.query = "^报告\\d+$".into();
    app.refresh_search(false);
    assert!(app.search.error.is_none());
    assert_eq!(app.search.matches, vec![b]);
    assert_eq!(app.search.occurrences, 1);

    // 非法正则：明确提示、清空旧匹配/标签/计数、不修改文档、保留修正能力
    let before = mm::to_xml(&app.map).unwrap();
    let dirty_before = app.dirty;
    app.search.query = "(".into();
    app.refresh_search(true);
    let err = app.search.error.clone().expect("非法正则应给出提示");
    assert!(err.contains("正则表达式无效"), "{err}");
    assert!(app.search.matches.is_empty(), "非法表达式不显示旧匹配");
    assert!(app.search.labels.is_empty());
    assert_eq!(app.search.occurrences, 0);
    assert_eq!(app.search.current, 0);
    assert_eq!(mm::to_xml(&app.map).unwrap(), before, "非法正则不修改文档");
    assert_eq!(app.dirty, dirty_before);
    // 修正后恢复
    app.search.query = "报告".into();
    app.refresh_search(false);
    assert!(app.search.error.is_none());
    assert_eq!(app.search.matches, vec![b]);
    assert_eq!(app.search.occurrences, 1);
    // 正则 + 区分大小写
    app.search.case_sensitive = true;
    app.search.query = "alpha".into();
    app.refresh_search(false);
    assert_eq!(app.search.matches, vec![a]);
    assert_eq!(app.search.occurrences, 1, "仅标题中的小写 alpha");
    // 仅备注范围 + 正则
    app.search.scope = SearchScope::Note;
    app.search.case_sensitive = false;
    app.refresh_search(false);
    assert_eq!(app.search.matches, vec![a]);
    assert_eq!(app.search.occurrences, 1);

    // 高级模式（正则/区分大小写）下替换禁用
    app.search.replace = "X".into();
    let before = mm::to_xml(&app.map).unwrap();
    app.replace_current(&ctx, false);
    app.replace_all(&ctx, false);
    assert_eq!(mm::to_xml(&app.map).unwrap(), before);
    assert!(app.undo.is_empty());
    assert!(app.status.contains("高级查找"));
}

/// T22：结果列表标签/顺序、上下循环跳转与点击跳转。
#[test]
fn t22_结果列表顺序与上下跳转() {
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A 分支", None).unwrap();
    let a1 = app.map.add_child(a, "项 alpha 1", None).unwrap();
    let a2 = app.map.add_child(a, "项 alpha 2", None).unwrap();
    let b = app.map.add_child(root, "B 分支", None).unwrap();
    let b1 = app.map.add_child(b, "项 alpha 3", None).unwrap();
    // 仅备注命中
    let c = app.map.add_child(root, "备注节点", None).unwrap();
    app.map.find_mut(c).unwrap().note = Some("这里有 alpha".into());

    app.open_search();
    app.search.query = "alpha".into();
    app.refresh_search(false);
    assert_eq!(app.search.matches, vec![a1, a2, b1, c]);
    assert_eq!(app.search.occurrences, 4);
    // 标签与 matches 等长、可区分、标注仅备注命中
    assert_eq!(app.search.labels.len(), app.search.matches.len());
    assert_eq!(app.search.note_only, vec![false, false, false, true]);
    assert!(app.search.labels[3].starts_with("〔备注〕"));
    assert!(app.search.labels[0].contains("根 › A 分支"));
    assert!(app.search.labels[2].contains("根 › B 分支"));
    assert_ne!(app.search.labels[0], app.search.labels[1]);
    assert!(app.search.labels.iter().all(|l| l.chars().count() <= 96));

    // 向下循环
    app.search_step(true);
    assert_eq!(app.search.current, 1);
    assert_eq!(app.selected, Some(a2));
    app.search_step(true);
    assert_eq!(app.search.current, 2);
    assert_eq!(app.selected, Some(b1));
    app.search_step(true);
    assert_eq!(app.search.current, 3);
    assert_eq!(app.selected, Some(c));
    app.search_step(true);
    assert_eq!(app.search.current, 0);
    assert_eq!(app.selected, Some(a1));
    // 向上循环
    app.search_step(false);
    assert_eq!(app.search.current, 3);
    assert_eq!(app.selected, Some(c));

    // 点击结果列表某条：设置 current 并跳转
    app.search.current = 1;
    app.search_jump_to(app.search.matches[1]);
    assert_eq!(app.search.current, 1);
    assert_eq!(app.selected, Some(a2));
    // 结果列表可隐藏（关闭结果恢复折叠由单独测试覆盖），重新显示后仍可访问全部结果
    app.set_search_results_visible(false);
    assert!(!app.search.show_results);
    assert_eq!(app.search.matches.len(), 4);
    app.set_search_results_visible(true);
    assert!(app.search.show_results);
    assert!(app.search.scroll_to_current);
}

/// T22：搜索跳转临时展开祖先；关闭/清空/关闭结果/切换分支均恢复；手动折叠不被覆盖。
#[test]
fn t22_折叠临时展开与恢复() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let a1 = app.map.add_child(a, "alpha 命中", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    let b1 = app.map.add_child(b, "alpha 另一处", None).unwrap();
    app.map.find_mut(a).unwrap().folded = true;
    app.map.find_mut(b).unwrap().folded = true;

    // 跳转临时展开 A，并记录原始折叠状态
    app.open_search();
    app.search.query = "alpha".into();
    app.refresh_search(true);
    assert_eq!(app.search.matches, vec![a1, b1]);
    assert_eq!(app.selected, Some(a1));
    assert!(!app.map.find(a).unwrap().folded, "搜索跳转临时展开折叠祖先");
    assert!(app.map.find(b).unwrap().folded);
    assert_eq!(app.search.fold_backup, vec![(a, true)]);

    // 关闭搜索（Esc/×/顶栏统一入口）：恢复搜索前折叠
    app.close_search();
    assert!(app.map.find(a).unwrap().folded);
    assert!(app.search.fold_backup.is_empty());
    assert!(!app.search.open);

    // 重新打开后跳转到 B 分支临时展开 B；清空查询恢复折叠
    app.open_search();
    app.search_step(true); // 当前 0 → 1，跳 b1
    assert_eq!(app.selected, Some(b1));
    assert!(!app.map.find(b).unwrap().folded);
    app.search.query.clear();
    app.refresh_search(true);
    assert!(app.search.matches.is_empty());
    assert!(app.map.find(b).unwrap().folded, "清空查询应恢复临时展开");

    // 关闭结果列表：恢复临时展开
    app.search.query = "alpha".into();
    app.refresh_search(true);
    assert!(!app.map.find(a).unwrap().folded);
    app.set_search_results_visible(false);
    assert!(!app.search.show_results);
    assert!(
        app.map.find(a).unwrap().folded,
        "关闭结果列表应恢复临时展开"
    );
    app.set_search_results_visible(true);

    // 切换分支（主选改为 B）：恢复旧分支 A 的临时展开，结果按 B 子树刷新
    app.search_jump_to(app.search.matches[0]);
    assert!(!app.map.find(a).unwrap().folded);
    app.search.range = SearchRange::Branch;
    app.select_only(b);
    assert!(
        app.map.find(a).unwrap().folded,
        "切换分支应恢复旧分支临时展开"
    );
    assert_eq!(app.search.branch_root, Some(b));
    assert_eq!(app.search.matches, vec![b1]);
    assert_eq!(app.selected, Some(b));
    assert!(app.map.find(b).unwrap().folded, "仅切换分支不跳转、不展开");

    // 手动折叠：搜索临时展开 B 后用户手动折叠，关闭搜索不得重新展开
    app.search_step(true);
    assert!(!app.map.find(b).unwrap().folded);
    app.select_only(b);
    assert!(!app.map.find(b).unwrap().folded);
    app.toggle_fold(&ctx);
    assert!(app.map.find(b).unwrap().folded);
    app.close_search();
    assert!(app.map.find(b).unwrap().folded, "用户手动折叠应被保留");

    // 手动展开：搜索临时展开后用户手动折叠再展开，关闭搜索不得重新折叠
    app.open_search();
    app.search.query = "alpha".into();
    app.search.range = SearchRange::Branch;
    app.select_only(b);
    app.refresh_search(true);
    assert!(!app.map.find(b).unwrap().folded);
    app.select_only(b);
    app.toggle_fold(&ctx);
    assert!(app.map.find(b).unwrap().folded);
    app.toggle_fold(&ctx);
    assert!(!app.map.find(b).unwrap().folded);
    app.close_search();
    assert!(
        !app.map.find(b).unwrap().folded,
        "用户手动展开后关闭搜索不得重新折叠"
    );
}

/// T22：撤销快照与保存不写入搜索临时展开；撤销后搜索仍开启时保持临时展开显示。
#[test]
fn t22_撤销与保存不写入搜索临时展开() {
    let ctx = Context::default();
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join(format!("t22-save-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("demo.mm");

    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.file_path = Some(path.clone());
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let _a1 = app.map.add_child(a, "alpha", None).unwrap();
    app.map.find_mut(a).unwrap().folded = true;

    app.open_search();
    app.search.query = "alpha".into();
    app.refresh_search(true);
    assert!(!app.map.find(a).unwrap().folded);

    // 撤销快照：临时展开的 A 应保存为搜索前的折叠状态
    app.push_undo();
    assert!(
        app.undo.last().unwrap().find(a).unwrap().folded,
        "撤销快照不应包含搜索临时展开"
    );
    // 保存：文档中 A 仍为折叠状态，当前界面保持临时展开
    assert!(app.write_file(&path, &ctx));
    let saved = mm::parse(&std::fs::read(&path).unwrap()).unwrap();
    assert!(
        saved.root.children[0].folded,
        "保存文件不得写入搜索临时展开"
    );
    assert!(
        !app.map.find(a).unwrap().folded,
        "保存后界面仍保持搜索临时展开"
    );

    // 关闭搜索后撤销：临时展开不会借撤销永久回到文档
    app.close_search();
    app.do_undo(&ctx);
    assert!(
        app.map.find(a).unwrap().folded,
        "撤销恢复的地图不应带有搜索临时展开"
    );

    // 搜索仍开启时撤销：恢复地图后重新应用临时展开以显示命中
    app.open_search();
    app.search_step(true);
    assert!(!app.map.find(a).unwrap().folded);
    app.push_undo();
    app.do_undo(&ctx);
    assert!(
        !app.map.find(a).unwrap().folded,
        "搜索开启时撤销后应重新应用临时展开"
    );

    // 清理测试目录（先释放文档锁）
    app.reset_transient_state();
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

// -----------------------------------------------------------------------
// T24 多文档状态隔离 / T25 标签页与会话
// -----------------------------------------------------------------------

/// T24/T25 测试目录（每个测试独立子目录，结束时清理）。
fn tabs_dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join(format!("t25-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// 写入一个“根 + 子节点列表”的 .mm 测试文件（T24/T25）。
fn write_tab_file(dir: &Path, name: &str, root: &str, children: &[&str]) -> PathBuf {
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

    // 新标签页本身就是空白未命名文档：再次新建复用当前空白页，不堆积空标签页
    app.action_new(&ctx);
    assert_eq!(app.tabs.entries.len(), 2);
    assert_eq!(app.tabs.active, 1);
    assert_eq!(app.map.root.text, "中心主题");
    assert_eq!(app.map.root.children.len(), 3);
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

// -----------------------------------------------------------------------
// T52 文本编码失败取消 / 目录树预览确认 测试
// -----------------------------------------------------------------------

#[test]
fn t52_文本编码失败可取消且不破坏当前图() {
    let ctx = Context::default();
    let mut app = test_app();
    let original_root = app.map.root.text.clone();
    let original_nodes = app.map.total_nodes();
    let original_undo = app.undo.len();
    let original_dirty = app.dirty;

    // 无效字节：严格编码识别失败，只挂起待处理对话框，不修改文档。
    app.start_text_import(
        PathBuf::from("坏.txt"),
        vec![b'a', 0xFF, b'\n'],
        ImportKind::Txt,
        &ctx,
    );
    assert!(app.pending_text_decode(&ctx).is_some());
    assert_eq!(app.map.root.text, original_root);
    assert_eq!(app.map.total_nodes(), original_nodes);
    assert_eq!(app.undo.len(), original_undo);
    assert_eq!(app.dirty, original_dirty);
    assert!(app.status.contains("当前导图未改动"), "{}", app.status);

    // 取消：对话框关闭，当前图与脏标记保持不变。
    app.cancel_pending_text_decode(&ctx);
    assert!(app.pending_text_decode(&ctx).is_none());
    assert_eq!(app.map.root.text, original_root);
    assert_eq!(app.map.total_nodes(), original_nodes);
    assert_eq!(app.dirty, original_dirty);
    assert!(app.status.contains("已取消导入"), "{}", app.status);

    // 再次失败后选择有损强制导入：有损文字替换到新导图，原图被替换（仅此时才改动）。
    app.start_text_import(
        PathBuf::from("坏.txt"),
        vec![b'a', 0xFF, b'\n'],
        ImportKind::Txt,
        &ctx,
    );
    app.force_pending_text_decode(import::TextEncoding::Utf8, &ctx);
    assert!(app.pending_text_decode(&ctx).is_none());
    assert!(app.map.root.text.starts_with('a'));
    assert!(app.map.root.text.contains('\u{FFFD}'));
    assert!(app.dirty);
    assert!(app.undo.is_empty());
    assert!(app.status.contains("已导入 TXT"), "{}", app.status);

    // 可解析文本但解析失败（控制字符）：不改动当前图。
    let before_root = app.map.root.text.clone();
    let before_dirty = app.dirty;
    app.start_text_import(
        PathBuf::from("坏字符.txt"),
        "第一行\n第二\u{0001}行\n".as_bytes().to_vec(),
        ImportKind::Txt,
        &ctx,
    );
    assert!(app.pending_text_decode(&ctx).is_none());
    assert_eq!(app.map.root.text, before_root);
    assert_eq!(app.dirty, before_dirty);
    assert!(app.status.contains("导入 TXT 失败"), "{}", app.status);

    // HTML 编码失败：挂起的是 HTML 类型；取消仍不改图。
    let before_root = app.map.root.text.clone();
    app.start_text_import(
        PathBuf::from("坏.html"),
        vec![0xFF, 0xFE, 0x00],
        ImportKind::Html,
        &ctx,
    );
    let pending = app.pending_text_decode(&ctx).unwrap();
    assert_eq!(pending.kind, TextImportKind::Html);
    app.cancel_pending_text_decode(&ctx);
    assert_eq!(app.map.root.text, before_root);
}

#[test]
fn t52_目录树预览确认才导入取消不改图() {
    let ctx = Context::default();
    let mut app = test_app();
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join(format!("t52-app-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("root");
    std::fs::create_dir_all(root.join("a")).unwrap();
    std::fs::create_dir_all(root.join("b")).unwrap();
    std::fs::write(root.join("a").join("x.txt"), "x").unwrap();
    std::fs::write(root.join("README.md"), "r").unwrap();

    let original_root = app.map.root.text.clone();
    let original_nodes = app.map.total_nodes();

    // 打开预览：只读扫描，不替换当前图。
    app.open_dir_import(root.clone(), &ctx);
    assert!(app.dir_import_dialog(&ctx).is_some());
    assert_eq!(app.map.root.text, original_root);
    assert_eq!(app.map.total_nodes(), original_nodes);
    assert!(!app.dirty);
    assert!(
        app.status.contains("确认导入前不会修改当前导图"),
        "{}",
        app.status
    );

    // 修改选项后刷新：最大深度 0 时只剩根节点。
    let mut dialog = app.dir_import_dialog(&ctx).unwrap();
    dialog.options.max_depth = 0;
    app.set_dir_import_dialog(&ctx, Some(dialog));
    app.refresh_dir_import(&ctx);
    let dialog = app.dir_import_dialog(&ctx).unwrap();
    assert!(dialog.error.is_none());
    assert_eq!(dialog.plan.total_nodes(), 1);
    assert_eq!(dialog.plan.preview_lines(10), vec!["root/"]);
    assert_eq!(app.map.root.text, original_root);

    // 取消：不改图，清空对话框。
    app.cancel_dir_import(&ctx);
    assert!(app.dir_import_dialog(&ctx).is_none());
    assert_eq!(app.map.root.text, original_root);
    assert_eq!(app.map.total_nodes(), original_nodes);
    assert!(!app.dirty);
    assert!(app.status.contains("已取消目录树导入"), "{}", app.status);

    // 重新打开并确认：替换为新导图，目录树结构正确。
    app.open_dir_import(root.clone(), &ctx);
    app.confirm_dir_import(&ctx);
    assert!(app.dir_import_dialog(&ctx).is_none());
    assert_eq!(app.map.root.text, "root");
    let children: Vec<&str> = app
        .map
        .root
        .children
        .iter()
        .map(|n| n.text.as_str())
        .collect();
    assert_eq!(children, vec!["a", "b", "README.md"]);
    assert_eq!(app.map.root.children[0].children[0].text, "x.txt");
    assert!(app.dirty);
    assert!(app.status.contains("已导入目录树"), "{}", app.status);

    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn t54_xmind_多画布预览报告确认与取消不改图() {
    let ctx = Context::default();
    let mut app = test_app();
    let original_root = app.map.root.text.clone();
    let original_nodes = app.map.total_nodes();
    // 两个画布的小型 XMind（stored ZIP；第二个画布带 labels）。
    let b64 = "UEsDBBQAAAAAAAAAIVhlvKIAIQEAACEBAAAMAAAAY29udGVudC5qc29uW3siaWQiOiJzMSIsImNsYXNzIjoic2hlZXQiLCJ0aXRsZSI6IueUsueUu+W4gyIsInJvb3RUb3BpYyI6eyJpZCI6InIxIiwiY2xhc3MiOiJ0b3BpYyIsInRpdGxlIjoi5qC555SyIiwiY2hpbGRyZW4iOnsiYXR0YWNoZWQiOlt7ImlkIjoiYzEiLCJ0aXRsZSI6IuWtkOeUsiJ9XX19fSx7ImlkIjoiczIiLCJjbGFzcyI6InNoZWV0IiwidGl0bGUiOiLkuZnnlLvluIMiLCJyb290VG9waWMiOnsiaWQiOiJyMiIsImNsYXNzIjoidG9waWMiLCJ0aXRsZSI6IuagueS5mSIsImxhYmVscyI6WyLmoIfnrb7kuIAiXX19XVBLAQIUABQAAAAAAAAAIVhlvKIAIQEAACEBAAAMAAAAAAAAAAAAAACAAQAAAABjb250ZW50Lmpzb25QSwUGAAAAAAEAAQA6AAAASwEAAAAA";
    use base64::Engine as _;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(b64)
        .unwrap();

    // 列出两个画布：打开选择对话框本身不修改当前导图。
    app.start_xmind_import(PathBuf::from("示例.xmind"), bytes.clone(), &ctx);
    let dialog = app.xmind_dialog(&ctx).unwrap();
    assert_eq!(dialog.sheets.len(), 2);
    assert_eq!(dialog.sheets[0].title, "甲画布");
    assert_eq!(dialog.sheets[0].topic_count, 2);
    assert_eq!(dialog.sheets[1].title, "乙画布");
    assert_eq!(dialog.sheets[1].topic_count, 1);
    assert_eq!(app.map.root.text, original_root);
    assert_eq!(app.map.total_nodes(), original_nodes);
    assert!(!app.dirty);

    // 选择第二个画布并生成预览与报告：仍未替换当前图。
    let mut dialog = app.xmind_dialog(&ctx).unwrap();
    dialog.selected = 1;
    app.set_xmind_dialog(&ctx, Some(dialog));
    app.preview_xmind_sheet(&ctx);
    let dialog = app.xmind_dialog(&ctx).unwrap();
    assert!(dialog.error.is_none());
    let preview = dialog.preview.as_ref().unwrap();
    assert_eq!(preview.map.root.text, "根乙");
    assert_eq!(preview.report.node_count, 1);
    assert!(
        preview
            .report
            .unsupported_summary()
            .contains("主题标签（labels）：1"),
        "{}",
        preview.report.unsupported_summary()
    );
    assert_eq!(app.map.root.text, original_root);
    assert!(!app.dirty);

    // 取消：不修改当前图，关闭对话框。
    app.cancel_xmind_import(&ctx);
    assert!(app.xmind_dialog(&ctx).is_none());
    assert_eq!(app.map.root.text, original_root);
    assert_eq!(app.map.total_nodes(), original_nodes);
    assert!(!app.dirty);
    assert!(app.status.contains("已取消 XMind 导入"), "{}", app.status);

    // 重新打开、选默认画布并确认：此时才替换导图。
    app.start_xmind_import(PathBuf::from("示例.xmind"), bytes.clone(), &ctx);
    app.preview_xmind_sheet(&ctx);
    app.confirm_xmind_import(&ctx);
    assert!(app.xmind_dialog(&ctx).is_none());
    assert_eq!(app.map.root.text, "根甲");
    assert_eq!(app.map.root.children[0].text, "子甲");
    assert!(app.dirty);
    assert!(app.status.contains("已导入 XMind"), "{}", app.status);

    // 无效文件只报状态，不修改当前图。
    let before = app.map.root.text.clone();
    app.start_xmind_import(
        PathBuf::from("坏.xmind"),
        b"not a zip file.....".to_vec(),
        &ctx,
    );
    assert!(app.xmind_dialog(&ctx).is_none());
    assert_eq!(app.map.root.text, before);
    assert!(app.status.contains("读取 XMind 失败"), "{}", app.status);

    // 没有预览时确认不会改变当前图。
    app.start_xmind_import(PathBuf::from("示例.xmind"), bytes, &ctx);
    let before = app.map.root.text.clone();
    app.confirm_xmind_import(&ctx);
    assert_eq!(app.map.root.text, before);
    assert!(app.status.contains("尚未生成预览"), "{}", app.status);
}

// -----------------------------------------------------------------------
// T55 分支另存与导图插入
// -----------------------------------------------------------------------

/// 构造带备注/链接的目标图与选中分支。
fn t55_app_with_map() -> (FreemindApp, NodeId, NodeId) {
    let mut map = MindMap::with_root_text("目标根");
    let a = map.add_child(1, "目标分支", None).unwrap();
    let a1 = map.add_child(a, "目标子节点", None).unwrap();
    map.find_mut(a).unwrap().note = Some("目标备注".into());
    map.find_mut(a1).unwrap().link = Some("https://example.com".into());
    let mut app = test_app();
    app.map = map;
    app.selected = Some(a);
    app.multi_selected = vec![a];
    app.selection_anchor = Some(a);
    (app, a, a1)
}

/// 外部导图：根 → 外部子（备注、文件内 ID 与指向根的箭头链接）。
fn t55_external_map() -> MindMap {
    let mut m = MindMap::with_root_text("外部根");
    let x = m.add_child(1, "外部子", None).unwrap();
    {
        let n = m.find_mut(x).unwrap();
        n.note = Some("外部备注".into());
        n.file_id = Some("ID_external".into());
        n.arrowlinks.push(ArrowLink {
            destination: "ID_other".into(),
            target: Some(1),
            start_arrow: None,
            end_arrow: None,
            color: None,
            extra_attrs: Vec::new(),
        });
    }
    m
}

/// T55：分支另存 .mm 写出独立分支（保留后代/备注/链接），当前文档状态完全不变。
#[test]
fn t55_分支另存不改当前文档() {
    let (app, a, a1) = t55_app_with_map();
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join(format!("t55-branch-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("branch.mm");
    let before_dirty = app.dirty;
    let before_undo = app.undo.len();
    let before_redo = app.redo.len();
    let before_selected = app.selected;
    let before_multi = app.multi_selected.clone();
    let before_path = app.file_path.clone();
    let before_total = app.map.total_nodes();

    app.export_branch_mm_to_path(a, &path).unwrap();
    let xml = std::fs::read_to_string(&path).unwrap();
    let parsed = mm::parse(xml.as_bytes()).unwrap();
    assert_eq!(parsed.root.text, "目标分支");
    assert_eq!(parsed.root.children.len(), 1);
    assert_eq!(parsed.root.note.as_deref(), Some("目标备注"));
    assert_eq!(parsed.root.children[0].text, "目标子节点");
    assert_eq!(
        parsed.root.children[0].link.as_deref(),
        Some("https://example.com")
    );
    assert!(!xml.contains("目标根"), "另存分支不应包含分支之外的祖先");
    // 当前文档与界面状态完全未变（导出不改当前文档）
    assert_eq!(app.selected, before_selected);
    assert_eq!(app.multi_selected, before_multi);
    assert_eq!(app.dirty, before_dirty);
    assert_eq!(app.undo.len(), before_undo);
    assert_eq!(app.redo.len(), before_redo);
    assert_eq!(app.file_path, before_path);
    assert_eq!(app.map.total_nodes(), before_total);
    assert_eq!(app.map.find(a).unwrap().children.len(), 1);
    assert_eq!(app.map.find(a1).unwrap().text, "目标子节点");
    assert_eq!(app.map.find(1).unwrap().text, "目标根");

    // 不存在的分支不写出文件、不改变状态
    let bad = dir.join("bad.mm");
    let err = app.export_branch_mm_to_path(999_999, &bad).unwrap_err();
    assert!(err.to_string().contains("分支不存在"));
    assert!(!bad.exists());
    // 根节点另存等价于整图副本
    let whole = dir.join("whole.mm");
    app.export_branch_mm_to_path(1, &whole).unwrap();
    assert_eq!(
        mm::parse(&std::fs::read(&whole).unwrap())
            .unwrap()
            .root
            .text,
        "目标根"
    );
    // 默认文件名主干：清理非法字符、限长、空标题回退
    assert_eq!(safe_branch_file_stem("a/b:c*?"), "a_b_c__");
    assert_eq!(safe_branch_file_stem("  ..  "), "分支");
    assert_eq!(safe_branch_file_stem("   "), "分支");
    assert!(safe_branch_file_stem(&"长".repeat(80)).chars().count() <= 40);
    let _ = std::fs::remove_dir_all(&dir);
}

/// T55：插入导图只修改当前目标图（源文件不变）、重映射 ID/清理外部关联，并可一步撤销/重做。
#[test]
fn t55_插入导图只改目标图且可一步撤销() {
    let (mut app, a, a1) = t55_app_with_map();
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join(format!("t55-insert-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let source_path = dir.join("external.mm");
    std::fs::write(&source_path, mm::to_xml(&t55_external_map()).unwrap()).unwrap();
    let source_bytes = std::fs::read(&source_path).unwrap();

    let external = mm::parse(&source_bytes).unwrap();
    let total_before = app.map.total_nodes();
    let external_total = external.total_nodes();
    let map_rev_before = app.map_rev;
    let new_id = app.insert_external_map(external).expect("插入应成功");
    // 目标图包含源图全部节点，插入节点挂在选中分支下并成为新的主选
    assert_eq!(app.map.total_nodes(), total_before + external_total);
    assert_eq!(app.map.parent_of(new_id), Some(a));
    assert_eq!(app.selected, Some(new_id));
    assert_eq!(app.multi_selected, vec![new_id]);
    let inserted = app.map.find(new_id).unwrap();
    assert_eq!(inserted.text, "外部根");
    assert_eq!(inserted.children.len(), 1);
    let child = inserted.children[0].clone();
    assert_eq!(child.text, "外部子");
    assert_eq!(child.note.as_deref(), Some("外部备注"));
    // 副本不继承文件内 ID 与箭头链接（沿用 insert_subtree 的复制规则），运行期 ID 唯一
    assert_eq!(child.file_id, None);
    assert!(child.arrowlinks.is_empty());
    assert_ne!(child.id, new_id);
    // 原有节点 ID 与内容保持不变
    assert_eq!(app.map.parent_of(a1), Some(a));
    assert_eq!(app.map.find(a).unwrap().note.as_deref(), Some("目标备注"));
    assert_eq!(
        app.map.find(a1).unwrap().link.as_deref(),
        Some("https://example.com")
    );
    // 一次撤销记录；文档标记为已修改；源文件只读未变
    assert_eq!(app.undo.len(), 1);
    assert!(app.dirty);
    assert_eq!(app.map_rev, map_rev_before + 1);
    assert_eq!(std::fs::read(&source_path).unwrap(), source_bytes);

    // 一步撤销：目标图完全还原，插入子树消失；重做可恢复整棵子树
    let ctx = egui::Context::default();
    app.do_undo(&ctx);
    assert_eq!(app.map.total_nodes(), total_before);
    assert!(app.map.find(new_id).is_none());
    assert_eq!(app.map.find(a1).unwrap().text, "目标子节点");
    assert_eq!(
        app.map.find(a1).unwrap().link.as_deref(),
        Some("https://example.com")
    );
    assert_eq!(app.undo.len(), 0);
    assert_eq!(app.redo.len(), 1);
    app.do_redo(&ctx);
    assert_eq!(app.map.total_nodes(), total_before + external_total);
    assert!(app.map.find(new_id).is_some());

    // 没有有效选区时插入到根节点下
    let mut app2 = test_app();
    app2.selected = None;
    app2.multi_selected.clear();
    let ext2 = t55_external_map();
    let root_child = app2.insert_external_map(ext2).expect("应插入根下");
    assert_eq!(app2.map.parent_of(root_child), Some(1));
    assert_eq!(app2.map.find(root_child).unwrap().text, "外部根");
    let _ = std::fs::remove_dir_all(&dir);
}

/// T55/T56：按导出设置生成全部格式的字节（范围/折叠/备注/位图透明与像素），且不修改文档状态。
#[test]
fn t55_导出设置字节覆盖格式与选项() {
    let (mut app, a, _a1) = t55_app_with_map();
    // 让“目标分支”折叠（隐藏其子节点），验证导出选项与文档折叠状态互不干扰
    app.map.find_mut(a).unwrap().folded = true;
    app.open_export_dialog(ExportKind::Opml);
    let mut state = app.export_dialog.clone().unwrap();
    // 默认：全图、全部展开、含备注
    let text = String::from_utf8(app.export_dialog_bytes(&state, None).unwrap()).unwrap();
    assert!(text.contains("text=\"目标根\""));
    assert!(text.contains("text=\"目标子节点\""));
    assert!(text.contains("_note=\"目标备注\""));
    // 全图 + 当前折叠：折叠分支的后代不导出，折叠节点本身保留
    state.current_fold = true;
    let text = String::from_utf8(app.export_dialog_bytes(&state, None).unwrap()).unwrap();
    assert!(text.contains("text=\"目标分支\""));
    assert!(!text.contains("目标子节点"));
    // 选中分支 + 不含备注
    state.branch_only = true;
    state.include_notes = false;
    let text = String::from_utf8(app.export_dialog_bytes(&state, None).unwrap()).unwrap();
    assert!(text.contains("text=\"目标分支\""));
    assert!(!text.contains("目标根"));
    assert!(!text.contains("_note="));
    // 设置窗口状态不会因生成字节而改变
    assert!(app.export_dialog.is_some());
    app.close_export_dialog();
    assert!(app.export_dialog.is_none());

    // 其他文本格式：Markdown / 离线 HTML / SVG
    let md = String::from_utf8(
        app.export_dialog_bytes(&ExportDialogState::new(ExportKind::Markdown), None)
            .unwrap(),
    )
    .unwrap();
    assert!(md.starts_with("# 目标根"));
    let html = String::from_utf8(
        app.export_dialog_bytes(&ExportDialogState::new(ExportKind::Html), None)
            .unwrap(),
    )
    .unwrap();
    assert!(html.contains("<!DOCTYPE html>"));
    let svg = String::from_utf8(
        app.export_dialog_bytes(&ExportDialogState::new(ExportKind::Svg), None)
            .unwrap(),
    )
    .unwrap();
    assert!(svg.contains("<svg"));
    assert!(svg.contains("notes-appendix"), "SVG 默认包含备注附录");
    // T57：矢量 PDF（结构、ToUnicode 可选文字与默认备注附录）
    let pdf = app
        .export_dialog_bytes(&ExportDialogState::new(ExportKind::Pdf), None)
        .unwrap();
    assert!(pdf.starts_with(b"%PDF-1.7"));
    let pdf_text = String::from_utf8_lossy(&pdf);
    assert!(pdf_text.contains("/Subtype /Type0"));
    assert!(pdf_text.contains("/CIDFontType2"));
    assert!(pdf_text.contains("/ToUnicode"));
    let extracted = crate::export_pdf::debug_extract_text(&pdf);
    for needle in ["目标根", "目标分支", "目标子节点", "目标备注"] {
        assert!(
            extracted.contains(needle),
            "导出 PDF 缺少：{needle}\n{extracted}"
        );
    }
    // PDF 同样遵循范围/折叠/备注选项：选中分支 + 当前折叠 + 不含备注
    let mut pdf_state = ExportDialogState::new(ExportKind::Pdf);
    pdf_state.branch_only = true;
    pdf_state.current_fold = true;
    pdf_state.include_notes = false;
    let pdf = app.export_dialog_bytes(&pdf_state, None).unwrap();
    let extracted = crate::export_pdf::debug_extract_text(&pdf);
    assert!(extracted.contains("目标分支"));
    assert!(!extracted.contains("目标根"), "分支导出不应包含根节点");
    assert!(!extracted.contains("目标子节点"), "当前折叠应排除折叠后代");
    assert!(!extracted.contains("目标备注"), "不含备注时不应出现备注");

    // PNG：透明背景 + 指定宽度
    let mut png = ExportDialogState::new(ExportKind::Png);
    png.transparent = true;
    png.width_px = Some(320);
    let bytes = app.export_dialog_bytes(&png, None).unwrap();
    let img = image::load_from_memory(&bytes).unwrap();
    assert_eq!(img.width(), 320);
    let rgba = img.to_rgba8();
    assert_eq!(rgba.get_pixel(0, 0)[3], 0, "透明 PNG 角落应为透明");

    // JPEG：指定高度 + 透明选项（按白色合成，不报错）
    let mut jpg = ExportDialogState::new(ExportKind::Jpeg);
    jpg.height_px = Some(240);
    jpg.transparent = true;
    let bytes = app.export_dialog_bytes(&jpg, None).unwrap();
    assert_eq!(&bytes[..3], &[0xFF, 0xD8, 0xFF]);
    assert_eq!(image::load_from_memory(&bytes).unwrap().height(), 240);

    // 导出只读当前文档：折叠、节点数、备注、撤销栈、脏标记均不变
    assert!(app.map.find(a).unwrap().folded);
    assert_eq!(app.map.total_nodes(), 3);
    assert_eq!(app.map.find(a).unwrap().note.as_deref(), Some("目标备注"));
    assert_eq!(app.undo.len(), 0);
    assert!(!app.dirty);

    // 选中分支但主选无效时报错
    let mut state = ExportDialogState::new(ExportKind::Opml);
    state.branch_only = true;
    app.selected = None;
    let err = app.export_dialog_bytes(&state, None).unwrap_err();
    assert!(err.to_string().contains("请先选择要导出的分支节点"));
}

/// T55/T56：导出设置窗口在各格式下无头渲染不 panic。
#[test]
fn t55_导出设置窗口渲染冒烟() {
    let ctx = egui::Context::default();
    for kind in [
        ExportKind::Png,
        ExportKind::Jpeg,
        ExportKind::Svg,
        ExportKind::Pdf,
        ExportKind::Opml,
        ExportKind::Markdown,
        ExportKind::Html,
    ] {
        let mut app = test_app();
        app.open_export_dialog(kind);
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            app.export_dialog_window(ctx);
        });
        assert!(app.export_dialog.is_some(), "仅渲染不应关闭设置窗口");
        app.close_export_dialog();
        assert!(app.export_dialog.is_none());
    }
}

/// T56：同一导出设置在不同窗口/画布尺寸与缩放平移的两个应用实例上得到完全一致的 PNG/JPEG 字节。
#[test]
fn t56_位图导出与窗口大小无关() {
    let mut state = ExportDialogState::new(ExportKind::Png);
    state.scale = 1.5;
    let (mut small, _, _) = t55_app_with_map();
    small.canvas = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(320.0, 200.0));
    small.view = View {
        pan: egui::vec2(123.0, -45.0),
        zoom: 0.35,
    };
    let (mut large, _, _) = t55_app_with_map();
    large.canvas = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(2560.0, 1440.0));
    large.view = View {
        pan: egui::vec2(-999.0, 777.0),
        zoom: 3.8,
    };
    let a = small.export_dialog_bytes(&state, None).unwrap();
    let b = large.export_dialog_bytes(&state, None).unwrap();
    assert_eq!(a, b, "离屏整图导出不应受窗口/画布尺寸或当前缩放平移影响");
    // JPEG 同样一致
    let mut jstate = ExportDialogState::new(ExportKind::Jpeg);
    jstate.scale = 1.5;
    assert_eq!(
        small.export_dialog_bytes(&jstate, None).unwrap(),
        large.export_dialog_bytes(&jstate, None).unwrap()
    );
}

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
fn test_png(w: u32, h: u32, rgba: [u8; 4]) -> Vec<u8> {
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
fn outline_expected(map: &MindMap) -> Vec<(NodeId, u32, bool, bool, String)> {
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

fn outline_cache_rows(app: &FreemindApp) -> Vec<(NodeId, u32, bool, bool, String)> {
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
fn run_shortcuts_with_input(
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
fn run_ui_frame(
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

// -----------------------------------------------------------------------
// T26 分屏与跨图拖放
// -----------------------------------------------------------------------

/// T26 测试目录（独立子目录，结束时清理）。
fn cross_dir(name: &str) -> PathBuf {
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
fn open_split_pair(app: &mut FreemindApp, ctx: &Context, a: &Path, b: &Path) {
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

// -----------------------------------------------------------------------
// T70 异步加载/保存/导出、取消与文档代际校验
// -----------------------------------------------------------------------

/// 等待所有后台任务结束并轮询应用结果（带超时，避免测试挂死）。
fn t70_wait_async(app: &mut FreemindApp, ctx: &Context) {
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
fn t70_app() -> FreemindApp {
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

// -----------------------------------------------------------------------
// T70 × T73：异步状态/取消/错误提示与 --perf-t70 帮助的多语言接入
// -----------------------------------------------------------------------

/// T70 + T73：英文界面下异步保存/打开/失败提示按登记资源翻译；未登记文本回退中文原文；
/// `--perf-t70` 帮助/用法/错误同样走 i18n 资源。
#[test]
fn t70_英文界面异步状态与性能基准帮助走多语言资源() {
    use crate::i18n::{tr, translate, UiLocale};
    // 新增动态模板：进度/过期/再次保存提示
    assert_eq!(
        translate(UiLocale::En, "正在打开 demo.mm …"),
        "Opening demo.mm …"
    );
    assert_eq!(
        translate(UiLocale::En, "正在保存 demo.mm …"),
        "Saving demo.mm …"
    );
    assert_eq!(
        translate(UiLocale::En, "正在导出 demo.svg …"),
        "Exporting demo.svg …"
    );
    assert_eq!(
        translate(UiLocale::En, "正在另存分支：demo.mm …"),
        "Saving branch: demo.mm …"
    );
    assert_eq!(
            translate(
                UiLocale::En,
                "打开 demo.mm 的结果已过期（标签页内容已变化），已丢弃，未覆盖当前文档"
            ),
            "The open result for demo.mm is stale (the tab changed); discarded without overwriting the current document"
        );
    assert_eq!(
            translate(UiLocale::En, "已写入 demo.mm，但保存期间文档又有修改，仍为未保存状态；请再次保存"),
            "Wrote demo.mm, but the document changed again during saving and is still unsaved; save again"
        );
    // 新增静态资源：取消提示与基准帮助
    assert_eq!(
        tr(UiLocale::En, "正在保存当前文档，请稍候"),
        "Saving the current document, please wait"
    );
    assert_eq!(
        tr(UiLocale::En, "保存已取消，原文件未改动"),
        "Save canceled; the original file was not changed"
    );
    assert_eq!(
        tr(UiLocale::En, "导出已取消，未写出文件"),
        "Export canceled; no file was written"
    );
    assert_eq!(
        tr(UiLocale::En, "另存分支已取消，未写出文件"),
        "Save-branch canceled; no file was written"
    );
    assert!(tr(
            UiLocale::En,
            "T70 性能与内存基准（需以 --features perf 构建）：\n  freemind-rs --perf-t70 undo old|new <wide|deep> <节点数> [--steps 120] [--budget-mib 6144]\n  freemind-rs --perf-t70 ops <wide|deep> <节点数> [--reps 3] [--svg]\n    比较旧式整图撤销与增量撤销的工作集/耗时；ops 测打开/保存/SVG 导出的同步阻塞与异步 UI 阻塞"
        )
        .contains("T70 performance & memory benchmarks"));
    assert_eq!(
        tr(UiLocale::En, "形状必须是 wide 或 deep"),
        "Shape must be wide or deep"
    );
    assert_eq!(
        translate(UiLocale::En, "未知参数：--bogus"),
        "Unknown option: --bogus"
    );
    assert_eq!(
        translate(UiLocale::En, "未知 T70 基准模式：foo（支持 undo、ops）"),
        "Unknown T70 benchmark mode: foo (supported: undo, ops)"
    );
    // 未登记文本回退中文原文
    assert_eq!(
        translate(UiLocale::En, "未登记的异步提示 42"),
        "未登记的异步提示 42"
    );

    // 应用层：英文偏好下发起异步保存/打开，完成与失败提示为英文。
    let ctx = Context::default();
    let dir = t15_dir("t70-i18n");
    let saved = dir.join("save.mm");
    let opened = dir.join("open.mm");
    write_file_atomic(&saved, br#"<map version="1.0.1"><node TEXT="Old"/></map>"#).unwrap();
    write_file_atomic(
        &opened,
        br#"<map version="1.0.1"><node TEXT="Open Root"/></map>"#,
    )
    .unwrap();
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));
    app.prefs.language = crate::i18n::Language::En;
    assert_eq!(app.ui_lang(), UiLocale::En);
    app.open_path_with_backup(&saved, &ctx);
    assert_eq!(app.map.root.text, "Old");
    app.map.root.text = "Edited".into();
    app.touch();
    let gate = app.async_tasks.set_test_gate();
    assert!(app.save_document_async(&ctx));
    assert!(
        app.status.contains("Saving") && app.status.contains("save.mm"),
        "英文保存中提示：{}",
        app.status
    );
    gate.release();
    t70_wait_async(&mut app, &ctx);
    assert!(
        app.status.contains("Saved") && app.status.contains("save.mm"),
        "英文保存完成提示：{}",
        app.status
    );
    // 打开失败：错误提示按登记模板翻译
    let missing = dir.join("missing.mm");
    app.open_path_async(&missing, &ctx);
    t70_wait_async(&mut app, &ctx);
    assert!(
        app.status.contains("Failed to read file"),
        "英文打开失败提示：{}",
        app.status
    );
    assert_eq!(app.map.root.text, "Edited", "失败打开不得改动当前文档");
    // 打开成功：完成提示与进度提示为英文
    app.open_path_async(&opened, &ctx);
    assert!(
        app.status.contains("Opening") && app.status.contains("open.mm"),
        "英文打开中提示：{}",
        app.status
    );
    t70_wait_async(&mut app, &ctx);
    assert!(app.map.root.text == "Open Root");
    assert!(
        app.status.contains("Opened") && app.status.contains("open.mm"),
        "英文打开完成提示：{}",
        app.status
    );
    // 切回中文后同一流程恢复中文提示
    app.prefs.language = crate::i18n::Language::ZhCn;
    assert_eq!(app.ui_lang(), UiLocale::ZhCn);
    let _ = std::fs::remove_dir_all(&dir);
}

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
