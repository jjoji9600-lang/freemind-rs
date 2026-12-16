//! 内容模板（T34）：会议、项目、学习与 SWOT。
//!
//! 模板是代码内置的原始示例结构，不依赖外部文件或第三方资源（无额外许可问题）。
//! 每次 [`build`] 都构造一份全新的 [`MindMap`] 副本；用户编辑副本不会改动模板本身。

use crate::model::{MindMap, NodeFont, NodeId};

/// 内置内容模板类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TemplateKind {
    /// 会议纪要
    Meeting,
    /// 项目计划
    Project,
    /// 学习计划
    Study,
    /// SWOT 分析
    Swot,
}

impl TemplateKind {
    pub const ALL: [TemplateKind; 4] = [
        TemplateKind::Meeting,
        TemplateKind::Project,
        TemplateKind::Study,
        TemplateKind::Swot,
    ];

    pub fn label(self) -> &'static str {
        match self {
            TemplateKind::Meeting => crate::i18n::trc("会议纪要"),
            TemplateKind::Project => crate::i18n::trc("项目计划"),
            TemplateKind::Study => crate::i18n::trc("学习计划"),
            TemplateKind::Swot => crate::i18n::trc("SWOT 分析"),
        }
    }
}

/// 给节点追加一个普通子节点并返回其运行期 id。
fn add(map: &mut MindMap, parent: NodeId, text: &str) -> NodeId {
    map.add_child(parent, text, None)
        .expect("模板父节点必须存在")
}

/// 给节点批量追加子节点。
fn add_many(map: &mut MindMap, parent: NodeId, texts: &[&str]) -> Vec<NodeId> {
    texts.iter().map(|t| add(map, parent, t)).collect()
}

/// 给一级分支设置轻量标题样式（浅色背景 + 粗体），不改变文字与层级。
fn style_branch(map: &mut MindMap, id: NodeId, background: &str) {
    if let Some(node) = map.find_mut(id) {
        node.background = Some(background.to_string());
        node.font = Some(NodeFont {
            bold: true,
            ..Default::default()
        });
    }
}

