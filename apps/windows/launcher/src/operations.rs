//! 同一会话下串行化便携版注册、启动及开机自启变更。

use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};
use windows::core::w;

static PANEL_BUSY: AtomicBool = AtomicBool::new(false);

pub(super) struct PanelJob;

impl PanelJob {
    pub(super) fn begin() -> Option<Self> {
        PANEL_BUSY
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| Self)
    }

    pub(super) fn busy() -> bool {
        PANEL_BUSY.load(Ordering::Acquire)
    }
}

impl Drop for PanelJob {
    fn drop(&mut self) {
        PANEL_BUSY.store(false, Ordering::Release);
    }
}

pub(super) struct InstallOperation(HANDLE);

impl InstallOperation {
    /// 控制中心会话级串行锁（与 `YiIMEServer.exe` 内部提权注册锁 `Global\YiIMEPortableTsfRegistry` 分离，
    /// 避免父进程 `YiIME.exe` 持锁拉起子进程 `YiIMEServer.exe --register-portable` 时发生同名互斥体自锁）。
    pub(super) fn try_begin() -> Option<Self> {
        let handle =
            unsafe { CreateMutexW(None, false, w!("Local\\YiIMEPortableLauncherOp")) }.ok()?;
        let wait = unsafe { WaitForSingleObject(handle, 0) };
        if wait == WAIT_OBJECT_0 || wait == WAIT_ABANDONED {
            Some(Self(handle))
        } else {
            let _ = unsafe { CloseHandle(handle) };
            None
        }
    }
}

impl Drop for InstallOperation {
    fn drop(&mut self) {
        let _ = unsafe { ReleaseMutex(self.0) };
        let _ = unsafe { CloseHandle(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::{InstallOperation, PanelJob};
    use windows::Win32::Foundation::{CloseHandle, WAIT_ABANDONED, WAIT_OBJECT_0};
    use windows::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};
    use windows::core::w;

    #[test]
    fn only_one_background_panel_operation_at_a_time() {
        let running = PanelJob::begin().expect("first background operation");
        assert!(PanelJob::busy());
        assert!(PanelJob::begin().is_none());
        drop(running);
        assert!(!PanelJob::busy());
        assert!(PanelJob::begin().is_some());
    }

    #[test]
    fn install_operation_does_not_deadlock_server_registry_mutex() {
        let _launcher_lock = InstallOperation::try_begin().expect("launcher mutex acquired");
        // 模拟子进程 YiIMEServer.exe 获取 TSF 注册互斥体，不能被父进程控制中心锁阻塞
        let server_mutex =
            unsafe { CreateMutexW(None, false, w!("Global\\YiIMEPortableTsfRegistry")) }
                .expect("server registry mutex created");
        let wait = unsafe { WaitForSingleObject(server_mutex, 0) };
        assert!(wait == WAIT_OBJECT_0 || wait == WAIT_ABANDONED);
        let _ = unsafe { ReleaseMutex(server_mutex) };
        let _ = unsafe { CloseHandle(server_mutex) };
    }
}
