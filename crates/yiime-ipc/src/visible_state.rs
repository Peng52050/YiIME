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
    /// 预留扩展槽（凑满 64 字节）。
    pub _pad: [u8; 32],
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
            _pad: [0; 32],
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
        out[32..64].copy_from_slice(&self._pad);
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
        let mut _pad = [0u8; 32];
        _pad.copy_from_slice(&bytes[32..64]);
        Some(Self {
            revision,
            flags,
            badge_len,
            reserved,
            badge,
            _pad,
        })
    }
}

/// 构造按当前用户 SID 隔离的共享内存页名：`Local\YimaVisibleState_<UserSID>`。
pub fn visible_state_name(user_sid: &str) -> String {
    let clean: String = user_sid
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        .collect();
    format!(r"Local\YiIMEVisibleState_{clean}")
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
}
