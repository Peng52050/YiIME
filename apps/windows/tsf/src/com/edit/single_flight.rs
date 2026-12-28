//! 单飞合并编辑会话（`WBS.3` / `SingleFlightEditor`）：
//! 同一 `ITfContext` 任意时刻最多保持 1 个在途异步 `RequestEditSession`。
//! 高速连击期间的连续预编辑更新在内存原地覆盖合并为最新目标串，提交操作严格 FIFO 不丢失。

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};

use yiime_ipc::protocol::CaretEdit;

#[derive(Debug, Default)]
struct Slot {
    in_flight: bool,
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
            slot.in_flight = false;
        }
        if let Some(text) = commit {
            slot.pending_commits.push_back((text, caret));
        } else if caret.is_some() {
            slot.pending_caret_only = caret;
        }
        slot.latest_preedit = Some(preedit);
        slot.latest_edit_seq = edit_seq;
        if slot.in_flight {
            false
        } else {
            slot.in_flight = true;
            true
        }
    })
}

/// 在 `RequestEditSession` 同步拒绝/报错时释放槽位并取回未落盘数据。
pub(super) fn abort_in_flight(context_key: usize) {
    SLOTS.with(|slots| {
        if let Some(slot) = slots.borrow_mut().get_mut(&context_key) {
            slot.in_flight = false;
            slot.pending_commits.clear();
            slot.pending_caret_only = None;
            slot.latest_preedit = None;
        }
    });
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

/// 结束当前在途会话；若回调执行期间又积压了新更新，返回 `true` 提示补发 1 次会话。
pub(super) fn finish_in_flight(context_key: usize) -> bool {
    SLOTS.with(|slots| {
        let mut map = slots.borrow_mut();
        let Some(slot) = map.get_mut(&context_key) else {
            return false;
        };
        let has_more = slot.latest_preedit.is_some() || !slot.pending_commits.is_empty();
        slot.in_flight = has_more;
        if !has_more {
            map.remove(&context_key);
        }
        has_more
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
        let drained = drain_for_execution(ctx).unwrap();
        assert_eq!(drained.preedit, "jing");
        assert_eq!(drained.edit_seq, 4);
        assert!(drained.commit.is_none());
        assert!(!finish_in_flight(ctx));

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
}
