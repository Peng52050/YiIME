//! 64 字节只读可见状态共享快照（`revision` 原子比对，消除 TSF 前台定时 `SyncMode` 轮询）。
//!
//! 服务端在模式、语言、全半角、标点或日志开关变更时递增 `revision` 并写入原子槽位；
//! 前端（TSF DLL / 状态条）在按键与焦点事件入口仅需一次纳秒级原子读取比对即可判鲜。

use std::sync::atomic::{AtomicU64, Ordering};

/// 状态标志位掩码。
pub const FLAG_ENGLISH: u32 = 1 << 0;
pub const FLAG_FULL_WIDTH: u32 = 1 << 1;
pub const FLAG_TRADITIONAL: u32 = 1 << 2;
pub const FLAG_CHINESE_PUNCT: u32 = 1 << 3;
pub const FLAG_TSF_LOG: u32 = 1 << 4;
pub const FLAG_VIETNAMESE: u32 = 1 << 5;
pub const FLAG_CANTONESE: u32 = 1 << 6;

/// 扩展标志位掩码（`WBC.2` / `WBD.2`）。
pub const EXTRA_FLAG_UPDATE_AVAILABLE: u32 = 1 << 0;
pub const EXTRA_FLAG_CLICK_COMMIT_PENDING: u32 = 1 << 1;
pub const EXTRA_FLAG_HAS_RECENT_COMMITS: u32 = 1 << 2;

/// 紧凑可见状态帧（固定 64 字节对齐，便于跨进程共享内存零拷贝读写）。
#[repr(C, align(64))]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct VisibleStateSnapshot {
    /// 单调递增版本号；消费者仅在 `revision != last_seen` 时刷新本地状态。
    pub revision: u64,
    /// 状态位组合（见 `FLAG_*`）。
    pub flags: u32,
    /// 当前方案短标识 UTF-8 字节长度（0..=16）。
    pub badge_len: u8,
    /// 保留字节。
    pub reserved: [u8; 3],
    /// 当前方案/语言自定义短标（UTF-8，最多 16 字节）。
    pub badge: [u8; 16],
    /// 空缓冲 ASCII 吃键位图（0..64 与 64..128，供 TSF `OnTestKeyDown` 0ms 判吃键，对齐 `WAX.2`）。
    pub eat_bitmap_lo: u64,
    pub eat_bitmap_hi: u64,
    /// 仅当后台重排/云联想/鼠标点选产出新帧时原子递增（供 TSF/Hook 零盲轮询，`WBC.2`）。
    pub async_frame_seq: u32,
    /// 仅当 `InputSettings` / 快捷键变更时原子递增（`WBC.2`）。
    pub settings_seq: u32,
    /// 当前活跃组句字符数（0 = 空闲，`WBC.2`）。
    pub active_comp_len: u16,
    /// 服务端心跳 tick（单调回绕，`WBC.2`）。
    pub server_alive_tick: u16,
    /// 扩展标志位（见 `EXTRA_FLAG_*`，`WBC.2`）。
    pub extra_flags: u32,
}

const _: () = assert!(core::mem::size_of::<VisibleStateSnapshot>() == 64);

impl VisibleStateSnapshot {
    pub fn new(revision: u64, flags: u32, badge: &str) -> Self {
        let mut buf = [0u8; 16];
        let mut len = 0usize;
        for ch in badge.chars() {
            let mut tmp = [0u8; 4];
            let encoded = ch.encode_utf8(&mut tmp).as_bytes();
            if len + encoded.len() > buf.len() {
                break;
            }
            buf[len..len + encoded.len()].copy_from_slice(encoded);
            len += encoded.len();
        }
        Self {
            revision,
            flags,
            badge_len: len as u8,
            reserved: [0; 3],
            badge: buf,
            eat_bitmap_lo: 0,
            eat_bitmap_hi: 0,
            async_frame_seq: 0,
            settings_seq: 0,
            active_comp_len: 0,
            server_alive_tick: 0,
            extra_flags: 0,
        }
    }

