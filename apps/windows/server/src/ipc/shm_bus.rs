//! `YiBus v4` 服务端共享内存总线宿主端（`WBS.4`）。
//! 创建 `Local\YiIMEBusV4_*` 共享内存段与自动复位事件（带本用户与 AppContainer/Low-IL SDDL），
//! 发布服务端心跳并接收来自 TSF 的 `ContextSlot` 原子上下文（隐私/锚点）与无锁击键日志。

use std::sync::atomic::Ordering;

use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, INVALID_HANDLE_VALUE, LocalFree};
use windows::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows::Win32::System::Memory::{
    CreateFileMappingW, FILE_MAP_ALL_ACCESS, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile,
    PAGE_READWRITE, UnmapViewOfFile,
};
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::Threading::{CreateEventW, GetCurrentProcessId, SetEvent};
use windows::core::{HSTRING, PCWSTR};

use yiime_platform::pipe::UserSid;
use yiime_platform::shm_journal::{
    YIBUS_SHM_MAGIC, YIBUS_SHM_VERSION, YiBusShmLayout, yibus_key_event_name,
    yibus_reply_event_name, yibus_shm_name,
};

fn current_epoch_us() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_micros().min(u64::MAX as u128) as u64)
}

fn mapping_sddl() -> Option<String> {
    let user = UserSid::current().ok()?.to_sddl().ok()?;
    Some(format!(
        "O:{user}D:(A;;GA;;;{user})(A;;GRGW;;;AC)(A;;GRGW;;;S-1-15-2-2)S:(ML;;NW;;;LW)"
    ))
}

fn with_sa<T>(f: impl FnOnce(Option<&SECURITY_ATTRIBUTES>) -> T) -> T {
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
    let out = f(has_sd.then_some(&sa));
    if has_sd && !sd.0.is_null() {
        unsafe {
            let _ = LocalFree(Some(HLOCAL(sd.0)));
        }
    }
    out
}

pub struct ShmBusHost {
    mapping: HANDLE,
    view: MEMORY_MAPPED_VIEW_ADDRESS,
    key_event: Option<HANDLE>,
    reply_event: Option<HANDLE>,
}

// SAFETY: Exclusively owned by Server Router / worker thread.
unsafe impl Send for ShmBusHost {}

impl ShmBusHost {
    pub fn create_default() -> Option<Self> {
        let mut session = 0u32;
        let _ = unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut session) };
        let sid = UserSid::current()
            .and_then(|u| u.to_sddl())
            .unwrap_or_else(|_| "default".to_owned());
        Self::create_named(
            &yibus_shm_name(&sid, session),
            &yibus_key_event_name(&sid, session),
            &yibus_reply_event_name(&sid, session),
        )
    }

    pub fn create_named(shm_name: &str, key_evt: &str, reply_evt: &str) -> Option<Self> {
        let size = std::mem::size_of::<YiBusShmLayout>();
        let wide_shm = HSTRING::from(shm_name);
        let wide_key = HSTRING::from(key_evt);
        let wide_reply = HSTRING::from(reply_evt);
        let (mapping, key_event, reply_event) = with_sa(|sa| unsafe {
            let sa_ptr = sa.map(|p| p as *const SECURITY_ATTRIBUTES);
            let mapping = CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                sa_ptr,
                PAGE_READWRITE,
                (size >> 32) as u32,
                size as u32,
                &wide_shm,
            )
            .ok()?;
            let key_event = CreateEventW(sa_ptr, false, false, &wide_key).ok();
            let reply_event = CreateEventW(sa_ptr, false, false, &wide_reply).ok();
            Some((mapping, key_event, reply_event))
        })?;
        let view = unsafe { MapViewOfFile(mapping, FILE_MAP_ALL_ACCESS, 0, 0, size) };
        if view.Value.is_null() {
            unsafe {
                if let Some(h) = key_event {
                    let _ = CloseHandle(h);
                }
                if let Some(h) = reply_event {
                    let _ = CloseHandle(h);
                }
                let _ = CloseHandle(mapping);
            }
            return None;
        }
        let host = Self {
            mapping,
            view,
            key_event,
            reply_event,
        };
        // SAFETY: 映射刚由服务端创建且尚未对外发布，仅初始化魔数与版本字段。
        unsafe {
            let base = host.view.Value.cast::<YiBusShmLayout>();
            std::ptr::write_volatile(
                std::ptr::addr_of_mut!((*base).header.magic),
                YIBUS_SHM_MAGIC,
            );
            std::ptr::write_volatile(
                std::ptr::addr_of_mut!((*base).header.version),
                YIBUS_SHM_VERSION,
            );
        }
        let layout = host.layout();
        layout
            .header
            .server_boot_id
            .store(current_epoch_us().max(1), Ordering::Release);
        layout.publish_heartbeat(current_epoch_us());
        Some(host)
    }

    fn layout(&self) -> &YiBusShmLayout {
        // SAFETY: Mapping covers full `YiBusShmLayout` and is initialized above; shared `&self` avoids UB aliasing.
        unsafe { &*self.view.Value.cast::<YiBusShmLayout>() }
    }

    pub fn publish_heartbeat(&self) {
        self.layout().publish_heartbeat(current_epoch_us());
    }

    pub fn note_applied_key(&self, key_seq: u64) {
        let layout = self.layout();
        layout
            .header
            .applied_key_seq
            .store(key_seq, Ordering::Release);
        layout.publish_heartbeat(current_epoch_us());
        if let Some(evt) = self.reply_event {
            unsafe {
                let _ = SetEvent(evt);
            }
        }
    }

    pub fn caret_rect(&self) -> Option<[i32; 4]> {
        let rect = self.layout().context.caret_rect();
        (rect[2] > rect[0] || rect[3] > rect[1]).then_some(rect)
    }
}

impl Drop for ShmBusHost {
    fn drop(&mut self) {
        unsafe {
            let _ = UnmapViewOfFile(self.view);
            if let Some(h) = self.key_event.take() {
                let _ = CloseHandle(h);
            }
            if let Some(h) = self.reply_event.take() {
                let _ = CloseHandle(h);
            }
            let _ = CloseHandle(self.mapping);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yibus_shm_host_initializes_header_and_heartbeat() {
        let tag = std::process::id();
        let host = ShmBusHost::create_named(
            &format!("Local\\YiIMEBusV4Test_{tag}"),
            &format!("Local\\YiIMEBusV4KeyTest_{tag}"),
            &format!("Local\\YiIMEBusV4ReplyTest_{tag}"),
        )
        .expect("create shm host");
        let hb1 = host.layout().heartbeat_qpc();
        assert!(hb1 > 0);
        host.note_applied_key(9);
        assert_eq!(
            host.layout().header.applied_key_seq.load(Ordering::Acquire),
            9
        );
    }
}
