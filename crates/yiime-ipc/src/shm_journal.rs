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

    #[test]
    fn yibus_v4_shm_layout_roundtrips_key_context_and_raw_tail() {
        let mut layout = Box::new(YiBusShmLayout::zeroed());
        layout.header.magic = YIBUS_SHM_MAGIC;
        layout.header.version = YIBUS_SHM_VERSION;
        layout.context.write_caret(10, 20, 30, 60, 1);
        assert_eq!(layout.context.caret_rect(), [10, 20, 30, 60]);
        assert_eq!(layout.context.privacy.load(Ordering::Acquire), 1);

        let mut entry = YiBusKeyEntry {
            key_seq: 7,
            comp_id: 2,
            client_pid: 1234,
            context_id: 0xABCD,
            focus_epoch: 3,
            vk: b'G' as u16,
            character: 'g' as u32,
            raw_tail_len: 4,
            ..Default::default()
        };
        entry.raw_tail[..4].copy_from_slice(b"jing");
        assert!(layout.try_push_key(entry));
        let popped = layout.try_pop_key().unwrap();
        assert_eq!(popped.key_seq, 7);
        assert_eq!(&popped.raw_tail[..4], b"jing");
        assert!(layout.try_pop_key().is_none());

        assert!(layout.try_push_commit(YiBusCommitEntry {
            commit_id_lo: 42,
            comp_id: 2,
            key_seq: 7,
            text_len: 3,
            ..Default::default()
        }));
        let c = layout.try_pop_commit().unwrap();
        assert_eq!(c.commit_id_lo, 42);
    }
}

// ============================================================================
// YiBus v4 固定布局无堆指针跨进程共享内存总线（WBS.4）
// ============================================================================

pub const YIBUS_SHM_MAGIC: u32 = 0x5949_4234; // "YIB4"
pub const YIBUS_SHM_VERSION: u32 = 1;
pub const YIBUS_KEY_RING_CAP: usize = 64;
const YIBUS_KEY_MASK: usize = YIBUS_KEY_RING_CAP - 1;
pub const YIBUS_COMMIT_RING_CAP: usize = 32;
const YIBUS_COMMIT_MASK: usize = YIBUS_COMMIT_RING_CAP - 1;
pub const YIBUS_FRAME_PAYLOAD_CAP: usize = 16 * 1024;
pub const YIBUS_CONTEXT_TEXT_CAP: usize = 256;

