//! 64 字节跨进程只读可见状态共享内存写入端（对齐 `WAY.5`）：
//! 服务端通过 `Local\YiIMEVisibleState_<UserSid>_<SessionId>`（含 AppContainer/Low-IL 只读 SDDL
//! 与奇偶 Seqlock `revision`）发布模式标志、短标与空缓冲 ASCII 吃键位图 `EatBitmap`。

use std::sync::atomic::{AtomicU64, Ordering};

use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, INVALID_HANDLE_VALUE, LocalFree};
use windows::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows::Win32::System::Memory::{
    CreateFileMappingW, FILE_MAP_WRITE, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile, PAGE_READWRITE,
    UnmapViewOfFile,
};
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::core::{HSTRING, PCWSTR};
use yiime_platform::pipe::UserSid;
use yiime_platform::visible_state::{
    VISIBLE_STATE_V2_SIZE, VisibleStateClock, VisibleStateExtV2, VisibleStateSnapshot,
    visible_state_name_for_session,
};

const MAPPING_SIZE: usize = VISIBLE_STATE_V2_SIZE;

fn mapping_key() -> String {
    let mut session = 0u32;
    let _ = unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut session) };
    let sid = UserSid::current()
        .and_then(|u| u.to_sddl())
        .unwrap_or_else(|_| "default".to_owned());
    visible_state_name_for_session(&sid, session)
}

fn mapping_sddl() -> Option<String> {
    let user = UserSid::current().ok()?.to_sddl().ok()?;
    // FILE_MAP_READ = 0x4；授权本用户完全控制，授权 AppContainer / Restricted AC / Low-IL 只读。
    Some(format!(
        "O:{user}D:(A;;GA;;;{user})(A;;FR;;;AC)(A;;FR;;;S-1-15-2-2)S:(ML;;NW;;;LW)"
    ))
}

pub(crate) struct VisibleStateWriter {
    handle: HANDLE,
    view: MEMORY_MAPPED_VIEW_ADDRESS,
    clock: VisibleStateClock,
}

// SAFETY: Windows section handle and mapped 64-byte view are owned exclusively by Router.
unsafe impl Send for VisibleStateWriter {}

impl VisibleStateWriter {
    pub(crate) fn create() -> Option<Self> {
        Self::create_named(&mapping_key())
    }

