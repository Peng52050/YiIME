//! `YiShmTransport v3` 无锁 SPSC 击键日志环与快照元数据原语（`WBP.7`）。
//!
//! 为 TSF / Hook 客户端与 Server Plane A（`KeystrokeActor`）提供零阻塞、严格单调幂等
//! `key_seq` 传输契约，杜绝命名管道 `80ms` 超时重发导致的 `zzh`/`cchi` 双写与丢键。

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

/// 日志环容量（2 的幂，256 × 64B = 16 KB）。
pub const KEY_JOURNAL_CAPACITY: usize = 256;
const RING_MASK: usize = KEY_JOURNAL_CAPACITY - 1;

/// 日志条目操作类型。
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JournalOp {
    KeyDown = 1,
    HostTerminated = 2,
    FocusCommit = 3,
    CaretSync = 4,
}

impl JournalOp {
    pub fn from_u8(v: u8) -> Option<Self> {
        match v {
            1 => Some(Self::KeyDown),
            2 => Some(Self::HostTerminated),
            3 => Some(Self::FocusCommit),
            4 => Some(Self::CaretSync),
            _ => None,
        }
    }
}

/// 64 字节对齐的单条击键日志，写入共享内存 SPSC 环无跨缓存行撕裂。
#[repr(C, align(64))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyJournalEntry {
    pub key_seq: u64,
    pub context_ptr: u64,
    pub doc_gen: u32,
    pub op_kind: u8,
    pub privacy: u8,
    pub vk: u16,
    pub scan: u16,
    pub modifiers: u16,
    pub character: u32,
    pub baked_utf16_len: u16,
    pub pad: u16,
    pub caret_rect: [i32; 4],
    pub timestamp_us: u64,
}

impl Default for KeyJournalEntry {
    fn default() -> Self {
        Self {
            key_seq: 0,
            context_ptr: 0,
            doc_gen: 0,
            op_kind: JournalOp::KeyDown as u8,
            privacy: 0,
            vk: 0,
            scan: 0,
            modifiers: 0,
            character: 0,
            baked_utf16_len: 0,
            pad: 0,
            caret_rect: [0; 4],
            timestamp_us: 0,
        }
    }
}

/// 下行三槽 `SeqLock` 帧总线头部元数据。
#[repr(C, align(64))]
#[derive(Debug, Default)]
pub struct FrameSnapshotMeta {
    pub seq: AtomicU64,
    pub applied_key_seq: AtomicU64,
    pub composing_until_seq: AtomicU64,
    pub latest_commit_seq: AtomicU64,
    pub syllable_jump_mask: AtomicU32,
    pub mode_flags: AtomicU32,
    pub eat_bitmap: [AtomicU64; 2],
}

/// 单生产者单消费者无锁击键日志环（内存/共享页通用核心）。
pub struct KeyJournalRing {
    head: AtomicU64,
    tail: AtomicU64,
    slots: Box<[KeyJournalEntry; KEY_JOURNAL_CAPACITY]>,
}

impl Default for KeyJournalRing {
    fn default() -> Self {
        Self::new()
    }
}

impl KeyJournalRing {
    pub fn new() -> Self {
        Self {
            head: AtomicU64::new(0),
            tail: AtomicU64::new(0),
            slots: Box::new([KeyJournalEntry::default(); KEY_JOURNAL_CAPACITY]),
        }
    }

    pub fn len(&self) -> usize {
        let head = self.head.load(Ordering::Acquire);
        let tail = self.tail.load(Ordering::Acquire);
        tail.saturating_sub(head) as usize
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// 生产者压入一条日志；环满返回 `false`（绝不覆盖未消费击键）。
    pub fn try_push(&mut self, entry: KeyJournalEntry) -> bool {
        let tail = self.tail.load(Ordering::Relaxed);
        let head = self.head.load(Ordering::Acquire);
        if tail.wrapping_sub(head) >= KEY_JOURNAL_CAPACITY as u64 {
            return false;
        }
        self.slots[(tail as usize) & RING_MASK] = entry;
        self.tail.store(tail.wrapping_add(1), Ordering::Release);
        true
    }

    /// 消费者弹出一条日志。
    pub fn try_pop(&self) -> Option<KeyJournalEntry> {
        let head = self.head.load(Ordering::Relaxed);
        let tail = self.tail.load(Ordering::Acquire);
        if head == tail {
            return None;
        }
        let entry = self.slots[(head as usize) & RING_MASK];
        self.head.store(head.wrapping_add(1), Ordering::Release);
        Some(entry)
    }
}

/// Plane A 幂等去重过滤器：保证同一 `key_seq` 最多执行一次，合法双字母（`zz`/`cc`）因 `key_seq` 不同正常放行。
#[derive(Debug, Default)]
pub struct KeySeqDeduper {
    last_applied_key_seq: u64,
}

impl KeySeqDeduper {
    pub fn last_applied(&self) -> u64 {
        self.last_applied_key_seq
    }

    pub fn accept(&mut self, key_seq: u64) -> bool {
        if key_seq == 0 || key_seq <= self.last_applied_key_seq {
            return false;
        }
        self.last_applied_key_seq = key_seq;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entry_is_64_byte_aligned_and_fifo_preserves_order() {
        assert_eq!(std::mem::align_of::<KeyJournalEntry>(), 64);
        assert_eq!(std::mem::size_of::<KeyJournalEntry>(), 64);
        let mut ring = KeyJournalRing::new();
        for seq in 1..=KEY_JOURNAL_CAPACITY as u64 {
            assert!(ring.try_push(KeyJournalEntry {
                key_seq: seq,
                character: 'z' as u32,
                ..Default::default()
            }));
        }
        // 环满拒绝覆盖
        assert!(!ring.try_push(KeyJournalEntry {
            key_seq: 999,
            ..Default::default()
        }));
        for expected in 1..=KEY_JOURNAL_CAPACITY as u64 {
            let e = ring.try_pop().unwrap();
            assert_eq!(e.key_seq, expected);
        }
        assert!(ring.is_empty());
    }

    #[test]
    fn deduper_blocks_duplicate_seq_but_allows_deliberate_double_letters() {
        let mut dedup = KeySeqDeduper::default();
        assert!(dedup.accept(1)); // first 'z'
        assert!(!dedup.accept(1)); // duplicate retry of same physical key
        assert!(dedup.accept(2)); // deliberate second 'z'
        assert!(!dedup.accept(0));
        assert_eq!(dedup.last_applied(), 2);
    }
}
