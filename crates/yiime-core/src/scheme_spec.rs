//! Trellis 零特判声明式方案规格引擎（`WCI.3`）：
//! - `AlphabetMask`: 最多 30 键的内联 `u32` 位图（零堆分配），支持 `U-B-P` / `A+B` 集合代数表达式；
//! - `SplitRule`: 解耦触发位置（`match_len` + `next_mask`）与实际提交前缀长度（`commit_len`）；
//! - 五轴正交 `CommitmentPolicy`：`on_terminal` / `on_max_length` / `on_space_conflict` / `on_dead_end` / `on_invalid`；
//! - `TuningPolicy` 与 `tuning_lock_max_len`：例如 1–3 码简码锁静态序、4 码词组动态调频；
//! - 内置 14 套 Trellis Studio 纯声明式参考模板与 YiIME 全部 5 套形码方案的统一构造与验证。

use crate::code_scheme::{DingCategory, DingRule, EmptyCodeAction};

/// 最多 30 键的内联键集位图（零堆分配）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AlphabetMask(pub u32);

impl AlphabetMask {
    pub const EMPTY: Self = Self(0);
    pub const AZ: Self = Self((1u32 << 26) - 1);

    pub fn from_chars(chars: &str) -> Self {
        let mut mask = 0u32;
        for ch in chars.bytes() {
            if let Some(bit) = Self::bit_of(ch) {
                mask |= bit;
            }
        }
        Self(mask)
    }

    pub const fn bit_of(ch: u8) -> Option<u32> {
        let lc = ch.to_ascii_lowercase();
        match lc {
            b'a'..=b'z' => Some(1u32 << (lc - b'a')),
            b';' => Some(1u32 << 26),
            b',' => Some(1u32 << 27),
            b'.' => Some(1u32 << 28),
            b'/' => Some(1u32 << 29),
            _ => None,
        }
    }

    pub const fn contains(self, ch: char) -> bool {
        if !ch.is_ascii() {
            return false;
        }
        match Self::bit_of(ch as u8) {
            Some(bit) => (self.0 & bit) != 0,
            None => false,
        }
    }

    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub const fn difference(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }

    pub const fn intersection(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }

    pub const fn len(self) -> usize {
        self.0.count_ones() as usize
    }

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// 求值集合代数表达式（例如 `"U-B-P"`、`"A+B"`），未识别标识符回退字面字符集。
    pub fn eval_expr(expr: &str, env: &[(&str, Self)]) -> Self {
        let mut acc = Self::EMPTY;
        let mut op = '+';
        let mut token = String::new();
        let flush = |tok: &str, acc: &mut Self, op: char| {
            let t = tok.trim();
            if t.is_empty() {
                return;
            }
            let val = env
                .iter()
                .find(|(name, _)| *name == t)
                .map(|(_, m)| *m)
                .unwrap_or_else(|| Self::from_chars(t));
            *acc = match op {
                '-' => acc.difference(val),
                '&' => acc.intersection(val),
                _ => acc.union(val),
            };
        };
        for ch in expr.chars() {
            if matches!(ch, '+' | '-' | '&') {
                flush(&token, &mut acc, op);
                token.clear();
                op = ch;
            } else {
                token.push(ch);
            }
        }
        flush(&token, &mut acc, op);
        acc
    }
}

/// 顶功触发切分规则：解耦触发位置（`match_len` + `next_mask`）与实际提交前缀长度（`commit_len`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SplitRule {
    pub match_len: usize,
    pub next_mask: AlphabetMask,
    pub commit_len: usize,
    /// 若为 `true`，仅在当前编码候选唯一时触发提前顶字。
    pub when_unique: bool,
}

/// 动作枚举（零方案名特判）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpecCommitAction {
    Hold,
    CommitTop,
    CommitUnique,
    CommitPrefix(usize),
    ClearEmpty,
    BlockEmpty,
}

/// 死路（空码/无后续扩展）策略。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeadEndPolicy {
    pub min_len: usize,
    pub action: SpecCommitAction,
}

/// 非法键处理策略。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvalidKeyAction {
    PassThrough,
    CommitTopThenPass,
    Block,
}

