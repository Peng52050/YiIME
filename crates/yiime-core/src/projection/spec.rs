//! `Trellis` 编码投影管线纯数据结构契约（`Stage 2`）：阶段、规则、四正交动词、五种作用域与装载期预算。

use std::collections::BTreeMap;

/// 装载期预算，防止异常派生规则引发指数膨胀。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProjectionBudget {
    pub max_import_depth: usize,
    pub max_derivations_per_syllable: usize,
}

impl Default for ProjectionBudget {
    fn default() -> Self {
        Self {
            max_import_depth: 16,
            max_derivations_per_syllable: 64,
        }
    }
}

/// 批量映射匹配作用域（对齐 `Trellis projection.html` 五种作用域）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MapScope {
    /// 仅匹配当前连续 `active` 片段的开头（最长匹配优先）。
    Prefix,
    /// 仅匹配当前连续 `active` 片段的结尾（最长匹配优先）。
    Suffix,
    /// 整段恰好相等时匹配。
    Exact,
    /// 在任意 `active` 连续位置匹配。
    Any,
}

/// 四个流语义严格正交的投影动作动词。
#[derive(Debug, Clone, PartialEq)]
pub enum ProjectionRule {
    /// 替换：不保留原分支；未命中时原分支原样通过。
    Replace {
        id: String,
        scope: MapScope,
        mappings: BTreeMap<String, String>,
        lock: bool,
        cost: f32,
    },
    /// 派生：保留原分支并产出等价正式读法（允许完整候选/自动上屏资格）。
    Derive {
        id: String,
        scope: MapScope,
        mappings: BTreeMap<String, String>,
        lock: bool,
        cost: f32,
    },
    /// 简拼/近似派生：保留原分支并产出近似分支（不获得精确自动上屏资格）。
    Abbrev {
        id: String,
        scope: MapScope,
        mappings: BTreeMap<String, String>,
        lock: bool,
        cost: f32,
    },
    /// 条件丢弃：匹配整段或模式时剔除当前分支。
    Erase {
        id: String,
        scope: MapScope,
        keys: Vec<String>,
    },
}

impl ProjectionRule {
    pub fn id(&self) -> &str {
        match self {
            Self::Replace { id, .. }
            | Self::Derive { id, .. }
            | Self::Abbrev { id, .. }
            | Self::Erase { id, .. } => id,
        }
    }
}

/// 一个有序投影阶段：同阶段内规则按顺序串行执行，阶段结束时统一释放 1-bit 定格标记。
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectionStage {
    pub id: String,
    pub rules: Vec<ProjectionRule>,
}

/// 投影装载期强校验错误。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectionError {
    DuplicateRuleId(String),
    EmptyKey {
        rule_id: String,
    },
    InvalidCost {
        rule_id: String,
        reason: &'static str,
    },
    BudgetExceeded {
        syllable: String,
        count: usize,
        limit: usize,
    },
    ImportDepthExceeded {
        depth: usize,
        limit: usize,
    },
}

impl std::fmt::Display for ProjectionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::DuplicateRuleId(id) => write!(f, "duplicate projection rule id: {id}"),
            Self::EmptyKey { rule_id } => write!(f, "empty mapping key in rule: {rule_id}"),
            Self::InvalidCost { rule_id, reason } => {
                write!(f, "invalid cost in rule {rule_id}: {reason}")
            }
            Self::BudgetExceeded {
                syllable,
                count,
                limit,
            } => write!(
                f,
                "projection budget exceeded for '{syllable}': {count} > {limit}"
            ),
            Self::ImportDepthExceeded { depth, limit } => {
                write!(f, "projection import depth exceeded: {depth} > {limit}")
            }
        }
    }
}

impl std::error::Error for ProjectionError {}