fn sanitize_name_part(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

pub fn yibus_shm_name(sid: &str, session: u32) -> String {
    format!("Local\\YiIMEBusV4_{}_{}", sanitize_name_part(sid), session)
}

pub fn yibus_key_event_name(sid: &str, session: u32) -> String {
    format!(
        "Local\\YiIMEBusV4Key_{}_{}",
        sanitize_name_part(sid),
        session
    )
}

pub fn yibus_reply_event_name(sid: &str, session: u32) -> String {
    format!(
        "Local\\YiIMEBusV4Reply_{}_{}",
        sanitize_name_part(sid),
        session
    )
}

#[repr(C, align(64))]
#[derive(Default)]
pub struct YiBusServerHeader {
    pub magic: u32,
    pub version: u32,
    pub heartbeat_qpc: AtomicU64,
    pub server_boot_id: AtomicU64,
    pub applied_key_seq: AtomicU64,
    pub frame_seq: AtomicU64,
    pub key_head: AtomicU64,
    pub key_tail: AtomicU64,
    pub commit_head: AtomicU64,
    pub commit_tail: AtomicU64,
    pub mode_flags: AtomicU32,
    pub pad: u32,
}

#[repr(C, align(64))]
pub struct YiBusContextSlot {
    pub seq: AtomicU64,
    pub privacy: AtomicU32,
    pub caret_rect: [AtomicU32; 4],
    pub surrounding_len: AtomicU32,
    pub surrounding_utf8: [u8; YIBUS_CONTEXT_TEXT_CAP],
}

impl YiBusContextSlot {
    pub fn write_caret(&self, left: i32, top: i32, right: i32, bottom: i32, privacy: u32) {
        let odd = self.seq.load(Ordering::Relaxed) | 1;
        self.seq.store(odd, Ordering::Relaxed);
        std::sync::atomic::fence(Ordering::Release);
        self.privacy.store(privacy, Ordering::Relaxed);
        self.caret_rect[0].store(left as u32, Ordering::Relaxed);
        self.caret_rect[1].store(top as u32, Ordering::Relaxed);
        self.caret_rect[2].store(right as u32, Ordering::Relaxed);
        self.caret_rect[3].store(bottom as u32, Ordering::Relaxed);
        std::sync::atomic::fence(Ordering::Release);
        self.seq.store(odd.wrapping_add(1), Ordering::Relaxed);
    }

    pub fn caret_rect(&self) -> [i32; 4] {
        // 标准 seqlock 无锁读循环：配对 Acquire/Release 内存屏障，保证 4 个坐标来自同一次完整写入。
        for _ in 0..8 {
            let s1 = self.seq.load(Ordering::Acquire);
            if s1 & 1 != 0 {
                std::hint::spin_loop();
                continue;
            }
            let rect = [
                self.caret_rect[0].load(Ordering::Relaxed) as i32,
                self.caret_rect[1].load(Ordering::Relaxed) as i32,
                self.caret_rect[2].load(Ordering::Relaxed) as i32,
                self.caret_rect[3].load(Ordering::Relaxed) as i32,
            ];
            std::sync::atomic::fence(Ordering::Acquire);
            let s2 = self.seq.load(Ordering::Relaxed);
            if s1 == s2 {
                return rect;
            }
        }
        [0; 4]
    }
}

#[repr(C, align(64))]
#[derive(Debug, Clone, Copy)]
pub struct YiBusKeyEntry {
    pub key_seq: u64,
    pub comp_id: u64,
    pub client_pid: u32,
    pub focus_epoch: u32,
    pub context_id: u64,
    pub vk: u16,
    pub scan: u16,
    pub modifiers: u16,
    pub privacy: u8,
    pub raw_tail_len: u8,
    pub character: u32,
    pub op_kind: u8,
    pub repeat: u8,
    pub pad: u16,
    pub caret_rect: [i32; 4],
    pub raw_tail: [u8; 32],
    pub pad2: [u8; 32],
}

impl Default for YiBusKeyEntry {
    fn default() -> Self {
        Self {
            key_seq: 0,
            comp_id: 0,
            client_pid: 0,
            focus_epoch: 0,
            context_id: 0,
            vk: 0,
            scan: 0,
            modifiers: 0,
            privacy: 0,
            raw_tail_len: 0,
            character: 0,
            op_kind: JournalOp::KeyDown as u8,
            repeat: 0,
            pad: 0,
            caret_rect: [0; 4],
            raw_tail: [0; 32],
            pad2: [0; 32],
        }
    }
}

#[repr(C, align(64))]
#[derive(Debug, Clone, Copy)]
pub struct YiBusCommitEntry {
    pub commit_id_lo: u64,
    pub commit_id_hi: u64,
    pub comp_id: u64,
    pub key_seq: u64,
    pub absorb_utf16: u32,
    pub text_len: u32,
    pub text_utf8: [u8; 200],
    pub pad: [u8; 16],
}

impl Default for YiBusCommitEntry {
    fn default() -> Self {
        Self {
            commit_id_lo: 0,
            commit_id_hi: 0,
            comp_id: 0,
            key_seq: 0,
            absorb_utf16: 0,
            text_len: 0,
            text_utf8: [0; 200],
            pad: [0; 16],
        }
    }
}

#[repr(C, align(64))]
pub struct YiBusFrameSlot {
    pub seq: AtomicU64,
    pub applied_key_seq: AtomicU64,
    pub comp_id: AtomicU64,
    pub payload_len: AtomicU32,
    pub consumed: AtomicU32,
    pub payload: [u8; YIBUS_FRAME_PAYLOAD_CAP],
}

#[repr(C)]
pub struct YiBusShmLayout {
    pub header: YiBusServerHeader,
    pub context: YiBusContextSlot,
    pub keys: [std::cell::UnsafeCell<YiBusKeyEntry>; YIBUS_KEY_RING_CAP],
    pub commits: [std::cell::UnsafeCell<YiBusCommitEntry>; YIBUS_COMMIT_RING_CAP],
    pub frame: YiBusFrameSlot,
}

// SAFETY: `keys` and `commits` are SPSC ring slots synchronized via atomic Acquire/Release head/tail indices.
unsafe impl Sync for YiBusShmLayout {}

impl YiBusShmLayout {
    pub fn zeroed() -> Self {
        // SAFETY: All fields are plain integer/atomic/UnsafeCell arrays where all-zero bits are valid.
        unsafe { std::mem::zeroed() }
    }

    pub fn try_push_key(&self, entry: YiBusKeyEntry) -> bool {
        let tail = self.header.key_tail.load(Ordering::Relaxed);
        let head = self.header.key_head.load(Ordering::Acquire);
        if tail.wrapping_sub(head) >= YIBUS_KEY_RING_CAP as u64 {
            return false;
        }
        let slot = (tail as usize) & YIBUS_KEY_MASK;
        // SAFETY: SPSC 环形槽位在 tail 未发布前由单生产者独占写入，配合 UnsafeCell 与 Release 发布无 UB。
        unsafe {
            std::ptr::write_volatile(self.keys[slot].get(), entry);
        }
        self.header
            .key_tail
            .store(tail.wrapping_add(1), Ordering::Release);
        true
    }

    pub fn try_pop_key(&self) -> Option<YiBusKeyEntry> {
        let head = self.header.key_head.load(Ordering::Relaxed);
        let tail = self.header.key_tail.load(Ordering::Acquire);
        if head == tail {
            return None;
        }
        let slot = (head as usize) & YIBUS_KEY_MASK;
        // SAFETY: `head != tail` with Acquire ensures producer finished writing this slot.
        let entry = unsafe { std::ptr::read_volatile(self.keys[slot].get()) };
        self.header
            .key_head
            .store(head.wrapping_add(1), Ordering::Release);
        Some(entry)
    }

    pub fn try_push_commit(&self, entry: YiBusCommitEntry) -> bool {
        let tail = self.header.commit_tail.load(Ordering::Relaxed);
        let head = self.header.commit_head.load(Ordering::Acquire);
        if tail.wrapping_sub(head) >= YIBUS_COMMIT_RING_CAP as u64 {
            return false;
        }
        let slot = (tail as usize) & YIBUS_COMMIT_MASK;
        // SAFETY: SPSC 环形槽位在 tail 未发布前由单生产者独占写入，配合 UnsafeCell 与 Release 发布无 UB。
        unsafe {
            std::ptr::write_volatile(self.commits[slot].get(), entry);
        }
        self.header
            .commit_tail
            .store(tail.wrapping_add(1), Ordering::Release);
        true
    }

    pub fn try_pop_commit(&self) -> Option<YiBusCommitEntry> {
        let head = self.header.commit_head.load(Ordering::Relaxed);
        let tail = self.header.commit_tail.load(Ordering::Acquire);
        if head == tail {
            return None;
        }
        let slot = (head as usize) & YIBUS_COMMIT_MASK;
        // SAFETY: `head != tail` with Acquire ensures producer finished writing this slot.
        let entry = unsafe { std::ptr::read_volatile(self.commits[slot].get()) };
        self.header
            .commit_head
            .store(head.wrapping_add(1), Ordering::Release);
        Some(entry)
    }

    pub fn publish_heartbeat(&self, qpc: u64) {
        self.header.heartbeat_qpc.store(qpc, Ordering::Release);
    }

    pub fn heartbeat_qpc(&self) -> u64 {
        self.header.heartbeat_qpc.load(Ordering::Acquire)
    }
}

/// `YiBus v5` 64 字节对齐击键条目（`WBU.5`）：携带 `raw_len` + `raw_snapshot`（29 B），
/// 支持 State+Delta 瞬时自愈，无需额外管道回读全缓冲即可恢复 30 键级输入上下文。
#[repr(C, align(64))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct YiBusKeyEntryV5 {
    pub key_seq: u64,
    pub focus_epoch: u64,
    pub comp_id: u32,
    pub character: u32,
    pub vk: u16,
    pub modifiers: u16,
    pub flags: u16,
    pub raw_len: u8,
    pub op_kind: u8,
    pub raw_snapshot: [u8; 29],
    pub _pad: [u8; 3],
}