    pub fn set_eat_bitmap(&mut self, lo: u64, hi: u64) {
        self.eat_bitmap_lo = lo;
        self.eat_bitmap_hi = hi;
    }

    #[inline]
    pub fn set_signal_bus(
        &mut self,
        async_frame_seq: u32,
        settings_seq: u32,
        active_comp_len: u16,
        server_alive_tick: u16,
        extra_flags: u32,
    ) {
        self.async_frame_seq = async_frame_seq;
        self.settings_seq = settings_seq;
        self.active_comp_len = active_comp_len;
        self.server_alive_tick = server_alive_tick;
        self.extra_flags = extra_flags;
    }

    #[inline]
    pub fn has_extra_flag(&self, mask: u32) -> bool {
        (self.extra_flags & mask) != 0
    }

    #[inline]
    pub fn eats_ascii(&self, c: char) -> bool {
        if !c.is_ascii() {
            return false;
        }
        let b = c as u32;
        if b < 64 {
            (self.eat_bitmap_lo & (1u64 << b)) != 0
        } else {
            (self.eat_bitmap_hi & (1u64 << (b - 64))) != 0
        }
    }

    pub fn badge_str(&self) -> &str {
        let len = usize::from(self.badge_len).min(self.badge.len());
        core::str::from_utf8(&self.badge[..len]).unwrap_or("")
    }

    #[inline]
    pub fn has_flag(&self, mask: u32) -> bool {
        (self.flags & mask) != 0
    }

    /// 供 TSF DLL / 状态条在按键与焦点入口执行一次纳秒级版本比对。
    #[inline]
    pub fn changed_since(&self, last_seen: u64) -> bool {
        self.revision != last_seen
    }

    /// 编码为 64 字节固定小端字节数组（无 `unsafe`，跨平台零对齐风险）。
    pub fn to_bytes(self) -> [u8; 64] {
        let mut out = [0u8; 64];
        out[0..8].copy_from_slice(&self.revision.to_le_bytes());
        out[8..12].copy_from_slice(&self.flags.to_le_bytes());
        out[12] = self.badge_len;
        out[13..16].copy_from_slice(&self.reserved);
        out[16..32].copy_from_slice(&self.badge);
        out[32..40].copy_from_slice(&self.eat_bitmap_lo.to_le_bytes());
        out[40..48].copy_from_slice(&self.eat_bitmap_hi.to_le_bytes());
        out[48..52].copy_from_slice(&self.async_frame_seq.to_le_bytes());
        out[52..56].copy_from_slice(&self.settings_seq.to_le_bytes());
        out[56..58].copy_from_slice(&self.active_comp_len.to_le_bytes());
        out[58..60].copy_from_slice(&self.server_alive_tick.to_le_bytes());
        out[60..64].copy_from_slice(&self.extra_flags.to_le_bytes());
        out
    }

    /// 从至少 64 字节切片解码快照并校验 `badge_len` 边界。
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < 64 {
            return None;
        }
        let revision = u64::from_le_bytes(bytes[0..8].try_into().ok()?);
        let flags = u32::from_le_bytes(bytes[8..12].try_into().ok()?);
        let badge_len = bytes[12];
        if usize::from(badge_len) > 16 {
            return None;
        }
        let mut badge = [0u8; 16];
        badge.copy_from_slice(&bytes[16..32]);
        let _ = core::str::from_utf8(&badge[..usize::from(badge_len)]).ok()?;
        let mut reserved = [0u8; 3];
        reserved.copy_from_slice(&bytes[13..16]);
        let eat_bitmap_lo = u64::from_le_bytes(bytes[32..40].try_into().ok()?);
        let eat_bitmap_hi = u64::from_le_bytes(bytes[40..48].try_into().ok()?);
        let async_frame_seq = u32::from_le_bytes(bytes[48..52].try_into().ok()?);
        let settings_seq = u32::from_le_bytes(bytes[52..56].try_into().ok()?);
        let active_comp_len = u16::from_le_bytes(bytes[56..58].try_into().ok()?);
        let server_alive_tick = u16::from_le_bytes(bytes[58..60].try_into().ok()?);
        let extra_flags = u32::from_le_bytes(bytes[60..64].try_into().ok()?);
        Some(Self {
            revision,
            flags,
            badge_len,
            reserved,
            badge,
            eat_bitmap_lo,
            eat_bitmap_hi,
            async_frame_seq,
            settings_seq,
            active_comp_len,
            server_alive_tick,
            extra_flags,
        })
    }
}

