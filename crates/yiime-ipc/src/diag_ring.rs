//! 仅内存脱敏环形诊断事件记录（`WBS.6`）。
//!
//! 严禁记录正文、真实指针、可复用令牌与密码框内容；仅保留临时文档编号、
//! 相对微秒时间戳、操作号、阶段、字符长度与原因码，用于定位高速键入卡顿与丢键。

use std::sync::atomic::{AtomicU64, Ordering};

pub const DIAG_RING_CAPACITY: usize = 256;
const DIAG_MASK: usize = DIAG_RING_CAPACITY - 1;

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagStage {
    KeyEnter = 1,
    Queued = 2,
    EngineDone = 3,
    ReplyRecv = 4,
    EditRequested = 5,
    EditBegin = 6,
    EditCommitted = 7,
    HostTerminated = 8,
    FocusGrace = 9,
    ShmFallback = 10,
}

#[repr(u16)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagReason {
    Ok = 0,
    Timeout = 1,
    PipeError = 2,
    Disconnected = 3,
    GraceCancelled = 4,
    GraceExpired = 5,
    OrphanAbsorbed = 6,
    Coalesced = 7,
    ShmFastPath = 8,
    ReplaySent = 9,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DiagEvent {
    pub rel_us: u64,
    pub doc_tag: u32,
    pub op_seq: u64,
    pub stage: u8,
    pub reason: u16,
    pub len: u16,
}

pub struct DiagRing {
    write_idx: AtomicU64,
    slots: [std::sync::Mutex<DiagEvent>; DIAG_RING_CAPACITY],
}

impl Default for DiagRing {
    fn default() -> Self {
        Self::new()
    }
}

impl DiagRing {
    pub fn new() -> Self {
        Self {
            write_idx: AtomicU64::new(0),
            slots: std::array::from_fn(|_| std::sync::Mutex::new(DiagEvent::default())),
        }
    }

    /// 记录一条脱敏事件；`is_password == true` 时直接静音丢弃。
    // 参数就是一条脱敏事件的固定字段集（与 DiagEvent 一一对应），拆成结构体反而更啰嗦。
    #[allow(clippy::too_many_arguments)]
    pub fn record(
        &self,
        is_password: bool,
        rel_us: u64,
        doc_tag: u32,
        op_seq: u64,
        stage: DiagStage,
        reason: DiagReason,
        len: usize,
    ) {
        if is_password {
            return;
        }
        let idx = self.write_idx.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut slot) = self.slots[(idx as usize) & DIAG_MASK].lock() {
            *slot = DiagEvent {
                rel_us,
                doc_tag,
                op_seq,
                stage: stage as u8,
                reason: reason as u16,
                len: len.min(u16::MAX as usize) as u16,
            };
        }
    }

    /// 按时间正序导出最近 `limit` 条脱敏事件（不含任何文本/指针/令牌）。
    pub fn snapshot(&self, limit: usize) -> Vec<DiagEvent> {
        let end = self.write_idx.load(Ordering::Acquire);
        let count = (end as usize).min(DIAG_RING_CAPACITY).min(limit);
        let start = end.saturating_sub(count as u64);
        let mut out = Vec::with_capacity(count);
        for i in start..end {
            if let Ok(slot) = self.slots[(i as usize) & DIAG_MASK].lock() {
                out.push(*slot);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_mode_is_silently_dropped_and_ring_is_bounded() {
        let ring = DiagRing::new();
        ring.record(true, 10, 1, 99, DiagStage::KeyEnter, DiagReason::Ok, 1);
        assert!(ring.snapshot(16).is_empty());

        for seq in 1..=(DIAG_RING_CAPACITY as u64 + 20) {
            ring.record(
                false,
                seq * 100,
                7,
                seq,
                DiagStage::KeyEnter,
                DiagReason::ShmFastPath,
                1,
            );
        }
        let all = ring.snapshot(DIAG_RING_CAPACITY + 100);
        assert_eq!(all.len(), DIAG_RING_CAPACITY);
        assert_eq!(all.first().unwrap().op_seq, 21);
        assert_eq!(all.last().unwrap().op_seq, DIAG_RING_CAPACITY as u64 + 20);
    }
}
