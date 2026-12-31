//! `Trellis` 编码投影管线（`Stage 2`）：
//! - `spec`: 阶段、规则、四个正交动词（`Replace`/`Derive`/`Abbrev`/`Erase`）、五种作用域与预算；
//! - `compile`: 1-bit 字符定格标记（`active`/`done`）阶段化编译器与强校验；
//! - `index`: 版本化双向索引（`canonical ↔ keys`）与稳定内容指纹；
//! - `trace`: 可选零热路径开销变换链路记录。

mod compile;
mod index;
mod spec;
mod trace;

pub use compile::{ProjectionOutput, run_projection, validate_stages};
pub use index::{CanonicalHit, PROJECTION_INDEX_VERSION, ProjectionIndex};
pub use spec::{MapScope, ProjectionBudget, ProjectionError, ProjectionRule, ProjectionStage};
pub use trace::{ProjectionStep, ProjectionTrace};

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    }

    #[test]
    fn xiaohe_shang_uses_one_bit_lock_to_prevent_double_rewrite() {
        // 小鹤 `shang`: sh→u（定格），剩余 active 区 `ang`→h，结果 `uh`；
        // 即便存在韵母规则把 `u` 映为 `x`，定格位也不会被再次改写。
        let stages = vec![ProjectionStage {
            id: "xiaohe_main".to_owned(),
            rules: vec![
                ProjectionRule::Replace {
                    id: "initials".to_owned(),
                    scope: MapScope::Prefix,
                    mappings: map(&[("sh", "u")]),
                    lock: true,
                    cost: 0.0,
                },
                ProjectionRule::Replace {
                    id: "finals".to_owned(),
                    scope: MapScope::Suffix,
                    mappings: map(&[("ang", "h"), ("u", "x")]),
                    lock: true,
                    cost: 0.0,
                },
            ],
        }];
        let mut trace = ProjectionTrace::default();
        let out = run_projection(
            "shang",
            &stages,
            ProjectionBudget::default(),
            Some(&mut trace),
        )
        .unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].key, "uh");
        assert!(!out[0].is_abbrev);
        assert_eq!(trace.steps.len(), 2);
    }

    #[test]
    fn fuzzy_and_typo_costs_accumulate_and_abbrev_loses_exact_priority() {
        let stages = vec![ProjectionStage {
            id: "fuzzy_typo".to_owned(),
            rules: vec![
                ProjectionRule::Derive {
                    id: "zh_z".to_owned(),
                    scope: MapScope::Prefix,
                    mappings: map(&[("zh", "z")]),
                    lock: false,
                    cost: 0.6,
                },
                ProjectionRule::Abbrev {
                    id: "ng_gn".to_owned(),
                    scope: MapScope::Suffix,
                    mappings: map(&[("ng", "gn")]),
                    lock: false,
                    cost: 1.2,
                },
            ],
        }];
        let out = run_projection("zhong", &stages, ProjectionBudget::default(), None).unwrap();
        let find = |k: &str| out.iter().find(|o| o.key == k).unwrap();
        assert!((find("zhong").cost - 0.0).abs() < 1e-5);
        assert!(!find("zong").is_abbrev && (find("zong").cost - 0.6).abs() < 1e-5);
        assert!(find("zhogn").is_abbrev && (find("zhogn").cost - 1.2).abs() < 1e-5);
        assert!(find("zogn").is_abbrev && (find("zogn").cost - 1.8).abs() < 1e-5);
    }

    #[test]
    fn rejects_invalid_rules_and_budget_overflow() {
        let neg = vec![ProjectionStage {
            id: "bad".to_owned(),
            rules: vec![ProjectionRule::Derive {
                id: "neg".to_owned(),
                scope: MapScope::Prefix,
                mappings: map(&[("a", "b")]),
                lock: false,
                cost: -0.1,
            }],
        }];
        assert!(matches!(
            validate_stages(&neg),
            Err(ProjectionError::InvalidCost { .. })
        ));

        let boom = vec![ProjectionStage {
            id: "boom".to_owned(),
            rules: vec![
                ProjectionRule::Derive {
                    id: "r1".to_owned(),
                    scope: MapScope::Prefix,
                    mappings: map(&[("a", "b")]),
                    lock: false,
                    cost: 0.1,
                },
                ProjectionRule::Derive {
                    id: "r2".to_owned(),
                    scope: MapScope::Suffix,
                    mappings: map(&[("c", "d")]),
                    lock: false,
                    cost: 0.1,
                },
            ],
        }];
        let err = run_projection(
            "ac",
            &boom,
            ProjectionBudget {
                max_import_depth: 16,
                max_derivations_per_syllable: 3,
            },
            None,
        )
        .unwrap_err();
        assert!(matches!(err, ProjectionError::BudgetExceeded { .. }));
    }

    #[test]
    fn bidirectional_index_and_fingerprint_detect_rule_changes() {
        let s1 = vec![ProjectionStage {
            id: "p1".to_owned(),
            rules: vec![ProjectionRule::Replace {
                id: "t".to_owned(),
                scope: MapScope::Exact,
                mappings: map(&[("dui", "dt"), ("die", "dt")]),
                lock: true,
                cost: 0.0,
            }],
        }];
        let s2 = vec![ProjectionStage {
            id: "p1".to_owned(),
            rules: vec![ProjectionRule::Replace {
                id: "t".to_owned(),
                scope: MapScope::Exact,
                mappings: map(&[("dui", "dx"), ("die", "dt")]),
                lock: true,
                cost: 0.0,
            }],
        }];
        let i1 =
            ProjectionIndex::compile(["dui", "die"], &s1, ProjectionBudget::default()).unwrap();
        let i2 =
            ProjectionIndex::compile(["dui", "die"], &s2, ProjectionBudget::default()).unwrap();
        assert_ne!(i1.fingerprint(), i2.fingerprint());
        assert_eq!(i1.decode_key("dt").len(), 2);
        assert_eq!(i1.keys_for("dui")[0].key, "dt");
        assert_eq!(i2.decode_key("dx")[0].canonical, "dui");
    }
}
