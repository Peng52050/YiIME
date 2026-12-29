//! `YiBus v4` TSF 客户端共享内存总线访问端（`WBS.4`）。
//! 提供 20ns 服务端存活探测（`heartbeat_qpc`）与 `DoEditSession` 零管道 `ContextSlot` 原子写入。

use std::sync::atomic::Ordering;

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Memory::{
    FILE_MAP_READ, FILE_MAP_WRITE, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile, OpenFileMappingW,
    UnmapViewOfFile,
};
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::core::HSTRING;

use yiime_ipc::pipe::UserSid;
use yiime_ipc::shm_journal::{YIBUS_SHM_MAGIC, YIBUS_SHM_VERSION, YiBusShmLayout, yibus_shm_name};

fn current_epoch_us() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_micros().min(u64::MAX as u128) as u64)
}

#[derive(Default)]
pub struct ShmBusClient {
    handle: Option<HANDLE>,
    view: Option<MEMORY_MAPPED_VIEW_ADDRESS>,
}

impl ShmBusClient {
    fn ensure_open(&mut self) -> Option<&mut YiBusShmLayout> {
        if self.view.is_none() {
            let mut session = 0u32;
            let _ = unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut session) };
            let sid = UserSid::current()
                .and_then(|u| u.to_sddl())
                .unwrap_or_else(|_| "default".to_owned());
            let name = HSTRING::from(yibus_shm_name(&sid, session));
            let access = FILE_MAP_READ | FILE_MAP_WRITE;
            let handle = unsafe { OpenFileMappingW(access.0, false, &name).ok()? };
            let size = std::mem::size_of::<YiBusShmLayout>();
            let view = unsafe { MapViewOfFile(handle, access, 0, 0, size) };
            if view.Value.is_null() {
                unsafe {
                    let _ = CloseHandle(handle);
                }
                return None;
            }
            self.handle = Some(handle);
            self.view = Some(view);
        }
        let view = self.view?;
        let layout = unsafe { &mut *view.Value.cast::<YiBusShmLayout>() };
        if layout.header.magic != YIBUS_SHM_MAGIC || layout.header.version != YIBUS_SHM_VERSION {
            return None;
        }
        Some(layout)
    }

    /// 20ns 无锁检查服务端心跳是否新鲜（默认 5 秒阈值，无服务端时立即返回 `false`）。
    pub fn server_heartbeat_fresh(&mut self, max_age_ms: u64) -> bool {
        let Some(layout) = self.ensure_open() else {
            return false;
        };
        let hb = layout.heartbeat_qpc();
        if hb == 0 {
            return false;
        }
        current_epoch_us().saturating_sub(hb) <= max_age_ms.saturating_mul(1000)
    }

    /// 在 `DoEditSession` 写锁内零管道原子发布光标矩形与隐私级别。
    pub fn publish_context(&mut self, left: i32, top: i32, right: i32, bottom: i32, privacy: u32) {
        if let Some(layout) = self.ensure_open() {
            layout
                .context
                .write_caret(left, top, right, bottom, privacy);
        }
    }

    /// 读取服务端已应用的最大 `key_seq`。
    pub fn applied_key_seq(&mut self) -> u64 {
        self.ensure_open()
            .map_or(0, |l| l.header.applied_key_seq.load(Ordering::Acquire))
    }
}

impl Drop for ShmBusClient {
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
