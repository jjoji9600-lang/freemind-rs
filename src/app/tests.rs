//! app.rs 的测试模块（由原 app.rs 内联测试迁出，按功能拆分见子模块）。

use super::*;

// 按功能分组的测试子模块（共享辅助函数与核心测试保留在本文件）。
mod fold_levels;
mod integrations;
mod n02_clone_persist;
mod t24_t25;
mod t26_panes_drag;
mod t38_t39_t42;
mod t52_imports;
mod t55_branch;
mod t55_multitab;
mod t59_t60_print;
mod t70_async;
mod t70_t26;
mod t70_t73_i18n;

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
        paste_detector: ClipboardPasteDetector::default(),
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
            minimap_auto_hide: false,
            minimap_collapsed: false,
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
        fit_animate: false,
        view_anim: None,
        minimap_force_open: false,
        minimap_peek_open: false,
        minimap_hover: Default::default(),
        hover_quick_add_node: None,
        quick_add_hover: None,
        toasts: Vec::new(),
        newbie_guide: None,
        draft_notice: None,
        last_window_save: 0.0,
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

    // 模拟重启：新实例启动时只显示非模态草稿提醒，不直接打断进入画布
    let mut app = test_app();
    app.backup_root = Some(backups.clone());
    assert!(app.draft_recovery.is_none());
    assert!(app.draft_notice.is_none());
    app.check_startup_drafts();
    assert!(
        app.draft_recovery.is_none(),
        "启动时不应直接弹出模态恢复窗口"
    );
    {
        let notice = app.draft_notice.as_ref().expect("启动时应发现草稿提醒");
        assert_eq!(notice.entries.len(), 1);
        assert_ne!(notice.entries[0].hash, 0);
    }
    // 点“查看”后才打开恢复窗口并列出草稿
    assert!(app.open_draft_notice());
    assert!(app.draft_notice.is_none());
    {
        let rec = app.draft_recovery.as_ref().expect("查看后应打开恢复窗口");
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
    assert!(app.draft_recovery.is_none(), "损坏草稿启动时也只显示提醒");
    assert!(app.open_draft_notice());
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
    assert!(app.draft_notice.is_some());
    assert!(app.open_draft_notice());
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

#[test]
fn ux_新偏好序列化往返与新建空白和入门引导分离() {
    let ctx = Context::default();
    let mut prefs = AppPrefs::default();
    assert!(prefs.show_dot_grid);
    assert!(!prefs.wheel_pan);
    assert!(prefs.minimap_auto_hide);
    assert!(!prefs.welcome_shown);

    prefs.show_dot_grid = false;
    prefs.wheel_pan = true;
    prefs.minimap_auto_hide = false;
    prefs.welcome_shown = true;
    let (parsed, issues) = AppPrefs::from_text_report(&prefs.to_text());
    assert!(
        issues.is_empty(),
        "新增偏好序列化后解析不应产生问题: {issues:?}"
    );
    assert!(!parsed.show_dot_grid);
    assert!(parsed.wheel_pan);
    assert!(!parsed.minimap_auto_hide);
    assert!(parsed.welcome_shown);

    // 空白导图只有中心主题；入门引导导图带有 3 个提示节点
    let blank = MindMap::blank();
    assert_eq!(blank.root.text, "中心主题");
    assert_eq!(blank.root.children.len(), 0);
    let welcome = MindMap::new();
    assert_eq!(welcome.root.children.len(), 3);

    // action_open_welcome 打开入门引导导图；日常新建为干净空白导图
    let mut app = test_app();
    app.action_open_welcome(&ctx);
    assert_eq!(app.map.root.children.len(), 3);
    assert!(!app.dirty);
    app.action_new(&ctx);
    assert_eq!(app.map.root.children.len(), 0);

    // 小图自适应缩放上限收敛在 1.05，避免文字显得过于硕大
    let rect = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1600.0, 900.0));
    app.layout = crate::layout::layout(&app.map, &app.style, |_, _| egui::vec2(80.0, 24.0));
    let fit = app.compute_fit_view(rect);
    assert!(
        fit.zoom <= 1.05 + 1e-4,
        "小图适应窗口不应放大超过 105%，实际 {}",
        fit.zoom
    );
}

