//! 单飞合并编辑会话（`WBS.3` / `WBU.1` / `SingleFlightEditor v2`）：
//! 同一 `ITfContext` 任意时刻最多保持 1 个在途异步 `RequestEditSession`。
//!
//! 五态闭环：`Idle` → `Scheduled` → `Running` → `RunningDirty` → `Scheduled`（托管接力续发），
//! 或在 `RequestEditSession` 同步拒绝/报错时转入 `RetryPending { attempts }`（保留待上屏队列，
//! 最多退避重试 `MAX_RETRY_ATTEMPTS` 次，严禁静默清空导致吞字/丢汉字）。

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};

use yiime_ipc::protocol::CaretEdit;

const MAX_RETRY_ATTEMPTS: u8 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum EditState {
    #[default]
    Idle,
    Scheduled,
    Running,
    RunningDirty,
    RetryPending {
        attempts: u8,
    },
}

#[derive(Debug, Default)]
struct Slot {
    state: EditState,
    focus_epoch: u64,
    pending_commits: VecDeque<(String, Option<CaretEdit>)>,
    pending_caret_only: Option<CaretEdit>,
    latest_preedit: Option<String>,
    latest_edit_seq: u64,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct DrainedEdit {
    pub(super) commit: Option<String>,
    pub(super) preedit: String,
    pub(super) caret: Option<CaretEdit>,
    pub(super) edit_seq: u64,
}

thread_local! {
    static SLOTS: RefCell<HashMap<usize, Slot>> = RefCell::new(HashMap::new());
}

/// 入队一次组句更新；返回 `true` 表示需要立即调用 `RequestEditSession`，`false` 表示已合批至在途会话。
pub(super) fn enqueue_update(
    context_key: usize,
    focus_epoch: u64,
    edit_seq: u64,
    commit: Option<String>,
    preedit: String,
    caret: Option<CaretEdit>,
) -> bool {
    SLOTS.with(|slots| {
        let mut map = slots.borrow_mut();
        let slot = map.entry(context_key).or_default();
        if slot.focus_epoch != focus_epoch {
            slot.focus_epoch = focus_epoch;
            slot.pending_commits.clear();
            slot.pending_caret_only = None;
            slot.latest_preedit = None;
            slot.state = EditState::Idle;
        }
        if let Some(text) = commit {
            slot.pending_commits.push_back((text, caret));
        } else if caret.is_some() {
            slot.pending_caret_only = caret;
        }
        slot.latest_preedit = Some(preedit);
        slot.latest_edit_seq = edit_seq;
        match slot.state {
            EditState::Idle | EditState::RetryPending { .. } => {
                slot.state = EditState::Scheduled;
                true
            }
            EditState::Scheduled => false,
            EditState::Running | EditState::RunningDirty => {
                slot.state = EditState::RunningDirty;
                false
            }
        }
    })
}

/// 在 `RequestEditSession` 同步拒绝/报错时保留待上屏队列进入 `RetryPending`（最多重试 3 次）。
/// 返回 `true` 表示队列已保留等待重试，`false` 表示已超重试上限或槽位不存在并已清理。
pub(super) fn mark_retry_or_drop(context_key: usize) -> bool {
    SLOTS.with(|slots| {
        let mut map = slots.borrow_mut();
        let Some(slot) = map.get_mut(&context_key) else {
            return false;
        };
        let next_attempts = match slot.state {
            EditState::RetryPending { attempts } => attempts.saturating_add(1),
            _ => 1,
        };
        let has_work = !slot.pending_commits.is_empty()
            || slot.latest_preedit.is_some()
            || slot.pending_caret_only.is_some();
        if has_work && next_attempts <= MAX_RETRY_ATTEMPTS {
            slot.state = EditState::RetryPending {
                attempts: next_attempts,
            };
            true
        } else {
            map.remove(&context_key);
            false
        }
    })
}

/// 若 `context_key` 处于 `RetryPending` 且属于 `focus_epoch`，切至 `Scheduled` 并返回待重试 `edit_seq`。
pub(super) fn take_retry(context_key: usize, focus_epoch: u64) -> Option<u64> {
    SLOTS.with(|slots| {
        let mut map = slots.borrow_mut();
        let slot = map.get_mut(&context_key)?;
        if slot.focus_epoch != focus_epoch {
            return None;
        }
        match slot.state {
            EditState::RetryPending { .. } => {
                slot.state = EditState::Scheduled;
                Some(slot.latest_edit_seq)
            }
            _ => None,
        }
    })
}

/// 查询当前上下文槽位状态（供单测与诊断使用）。
#[cfg(test)]
pub(super) fn slot_state(context_key: usize) -> EditState {
    SLOTS.with(|slots| {
        slots
            .borrow()
            .get(&context_key)
            .map_or(EditState::Idle, |slot| slot.state)
    })
}

/// 失焦直提时清空同上下文尚未执行的纯预编辑合批项，防止迟到 preedit 覆盖失焦提交。
pub(super) fn clear_pending_preedit(context_key: usize) {
    SLOTS.with(|slots| {
        if let Some(slot) = slots.borrow_mut().get_mut(&context_key) {
            slot.latest_preedit = None;
        }
    });
}

/// 在 `DoEditSession` 开始时一次性排空全部合并提交与最新目标 preedit。
pub(super) fn drain_for_execution(context_key: usize) -> Option<DrainedEdit> {
    SLOTS.with(|slots| {
        let mut map = slots.borrow_mut();
        let slot = map.get_mut(&context_key)?;
        slot.state = EditState::Running;
        let mut merged_commit = String::new();
        let mut caret = None;
        while let Some((text, c)) = slot.pending_commits.pop_front() {
            merged_commit.push_str(&text);
            if c.is_some() {
                caret = c;
            }
        }
        if caret.is_none() {
            caret = slot.pending_caret_only.take();
        }
        let preedit = slot.latest_preedit.take()?;
        let edit_seq = slot.latest_edit_seq;
        Some(DrainedEdit {
            commit: (!merged_commit.is_empty()).then_some(merged_commit),
            preedit,
            caret,
            edit_seq,
        })
    })
}

/// 结束当前在途会话；若回调执行期间又积压了新更新（`RunningDirty` 或仍有待发队列），
/// 转移至 `Scheduled` 并返回 `true` 提示调用方补发 1 次托管会话（`coalesced: true`）。
pub(super) fn finish_in_flight(context_key: usize) -> bool {
    SLOTS.with(|slots| {
        let mut map = slots.borrow_mut();
        let Some(slot) = map.get_mut(&context_key) else {
            return false;
        };
        let has_more = slot.state == EditState::RunningDirty
            || slot.latest_preedit.is_some()
            || !slot.pending_commits.is_empty();
        if has_more {
            slot.state = EditState::Scheduled;
            true
        } else {
            map.remove(&context_key);
            false
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coalesces_burst_preedits_into_single_edit_session_and_keeps_fifo_commits() {
        let ctx = 0x1001_usize;
        // 4 次连击 j -> ji -> jin -> jing 仅触发 1 次 RequestEditSession
        assert!(enqueue_update(ctx, 1, 1, None, "j".into(), None));
        assert!(!enqueue_update(ctx, 1, 2, None, "ji".into(), None));
        assert!(!enqueue_update(ctx, 1, 3, None, "jin".into(), None));
        assert!(!enqueue_update(ctx, 1, 4, None, "jing".into(), None));
        assert_eq!(slot_state(ctx), EditState::Scheduled);
        let drained = drain_for_execution(ctx).unwrap();
        assert_eq!(drained.preedit, "jing");
        assert_eq!(drained.edit_seq, 4);
        assert!(drained.commit.is_none());
        assert!(!finish_in_flight(ctx));
        assert_eq!(slot_state(ctx), EditState::Idle);

        // 连续提交严格按 FIFO 顺序合并，不丢失
        assert!(enqueue_update(
            ctx,
            1,
            5,
            Some("京".into()),
            "".into(),
            None
        ));
        assert!(!enqueue_update(
            ctx,
            1,
            6,
            Some("东".into()),
            "sh".into(),
            None
        ));
        let drained = drain_for_execution(ctx).unwrap();
        assert_eq!(drained.commit.as_deref(), Some("京东"));
        assert_eq!(drained.preedit, "sh");
        assert!(!finish_in_flight(ctx));
    }

    #[test]
    fn wbu1_dirty_followup_stays_managed_and_never_deadlocks() {
        let ctx = 0x2002_usize;
        // 模拟 y -> yi -> (DoEditSession 执行期间) -> yix -> yixia -> (finish -> 接力补发)
        assert!(enqueue_update(ctx, 1, 1, None, "y".into(), None));
        assert!(!enqueue_update(ctx, 1, 2, None, "yi".into(), None));
        let first = drain_for_execution(ctx).unwrap();
        assert_eq!(first.preedit, "yi");
        assert_eq!(slot_state(ctx), EditState::Running);

        // 执行期间连击到达，状态进入 RunningDirty
        assert!(!enqueue_update(ctx, 1, 3, None, "yix".into(), None));
        assert_eq!(slot_state(ctx), EditState::RunningDirty);
        assert!(!enqueue_update(ctx, 1, 4, None, "yixia".into(), None));

        // 首次回调结束必须返回 true 并转回 Scheduled（由调用方以 coalesced: true 接力）
        assert!(finish_in_flight(ctx));
        assert_eq!(slot_state(ctx), EditState::Scheduled);

        // 补发会话排空并正常归零至 Idle，绝不死锁
        let second = drain_for_execution(ctx).unwrap();
        assert_eq!(second.preedit, "yixia");
        assert_eq!(second.edit_seq, 4);
        assert!(!finish_in_flight(ctx));
        assert_eq!(slot_state(ctx), EditState::Idle);
    }

    #[test]
    fn wbu1_request_error_preserves_pending_commits_for_retry() {
        let ctx = 0x3003_usize;
        assert!(enqueue_update(
            ctx,
            7,
            10,
            Some("一下".into()),
            "j".into(),
            None
        ));
        // 模拟连续 3 次 RequestEditSession 同步失败（如 TS_E_SYNCHRONOUS / 锁冲突）
        assert!(mark_retry_or_drop(ctx));
        assert_eq!(slot_state(ctx), EditState::RetryPending { attempts: 1 });
        assert!(mark_retry_or_drop(ctx));
        assert_eq!(slot_state(ctx), EditState::RetryPending { attempts: 2 });
        assert!(mark_retry_or_drop(ctx));
        assert_eq!(slot_state(ctx), EditState::RetryPending { attempts: 3 });

        // 重试前新键 arrival 仍保留之前待上屏的「一下」并立即触发补发
        assert!(enqueue_update(ctx, 7, 11, None, "ji".into(), None));
        let drained = drain_for_execution(ctx).unwrap();
        assert_eq!(drained.commit.as_deref(), Some("一下"));
        assert_eq!(drained.preedit, "ji");
        assert!(!finish_in_flight(ctx));
        assert_eq!(slot_state(ctx), EditState::Idle);

        // 超过重试上限后安全回收，不泄漏槽位
        assert!(enqueue_update(ctx, 7, 12, None, "a".into(), None));
        assert!(mark_retry_or_drop(ctx));
        assert!(mark_retry_or_drop(ctx));
        assert!(mark_retry_or_drop(ctx));
        assert!(!mark_retry_or_drop(ctx));
        assert_eq!(slot_state(ctx), EditState::Idle);
    }
}
