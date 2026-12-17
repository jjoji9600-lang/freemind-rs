//! 测试分组：T70 × T73：异步状态/取消/错误提示与 --perf-t70 帮助的多语言接入

use super::t15_dir;
use super::t70_async::t70_wait_async;
use super::test_app;
use super::*;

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
