//! 64 字节跨进程只读可见状态共享内存读取端（对齐 `WAY.5`）：
//! 供 TSF `OnTestKeyDown` 0ms 无锁直读服务端发布的 `EatBitmap` 与模式标志（Seqlock 防止跨核撕裂读）。

use std::sync::atomic::{AtomicU64, Ordering};

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Memory::{
    FILE_MAP_READ, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile, OpenFileMappingW, UnmapViewOfFile,
};
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::core::HSTRING;
use yiime_ipc::pipe::UserSid;
use yiime_ipc::{
    VISIBLE_STATE_V2_SIZE, VisibleStateExtV2, VisibleStateSnapshot, visible_state_name_for_session,
};

const MAPPING_SIZE_V1: usize = 64;
const MAPPING_SIZE_V2: usize = VISIBLE_STATE_V2_SIZE;

fn mapping_key() -> String {
    let mut session = 0u32;
    let _ = unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut session) };
    let sid = UserSid::current()
        .and_then(|u| u.to_sddl())
        .unwrap_or_else(|_| "default".to_owned());
    visible_state_name_for_session(&sid, session)
}

#[derive(Default)]
pub(crate) struct VisibleStateReader {
    handle: Option<HANDLE>,
    view: Option<MEMORY_MAPPED_VIEW_ADDRESS>,
    mapped_size: usize,
}

impl VisibleStateReader {
    fn ensure_open(&mut self) -> Option<(MEMORY_MAPPED_VIEW_ADDRESS, usize)> {
        if let Some(view) = self.view {
            return Some((view, self.mapped_size));
        }
        let name = mapping_key();
        let wide = HSTRING::from(name.as_str());
        let handle = unsafe { OpenFileMappingW(FILE_MAP_READ.0, false, &wide).ok()? };
        let mut size = MAPPING_SIZE_V2;
        let mut view = unsafe { MapViewOfFile(handle, FILE_MAP_READ, 0, 0, size) };
        if view.Value.is_null() {
            size = MAPPING_SIZE_V1;
            view = unsafe { MapViewOfFile(handle, FILE_MAP_READ, 0, 0, size) };
        }
        if view.Value.is_null() {
            let _ = unsafe { CloseHandle(handle) };
            return None;
        }
        self.handle = Some(handle);
        self.view = Some(view);
        self.mapped_size = size;
        Some((view, size))
    }

    pub(crate) fn read(&mut self) -> Option<VisibleStateSnapshot> {
        self.read_v2().map(|(snap, _)| snap)
    }

    pub(crate) fn read_v2(&mut self) -> Option<(VisibleStateSnapshot, Option<VisibleStateExtV2>)> {
        let (view, size) = self.ensure_open()?;
        let mut buf = [0u8; MAPPING_SIZE_V2];
        // SAFETY: `view.Value` points to a valid read-only mapped view of `size` bytes (64 or 96).
        // Seqlock retry guarantees tear-free snapshot reads without blocking.
        for _ in 0..4 {
            let (s1, s2) = unsafe {
                let base = view.Value.cast::<u8>();
                let seq = &*base.cast::<AtomicU64>();
                let s1 = seq.load(Ordering::Acquire);
                if (s1 & 1) != 0 {
                    std::hint::spin_loop();
                    continue;
                }
                std::ptr::copy_nonoverlapping(base.add(8), buf[8..].as_mut_ptr(), size - 8);
                let s2 = seq.load(Ordering::Acquire);
                (s1, s2)
            };
            if s1 == s2 {
                buf[0..8].copy_from_slice(&s1.to_le_bytes());
                let snap = VisibleStateSnapshot::from_bytes(&buf[..MAPPING_SIZE_V1])?;
                let ext = (size >= MAPPING_SIZE_V2)
                    .then(|| VisibleStateExtV2::from_bytes(&buf[MAPPING_SIZE_V1..MAPPING_SIZE_V2]))
                    .flatten();
                return Some((snap, ext));
            }
        }
        None
    }
}

impl Drop for VisibleStateReader {
    fn drop(&mut self) {
        unsafe {
            if let Some(view) = self.view.take() {
                let _ = UnmapViewOfFile(view);
            }
            if let Some(handle) = self.handle.take() {
                let _ = CloseHandle(handle);
            }
        }
    }
}