fn paste_test_png(w: u32, h: u32, rgba: [u8; 4]) -> Vec<u8> {
    let img = image::RgbaImage::from_fn(w, h, |_, _| image::Rgba(rgba));
    let mut out = Vec::new();
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .unwrap();
    out
}

fn run_detector_step(
    ctx: &Context,
    det: &mut ClipboardPasteDetector,
    time: f64,
    focused: bool,
    modifiers: egui::Modifiers,
    events: Vec<egui::Event>,
) -> bool {
    let raw = egui::RawInput {
        time: Some(time),
        focused,
        modifiers,
        events,
        ..Default::default()
    };
    let mut triggered = false;
    let _ = ctx.run(raw, |ctx| {
        det.sync_frame(ctx);
        triggered = det.take_empty_paste_shortcut();
    });
    triggered
}

#[test]
fn t29_剪贴板粘贴快捷键检测器状态机() {
    let ctx = Context::default();
    let mut det = ClipboardPasteDetector::default();
    let ctrl = egui::Modifiers {
        ctrl: true,
        command: true,
        ..Default::default()
    };
    let shift = egui::Modifiers {
        shift: true,
        ..Default::default()
    };
    let none = egui::Modifiers::NONE;

    // 1. 纯图片 Ctrl+V：先松 V（Ctrl 仍按下）
    assert!(run_detector_step(
        &ctx,
        &mut det,
        1.0,
        true,
        ctrl,
        vec![egui::Event::Key {
            key: Key::V,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: ctrl,
        }],
    ));

    // 2. 纯图片 Ctrl+V：先松 Ctrl 再松 V（利用 last_command_time 窗口）
    assert!(!run_detector_step(&ctx, &mut det, 2.0, true, ctrl, vec![]));
    assert!(run_detector_step(
        &ctx,
        &mut det,
        2.2,
        true,
        none,
        vec![egui::Event::Key {
            key: Key::V,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: none,
        }],
    ));

    // 3. 连续两次 Ctrl+V 每次均触发
    assert!(run_detector_step(
        &ctx,
        &mut det,
        3.0,
        true,
        ctrl,
        vec![egui::Event::Key {
            key: Key::V,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: ctrl,
        }],
    ));
    assert!(run_detector_step(
        &ctx,
        &mut det,
        3.3,
        true,
        ctrl,
        vec![egui::Event::Key {
            key: Key::V,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: ctrl,
        }],
    ));

    // 4. 普通输入 v（有按下事件）不误触发
    assert!(!run_detector_step(
        &ctx,
        &mut det,
        4.0,
        true,
        none,
        vec![egui::Event::Key {
            key: Key::V,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: none,
        }],
    ));
    assert!(!run_detector_step(
        &ctx,
        &mut det,
        4.1,
        true,
        none,
        vec![egui::Event::Key {
            key: Key::V,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: none,
        }],
    ));

    // 5. 有文本 Event::Paste 后松 V 不二次触发
    assert!(!run_detector_step(
        &ctx,
        &mut det,
        5.0,
        true,
        ctrl,
        vec![egui::Event::Paste("hello".to_string())],
    ));
    assert!(!run_detector_step(
        &ctx,
        &mut det,
        5.1,
        true,
        ctrl,
        vec![egui::Event::Key {
            key: Key::V,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: ctrl,
        }],
    ));

    // 6. 窗口失焦清状态，之后孤立松 V 不误触发
    assert!(!run_detector_step(&ctx, &mut det, 6.0, true, ctrl, vec![]));
    assert!(!run_detector_step(
        &ctx,
        &mut det,
        6.1,
        false,
        none,
        vec![egui::Event::WindowFocused(false)],
    ));
    assert!(!run_detector_step(
        &ctx,
        &mut det,
        6.2,
        true,
        none,
        vec![egui::Event::Key {
            key: Key::V,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: none,
        }],
    ));

    // 7. Windows 下 Shift+Insert 松开触发无文本粘贴
    let shift_insert = run_detector_step(
        &ctx,
        &mut det,
        7.0,
        true,
        shift,
        vec![egui::Event::Key {
            key: Key::Insert,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: shift,
        }],
    );
    assert_eq!(shift_insert, cfg!(target_os = "windows"));
}