/// 构造指定模板的一份新副本。
///
/// 返回的导图为全新数据，不共享任何可变状态；模板定义本身不可被用户修改。
pub fn build(kind: TemplateKind) -> MindMap {
    let mut map = MindMap::new();
    map.root.text = match kind {
        TemplateKind::Meeting => "会议纪要",
        TemplateKind::Project => "项目计划",
        TemplateKind::Study => "学习计划",
        TemplateKind::Swot => "SWOT 分析",
    }
    .to_string();
    let root = map.root.id;
    match kind {
        TemplateKind::Meeting => {
            let info = add(&mut map, root, "会议信息");
            add_many(
                &mut map,
                info,
                &[
                    "主题：",
                    "时间：",
                    "地点：",
                    "主持人：",
                    "参会人：",
                    "记录人：",
                ],
            );
            style_branch(&mut map, info, "#dbeafe");
            let agenda = add(&mut map, root, "议程");
            add_many(&mut map, agenda, &["议题一", "议题二", "议题三"]);
            style_branch(&mut map, agenda, "#d1fae5");
            let points = add(&mut map, root, "讨论要点");
            add_many(&mut map, points, &["要点一", "要点二", "待确认事项"]);
            style_branch(&mut map, points, "#fef3c7");
            let actions = add(&mut map, root, "决议与行动项");
            add_many(
                &mut map,
                actions,
                &["决议一", "行动项（负责人 / 截止日期 / 状态）"],
            );
            style_branch(&mut map, actions, "#ffe4e6");
            let follow = add(&mut map, root, "待跟进问题");
            add_many(&mut map, follow, &["问题一", "问题二"]);
            style_branch(&mut map, follow, "#ede9fe");
            let next = add(&mut map, root, "下次会议");
            add_many(&mut map, next, &["时间：", "议题："]);
            style_branch(&mut map, next, "#e5e7eb");
        }
        TemplateKind::Project => {
            let goal = add(&mut map, root, "项目背景与目标");
            add_many(&mut map, goal, &["背景：", "目标：", "成功标准："]);
            style_branch(&mut map, goal, "#dbeafe");
            let scope = add(&mut map, root, "范围与交付物");
            add_many(&mut map, scope, &["范围：", "不在范围内：", "交付物："]);
            style_branch(&mut map, scope, "#d1fae5");
            let milestones = add(&mut map, root, "里程碑");
            add_many(
                &mut map,
                milestones,
                &["需求确认", "设计评审", "开发完成", "测试通过", "上线发布"],
            );
            style_branch(&mut map, milestones, "#fef3c7");
            let tasks = add(&mut map, root, "任务分解");
            add_many(
                &mut map,
                tasks,
                &["需求分析", "方案设计", "开发实现", "测试验证", "发布上线"],
            );
            style_branch(&mut map, tasks, "#ffe4e6");
            let roles = add(&mut map, root, "角色与分工");
            add_many(
                &mut map,
                roles,
                &["项目负责人", "产品", "设计", "开发", "测试"],
            );
            style_branch(&mut map, roles, "#ede9fe");
            let risks = add(&mut map, root, "风险与应对");
            add_many(
                &mut map,
                risks,
                &[
                    "风险一（影响 / 概率 / 应对）",
                    "风险二（影响 / 概率 / 应对）",
                ],
            );
            style_branch(&mut map, risks, "#e5e7eb");
            let comm = add(&mut map, root, "沟通与评审");
            add_many(&mut map, comm, &["周会：", "周报：", "评审节点："]);
            style_branch(&mut map, comm, "#dbeafe");
        }
        TemplateKind::Study => {
            let goals = add(&mut map, root, "学习目标");
            add_many(&mut map, goals, &["目标一", "目标二", "验收方式"]);
            style_branch(&mut map, goals, "#dbeafe");
            let frame = add(&mut map, root, "知识框架");
            add_many(
                &mut map,
                frame,
                &["基础概念", "核心方法", "实践案例", "进阶主题"],
            );
            style_branch(&mut map, frame, "#d1fae5");
            let schedule = add(&mut map, root, "进度安排");
            add_many(
                &mut map,
                schedule,
                &["第 1 周：", "第 2 周：", "第 3 周：", "第 4 周："],
            );
            style_branch(&mut map, schedule, "#fef3c7");
            let practice = add(&mut map, root, "练习与复习");
            add_many(&mut map, practice, &["每日练习", "每周回顾", "错题整理"]);
            style_branch(&mut map, practice, "#ffe4e6");
            let resources = add(&mut map, root, "学习资源");
            add_many(&mut map, resources, &["书籍", "课程", "文档", "笔记"]);
            style_branch(&mut map, resources, "#ede9fe");
            let review = add(&mut map, root, "总结与复盘");
            add_many(&mut map, review, &["收获", "不足", "下一步"]);
            style_branch(&mut map, review, "#e5e7eb");
        }
        TemplateKind::Swot => {
            let s = add(&mut map, root, "优势 Strengths (S)");
            add_many(&mut map, s, &["优势一", "优势二", "如何发挥"]);
            style_branch(&mut map, s, "#d1fae5");
            let w = add(&mut map, root, "劣势 Weaknesses (W)");
            add_many(&mut map, w, &["劣势一", "劣势二", "如何弥补"]);
            style_branch(&mut map, w, "#ffe4e6");
            let o = add(&mut map, root, "机会 Opportunities (O)");
            add_many(&mut map, o, &["机会一", "机会二", "如何抓住"]);
            style_branch(&mut map, o, "#dbeafe");
            let t = add(&mut map, root, "威胁 Threats (T)");
            add_many(&mut map, t, &["威胁一", "威胁二", "如何规避"]);
            style_branch(&mut map, t, "#fef3c7");
            let combo = add(&mut map, root, "策略组合");
            add_many(
                &mut map,
                combo,
                &["SO 增长策略", "WO 改进策略", "ST 防御策略", "WT 规避策略"],
            );
            style_branch(&mut map, combo, "#ede9fe");
            // 仅添加一个内置图标，便于在画布中快速识别模板根节点。
            if let Some(root_node) = map.find_mut(root) {
                root_node.icons = vec!["idea".to_string()];
            }
        }
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 四种模板结构完整且每次构建互相独立() {
        for kind in TemplateKind::ALL {
            let mut first = build(kind);
            let second = build(kind);
            assert_eq!(first.root.text, kind.label());
            assert!(first.total_nodes() > 5, "{:?} 模板应有实质内容", kind);
            assert_eq!(
                first.total_nodes(),
                second.total_nodes(),
                "重复构建模板应得到相同节点数"
            );
            // 修改第一份副本不会影响第二份或再次构建的模板。
            first.root.text = "用户修改".into();
            first.root.children.clear();
            let third = build(kind);
            assert_eq!(second.root.text, kind.label());
            assert_eq!(third.root.text, kind.label());
            assert!(third.root.children.len() >= 4);
        }
        assert!(build(TemplateKind::Swot)
            .root
            .children
            .iter()
            .any(|c| c.text.contains("Strengths")));
        assert!(build(TemplateKind::Meeting)
            .root
            .children
            .iter()
            .any(|c| c.text == "决议与行动项"));
    }
}
