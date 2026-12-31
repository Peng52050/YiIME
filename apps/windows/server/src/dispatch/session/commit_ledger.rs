//! 上屏账本与 `commit_id: u128` 幂等确认（`WBD.2` / `WBK.1` / `WBK.2`）。

#[cfg(test)]
use yiime_platform::protocol::SessionId;

use crate::dispatch::Router;

impl Router {
    /// 记录一次最终上屏至 32 槽环形账本，返回单调递增 `commit_seq`（`WBD.2`）。
    pub(in crate::dispatch) fn record_commit_journal(&mut self, text: &str) -> u64 {
        if self.is_private() || text.is_empty() {
            return self.commit_seq;
        }
        self.commit_seq = self.commit_seq.wrapping_add(1).max(1);
        if self.commit_journal.len() >= 32 {
            self.commit_journal.pop_front();
        }
        self.commit_journal
            .push_back((self.commit_seq, text.to_owned()));
        self.commit_seq
    }

    pub(in crate::dispatch) fn ack_commit_seq(&mut self, acked: u64) {
        while self
            .commit_journal
            .front()
            .is_some_and(|(seq, _)| *seq <= acked)
        {
            self.commit_journal.pop_front();
        }
    }

    /// 构造全局单调唯一的 `commit_id: u128`（`WBK.1` / `WBK.2`）。
    #[cfg(test)]
    pub(in crate::dispatch) fn record_commit_id(&self, session: SessionId, seq: u64) -> u128 {
        ((session.0 as u128) << 64) | (seq as u128)
    }

    /// 基于 `commit_id` 幂等确认：首次确认返回 `true`，重复确认返回 `false`（`WBK.2`）。
    /// 先判重再推进 `acked_seq`，避免重复 `commit_id` 携更高序号误删其他待确认记录。
    pub(in crate::dispatch) fn ack_commit_id(&mut self, commit_id: u128, acked_seq: u64) -> bool {
        if commit_id != 0 && self.acked_commit_ids.contains(&commit_id) {
            return false;
        }
        if acked_seq > 0 {
            self.ack_commit_seq(acked_seq);
        }
        if commit_id != 0 {
            if self.acked_commit_ids.len() >= 64 {
                self.acked_commit_ids.pop_front();
            }
            self.acked_commit_ids.push_back(commit_id);
        }
        true
    }
}