#[test]
fn t29_handle_shortcuts外部文本粘贴回归() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    app.select_only(root);
    let before = app.map.total_nodes();

    run_shortcuts(
        &mut app,
        &ctx,
        vec![egui::Event::Paste("- A\n  - B".to_string())],
        egui::Modifiers::NONE,
    );

    assert_eq!(app.map.total_nodes(), before + 2);
    let a = app
        .map
        .root
        .children
        .iter()
        .find(|n| n.text == "A")
        .expect("应插入外部文本节点 A");
    assert_eq!(a.children.len(), 1);
    assert_eq!(a.children[0].text, "B");
}

#[test]
fn t29_批量粘贴图片条目与只读保护() {
    let ctx = Context::default();
    let dir = t15_dir("paste-batch-images");
    let map_path = dir.join("map.mm");
    let p1 = dir.join("one.png");
    let p2 = dir.join("two.png");
    std::fs::write(&p1, paste_test_png(4, 4, [255, 0, 0, 255])).unwrap();
    std::fs::write(&p2, paste_test_png(6, 5, [0, 255, 0, 255])).unwrap();

    let mut app = test_app();
    app.file_path = Some(map_path);
    let root = app.map.root.id;
    app.select_only(root);

    let items = vec![
        crate::media::ClipboardImageItem::ImageBytes {
            name: "shot.png".to_string(),
            bytes: paste_test_png(3, 3, [0, 0, 255, 255]),
        },
        crate::media::ClipboardImageItem::FilePath(p1.clone()),
        crate::media::ClipboardImageItem::FilePath(p2.clone()),
    ];
    assert!(app.insert_clipboard_images_into_selected(items, &ctx));
    assert_eq!(app.undo.len(), 1);
    let html = app.map.find(root).unwrap().rich_html.clone().unwrap();
    assert_eq!(html.matches("<img ").count(), 3);
    assert!(app.status.contains("已粘贴 3 张图片"));

    // 只读模式拒绝写入且不改变节点/磁盘文件数
    let images_dir = dir.join("images");
    let count_before = std::fs::read_dir(&images_dir).unwrap().count();
    let html_before = html.clone();
    app.prefs.read_only = true;
    assert!(!app.insert_clipboard_images_into_selected(
        vec![crate::media::ClipboardImageItem::FilePath(p1)],
        &ctx
    ));
    assert_eq!(
        app.map.find(root).unwrap().rich_html.as_deref(),
        Some(html_before.as_str())
    );
    assert_eq!(
        std::fs::read_dir(&images_dir).unwrap().count(),
        count_before
    );
}

#[test]
fn t29_行内编辑贴图保留新建节点与已有文字() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    app.select_only(root);

    // 1. 按 Tab 新建空子节点处于行内编辑时直接贴图，节点不被回滚删除，撤销一次可撤回
    let before_nodes = app.map.total_nodes();
    app.add_child_node(&ctx);
    let new_id = app.editing.as_ref().expect("应进入新建节点编辑态").id;
    let edit_id = egui::Id::new((app.current_pane_key(), "inline_node_editor", new_id));
    assert!(app.paste_clipboard_images_into_editing(
        String::new(),
        edit_id,
        vec![crate::media::ClipboardImageItem::ImageBytes {
            name: "shot.png".to_string(),
            bytes: paste_test_png(8, 6, [10, 20, 30, 255]),
        }],
        &ctx,
    ));
    assert!(app.editing.is_none());
    assert_eq!(app.map.total_nodes(), before_nodes + 1);
    assert_eq!(app.undo.len(), 1);
    let html = app.map.find(new_id).unwrap().rich_html.as_deref().unwrap();
    assert!(html.contains("<img "));
    assert!(html.contains("pending-image://"));

    app.do_undo(&ctx);
    assert_eq!(app.map.total_nodes(), before_nodes);

    // 2. 已有文字节点编辑时贴图保留文字并追加图片，压入 1 次撤销
    let child = app.map.add_child(root, "初始标题", None).unwrap();
    app.select_only(child);
    let prev_dirty = app.dirty;
    app.start_edit(child, false, prev_dirty);
    let edit_id2 = egui::Id::new((app.current_pane_key(), "inline_node_editor", child));
    assert!(app.paste_clipboard_images_into_editing(
        "修改后的标题".to_string(),
        edit_id2,
        vec![crate::media::ClipboardImageItem::ImageBytes {
            name: "shot2.png".to_string(),
            bytes: paste_test_png(5, 5, [40, 50, 60, 255]),
        }],
        &ctx,
    ));
    assert!(app.editing.is_none());
    assert_eq!(app.undo.len(), 1);
    let html2 = app.map.find(child).unwrap().rich_html.as_deref().unwrap();
    assert!(html2.contains("修改后的标题"));
    assert!(html2.contains("<img "));
}