/// 构造按当前用户 SID + 会话 ID 隔离的共享内存页名：`Local\YiIMEVisibleState_<SID>_<Session>`。
pub fn visible_state_name(user_sid: &str) -> String {
    let clean: String = user_sid
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        .collect();
    let suffix = if clean.is_empty() { "default" } else { &clean };
    format!(r"Local\YiIMEVisibleState_{suffix}")
}

/// 生成按当前用户 SID 与 Windows 会话隔离的共享内存页名（杜绝中文用户名空串碰撞，`WAY.5`）。
pub fn visible_state_name_for_session(user_sid: &str, session_id: u32) -> String {
    format!("{}_{}", visible_state_name(user_sid), session_id)
}

/// V2 双态位图与家族策略扩展区总尺寸（前 64 B 兼容老读取端，64..96 为 `VisibleStateExtV2`）。
pub const VISIBLE_STATE_V2_SIZE: usize = 96;

/// V2 扩展帧（32 字节）：承载组句态 30 键位图（`composing_code_bitmap`）、
/// 当前输入家族（`ActiveInputFamily`）与标点顶字策略（`PunctCommitPolicy`）。
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct VisibleStateExtV2 {
    pub composing_bitmap_lo: u64,
    pub composing_bitmap_hi: u64,
    pub active_family: u8,
    pub punct_policy: u8,
}

impl VisibleStateExtV2 {
    #[inline]
    pub fn composing_allows(&self, c: char) -> bool {
        if !c.is_ascii() {
            return false;
        }
        let b = c as u32;
        if b < 64 {
            (self.composing_bitmap_lo & (1u64 << b)) != 0
        } else {
            (self.composing_bitmap_hi & (1u64 << (b - 64))) != 0
        }
    }

    pub fn to_bytes(self) -> [u8; 32] {
        let mut out = [0u8; 32];
        out[0..8].copy_from_slice(&self.composing_bitmap_lo.to_le_bytes());
        out[8..16].copy_from_slice(&self.composing_bitmap_hi.to_le_bytes());
        out[16] = self.active_family;
        out[17] = self.punct_policy;
        out
    }

    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < 32 {
            return None;
        }
        let composing_bitmap_lo = u64::from_le_bytes(bytes[0..8].try_into().ok()?);
        let composing_bitmap_hi = u64::from_le_bytes(bytes[8..16].try_into().ok()?);
        Some(Self {
            composing_bitmap_lo,
            composing_bitmap_hi,
            active_family: bytes[16],
            punct_policy: bytes[17],
        })
    }
}

/// 进程内无锁版本计数器（服务端与单测共用）。
#[derive(Debug, Default)]
pub struct VisibleStateClock {
    revision: AtomicU64,
}

impl VisibleStateClock {
    #[inline]
    pub fn current(&self) -> u64 {
        self.revision.load(Ordering::Acquire)
    }

