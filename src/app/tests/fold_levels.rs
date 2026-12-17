//! 逐层收起/展开（对齐 FreeMind Alt+滚轮阶段算法）的按钮与命令测试。

use super::test_app;
use super::*;

/// 构造深度 3 的测试树：根 → A(1) → A1(2) → A11(3)，以及根 → B(1) → B1(2)。
fn fold_level_app() -> (FreemindApp, NodeId, NodeId, NodeId) {
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let a1 = app.map.add_child(a, "A1", None).unwrap();
    let _a11 = app.map.add_child(a1, "A11", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    let _b1 = app.map.add_child(b, "B1", None).unwrap();
    (app, a, a1, b)
}

#[test]
fn 逐层收起与展开按层推进并保持根展开() {
    let ctx = Context::default();
    let (mut app, a, a1, b) = fold_level_app();
    let root = app.map.root.id;

    // 第一次逐层收起：收起最深可见层 A1（深度 2），A/B 仍展开。
    app.fold_one_level(&ctx);
    assert!(!app.map.find(root).unwrap().folded);
    assert!(!app.map.find(a).unwrap().folded);
    assert!(app.map.find(a1).unwrap().folded);
    assert!(!app.map.find(b).unwrap().folded);
    assert_eq!(app.undo.len(), 1);
    assert!(app.status.contains("已逐层收起一层"), "{}", app.status);

    // 第二次逐层收起：再向根收拢一层，只剩根节点展开。
    app.fold_one_level(&ctx);
    assert!(!app.map.find(root).unwrap().folded);
    assert!(app.map.find(a).unwrap().folded);
    assert!(app.map.find(b).unwrap().folded);
    assert!(app.map.find(a1).unwrap().folded);
    assert_eq!(app.undo.len(), 2);

    // 第三次：已无更深层可收，不写撤销、不刷新地图版本。
    let rev_before_noop = app.map_rev;
    app.fold_one_level(&ctx);
    assert_eq!(app.undo.len(), 2);
    assert_eq!(app.map_rev, rev_before_noop);
    assert!(
        app.status.contains("没有可继续收起的层级"),
        "{}",
        app.status
    );

    // 第一次逐层展开：解开最浅折叠边界 A/B，A1 仍保持折叠。
    app.unfold_one_level(&ctx);
    assert!(!app.map.find(root).unwrap().folded);
    assert!(!app.map.find(a).unwrap().folded);
    assert!(!app.map.find(b).unwrap().folded);
    assert!(app.map.find(a1).unwrap().folded);
    assert_eq!(app.undo.len(), 3);

    // 第二次逐层展开：解开 A1，整棵树恢复展开。
    app.unfold_one_level(&ctx);
    assert!(!app.map.find(a1).unwrap().folded);
    assert_eq!(app.undo.len(), 4);

    // 第三次：已全部展开，不写撤销、不刷新地图版本。
    let rev_before_noop = app.map_rev;
    app.unfold_one_level(&ctx);
    assert_eq!(app.undo.len(), 4);
    assert_eq!(app.map_rev, rev_before_noop);
    assert!(app.status.contains("已展开全部"), "{}", app.status);
}

#[test]
fn 逐层收起展开的撤销搜索临时展开与只读保护() {
    let ctx = Context::default();
    let (mut app, a, a1, _b) = fold_level_app();

    // 一次逐层收起只产生一条撤销；撤销恢复操作前的折叠状态。
    app.fold_one_level(&ctx);
    assert!(app.map.find(a1).unwrap().folded);
    app.do_undo(&ctx);
    assert!(!app.map.find(a1).unwrap().folded);
    assert!(!app.map.find(a).unwrap().folded);

    // 模拟搜索临时展开备份：全局逐层折叠改变状态后应清空备份。
    app.search.fold_backup = vec![(a, true)];
    app.fold_one_level(&ctx);
    assert!(app.search.fold_backup.is_empty());
    assert!(app.map.find(a1).unwrap().folded);
    assert!(!app.map.find(a).unwrap().folded);

    // 只读模式拒绝逐层收起/展开，不写撤销、不改变折叠状态。
    let folded_before = (
        app.map.find(a).unwrap().folded,
        app.map.find(a1).unwrap().folded,
    );
    let undo_before = app.undo.len();
    app.prefs.read_only = true;
    app.fold_one_level(&ctx);
    app.unfold_one_level(&ctx);
    assert_eq!(app.undo.len(), undo_before);
    assert_eq!(
        (
            app.map.find(a).unwrap().folded,
            app.map.find(a1).unwrap().folded
        ),
        folded_before
    );
    assert!(app.status.contains("只读模式"), "{}", app.status);
    assert!(app.status.contains("逐层收起/展开"), "{}", app.status);
    app.prefs.read_only = false;

    // 单层树没有可折叠的内部节点：两个方向都无操作、不写撤销。
    let mut simple = test_app();
    let sroot = simple.map.root.id;
    let _leaf = simple.map.add_child(sroot, "叶子", None).unwrap();
    let undo_before = simple.undo.len();
    let rev_before = simple.map_rev;
    simple.fold_one_level(&ctx);
    simple.unfold_one_level(&ctx);
    assert_eq!(simple.undo.len(), undo_before);
    assert_eq!(simple.map_rev, rev_before);
}

#[test]
fn 逐层收起展开命令可经统一命令分发执行() {
    let ctx = Context::default();
    let (mut app, a, a1, _b) = fold_level_app();

    app.execute_command(CommandId::FoldOneLevel, &ctx);
    assert!(!app.map.find(a).unwrap().folded);
    assert!(app.map.find(a1).unwrap().folded);
    app.execute_command(CommandId::FoldOneLevel, &ctx);
    assert!(app.map.find(a).unwrap().folded);
    app.execute_command(CommandId::UnfoldOneLevel, &ctx);
    assert!(!app.map.find(a).unwrap().folded);
    assert!(
        app.map.find(a1).unwrap().folded,
        "逐层展开一次只解开最浅折叠边界"
    );

    let specs = crate::commands::commands();
    assert!(specs
        .iter()
        .any(|s| s.id == CommandId::FoldOneLevel && s.label == "逐层收起"));
    assert!(specs
        .iter()
        .any(|s| s.id == CommandId::UnfoldOneLevel && s.label == "逐层展开"));
    assert!(crate::commands::is_mutating(CommandId::FoldOneLevel));
    assert!(crate::commands::is_mutating(CommandId::UnfoldOneLevel));
}