#[test]
fn t29_裁切png尾随填充并正常解码() {
    let raw = paste_test_png(4, 3, [12, 34, 56, 255]);
    let mut padded = raw.clone();
    padded.extend_from_slice(&[0u8; 37]);
    let trimmed = crate::media::trim_png_to_iend(&padded);
    assert_eq!(trimmed.len(), raw.len());
    let decoded = image::load_from_memory(trimmed).expect("裁切后的 PNG 应正常解码");
    assert_eq!((decoded.width(), decoded.height()), (4, 3));
    // 非 PNG 数据原样返回
    let not_png = b"hello world";
    assert_eq!(crate::media::trim_png_to_iend(not_png), not_png);
}

#[test]
fn t29_解析剪贴板本地图片路径与拒绝普通文本() {
    let dir = t15_dir("parse-clipboard-img-paths");
    let p1 = dir.join("a.png");
    let p2 = dir.join("b.jpg");
    let txt = dir.join("note.txt");
    std::fs::write(&p1, paste_test_png(2, 2, [1, 2, 3, 255])).unwrap();
    std::fs::write(&p2, b"fake-jpg-placeholder").unwrap();
    std::fs::write(&txt, b"hello").unwrap();

    // 单行普通路径
    assert_eq!(
        crate::media::parse_clipboard_image_paths(&p1.to_string_lossy()),
        vec![p1.clone()]
    );
    // 带双引号路径
    let quoted = format!("\"{}\"", p1.to_string_lossy());
    assert_eq!(
        crate::media::parse_clipboard_image_paths(&quoted),
        vec![p1.clone()]
    );
    // file:// URL（Windows / Unix 通用规范化）
    let p1_slash = p1.to_string_lossy().replace('\\', "/");
    let file_url = if p1_slash.starts_with('/') {
        format!("file://{p1_slash}")
    } else {
        format!("file:///{p1_slash}")
    };
    assert_eq!(
        crate::media::parse_clipboard_image_paths(&file_url),
        vec![p1.clone()]
    );
    // 多行全部为图片
    let multi = format!("{}\n{}\n", p1.to_string_lossy(), p2.to_string_lossy());
    assert_eq!(
        crate::media::parse_clipboard_image_paths(&multi),
        vec![p1, p2]
    );
    // 拒绝非图片、不存在路径、普通文本
    assert!(crate::media::parse_clipboard_image_paths(&txt.to_string_lossy()).is_empty());
    assert!(crate::media::parse_clipboard_image_paths("普通文字节点").is_empty());
    assert!(
        crate::media::parse_clipboard_image_paths(&dir.join("missing.png").to_string_lossy())
            .is_empty()
    );
}

#[test]
fn t29_从剪贴板html提取data_uri和本地图片() {
    use base64::Engine as _;
    let dir = t15_dir("clipboard-html-images");
    let local = dir.join("local.png");
    let png = paste_test_png(3, 2, [200, 100, 50, 255]);
    std::fs::write(&local, &png).unwrap();
    let b64 = base64::engine::general_purpose::STANDARD.encode(&png);
    let local_slash = local.to_string_lossy().replace('\\', "/");
    let file_url = if local_slash.starts_with('/') {
        format!("file://{local_slash}")
    } else {
        format!("file:///{local_slash}")
    };
    let html = format!(
        r#"<html><body><img src="data:image/png;base64,{b64}"/><img src="{file_url}"/></body></html>"#
    );
    let items = crate::media::extract_images_from_clipboard_html(&html);
    assert_eq!(items.len(), 2);
    assert!(matches!(
        &items[0],
        crate::media::ClipboardImageItem::ImageBytes { name, .. } if name == "screenshot.png"
    ));
    assert!(matches!(
        &items[1],
        crate::media::ClipboardImageItem::FilePath(p) if p == &local
    ));
}

