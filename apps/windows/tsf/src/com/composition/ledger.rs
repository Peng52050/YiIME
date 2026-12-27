//! TSF 行内预编辑真实落盘账本（`WBI.1` / `WBK.2`）：
//! 仅在异步 `DoEditSession` 真正成功调用 `ITfRange::SetText` 写入宿主文档后更新 `flushed_inline_text`；
//! 非行内模式（「只在候选窗口」/「盲打」）恒为空串。
//! 遇宿主瞬态 `OnCompositionTerminated` 时，通过 `ReconcileTerminatedV2` 与服务端幂等对账，
//! 严禁在连续可打印键入（如 `jian` / `ying`）时因非空 `flushed` 误清空服务端缓冲。

use std::collections::VecDeque;

const MAX_SEEN_COMMIT_IDS: usize = 32;

/// 宿主强行终止组句时冻结的残余前缀快照（`WBP.3`：禁止清空前丢弃对账依据）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BakedPrefix {
    pub(crate) text: String,
    pub(crate) utf16_len: u32,
    pub(crate) at_key_seq: u64,
}

/// 记录宿主文档中当前已被 TSF 实际写入的行内组句文本。
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct DocPreeditLedger {
    flushed_inline_text: String,
    baked_orphan: Option<BakedPrefix>,
    latest_preedit_seq: u64,
    seen_commit_ids: VecDeque<u128>,
}

impl DocPreeditLedger {
    pub(crate) fn flushed(&self) -> &str {
        &self.flushed_inline_text
    }

    #[allow(dead_code)]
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

    /// 宿主终止时先冻结已落盘前缀至 `baked_orphan`，再清空活动行内串。
    pub(crate) fn freeze_orphan(&mut self, at_key_seq: u64) -> Option<BakedPrefix> {
        if self.flushed_inline_text.is_empty() {
            return None;
        }
        let text = std::mem::take(&mut self.flushed_inline_text);
        let utf16_len = text.encode_utf16().count() as u32;
        let baked = BakedPrefix {
            text,
            utf16_len,
            at_key_seq,
        };
        self.baked_orphan = Some(baked.clone());
        Some(baked)
    }

    pub(crate) fn baked_orphan(&self) -> Option<&BakedPrefix> {
        self.baked_orphan.as_ref()
    }

    pub(crate) fn take_baked_orphan(&mut self) -> Option<BakedPrefix> {
        self.baked_orphan.take()
    }

    /// 同一代次内仅允许较新的纯预编辑帧覆盖画面，防止第 7 帧先完成后被迟到的第 2 帧倒退覆盖。
    pub(crate) fn accept_preedit_seq(&mut self, seq: u64) -> bool {
        if seq == 0 {
            return true;
        }
        if seq < self.latest_preedit_seq {
            return false;
        }
        self.latest_preedit_seq = seq;
        true
    }

    pub(crate) fn reset_preedit_seq(&mut self) {
        self.latest_preedit_seq = 0;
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
/// `WBP.3`：严格按真实前缀（含分音符与非 BMP 代理对）校验，严禁仅按字符个数盲目截取。
pub(crate) fn unflushed_suffix(server_left: &str, flushed_inline: &str) -> Option<String> {
    if server_left.is_empty() {
        return None;
    }
    if flushed_inline.is_empty() {
        return Some(server_left.to_owned());
    }
    let suffix = server_left.strip_prefix(flushed_inline)?;
    (!suffix.is_empty()).then(|| suffix.to_owned())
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
        // WBP.3: 前缀不一致禁止盲按字符数截断
        assert_eq!(unflushed_suffix("zh", "x"), None);
        // 非 BMP 字符精确前缀匹配
        assert_eq!(unflushed_suffix("𠀀a", "𠀀"), Some("a".to_owned()));
    }

    #[test]
    fn orphan_freeze_and_out_of_order_preedit_seq_gate() {
        let mut ledger = DocPreeditLedger::default();
        ledger.set_flushed("zh");
        let orphan = ledger.freeze_orphan(102).unwrap();
        assert_eq!(orphan.text, "zh");
        assert_eq!(orphan.utf16_len, 2);
        assert_eq!(orphan.at_key_seq, 102);
        assert_eq!(ledger.flushed(), "");
        assert_eq!(ledger.baked_orphan().unwrap().text, "zh");
        assert!(ledger.take_baked_orphan().is_some());
        assert!(ledger.take_baked_orphan().is_none());

        // 同代次乱序：先收到第 7 帧，再收到迟到的第 2 帧必须丢弃
        assert!(ledger.accept_preedit_seq(7));
        assert!(!ledger.accept_preedit_seq(2));
        assert!(ledger.accept_preedit_seq(7));
        assert!(ledger.accept_preedit_seq(8));
        ledger.reset_preedit_seq();
        assert!(ledger.accept_preedit_seq(1));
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
