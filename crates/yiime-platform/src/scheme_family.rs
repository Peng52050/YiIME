//! 方案树形单归属分类、排序归一化与同族「四二顶 ↹ 三定」原子切换映射（`WCL.7`）。

use std::collections::BTreeMap;

use yiime_core::CodeInputMode;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SchemeGroupKind {
    PhoneticFull,
    PhoneticShuangpin,
    Fixed3,
    Fixed4,
    Ding1,
    Ding2,
    DingHybrid,
}

impl SchemeGroupKind {
    pub const ALL: [Self; 7] = [
        Self::PhoneticFull,
        Self::PhoneticShuangpin,
        Self::Fixed3,
        Self::Fixed4,
        Self::Ding1,
        Self::Ding2,
        Self::DingHybrid,
    ];

    pub const fn key(self) -> &'static str {
        match self {
            Self::PhoneticFull => "phonetic_full",
            Self::PhoneticShuangpin => "phonetic_shuangpin",
            Self::Fixed3 => "fixed_3",
            Self::Fixed4 => "fixed_4",
            Self::Ding1 => "ding_1",
            Self::Ding2 => "ding_2",
            Self::DingHybrid => "ding_hybrid",
        }
    }
}

/// 同族「四二顶 ↹ 三定」互斥方案对。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SchemeFamilyPair {
    pub ding_42_id: &'static str,
    pub fixed_3_id: &'static str,
}

pub const SCHEME_FAMILY_PAIRS: [SchemeFamilyPair; 2] = [
    SchemeFamilyPair {
        ding_42_id: "yima_yi",
        fixed_3_id: "yima_yi_fixed3",
    },
    SchemeFamilyPair {
        ding_42_id: "yima_easy",
        fixed_3_id: "yima_easy_fixed3",
    },
];

pub fn family_pair_for(scheme_id: &str) -> Option<(SchemeFamilyPair, bool)> {
    for pair in SCHEME_FAMILY_PAIRS {
        if scheme_id == pair.ding_42_id {
            return Some((pair, true));
        }
        if scheme_id == pair.fixed_3_id {
            return Some((pair, false));
        }
    }
    None
}

/// 严格单归属分类判定（`WCL.7`）。
pub fn classify_scheme_group(
    id: &str,
    is_code: bool,
    is_shuangpin: bool,
    mode: CodeInputMode,
) -> SchemeGroupKind {
    if !is_code {
        return if is_shuangpin {
            SchemeGroupKind::PhoneticShuangpin
        } else {
            SchemeGroupKind::PhoneticFull
        };
    }
    match (id, mode) {
        ("yima_yi_fixed3" | "yima_easy_fixed3", _) | (_, CodeInputMode::Fixed3) => {
            SchemeGroupKind::Fixed3
        }
        ("wubi86" | "wubi98", _) | (_, CodeInputMode::Fixed4 | CodeInputMode::Fixed5) => {
            SchemeGroupKind::Fixed4
        }
        ("yima_yi" | "yima_easy", _) => SchemeGroupKind::DingHybrid,
        ("yima" | "yima_v20", _) => SchemeGroupKind::Ding2,
        _ => SchemeGroupKind::DingHybrid,
    }
}

/// 按 `[scheme_order]` 持久化顺序重排组内方案 ID（去重并补齐未登记项）。
pub fn normalize_group_order(
    saved: &BTreeMap<String, Vec<String>>,
    group: SchemeGroupKind,
    ids: &[String],
) -> Vec<String> {
    let mut out = Vec::with_capacity(ids.len());
    if let Some(pref) = saved.get(group.key()) {
        for item in pref {
            if ids.contains(item) && !out.contains(item) {
                out.push(item.clone());
            }
        }
    }
    for id in ids {
        if !out.contains(id) {
            out.push(id.clone());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_builtin_families_and_pairs_42_with_fixed3() {
        assert_eq!(
            classify_scheme_group("yima_yi", true, false, CodeInputMode::Auto),
            SchemeGroupKind::DingHybrid
        );
        assert_eq!(
            classify_scheme_group("yima_yi_fixed3", true, false, CodeInputMode::Auto),
            SchemeGroupKind::Fixed3
        );
        assert_eq!(
            classify_scheme_group("wubi86", true, false, CodeInputMode::Auto),
            SchemeGroupKind::Fixed4
        );
        assert_eq!(
            classify_scheme_group("yima_v20", true, false, CodeInputMode::Auto),
            SchemeGroupKind::Ding2
        );
        let (pair, is_42) = family_pair_for("yima_yi").unwrap();
        assert!(is_42);
        assert_eq!(pair.fixed_3_id, "yima_yi_fixed3");
    }

    #[test]
    fn normalize_group_order_dedups_and_appends_missing() {
        let mut saved = BTreeMap::new();
        saved.insert(
            "fixed_3".to_owned(),
            vec!["b".to_owned(), "unknown".to_owned(), "b".to_owned()],
        );
        let out = normalize_group_order(
            &saved,
            SchemeGroupKind::Fixed3,
            &["a".into(), "b".into(), "c".into()],
        );
        assert_eq!(out, vec!["b", "a", "c"]);
    }
}