    pub(crate) fn create_named(name: &str) -> Option<Self> {
        let wide = HSTRING::from(name);
        let mut sd = PSECURITY_DESCRIPTOR::default();
        let has_sd = mapping_sddl().is_some_and(|sddl| {
            let ws = HSTRING::from(sddl.as_str());
            unsafe {
                ConvertStringSecurityDescriptorToSecurityDescriptorW(
                    PCWSTR(ws.as_ptr()),
                    SDDL_REVISION_1,
                    &mut sd,
                    None,
                )
                .is_ok()
            }
        });
        let sa = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: sd.0,
            bInheritHandle: false.into(),
        };
        let handle = unsafe {
            let res = CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                has_sd.then_some(&sa),
                PAGE_READWRITE,
                0,
                MAPPING_SIZE as u32,
                &wide,
            );
            if has_sd && !sd.0.is_null() {
                let _ = LocalFree(Some(HLOCAL(sd.0)));
            }
            res.ok()?
        };
        let view = unsafe { MapViewOfFile(handle, FILE_MAP_WRITE, 0, 0, MAPPING_SIZE) };
        if view.Value.is_null() {
            let _ = unsafe { CloseHandle(handle) };
            return None;
        }
        Some(Self {
            handle,
            view,
            clock: VisibleStateClock::default(),
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn publish(
        &mut self,
        flags: u32,
        badge: &str,
        eat_lo: u64,
        eat_hi: u64,
        composing_lo: u64,
        composing_hi: u64,
        active_family: u8,
        punct_policy: u8,
        async_frame_seq: u32,
        settings_seq: u32,
        active_comp_len: u16,
        server_alive_tick: u16,
        extra_flags: u32,
    ) {
        // 奇偶 Seqlock：写入前先置奇数，写完其余字节后再 Release 置偶数，彻底杜绝跨核撕裂读。
        let _ = self.clock.bump();
        let odd_seq = self.clock.bump() | 1;
        let even_seq = odd_seq.wrapping_add(1);
        let mut snap = VisibleStateSnapshot::new(even_seq, flags, badge);
        snap.set_eat_bitmap(eat_lo, eat_hi);
        snap.set_signal_bus(
            async_frame_seq,
            settings_seq,
            active_comp_len,
            server_alive_tick,
            extra_flags,
        );
        let bytes = snap.to_bytes();
        let ext = VisibleStateExtV2 {
            composing_bitmap_lo: composing_lo,
            composing_bitmap_hi: composing_hi,
            active_family,
            punct_policy,
        }
        .to_bytes();
        // SAFETY: `self.view.Value` points to a valid 96-byte aligned writable mapped view.
        unsafe {
            let base = self.view.Value.cast::<u8>();
            let seq = &*base.cast::<AtomicU64>();
            seq.store(odd_seq, Ordering::Release);
            std::ptr::copy_nonoverlapping(bytes[8..].as_ptr(), base.add(8), 56);
            std::ptr::copy_nonoverlapping(ext.as_ptr(), base.add(64), 32);
            seq.store(even_seq, Ordering::Release);
        }
    }
}

impl Drop for VisibleStateWriter {
    fn drop(&mut self) {
        unsafe {
            let _ = UnmapViewOfFile(self.view);
            let _ = CloseHandle(self.handle);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Memory::{FILE_MAP_READ, OpenFileMappingW};
    use yiime_platform::visible_state::FLAG_CHINESE_PUNCT;

    #[test]
    fn wax2_shared_memory_visible_state_roundtrips_eat_bitmap() {
        let name = format!(
            "Local\\YiIMEVisibleStateTest_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let mut writer = VisibleStateWriter::create_named(&name).expect("create mapping failed");
        let lo = 1u64 << (b';' as u32);
        let hi = 1u64 << (b'a' as u32 - 64);
        let comp_lo = 1u64 << (b'/' as u32);
        let comp_hi = hi;
        writer.publish(
            FLAG_CHINESE_PUNCT,
            "逸",
            lo,
            hi,
            comp_lo,
            comp_hi,
            3,
            0,
            11,
            22,
            3,
            44,
            yiime_platform::visible_state::EXTRA_FLAG_UPDATE_AVAILABLE,
        );

        let wide = HSTRING::from(name.as_str());
        let handle = unsafe { OpenFileMappingW(FILE_MAP_READ.0, false, &wide) }
            .expect("open mapping failed");
        let view = unsafe { MapViewOfFile(handle, FILE_MAP_READ, 0, 0, MAPPING_SIZE) };
        assert!(!view.Value.is_null());
        let mut buf = [0u8; VISIBLE_STATE_V2_SIZE];
        unsafe {
            std::ptr::copy_nonoverlapping(
                view.Value.cast::<u8>(),
                buf.as_mut_ptr(),
                VISIBLE_STATE_V2_SIZE,
            );
            let _ = UnmapViewOfFile(view);
            let _ = CloseHandle(handle);
        }
        let snap = VisibleStateSnapshot::from_bytes(&buf[..64]).expect("decode snapshot failed");
        assert_eq!(snap.revision % 2, 0);
        assert!(snap.revision >= 2);
        assert_eq!(snap.badge_str(), "逸");
        assert!(snap.has_flag(FLAG_CHINESE_PUNCT));
        assert!(snap.eats_ascii(';'));
        assert!(snap.eats_ascii('a'));
        assert!(!snap.eats_ascii('z'));
        assert_eq!(snap.async_frame_seq, 11);
        assert_eq!(snap.settings_seq, 22);
        assert_eq!(snap.active_comp_len, 3);
        assert_eq!(snap.server_alive_tick, 44);
        assert!(snap.has_extra_flag(yiime_platform::visible_state::EXTRA_FLAG_UPDATE_AVAILABLE));
        let ext = VisibleStateExtV2::from_bytes(&buf[64..96]).expect("decode ext v2 failed");
        assert!(ext.composing_allows('/'));
        assert!(ext.composing_allows('a'));
        assert!(!ext.composing_allows(','));
        assert_eq!(ext.active_family, 3);
        assert_eq!(ext.punct_policy, 0);
    }
}