impl Default for YiBusKeyEntryV5 {
    fn default() -> Self {
        Self {
            key_seq: 0,
            focus_epoch: 0,
            comp_id: 0,
            character: 0,
            vk: 0,
            modifiers: 0,
            flags: 0,
            raw_len: 0,
            op_kind: JournalOp::KeyDown as u8,
            raw_snapshot: [0; 29],
            _pad: [0; 3],
        }
    }
}

impl YiBusKeyEntryV5 {
    /// 从 UTF-8/ASCII 原始键串写入尾部快照（最多 29 字节），超长自动保留最新尾部。
    pub fn set_raw_snapshot(&mut self, raw: &str) {
        let bytes = raw.as_bytes();
        let len = bytes.len().min(self.raw_snapshot.len());
        let start = bytes.len() - len;
        self.raw_snapshot.fill(0);
        self.raw_snapshot[..len].copy_from_slice(&bytes[start..]);
        self.raw_len = len as u8;
    }

    /// 读取当前快照切片。
    pub fn raw_snapshot_bytes(&self) -> &[u8] {
        let len = usize::from(self.raw_len).min(self.raw_snapshot.len());
        &self.raw_snapshot[..len]
    }
}

#[cfg(test)]
mod v5_tests {
    use super::*;

    #[test]
    fn yibus_key_entry_v5_is_64_bytes_and_roundtrips_snapshot() {
        assert_eq!(std::mem::align_of::<YiBusKeyEntryV5>(), 64);
        assert_eq!(std::mem::size_of::<YiBusKeyEntryV5>(), 64);
        let mut entry = YiBusKeyEntryV5 {
            key_seq: 42,
            focus_epoch: 3,
            comp_id: 9,
            character: 'a' as u32,
            vk: b'A' as u16,
            ..Default::default()
        };
        entry.set_raw_snapshot("yixia");
        assert_eq!(entry.raw_snapshot_bytes(), b"yixia");

        let long_input = "abcdefghijklmnopqrstuvwxyz012345";
        entry.set_raw_snapshot(long_input);
        assert_eq!(entry.raw_snapshot_bytes().len(), 29);
        assert_eq!(entry.raw_snapshot_bytes(), &long_input.as_bytes()[3..]);
    }