/// 五轴正交提交策略（对齐 Trellis `pattern-space` 规范）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommitmentPolicy {
    pub on_terminal: SpecCommitAction,
    pub on_max_length: SpecCommitAction,
    pub on_space_conflict: SpecCommitAction,
    pub on_dead_end: DeadEndPolicy,
    pub on_invalid: InvalidKeyAction,
}

/// 动态调频激进程度。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TuningMode {
    Locked,
    #[default]
    Conservative,
    Aggressive,
}

/// 统一声明式方案规格（零 scheme-id 硬编码分支）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemeSpec {
    pub id: &'static str,
    pub alphabet: AlphabetMask,
    pub major_keys: AlphabetMask,
    pub minor_keys: AlphabetMask,
    pub patterns: Vec<&'static str>,
    pub max_len: usize,
    pub splits: Vec<SplitRule>,
    pub commitment: CommitmentPolicy,
    pub tuning: TuningMode,
    /// `<= tuning_lock_max_len` 的短码锁定静态序（如 1–3 码简码），长词动态调频。
    pub tuning_lock_max_len: usize,
    pub wildcard: Option<char>,
    pub allow_closed_loop_top: bool,
}

/// 逐键求值输入上下文（零堆分配）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpecInput {
    pub buf_len: usize,
    pub next_key: Option<char>,
    pub hit_count: usize,
    pub exact_unique: bool,
    pub has_extension: bool,
    pub has_higher_priority_override: bool,
    pub is_space: bool,
}

impl SchemeSpec {
    /// 从既有 `DingRule` 无损转为 `SchemeSpec`。
    pub fn from_ding_rule(
        id: &'static str,
        rule: &DingRule,
        max_len: usize,
        auto_commit: bool,
        empty_action: EmptyCodeAction,
        allow_closed_loop_top: bool,
    ) -> Self {
        let norm = rule.normalized();
        let major = AlphabetMask::from_chars(&norm.major_keys);
        let minor = AlphabetMask::from_chars(&norm.minor_keys);
        let alphabet = if major.is_empty() && minor.is_empty() {
            AlphabetMask::AZ
        } else {
            major.union(minor)
        };
        let mut splits = Vec::new();
        if norm.category != DingCategory::NoPattern
            && !(norm.category == DingCategory::ThreeKey && max_len == 3)
        {
            if !major.is_empty() && max_len >= 2 {
                splits.push(SplitRule {
                    match_len: max_len,
                    next_mask: major,
                    commit_len: max_len,
                    when_unique: false,
                });
            }
            if norm.no_conflict_top && !alphabet.is_empty() {
                splits.push(SplitRule {
                    match_len: 2,
                    next_mask: alphabet,
                    commit_len: 2,
                    when_unique: true,
                });
            }
        }
        let dead_action = match empty_action {
            EmptyCodeAction::Clear => SpecCommitAction::ClearEmpty,
            EmptyCodeAction::CommitPrev => SpecCommitAction::CommitTop,
            EmptyCodeAction::Block => SpecCommitAction::BlockEmpty,
            EmptyCodeAction::Keep => SpecCommitAction::Hold,
        };
        let terminal = if auto_commit {
            SpecCommitAction::CommitUnique
        } else {
            SpecCommitAction::Hold
        };
        Self {
            id,
            alphabet,
            major_keys: major,
            minor_keys: minor,
            patterns: Vec::new(),
            max_len: max_len.max(1),
            splits,
            commitment: CommitmentPolicy {
                on_terminal: terminal,
                on_max_length: if auto_commit {
                    SpecCommitAction::CommitUnique
                } else {
                    SpecCommitAction::CommitTop
                },
                on_space_conflict: SpecCommitAction::CommitTop,
                on_dead_end: DeadEndPolicy {
                    min_len: 1,
                    action: dead_action,
                },
                on_invalid: InvalidKeyAction::CommitTopThenPass,
            },
            tuning: TuningMode::Conservative,
            tuning_lock_max_len: if norm.category == DingCategory::ThreeKey && max_len == 3 {
                3
            } else {
                2
            },
            wildcard: None,
            allow_closed_loop_top,
        }
    }

