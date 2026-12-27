//! TSF 行内预编辑真实落盘账本（`WBI.1` / `WBK.2`）：
//! 仅在异步 `DoEditSession` 真正成功调用 `ITfRange::SetText` 写入宿主文档后更新 `flushed_inline_text`；
//! 非行内模式（「只在候选窗口」/「盲打」）恒为空串。
//! 遇宿主瞬态 `OnCompositionTerminated` 时，通过 `ReconcileTerminatedV2` 与服务端幂等对账，
//! 严禁在连续可打印键入（如 `jian` / `ying`）时因非空 `flushed` 误清空服务端缓冲。

use std::collections::VecDeque;

const MAX_SEEN_COMMIT_IDS: usize = 32;

/// 记录宿主文档中当前已被 TSF 实际写入的行内组句文本。
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct DocPreeditLedger {
    flushed_inline_text: String,
    seen_commit_ids: VecDeque<u128>,
}

impl DocPreeditLedger {
    pub(crate) fn flushed(&self) -> &str {
        &self.flushed_inline_text
    }

    pub(crate) fn flushed_utf16_len(&self) -> u32 {
        self.flushed_inline_text.encode_utf16().count() as u32
    }

    pub(crate) fn set_flushed(&mut self, text: &str) {
        self.flushed_inline_text.clear();
        self.flushed_inline_text.push_str(text);
    }

    pub(crate) fn clear(&mut self) {
        self.flushed_inline_text.clear();
    }

    /// 幂等去重：首次见到 `commit_id` 返回 `true` 并记入有界环形表；重复出现返回 `false`。
    pub(crate) fn mark_commit_id_seen(&mut self, commit_id: u128) -> bool {
        if commit_id == 0 {
            return true;
        }
        if self.seen_commit_ids.contains(&commit_id) {
            return false;
        }
        if self.seen_commit_ids.len() >= MAX_SEEN_COMMIT_IDS {
            self.seen_commit_ids.pop_front();
        }
        self.seen_commit_ids.push_back(commit_id);
        true
    }
}

/// 当宿主回调 `OnCompositionTerminated` 后，决定下一键是否应当保留 Server 端现有缓冲直接拼合（`WBK.2` / `M-01`）。
/// - 只要新键为常规可打印续接键（如高速输入 `jian` / `ying`），一律保留服务端缓冲并走 `ReconcileTerminatedV2`
///   对账，不再因宿主曾落盘非空行内文本就误调 `client.commit()` 把 `ji` / `y` 提前拆词上屏。
/// - 非续接功能键/命令键仍返回 `false`，交由对账收口路径处理。
pub(crate) fn should_keep_server_buffer(
    _flushed_inline: &str,
    is_printable_continue: bool,
) -> bool {
    is_printable_continue
}

/// 计算 Server 残留缓冲相对于宿主已落盘行内文本的未落盘后缀。
pub(crate) fn unflushed_suffix(server_left: &str, flushed_inline: &str) -> Option<String> {
    if server_left.is_empty() {
        return None;
    }
    let server_count = server_left.chars().count();
    let flushed_count = flushed_inline.chars().count();
    if server_count <= flushed_count {
        return None;
    }
    let suffix: String = server_left.chars().skip(flushed_count).collect();
    (!suffix.is_empty()).then_some(suffix)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fast_jian_ying_always_keep_server_buffer_on_printable_continue() {
        // 首键尚未落盘：保留缓冲
        assert!(should_keep_server_buffer("", true));
        // 即使宿主瞬态终止时已有非空行内文本（`ji` / `y`），续接可打印键仍须保留服务端缓冲走对账
        assert!(should_keep_server_buffer("y", true));
        assert!(should_keep_server_buffer("ji", true));
        // 功能键/命令键不保留
        assert!(!should_keep_server_buffer("", false));
        assert!(!should_keep_server_buffer("ji", false));
    }

    #[test]
    fn unflushed_suffix_handles_window_only_and_partial_flush() {
        assert_eq!(unflushed_suffix("yi", ""), Some("yi".to_owned()));
        assert_eq!(unflushed_suffix("jia", "j"), Some("ia".to_owned()));
        assert_eq!(unflushed_suffix("j", "j"), None);
        assert_eq!(unflushed_suffix("", "j"), None);
    }

    #[test]
    fn commit_id_dedup_prevents_duplicate_commits_and_bounds_memory() {
        let mut ledger = DocPreeditLedger::default();
        assert!(ledger.mark_commit_id_seen(101));
        assert!(!ledger.mark_commit_id_seen(101));
        assert!(ledger.mark_commit_id_seen(0));
        for id in 200..240u128 {
            assert!(ledger.mark_commit_id_seen(id));
        }
        assert!(!ledger.mark_commit_id_seen(239));
        // Evicted oldest entries remain bounded by MAX_SEEN_COMMIT_IDS
        assert!(ledger.seen_commit_ids.len() <= MAX_SEEN_COMMIT_IDS);
    }
}
