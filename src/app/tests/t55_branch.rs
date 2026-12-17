//! 测试分组：T55 分支另存与导图插入

use super::test_app;
use super::*;

// -----------------------------------------------------------------------
// T55 分支另存与导图插入
// -----------------------------------------------------------------------

/// 构造带备注/链接的目标图与选中分支。
pub(super) fn t55_app_with_map() -> (FreemindApp, NodeId, NodeId) {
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
pub(super) fn t55_external_map() -> MindMap {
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