    /// 零特判纯函数逐键裁决（原生与 `wasm32` 完全同源一致）。
    pub fn evaluate(&self, input: SpecInput) -> SpecCommitAction {
        if input.buf_len == 0 {
            return SpecCommitAction::Hold;
        }
        if input.is_space {
            return if input.hit_count == 0 {
                self.commitment.on_dead_end.action
            } else {
                self.commitment.on_space_conflict
            };
        }
        if input.hit_count == 0 && input.buf_len >= self.commitment.on_dead_end.min_len {
            return self.commitment.on_dead_end.action;
        }
        if input.has_higher_priority_override {
            return SpecCommitAction::Hold;
        }
        if let Some(ch) = input.next_key {
            if !self.alphabet.contains(ch) && self.wildcard != Some(ch) {
                return match self.commitment.on_invalid {
                    InvalidKeyAction::CommitTopThenPass => SpecCommitAction::CommitTop,
                    InvalidKeyAction::Block => SpecCommitAction::BlockEmpty,
                    InvalidKeyAction::PassThrough => SpecCommitAction::Hold,
                };
            }
            for split in &self.splits {
                if input.buf_len >= split.match_len
                    && split.next_mask.contains(ch)
                    && (!split.when_unique || (input.exact_unique && !input.has_extension))
                {
                    return if split.commit_len < input.buf_len {
                        SpecCommitAction::CommitPrefix(split.commit_len)
                    } else {
                        SpecCommitAction::CommitTop
                    };
                }
            }
            if input.buf_len >= self.max_len {
                return if input.exact_unique && !input.has_extension {
                    self.commitment.on_max_length
                } else {
                    SpecCommitAction::CommitTop
                };
            }
            if self.allow_closed_loop_top
                && input.buf_len >= 2
                && input.buf_len < self.max_len
                && input.exact_unique
                && !input.has_extension
            {
                return SpecCommitAction::CommitUnique;
            }
        }
        if input.buf_len >= self.max_len && input.exact_unique && !input.has_extension {
            return self.commitment.on_terminal;
        }
        SpecCommitAction::Hold
    }

    /// 判断给定编码长度是否应锁定静态序（禁止动态调频扰动短码肌肉记忆）。
    pub const fn is_tuning_locked(&self, code_len: usize) -> bool {
        matches!(self.tuning, TuningMode::Locked) || code_len <= self.tuning_lock_max_len
    }

