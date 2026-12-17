//! 测试分组：T52 文本编码失败取消 / 目录树预览确认 测试

use super::test_app;
use super::*;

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