#[test]
fn t29_handle_shortcuts粘贴本地png路径自动插图() {
    let ctx = Context::default();
    let dir = t15_dir("shortcut-paste-png-path");
    let map_path = dir.join("map.mm");
    let img_path = dir.join("clip.png");
    std::fs::write(&img_path, paste_test_png(5, 4, [20, 180, 90, 255])).unwrap();

    let mut app = test_app();
    app.file_path = Some(map_path);
    let root = app.map.root.id;
    app.select_only(root);

    run_shortcuts(
        &mut app,
        &ctx,
        vec![egui::Event::Paste(img_path.to_string_lossy().to_string())],
        egui::Modifiers::NONE,
    );

    let html = app
        .map
        .find(root)
        .unwrap()
        .rich_html
        .as_deref()
        .expect("应作为图片插入富文本而不是普通子节点");
    assert!(html.contains("<img "));
    assert!(html.contains("images/"));
    assert_eq!(app.map.root.children.len(), 0);
}

#[test]
fn t29_未选节点粘贴图片保留错误提示() {
    let ctx = Context::default();
    let mut app = test_app();
    app.clear_selection();
    let ok = app.insert_clipboard_images_into_selected(
        vec![crate::media::ClipboardImageItem::ImageBytes {
            name: "shot.png".to_string(),
            bytes: paste_test_png(2, 2, [1, 1, 1, 255]),
        }],
        &ctx,
    );
    assert!(!ok);
    assert!(app.status.contains("请先选择一个节点再粘贴图片"));
}

#[test]
fn ux_占位根节点直接输入整体替换与重新编辑全选() {
    let ctx = Context::default();
    let mut app = test_app();
    app.map.root.text = "中心主题".to_string();
    app.select_only(app.map.root.id);
    app.fit_pending = false;
    run_shortcuts(
        &mut app,
        &ctx,
        vec![eframe::egui::Event::Text("项目计划".into())],
        eframe::egui::Modifiers::default(),
    );
    let editing = app.editing.as_ref().expect("直接键入应进入编辑");
    assert_eq!(editing.buf, "项目计划", "占位根节点应整体替换而不是追加");
    assert!(!editing.select_all_on_open);
    app.commit_edit(&ctx);
    assert_eq!(app.map.root.text, "项目计划");

    // F2 / 双击重命名已有节点：标记首帧全选，直接输入即可整体覆盖。
    app.edit_node(app.map.root.id, &ctx);
    assert!(
        app.editing
            .as_ref()
            .expect("F2 应进入编辑")
            .select_all_on_open
    );
    app.cancel_edit(&ctx);
}

#[test]
fn ux_编辑中tab提交并新建子节点不写入制表符() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    app.select_only(root);
    app.add_child_node(&ctx);
    let first = app.editing.as_ref().expect("新建子节点应进入编辑").id;
    {
        let editing = app.editing.as_mut().unwrap();
        editing.buf = "子一".to_string();
        editing.just_opened = false;
    }
    run_shortcuts(
        &mut app,
        &ctx,
        vec![key_event(eframe::egui::Key::Tab)],
        eframe::egui::Modifiers::default(),
    );
    assert_eq!(app.map.find(first).unwrap().text, "子一");
    let editing = app.editing.as_ref().expect("Tab 后应继续编辑新子节点");
    assert_ne!(editing.id, first);
    assert_eq!(app.map.parent_of(editing.id), Some(first));
    assert!(editing.buf.is_empty());
    assert!(!app.map.find(first).unwrap().text.contains('\t'));
    app.cancel_edit(&ctx);
}

#[test]
fn ux_编辑中shift_tab提交并在上方新建兄弟() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let old = app.map.add_child(root, "旧", None).unwrap();
    app.select_only(old);
    let prev_dirty = app.dirty;
    app.start_edit(old, false, prev_dirty);
    {
        let editing = app.editing.as_mut().unwrap();
        editing.buf = "B".to_string();
        editing.just_opened = false;
    }
    let shift_mods = eframe::egui::Modifiers {
        shift: true,
        ..Default::default()
    };
    let ev = eframe::egui::Event::Key {
        key: eframe::egui::Key::Tab,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: shift_mods,
    };
    run_shortcuts(&mut app, &ctx, vec![ev], shift_mods);
    assert_eq!(app.map.find(old).unwrap().text, "B");
    let editing = app.editing.as_ref().expect("Shift+Tab 后应编辑新兄弟");
    assert_ne!(editing.id, old);
    assert_eq!(app.map.parent_of(editing.id), Some(root));
    let ids: Vec<_> = app
        .map
        .find(root)
        .unwrap()
        .children
        .iter()
        .map(|n| n.id)
        .collect();
    let new_pos = ids.iter().position(|id| *id == editing.id).unwrap();
    let old_pos = ids.iter().position(|id| *id == old).unwrap();
    assert_eq!(new_pos + 1, old_pos, "新兄弟应插在旧节点上方");
    app.cancel_edit(&ctx);
}