    /// 全部 14 套 Trellis Studio 纯声明式参考模板（7 顶功 + 7 形码）。
    pub fn studio_reference_templates() -> Vec<Self> {
        let ding_tpl =
            |id: &'static str, max_len: usize, match_len: usize, major: &str, commit_len: usize| {
                let m = AlphabetMask::from_chars(major);
                Self {
                    id,
                    alphabet: AlphabetMask::AZ,
                    major_keys: m,
                    minor_keys: AlphabetMask::AZ.difference(m),
                    patterns: vec!["A", "AA", "AB", "AAB"],
                    max_len,
                    splits: vec![SplitRule {
                        match_len,
                        next_mask: m,
                        commit_len,
                        when_unique: false,
                    }],
                    commitment: CommitmentPolicy {
                        on_terminal: SpecCommitAction::CommitUnique,
                        on_max_length: SpecCommitAction::CommitUnique,
                        on_space_conflict: SpecCommitAction::CommitTop,
                        on_dead_end: DeadEndPolicy {
                            min_len: 1,
                            action: SpecCommitAction::CommitTop,
                        },
                        on_invalid: InvalidKeyAction::CommitTopThenPass,
                    },
                    tuning: TuningMode::Locked,
                    tuning_lock_max_len: max_len.min(3),
                    wildcard: None,
                    allow_closed_loop_top: false,
                }
            };
        let shape_tpl =
            |id: &'static str, max_len: usize, alphabet_str: &str, wildcard: Option<char>| {
                let alpha = AlphabetMask::from_chars(alphabet_str);
                Self {
                    id,
                    alphabet: alpha,
                    major_keys: alpha,
                    minor_keys: AlphabetMask::EMPTY,
                    patterns: vec!["AAAA"],
                    max_len,
                    splits: Vec::new(),
                    commitment: CommitmentPolicy {
                        on_terminal: SpecCommitAction::CommitUnique,
                        on_max_length: SpecCommitAction::CommitTop,
                        on_space_conflict: SpecCommitAction::CommitTop,
                        on_dead_end: DeadEndPolicy {
                            min_len: 1,
                            action: SpecCommitAction::Hold,
                        },
                        on_invalid: InvalidKeyAction::PassThrough,
                    },
                    tuning: TuningMode::Conservative,
                    tuning_lock_max_len: max_len.saturating_sub(1),
                    wildcard,
                    allow_closed_loop_top: false,
                }
            };
        const AZ: &str = "abcdefghijklmnopqrstuvwxyz";
        vec![
            // 7 套顶功参考模板
            ding_tpl("sbfc_one_code", 4, 1, "qwertasdfgzxcvb", 1),
            ding_tpl("sbzr_two_code", 4, 2, "qwertasdfgzxcvb", 2),
            ding_tpl("sbsrf_feima", 4, 2, "aeuio", 2),
            ding_tpl("sbjm_three_code", 4, 3, "qwertasdfgzxcvb", 3),
            ding_tpl("xkjd6_real", 6, 3, "bcdfghjklmnpqrstwxyz", 3),
            ding_tpl("c42_real", 4, 4, "bcdfghjklmnpqrstwxyz", 2),
            ding_tpl("wubi86_dinggong", 4, 4, AZ, 4),
            // 7 套形码参考模板
            shape_tpl("tiger_real", 4, AZ, Some('z')),
            shape_tpl("zhengma_real", 4, AZ, None),
            shape_tpl("cangjie5_real", 5, AZ, Some('z')),
            shape_tpl("quick5_real", 2, AZ, None),
            shape_tpl("boshiamy_real", 5, "abcdefghijklmnopqrstuvwxyz,.", None),
            shape_tpl("array30_real", 4, "abcdefghijklmnopqrstuvwxyz;,./", None),
            shape_tpl("stroke_5_digits", 5, "hspnz", None),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alphabet_set_algebra_evaluates_zero_alloc_bitmasks() {
        let u = AlphabetMask::AZ;
        let b = AlphabetMask::from_chars("aeuio");
        let p = AlphabetMask::from_chars("vw");
        let env = [("U", u), ("B", b), ("P", p)];
        let main = AlphabetMask::eval_expr("U-B-P", &env);
        assert_eq!(main.len(), 19);
        assert!(!main.contains('a'));
        assert!(!main.contains('v'));
        assert!(main.contains('b'));
        assert!(AlphabetMask::eval_expr("B+P", &env).len() == 7);
    }

    #[test]
    fn studio_14_reference_templates_and_strict_fixed3_behave_without_branches() {
        let templates = SchemeSpec::studio_reference_templates();
        assert_eq!(templates.len(), 14);
        for tpl in &templates {
            assert!(!tpl.alphabet.is_empty());
            assert!(tpl.max_len >= 2);
            assert!(tpl.is_tuning_locked(1));
        }
        // c42_real: 4 码遇大码仅顶前 2 码（CommitPrefix(2)）
        let c42 = templates.iter().find(|t| t.id == "c42_real").unwrap();
        assert_eq!(
            c42.evaluate(SpecInput {
                buf_len: 4,
                next_key: Some('b'),
                hit_count: 2,
                exact_unique: false,
                has_extension: false,
                has_higher_priority_override: false,
                is_space: false,
            }),
            SpecCommitAction::CommitPrefix(2)
        );
        // 严格三码定长（关闭闭环提前顶）：2 码唯一敲第 3 键不顶上屏，满 3 码唯一自动上屏
        let fixed3_rule = DingRule {
            category: DingCategory::ThreeKey,
            no_conflict_top: false,
            ..DingRule::default()
        };
        let fixed3 = SchemeSpec::from_ding_rule(
            "yima_yi_fixed3",
            &fixed3_rule,
            3,
            true,
            EmptyCodeAction::Keep,
            false,
        );
        assert_eq!(
            fixed3.evaluate(SpecInput {
                buf_len: 2,
                next_key: Some('k'),
                hit_count: 1,
                exact_unique: true,
                has_extension: false,
                has_higher_priority_override: false,
                is_space: false,
            }),
            SpecCommitAction::Hold
        );
        assert_eq!(
            fixed3.evaluate(SpecInput {
                buf_len: 3,
                next_key: None,
                hit_count: 1,
                exact_unique: true,
                has_extension: false,
                has_higher_priority_override: false,
                is_space: false,
            }),
            SpecCommitAction::CommitUnique
        );
    }
}