    #[test]
    fn triple_buffer_frame_bus_coalesces_to_latest_without_tearing() {
        let bus = TripleBufferFrameBus::new();
        assert!(bus.try_read_latest().is_none());

        // 连续发布 3 帧，消费者未及时消费时自动保留最新完整帧，绝不阻塞或撕裂。
        bus.publish(1, b"y");
        bus.publish(2, b"yi");
        bus.publish(3, b"yixia");
        let (seq, data) = bus.try_read_latest().expect("latest frame must exist");
        assert_eq!(seq, 3);
        assert_eq!(data, b"yixia");
        // 无新帧时返回 None
        assert!(bus.try_read_latest().is_none());

        // 再次发布并验证 seq 严格单调推进
        bus.publish(4, b"jianm");
        let (seq2, data2) = bus.try_read_latest().unwrap();
        assert_eq!(seq2, 4);
        assert_eq!(data2, b"jianm");
    }
}

/// 无锁三槽帧总线（`WBU.5` / `TripleBufferFrameBus`）：
/// 写端永远向空闲槽写入完整帧并原子发布最新槽位（保留 `seq` 与字节长度），
/// 读端仅在存在新 `seq` 时取走最新完整帧，杜绝快打期帧撕裂与管道背压。
#[derive(Debug)]
struct FrameSlot {
    seq: AtomicU64,
    len: AtomicU32,
    bytes: std::cell::UnsafeCell<[u8; YIBUS_FRAME_PAYLOAD_CAP]>,
}

// SAFETY: Single-producer / single-consumer protocol coordinated by `state` atomic index packing.
unsafe impl Sync for FrameSlot {}

