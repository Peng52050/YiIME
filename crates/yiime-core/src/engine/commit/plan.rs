//! `CommitPlan` 分期提交与幂等撤销队列（`Stage 1`｜对齐 `Trellis` 与 `AC-5`）。
//!
//! - 宿主回执到达前，学习变更仅暂存于会话局部队列，不污染持久化层；
//! - 同一 `commit_id` 严格幂等应用一次；
//! - 宿主明确拒绝 → 丢弃学习变更集并返回原文供恢复可编辑态；
//! - 隐私态/试打态从源头禁止创建学习变更。

use std::collections::{HashMap, HashSet};

/// 单条待应用的学习增量（可逆）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LearningDelta {
    Choice {
        key: String,
        text: String,
        delta: i32,
    },
    Frequency {
        text: String,
        delta: i32,
    },
}

impl LearningDelta {
    pub fn inverse(&self) -> Self {
        match self {
            Self::Choice { key, text, delta } => Self::Choice {
                key: key.clone(),
                text: text.clone(),
                delta: -*delta,
            },
            Self::Frequency { text, delta } => Self::Frequency {
                text: text.clone(),
                delta: -*delta,
            },
        }
    }
}

/// 分期提交计划。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitPlan {
    pub commit_id: u64,
    pub text: String,
    pub raw_consumed: String,
    pub deltas: Vec<LearningDelta>,
    pub privacy_blocked: bool,
}

impl CommitPlan {
    pub fn new(
        commit_id: u64,
        text: impl Into<String>,
        raw_consumed: impl Into<String>,
        deltas: Vec<LearningDelta>,
        privacy_blocked: bool,
    ) -> Self {
        let deltas = if privacy_blocked { Vec::new() } else { deltas };
        Self {
            commit_id,
            text: text.into(),
            raw_consumed: raw_consumed.into(),
            deltas,
            privacy_blocked,
        }
    }
}

/// 确认回执状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmOutcome {
    Applied,
    AlreadyApplied,
    UnknownOrRejected,
}

/// 撤回结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RetractOutcome {
    CancelledPending,
    InverseDeltas(Vec<LearningDelta>),
    NotFound,
}

/// 幂等分期提交账本。
#[derive(Debug, Clone, Default)]
pub struct CommitLedger {
    pending: HashMap<u64, CommitPlan>,
    applied_deltas: HashMap<u64, Vec<LearningDelta>>,
    applied_ids: HashSet<u64>,
    flushed_ids: HashSet<u64>,
}

impl CommitLedger {
    pub fn stage(&mut self, plan: CommitPlan) {
        if self.applied_ids.contains(&plan.commit_id) {
            return;
        }
        self.pending.insert(plan.commit_id, plan);
    }

    pub fn confirm(&mut self, commit_id: u64) -> (ConfirmOutcome, Vec<LearningDelta>) {
        if self.applied_ids.contains(&commit_id) {
            return (ConfirmOutcome::AlreadyApplied, Vec::new());
        }
        let Some(plan) = self.pending.remove(&commit_id) else {
            return (ConfirmOutcome::UnknownOrRejected, Vec::new());
        };
        self.applied_ids.insert(commit_id);
        self.applied_deltas.insert(commit_id, plan.deltas.clone());
        (ConfirmOutcome::Applied, plan.deltas)
    }

    /// 宿主明确拒绝提交：丢弃待学习变更并返回原始按键供恢复编辑。
    pub fn reject(&mut self, commit_id: u64) -> Option<String> {
        self.pending.remove(&commit_id).map(|p| p.raw_consumed)
    }

    pub fn mark_flushed(&mut self, commit_id: u64) {
        if self.applied_ids.contains(&commit_id) {
            self.flushed_ids.insert(commit_id);
        }
    }

    /// 撤回一次提交：未确认直接取消，已确认/已刷盘返回反向变更集。
    pub fn retract(&mut self, commit_id: u64) -> RetractOutcome {
        if self.pending.remove(&commit_id).is_some() {
            return RetractOutcome::CancelledPending;
        }
        if let Some(deltas) = self.applied_deltas.remove(&commit_id) {
            let inverse = deltas.into_iter().map(|d| d.inverse()).collect();
            self.flushed_ids.remove(&commit_id);
            return RetractOutcome::InverseDeltas(inverse);
        }
        RetractOutcome::NotFound
    }

    pub fn pending_count(&self) -> usize {
        self.pending.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commit_ledger_enforces_idempotency_rejection_retraction_and_privacy() {
        let mut ledger = CommitLedger::default();
        let d = vec![LearningDelta::Choice {
            key: "nihao".to_owned(),
            text: "你好".to_owned(),
            delta: 1,
        }];
        ledger.stage(CommitPlan::new(1, "你好", "nihao", d.clone(), false));
        let (out1, deltas1) = ledger.confirm(1);
        assert_eq!(out1, ConfirmOutcome::Applied);
        assert_eq!(deltas1.len(), 1);
        // 重复确认幂等返回
        let (out2, deltas2) = ledger.confirm(1);
        assert_eq!(out2, ConfirmOutcome::AlreadyApplied);
        assert!(deltas2.is_empty());

        // 已刷盘后撤回产出反向变更
        ledger.mark_flushed(1);
        assert!(matches!(
            ledger.retract(1),
            RetractOutcome::InverseDeltas(ref v) if v == &[LearningDelta::Choice {
                key: "nihao".to_owned(),
                text: "你好".to_owned(),
                delta: -1,
            }]
        ));

        // 宿主拒编恢复原键且零学习
        ledger.stage(CommitPlan::new(2, "测试", "ceshi", d.clone(), false));
        assert_eq!(ledger.reject(2), Some("ceshi".to_owned()));
        assert_eq!(ledger.pending_count(), 0);

        // 隐私态从源头剥离学习变更
        let priv_plan = CommitPlan::new(3, "密码", "mima", d, true);
        assert!(priv_plan.deltas.is_empty());
        ledger.stage(priv_plan);
        let (out3, deltas3) = ledger.confirm(3);
        assert_eq!(out3, ConfirmOutcome::Applied);
        assert!(deltas3.is_empty());
    }
}
