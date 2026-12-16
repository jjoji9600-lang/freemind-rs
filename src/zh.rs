//! T72 中文检索辅助：拼音（全拼 / 首字母）与可选简繁归一化。
//!
//! 这里只生成用于比较的派生串，不修改节点原文；命中后搜索跳转仍定位原节点，
//! 替换操作也始终按原文的字面量进行。

use pinyin::ToPinyin;

/// 查询是否适合做拼音匹配：仅 ASCII 字母/数字、至少 2 个字符且至少含一个字母。
///
/// 中文查询、正则语法、带空格或标点的查询不触发拼音匹配，避免误命中。
pub fn is_pinyin_query(query: &str) -> bool {
    let trimmed = query.trim();
    trimmed.len() >= 2
        && trimmed.chars().all(|c| c.is_ascii_alphanumeric())
        && trimmed.chars().any(|c| c.is_ascii_alphabetic())
}

/// 生成全拼比较串：汉字取无声调全拼，其它字符原样保留并转小写。
///
/// 例如“项目管理”得到 `xiangmuguanli`；中英混排时英文与数字原样参与匹配，
/// 查询 `project` 仍可命中“项目管理 project”，查询 `xiangmu` 也可命中中文部分。
pub fn pinyin_full(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 4);
    for ch in text.chars() {
        if let Some(py) = ch.to_pinyin() {
            out.push_str(py.plain());
        } else {
            for lower in ch.to_lowercase() {
                out.push(lower);
            }
        }
    }
    out
}

/// 生成首字母比较串：汉字取拼音首字母，其它字符原样保留并转小写。
///
/// 例如“项目管理”得到 `xmgl`，“FreeMind 项目管理”得到 `freemind xmgl`。
pub fn pinyin_initials(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 2);
    for ch in text.chars() {
        if let Some(py) = ch.to_pinyin() {
            out.push_str(py.first_letter());
        } else {
            for lower in ch.to_lowercase() {
                out.push(lower);
            }
        }
    }
    out
}

/// 拼音命中次数：分别在“全拼串”和“首字母串”中统计查询的非重叠出现，取较大值。
///
/// 查询必须已经通过 [`is_pinyin_query`]；全拼与首字母同时命中同一文本时只计一次，
/// 避免“一处命中显示两处”。混排文本中的英文/数字片段按原样小写参与比较。
pub fn pinyin_match_count(text: &str, query: &str) -> usize {
    let needle = query.trim().to_ascii_lowercase();
    if needle.is_empty() || !is_pinyin_query(&needle) {
        return 0;
    }
    let full = pinyin_full(text);
    let initials = pinyin_initials(text);
    full.matches(&needle)
        .count()
        .max(initials.matches(&needle).count())
}

/// 把文本归一为简体（仅在启用“简繁匹配”时用于比较；不写回原文）。
///
/// `hanconv::t2s` 对已经是简体或非汉字的字符保持不变，因此同时兼容简繁混排。
pub fn to_simplified(text: &str) -> String {
    hanconv::t2s(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// T72：全拼（无声调）与首字母派生串，示例“项目管理”可由 xmgl / xiangmu 命中。
    #[test]
    fn t72_拼音全拼与首字母() {
        assert_eq!(pinyin_full("项目管理"), "xiangmuguanli");
        assert_eq!(pinyin_initials("项目管理"), "xmgl");
        assert_eq!(pinyin_match_count("项目管理", "xmgl"), 1);
        assert_eq!(pinyin_match_count("项目管理", "XMGL"), 1);
        assert_eq!(pinyin_match_count("项目管理", "xiangmu"), 1);
        assert_eq!(pinyin_match_count("项目管理", "xiangmuguanli"), 1);
        assert_eq!(pinyin_match_count("项目管理", "xmglx"), 0);
        assert_eq!(
            pinyin_match_count("项目管理", "gl"),
            1,
            "首字母尾部也可匹配"
        );

        // 中英混排：英文字母保持原样小写，中文按拼音参与。
        assert_eq!(pinyin_full("FreeMind 项目管理"), "freemind xiangmuguanli");
        assert_eq!(pinyin_initials("FreeMind 项目管理"), "freemind xmgl");
        assert_eq!(pinyin_match_count("FreeMind 项目管理", "mind"), 1);
        assert_eq!(pinyin_match_count("FreeMind 项目管理", "xmgl"), 1);

        // 查询边界：单字母、中文、含空格的查询不启用拼音匹配。
        assert!(is_pinyin_query("xmgl"));
        assert!(is_pinyin_query("xm2"));
        assert!(!is_pinyin_query("x"));
        assert!(!is_pinyin_query("项目管理"));
        assert!(!is_pinyin_query("xm gl"));
        assert!(!is_pinyin_query("1234"));
        assert_eq!(pinyin_match_count("项目管理", "x"), 0);
        assert_eq!(pinyin_match_count("项目管理", "1234"), 0);
    }

    /// T72：简繁归一化仅生成比较用文本，常见繁体与混排可转为简体，原文不参与修改。
    #[test]
    fn t72_简繁归一化比较不改原文() {
        assert_eq!(to_simplified("項目管理"), "项目管理");
        assert_eq!(to_simplified("這是繁體文檔"), "这是繁体文档");
        assert_eq!(
            to_simplified("已经是简体 FreeMind 123"),
            "已经是简体 FreeMind 123"
        );
        let original = String::from("項目管理");
        let converted = to_simplified(&original);
        assert_eq!(original, "項目管理", "归一化不应修改调用方原文");
        assert_eq!(converted, "项目管理");
    }
}