#[repr(C, align(64))]
#[derive(Debug)]
pub struct TripleBufferFrameBus {
    /// bit 0..=1: ready slot index (0..=2); bit 8: has unread frame flag.
    ready: AtomicU32,
    writer_idx: std::sync::atomic::AtomicUsize,
    reader_idx: std::sync::atomic::AtomicUsize,
    writer_busy: std::sync::atomic::AtomicBool,
    reader_busy: std::sync::atomic::AtomicBool,
    last_read_seq: AtomicU64,
    slots: [Box<FrameSlot>; 3],
}

impl Default for TripleBufferFrameBus {
    fn default() -> Self {
        Self::new()
    }
}

struct BusyGuard<'a>(&'a std::sync::atomic::AtomicBool);
impl Drop for BusyGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

impl TripleBufferFrameBus {
    pub fn new() -> Self {
        let mk = || {
            Box::new(FrameSlot {
                seq: AtomicU64::new(0),
                len: AtomicU32::new(0),
                bytes: std::cell::UnsafeCell::new([0u8; YIBUS_FRAME_PAYLOAD_CAP]),
            })
        };
        Self {
            ready: AtomicU32::new(1), // slot 1 starts as ready (empty)
            writer_idx: std::sync::atomic::AtomicUsize::new(0),
            reader_idx: std::sync::atomic::AtomicUsize::new(2),
            writer_busy: std::sync::atomic::AtomicBool::new(false),
            reader_busy: std::sync::atomic::AtomicBool::new(false),
            last_read_seq: AtomicU64::new(0),
            slots: [mk(), mk(), mk()],
        }
    }

    /// 写端无阻塞发布最新一帧（超长安全截断至 `YIBUS_FRAME_PAYLOAD_CAP`）。
    /// 并发双写端通过 `writer_busy` 串行化防护，消除 `Sync` 共享引用数据竞争 UB。
    pub fn publish(&self, seq: u64, payload: &[u8]) {
        if self
            .writer_busy
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            return;
        }
        let _guard = BusyGuard(&self.writer_busy);
        let w = self.writer_idx.load(Ordering::Relaxed);
        let len = payload.len().min(YIBUS_FRAME_PAYLOAD_CAP);
        // SAFETY: `writer_busy` guarantees exclusive access to `writer_idx`, never equal to `ready` or `reader_idx`.
        unsafe {
            let dst = &mut *self.slots[w].bytes.get();
            dst[..len].copy_from_slice(&payload[..len]);
        }
        self.slots[w].len.store(len as u32, Ordering::Release);
        self.slots[w].seq.store(seq, Ordering::Release);
        let packed_new = (w as u32) | (1 << 8);
        let prev = self.ready.swap(packed_new, Ordering::AcqRel);
        self.writer_idx
            .store((prev & 0b11) as usize, Ordering::Relaxed);
    }

    /// 读端无阻塞读取最新未消费完整帧；无新帧或并发读占用时返回 `None`，避免竞争 UB。
    pub fn try_read_latest(&self) -> Option<(u64, Vec<u8>)> {
        let cur = self.ready.load(Ordering::Acquire);
        if (cur & (1 << 8)) == 0 {
            return None;
        }
        if self
            .reader_busy
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            return None;
        }
        let _guard = BusyGuard(&self.reader_busy);
        let r = self.reader_idx.load(Ordering::Relaxed);
        let prev = self.ready.swap(r as u32, Ordering::AcqRel);
        if (prev & (1 << 8)) == 0 {
            return None;
        }
        let new_r = (prev & 0b11) as usize;
        self.reader_idx.store(new_r, Ordering::Relaxed);
        let seq = self.slots[new_r].seq.load(Ordering::Acquire);
        if seq <= self.last_read_seq.load(Ordering::Relaxed) {
            return None;
        }
        self.last_read_seq.store(seq, Ordering::Release);
        let len =
            (self.slots[new_r].len.load(Ordering::Acquire) as usize).min(YIBUS_FRAME_PAYLOAD_CAP);
        // SAFETY: `reader_busy` guarantees exclusive read ownership of `reader_idx` until `_guard` drops.
        let mut out = vec![0u8; len];
        unsafe {
            let src = &*self.slots[new_r].bytes.get();
            out.copy_from_slice(&src[..len]);
        }
        Some((seq, out))
    }
}