    #[inline]
    pub fn bump(&self) -> u64 {
        self.revision.fetch_add(1, Ordering::AcqRel) + 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_is_64_bytes_and_preserves_utf8_badge_boundary() {
        let snap = VisibleStateSnapshot::new(7, FLAG_TRADITIONAL | FLAG_FULL_WIDTH, "⚡逸码输入法");
        assert_eq!(core::mem::size_of::<VisibleStateSnapshot>(), 64);
        assert_eq!(snap.revision, 7);
        assert!(snap.has_flag(FLAG_TRADITIONAL));
        assert!(!snap.has_flag(FLAG_ENGLISH));
        assert!(snap.badge_str().starts_with("⚡逸码"));
        assert!(snap.badge_str().len() <= 16);

        let clock = VisibleStateClock::default();
        assert_eq!(clock.current(), 0);
        assert_eq!(clock.bump(), 1);
        assert_eq!(clock.bump(), 2);
        assert_eq!(clock.current(), 2);

        let raw = snap.to_bytes();
        let roundtrip = VisibleStateSnapshot::from_bytes(&raw).unwrap();
        assert_eq!(roundtrip, snap);
        assert!(roundtrip.changed_since(6));
        assert!(!roundtrip.changed_since(7));
        assert!(VisibleStateSnapshot::from_bytes(&raw[..16]).is_none());
        let mut bad = raw;
        bad[12] = 99;
        assert!(VisibleStateSnapshot::from_bytes(&bad).is_none());
        assert_eq!(
            visible_state_name("S-1-5-21-1000"),
            r"Local\YiIMEVisibleState_S-1-5-21-1000"
        );
    }

    #[test]
    fn wax2_visible_state_snapshot_roundtrips_eat_bitmap_in_64_bytes() {
        let mut snap = VisibleStateSnapshot::new(42, FLAG_CHINESE_PUNCT, "逸");
        snap.set_eat_bitmap(1u64 << (b';' as u32), 1u64 << ((b'a' as u32) - 64));
        assert!(snap.eats_ascii(';'));
        assert!(snap.eats_ascii('a'));
        assert!(!snap.eats_ascii('?'));
        let decoded = VisibleStateSnapshot::from_bytes(&snap.to_bytes()).unwrap();
        assert_eq!(decoded, snap);
        assert_eq!(core::mem::size_of::<VisibleStateSnapshot>(), 64);
    }

    #[test]
    fn wbc2_signal_bus_roundtrips_within_64_bytes() {
        let mut snap = VisibleStateSnapshot::new(10, FLAG_ENGLISH, "拼");
        snap.set_signal_bus(
            77,
            13,
            6,
            4096,
            EXTRA_FLAG_UPDATE_AVAILABLE | EXTRA_FLAG_CLICK_COMMIT_PENDING,
        );
        let decoded = VisibleStateSnapshot::from_bytes(&snap.to_bytes()).unwrap();
        assert_eq!(decoded.async_frame_seq, 77);
        assert_eq!(decoded.settings_seq, 13);
        assert_eq!(decoded.active_comp_len, 6);
        assert_eq!(decoded.server_alive_tick, 4096);
        assert!(decoded.has_extra_flag(EXTRA_FLAG_UPDATE_AVAILABLE));
        assert!(decoded.has_extra_flag(EXTRA_FLAG_CLICK_COMMIT_PENDING));
        assert_eq!(core::mem::size_of::<VisibleStateSnapshot>(), 64);
    }

    #[test]
    fn wbt4_ext_v2_roundtrips_composing_bitmap_in_32_bytes() {
        let ext = VisibleStateExtV2 {
            composing_bitmap_lo: (1u64 << (b';' as u32)) | (1u64 << (b'/' as u32)),
            composing_bitmap_hi: 1u64 << (b'a' as u32 - 64),
            active_family: 3,
            punct_policy: 0,
        };
        let bytes = ext.to_bytes();
        let decoded = VisibleStateExtV2::from_bytes(&bytes).unwrap();
        assert_eq!(decoded, ext);
        assert!(decoded.composing_allows(';'));
        assert!(decoded.composing_allows('/'));
        assert!(decoded.composing_allows('a'));
        assert!(!decoded.composing_allows(','));
        assert!(VisibleStateExtV2::from_bytes(&bytes[..16]).is_none());
        assert_eq!(VISIBLE_STATE_V2_SIZE, 96);
    }
}