#[test]
fn ux_toast入队上限与新手引导开关() {
    let ctx = Context::default();
    let mut app = test_app();
    app.toast(&ctx, ToastKind::Success, "已保存 demo.mm");
    app.toast(&ctx, ToastKind::Error, "保存失败");
    assert_eq!(app.toasts.len(), 2);
    assert_eq!(app.toasts[0].kind, ToastKind::Success);
    for _ in 0..3 {
        app.toast(&ctx, ToastKind::Info, "提示");
    }
    assert_eq!(app.toasts.len(), 3, "最多同时保留 3 条 toast");
    assert!(app.toasts.iter().all(|t| t.kind == ToastKind::Info));

    app.open_newbie_guide();
    assert_eq!(app.newbie_guide, Some(NewbieGuide { step: 0 }));
}

#[test]
fn ux_缩略图收起与位置偏好序列化往返() {
    let mut prefs = AppPrefs::default();
    assert!(prefs.minimap_collapsed, "缩略图默认收起为小胶囊");
    assert_eq!(prefs.minimap_dx, 0.0);
    assert_eq!(prefs.minimap_dy, 0.0);
    prefs.minimap_collapsed = false;
    prefs.minimap_dx = 120.5;
    prefs.minimap_dy = 64.0;
    let (parsed, issues) = AppPrefs::from_text_report(&prefs.to_text());
    assert!(issues.is_empty(), "新增偏好解析不应产生问题: {issues:?}");
    assert!(!parsed.minimap_collapsed);
    assert_eq!(parsed.minimap_dx, 120.5);
    assert_eq!(parsed.minimap_dy, 64.0);
}

