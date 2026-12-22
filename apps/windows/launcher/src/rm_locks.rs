use std::ffi::c_void;
use std::path::Path;
use std::process::Command;
use std::thread::sleep;
use std::time::Duration;

use windows::Win32::Foundation::{FreeLibrary, HMODULE, LPARAM, WPARAM};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::UI::WindowsAndMessaging::{
    HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE,
};
use windows::core::{HSTRING, PCWSTR, s, w};

const RM_SESSION_KEY_LEN: usize = 33;
const CCH_RM_MAX_APP_NAME: usize = 255;
const CCH_RM_MAX_SVC_NAME: usize = 63;
const ERROR_MORE_DATA_CODE: u32 = 234;

#[repr(C)]
#[derive(Clone, Copy)]
struct RmUniqueProcess {
    dw_process_id: u32,
    process_start_time: [u32; 2],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct RmProcessInfo {
    process: RmUniqueProcess,
    str_app_name: [u16; CCH_RM_MAX_APP_NAME + 1],
    str_service_short_name: [u16; CCH_RM_MAX_SVC_NAME + 1],
    application_type: u32,
    app_status: u32,
    ts_session_id: u32,
    b_restartable: i32,
}

impl Default for RmProcessInfo {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

type FnRmStartSession = unsafe extern "system" fn(*mut u32, u32, *mut u16) -> u32;
type FnRmRegisterResources = unsafe extern "system" fn(
    u32,
    u32,
    *const PCWSTR,
    u32,
    *const RmUniqueProcess,
    u32,
    *const PCWSTR,
) -> u32;
type FnRmGetList =
    unsafe extern "system" fn(u32, *mut u32, *mut u32, *mut RmProcessInfo, *mut u32) -> u32;
type FnRmEndSession = unsafe extern "system" fn(u32) -> u32;
type FnCoFreeUnusedLibrariesEx = unsafe extern "system" fn(u32, u32);

/// 广播设置变更并请求当前进程及 COM 清理未引用 DLL。
pub(crate) fn release_com_and_broadcast() {
    if let Ok(ole) = unsafe { LoadLibraryW(w!("ole32.dll")) } {
        if let Some(proc) = unsafe { GetProcAddress(ole, s!("CoFreeUnusedLibrariesEx")) } {
            let func: FnCoFreeUnusedLibrariesEx = unsafe { std::mem::transmute(proc) };
            unsafe { func(0, 0) };
        }
        let _ = unsafe { FreeLibrary(ole) };
    }
    let _ = unsafe {
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG,
            500,
            None,
        )
    };
}

/// 查询正在占用 `path` 的进程列表 `[(pid, 描述名)]`。
pub(crate) fn query_file_locks(path: &Path) -> Vec<(u32, String)> {
    let Ok(rm) = (unsafe { LoadLibraryW(w!("rstrtmgr.dll")) }) else {
        return Vec::new();
    };
    let result = query_with_library(rm, path);
    let _ = unsafe { FreeLibrary(rm) };
    result
}

fn query_with_library(rm: HMODULE, path: &Path) -> Vec<(u32, String)> {
    let (Some(p_start), Some(p_reg), Some(p_list), Some(p_end)) = (unsafe {
        (
            GetProcAddress(rm, s!("RmStartSession")),
            GetProcAddress(rm, s!("RmRegisterResources")),
            GetProcAddress(rm, s!("RmGetList")),
            GetProcAddress(rm, s!("RmEndSession")),
        )
    }) else {
        return Vec::new();
    };
    let start: FnRmStartSession = unsafe { std::mem::transmute(p_start) };
    let register: FnRmRegisterResources = unsafe { std::mem::transmute(p_reg) };
    let get_list: FnRmGetList = unsafe { std::mem::transmute(p_list) };
    let end: FnRmEndSession = unsafe { std::mem::transmute(p_end) };

    let mut session = 0u32;
    let mut key = [0u16; RM_SESSION_KEY_LEN];
    if unsafe { start(&mut session, 0, key.as_mut_ptr()) } != 0 {
        return Vec::new();
    }

    let wide = HSTRING::from(path.as_os_str());
    let ptr = PCWSTR(wide.as_ptr());
    let mut locks = Vec::new();
    if unsafe { register(session, 1, &ptr, 0, std::ptr::null(), 0, std::ptr::null()) } == 0 {
        let mut needed = 0u32;
        let mut count = 0u32;
        let mut reboot = 0u32;
        let rc = unsafe {
            get_list(
                session,
                &mut needed,
                &mut count,
                std::ptr::null_mut(),
                &mut reboot,
            )
        };
        if (rc == ERROR_MORE_DATA_CODE || rc == 0) && needed > 0 {
            let mut items = vec![RmProcessInfo::default(); needed as usize];
            count = needed;
            if unsafe {
                get_list(
                    session,
                    &mut needed,
                    &mut count,
                    items.as_mut_ptr(),
                    &mut reboot,
                )
            } == 0
            {
                let mut seen = Vec::new();
                for item in &items[..(count as usize).min(items.len())] {
                    let pid = item.process.dw_process_id;
                    if seen.contains(&pid) {
                        continue;
                    }
                    seen.push(pid);
                    let len = item
                        .str_app_name
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(item.str_app_name.len());
                    let name = String::from_utf16_lossy(&item.str_app_name[..len]);
                    let label = if name.trim().is_empty() {
                        format!("PID {pid}")
                    } else {
                        name
                    };
                    locks.push((pid, label));
                }
            }
        }
    }
    let _ = unsafe { end(session) };
    let _ = std::ptr::null::<c_void>();
    locks
}

pub(crate) fn query_with_retry(path: &Path) -> Vec<(u32, String)> {
    let first = query_file_locks(path);
    if first.is_empty() {
        return first;
    }
    sleep(Duration::from_millis(250));
    query_file_locks(path)
}

pub(crate) fn has_explorer_lock(locks: &[(u32, String)]) -> bool {
    locks.iter().any(|(_, name)| {
        let lower = name.to_ascii_lowercase();
        lower.contains("explorer") || name.contains("资源管理器")
    })
}

pub(crate) fn format_locks(locks: &[(u32, String)]) -> String {
    locks
        .iter()
        .map(|(pid, name)| format!("• {name} (PID {pid})"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn windows_dir() -> Option<std::path::PathBuf> {
    use windows::Win32::System::SystemInformation::GetWindowsDirectoryW;
    let mut buf = [0u16; 260];
    let len = unsafe { GetWindowsDirectoryW(Some(&mut buf)) } as usize;
    (len > 0 && len < buf.len())
        .then(|| std::path::PathBuf::from(String::from_utf16_lossy(&buf[..len])))
}

pub(crate) fn restart_explorer() -> bool {
    let win = windows_dir().unwrap_or_else(|| std::path::PathBuf::from(r"C:\Windows"));
    let taskkill = win.join("System32").join("taskkill.exe");
    let explorer = win.join("explorer.exe");
    let killed = Command::new(taskkill)
        .args(["/F", "/IM", "explorer.exe"])
        .status()
        .is_ok_and(|s| s.success());
    sleep(Duration::from_millis(300));
    let started = Command::new(explorer).spawn().is_ok();
    sleep(Duration::from_millis(400));
    killed && started
}

/// 清理 `PendingFileRenameOperations` 中误指向当前便携版 DLL 的延迟删除炸弹（防止下次重启被 `smss.exe` 删掉）。
pub(crate) fn clear_pending_delete_on_reboot(path: &Path) -> usize {
    const SM_KEY: &str = r"SYSTEM\CurrentControlSet\Control\Session Manager";
    const VALUE: &str = "PendingFileRenameOperations";
    use windows::Win32::System::Registry::{
        HKEY, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE, REG_MULTI_SZ, REG_VALUE_TYPE, RegCloseKey,
        RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    };
    let target = path.to_string_lossy().to_ascii_lowercase();
    let target_nt = format!(r"\??\{target}");
    let mut hkey = HKEY::default();
    if unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            w!(r"SYSTEM\CurrentControlSet\Control\Session Manager"),
            Some(0),
            KEY_READ | KEY_WRITE,
            &mut hkey,
        )
    }
    .is_err()
    {
        let _ = SM_KEY;
        return 0;
    }
    let mut size = 0u32;
    let mut ty = REG_VALUE_TYPE::default();
    let rc = unsafe {
        RegQueryValueExW(
            hkey,
            w!("PendingFileRenameOperations"),
            None,
            Some(&mut ty),
            None,
            Some(&mut size),
        )
    };
    if rc.is_err() || size < 4 {
        let _ = unsafe { RegCloseKey(hkey) };
        let _ = VALUE;
        return 0;
    }
    let mut buf = vec![0u16; (size as usize).div_ceil(2)];
    let mut got = (buf.len() * 2) as u32;
    if unsafe {
        RegQueryValueExW(
            hkey,
            w!("PendingFileRenameOperations"),
            None,
            Some(&mut ty),
            Some(buf.as_mut_ptr().cast()),
            Some(&mut got),
        )
    }
    .is_err()
    {
        let _ = unsafe { RegCloseKey(hkey) };
        return 0;
    }
    let mut items: Vec<String> = buf
        .split(|&c| c == 0)
        .map(String::from_utf16_lossy)
        .collect();
    while items.last().is_some_and(String::is_empty) {
        items.pop();
    }
    let mut kept: Vec<String> = Vec::with_capacity(items.len());
    let mut removed = 0usize;
    let mut i = 0;
    while i < items.len() {
        let src = &items[i];
        let dst = items.get(i + 1).map_or("", String::as_str);
        let lower = src.to_ascii_lowercase();
        if dst.is_empty() && (lower == target || lower == target_nt) {
            removed += 1;
        } else {
            kept.push(src.clone());
            if i + 1 < items.len() {
                kept.push(dst.to_owned());
            }
        }
        i += 2;
    }
    if removed > 0 {
        let mut raw: Vec<u16> = Vec::new();
        for s in &kept {
            raw.extend(s.encode_utf16());
            raw.push(0);
        }
        raw.push(0);
        let bytes = unsafe { std::slice::from_raw_parts(raw.as_ptr().cast::<u8>(), raw.len() * 2) };
        let _ = unsafe {
            RegSetValueExW(
                hkey,
                w!("PendingFileRenameOperations"),
                Some(0),
                REG_MULTI_SZ,
                Some(bytes),
            )
        };
    }
    let _ = unsafe { RegCloseKey(hkey) };
    removed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unlocked_temp_file_has_no_locks_and_formats_cleanly() {
        let path = std::env::temp_dir().join(format!("yima-rm-lock-{}.tmp", std::process::id()));
        std::fs::write(&path, b"probe").unwrap();
        assert!(query_file_locks(&path).is_empty());
        let _ = std::fs::remove_file(&path);
        assert!(has_explorer_lock(&[(100, "Windows 资源管理器".to_owned())]));
        assert!(has_explorer_lock(&[(200, "explorer.exe".to_owned())]));
        assert_eq!(
            format_locks(&[(10, "Notepad".to_owned())]),
            "• Notepad (PID 10)"
        );
    }
}
