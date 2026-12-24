//! 64 字节跨进程只读可见状态共享内存写入端（对齐 `WAX.2`）：
//! 服务端通过 `Local\YiIMEVisibleState_<USER>` 发布模式标志、短标与空缓冲 ASCII 吃键位图 `EatBitmap`，
//! 供 TSF DLL `OnTestKeyDown` 0ms 无锁读取判吃键，彻底消除跨进程 IPC 盲窗。

use windows::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows::Win32::System::Memory::{
    CreateFileMappingW, FILE_MAP_WRITE, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile, PAGE_READWRITE,
    UnmapViewOfFile,
};
use windows::core::HSTRING;
use yiime_platform::visible_state::{
    VisibleStateClock, VisibleStateSnapshot, visible_state_name,
};

const MAPPING_SIZE: usize = 64;

fn mapping_key() -> String {
    let user = std::env::var("USERNAME").unwrap_or_else(|_| "default".to_owned());
    visible_state_name(&user)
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
        let handle = unsafe {
            CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                None,
                PAGE_READWRITE,
                0,
                MAPPING_SIZE as u32,
                &wide,
            )
            .ok()?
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

    pub(crate) fn publish(&mut self, flags: u32, badge: &str, eat_lo: u64, eat_hi: u64) {
        let rev = self.clock.bump();
        let mut snap = VisibleStateSnapshot::new(rev, flags, badge);
        snap.set_eat_bitmap(eat_lo, eat_hi);
        let bytes = snap.to_bytes();
        // SAFETY: `self.view.Value` points to a valid writable 64-byte mapped view.
        unsafe {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), self.view.Value.cast::<u8>(), MAPPING_SIZE);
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
        writer.publish(FLAG_CHINESE_PUNCT, "逸", lo, hi);

        let wide = HSTRING::from(name.as_str());
        let handle = unsafe { OpenFileMappingW(FILE_MAP_READ.0, false, &wide) }
            .expect("open mapping failed");
        let view = unsafe { MapViewOfFile(handle, FILE_MAP_READ, 0, 0, MAPPING_SIZE) };
        assert!(!view.Value.is_null());
        let mut buf = [0u8; 64];
        unsafe {
            std::ptr::copy_nonoverlapping(view.Value.cast::<u8>(), buf.as_mut_ptr(), 64);
            let _ = UnmapViewOfFile(view);
            let _ = CloseHandle(handle);
        }
        let snap = VisibleStateSnapshot::from_bytes(&buf).expect("decode snapshot failed");
        assert_eq!(snap.revision, 1);
        assert_eq!(snap.badge_str(), "逸");
        assert!(snap.has_flag(FLAG_CHINESE_PUNCT));
        assert!(snap.eats_ascii(';'));
        assert!(snap.eats_ascii('a'));
        assert!(!snap.eats_ascii('z'));
    }
}