#[test]
fn ux_启动草稿改为非模态提醒且忽略后不再提示() {
    let dir = t15_dir("draft-ignore");
    let backups = dir.join("backups");
    std::fs::create_dir_all(&backups).unwrap();
    let path = backups.join("autosave.mm");
    write_file_atomic(
        &path,
        r#"<map version="1.0.1"><node TEXT="草稿内容" ID="ID_root"/></map>"#.as_bytes(),
    )
    .unwrap();
    write_backup_meta(&path, &DraftSource::Unnamed);

    let mut app = test_app();
    app.backup_root = Some(backups.clone());
    app.check_startup_drafts();
    assert!(app.draft_recovery.is_none(), "启动不应直接弹模态恢复窗口");
    let notice = app.draft_notice.as_ref().expect("应显示非模态草稿提醒");
    assert_eq!(notice.entries.len(), 1);
    let hash = notice.entries[0].hash;
    assert_ne!(hash, 0);

    // 点“忽略”：提醒消失、记住哈希、不删除备份文件。
    app.ignore_draft_notice();
    assert!(app.draft_notice.is_none());
    assert!(app.prefs.ignored_drafts.contains(&hash));
    assert!(path.exists(), "忽略不得删除备份文件");

    // 模拟下次启动：已忽略的草稿不再提醒。
    let mut next = test_app();
    next.backup_root = Some(backups.clone());
    next.prefs.ignored_drafts = app.prefs.ignored_drafts.clone();
    next.check_startup_drafts();
    assert!(next.draft_notice.is_none());
    assert!(next.draft_recovery.is_none());
    // 手动“文件 → 恢复草稿…”仍可看到全部草稿。
    assert!(next.reopen_draft_recovery());
    assert!(next.draft_recovery.is_some());
    // 恢复窗口“稍后处理”同样记住忽略。
    next.dismiss_draft_recovery();
    assert!(next.prefs.ignored_drafts.contains(&hash));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ux_保存成功后清理同来源草稿且清空不碰历史目录() {
    let ctx = Context::default();
    let dir = t15_dir("draft-prune");
    let backups = dir.join("backups");
    let path = dir.join("doc.mm");
    write_file_atomic(
        &path,
        r#"<map version="1.0.1"><node TEXT="旧内容" ID="ID_root"/></map>"#.as_bytes(),
    )
    .unwrap();
    let mut app = test_app();
    app.backup_root = Some(backups.clone());
    app.file_path = Some(path.clone());
    app.map.root.text = "未保存新内容".into();
    app.dirty = true;
    let draft = app.backup_current(&ctx).unwrap();
    assert!(draft.exists());
    assert!(backup_meta_path(&draft).exists());
    assert!(app.save_document(&ctx));
    assert!(!draft.exists(), "保存成功后应清理同来源草稿");
    assert!(!backup_meta_path(&draft).exists());

    // 顶层 autosave/备份在正常退出清理时删除；history 子目录中的历史版本保留。
    let auto = backups.join("autosave.mm");
    write_file_atomic(
        &auto,
        r#"<map version="1.0.1"><node TEXT="自动草稿" ID="ID_root"/></map>"#.as_bytes(),
    )
    .unwrap();
    let history_dir = backups.join("history");
    std::fs::create_dir_all(&history_dir).unwrap();
    let history_file = history_dir.join("snap.mm");
    write_file_atomic(&history_file, b"history").unwrap();
    app.clear_all_drafts();
    assert!(!auto.exists(), "正常退出应清理顶层自动草稿");
    assert!(history_file.exists(), "历史版本子目录不得被清理");
    app.reset_transient_state();
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ux_窗口几何与滚轮灵敏度偏好序列化往返() {
    let mut prefs = AppPrefs::default();
    assert_eq!(prefs.wheel_zoom_sensitivity, 0.0010);
    assert_eq!(prefs.window_x, None);
    assert!(!prefs.window_maximized);
    prefs.wheel_zoom_sensitivity = 0.0020;
    prefs.window_x = Some(120.5);
    prefs.window_y = Some(64.0);
    prefs.window_w = Some(1440.0);
    prefs.window_h = Some(900.0);
    prefs.window_maximized = true;
    prefs.ignored_drafts.push(0xDEAD_BEEF);
    let (parsed, issues) = AppPrefs::from_text_report(&prefs.to_text());
    assert!(issues.is_empty(), "新增偏好解析不应产生问题: {issues:?}");
    assert_eq!(parsed.wheel_zoom_sensitivity, 0.0020);
    assert_eq!(parsed.window_x, Some(120.5));
    assert_eq!(parsed.window_y, Some(64.0));
    assert_eq!(parsed.window_w, Some(1440.0));
    assert_eq!(parsed.window_h, Some(900.0));
    assert!(parsed.window_maximized);
    assert_eq!(parsed.ignored_drafts, vec![0xDEAD_BEEF]);
}

#[test]
fn ux_滚轮缩放按灵敏度缩放并保持指针下世界点不动() {
    let ctx = Context::default();
    let mut app = test_app();
    let canvas = Rect::from_min_size(
        eframe::egui::pos2(0.0, 0.0),
        eframe::egui::vec2(800.0, 600.0),
    );
    app.canvas = canvas;
    app.view = View {
        pan: Vec2::ZERO,
        zoom: 1.0,
    };
    let pointer = eframe::egui::pos2(620.0, 420.0);
    let world_before = app.view.to_world(canvas, pointer);
    app.wheel_zoom_at(pointer, canvas, 120.0, &ctx);
    let expected = (120.0_f32 * 0.0010).exp();
    assert!(
        (app.view.zoom - expected).abs() < 1e-3,
        "默认灵敏度下滚轮一格应按 sensitivity*delta 指数缩放"
    );
    let world_after = app.view.to_world(canvas, pointer);
    assert!((world_before.x - world_after.x).abs() < 0.5);
    assert!((world_before.y - world_after.y).abs() < 0.5);

    // 调高灵敏度：同样滚动量缩放更多。
    app.view = View {
        pan: Vec2::ZERO,
        zoom: 1.0,
    };
    app.prefs.wheel_zoom_sensitivity = 0.0020;
    app.wheel_zoom_at(pointer, canvas, 120.0, &ctx);
    let faster = (120.0_f32 * 0.0020).exp();
    assert!((app.view.zoom - faster).abs() < 1e-3);
    assert!(faster > expected);
}
