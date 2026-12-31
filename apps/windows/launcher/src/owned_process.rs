//! 控制中心只查看或停止同一便携目录中的服务；路径核对与停止使用同一个进程句柄。

use crate::lifecycle_events::{ServiceId, Signal};
use std::ffi::OsString;
use std::io;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{
    CloseHandle, ERROR_INVALID_PARAMETER, ERROR_NO_MORE_FILES, HANDLE, WAIT_OBJECT_0,
};
use windows::Win32::Security::{
    GetLengthSid, GetTokenInformation, IsValidSid, TOKEN_QUERY, TOKEN_USER, TokenSessionId,
    TokenUser,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
    QueryFullProcessImageNameW, TerminateProcess, WaitForSingleObject,
};
use windows::core::PWSTR;

struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

fn process_path(process: HANDLE, buffer: &mut [u16]) -> Option<PathBuf> {
    let mut len = buffer.len() as u32;
    unsafe {
        QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut len,
        )
    }
    .ok()?;
    Some(PathBuf::from(OsString::from_wide(&buffer[..len as usize])))
}

fn matches(path: &Path, expected: &Path) -> bool {
    std::fs::canonicalize(path).is_ok_and(|actual| {
        actual
            .as_os_str()
            .eq_ignore_ascii_case(expected.as_os_str())
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Status {
    Missing,
    Pending,
    Tsf,
    Hook,
}

fn state(id: &ServiceId) -> Status {
    let triggered = |signal| id.open(signal, false).is_ok_and(|event| event.signaled());
    if triggered(Signal::Stop) {
        Status::Pending
    } else if triggered(Signal::Hook) {
        Status::Hook
    } else if triggered(Signal::Tsf) {
        Status::Tsf
    } else {
        Status::Pending
    }
}

#[derive(PartialEq, Eq)]
struct ProcessOwner {
    sid: Vec<u8>,
    session: u32,
}

fn owner(process: HANDLE) -> io::Result<ProcessOwner> {
    let mut token = HANDLE::default();
    unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) }.map_err(io::Error::other)?;
    let token = Handle(token);
    let mut len = 0u32;
    let _ = unsafe { GetTokenInformation(token.0, TokenUser, None, 0, &mut len) };
    let mut storage = vec![0u64; (len as usize).div_ceil(8)];
    unsafe {
        GetTokenInformation(
            token.0,
            TokenUser,
            Some(storage.as_mut_ptr().cast()),
            len,
            &mut len,
        )
    }
    .map_err(io::Error::other)?;
    if (len as usize) < std::mem::size_of::<TOKEN_USER>() {
        return Err(io::Error::other("invalid process token user"));
    }
    let user = unsafe { &*storage.as_ptr().cast::<TOKEN_USER>() };
    if user.User.Sid.is_invalid() || !unsafe { IsValidSid(user.User.Sid) }.as_bool() {
        return Err(io::Error::other("invalid process SID"));
    }
    let sid = unsafe {
        std::slice::from_raw_parts(
            user.User.Sid.0.cast::<u8>(),
            GetLengthSid(user.User.Sid) as usize,
        )
    }
    .to_vec();
    let mut session = 0u32;
    unsafe {
        GetTokenInformation(
            token.0,
            TokenSessionId,
            Some((&mut session as *mut u32).cast()),
            std::mem::size_of::<u32>() as u32,
            &mut len,
        )
    }
    .map_err(io::Error::other)?;
    Ok(ProcessOwner { sid, session })
}

fn is_server_image_name(name: &str) -> bool {
    let lower_name = name.to_ascii_lowercase();
    lower_name == "yiimeserver.exe"
        || lower_name.starts_with("yiimeserver.exe.")
        || (lower_name.starts_with("yiimeserver") && lower_name.ends_with(".exe"))
        || lower_name == "yimaserver.exe"
        || lower_name.starts_with("yimaserver.exe.")
        || (lower_name.starts_with("yimaserver") && lower_name.ends_with(".exe"))
}

fn is_server_image_prefix(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.starts_with("yiimeserver") || lower.starts_with("yimaserver")
}

fn matches_update_target(actual: &Path, expected_paths: &[PathBuf]) -> bool {
    let Some(actual_name) = actual.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    if !is_server_image_name(actual_name) {
        return false;
    }
    expected_paths.iter().any(|target| {
        if matches(actual, target) {
            return true;
        }
        // 支持 Windows 下将旧版运行中的 YiIMEServer.exe 重命名（如 .old/.bak）后直接放入新版的热更新场景
        match (
            std::fs::canonicalize(actual)
                .ok()
                .and_then(|p| p.parent().map(Path::to_path_buf)),
            target.parent(),
        ) {
            (Some(actual_dir), Some(target_dir)) => actual_dir
                .as_os_str()
                .eq_ignore_ascii_case(target_dir.as_os_str()),
            _ => false,
        }
    })
}

fn owned_for_paths(
    expected_paths: &[PathBuf],
    allow_renamed_in_dir: bool,
) -> io::Result<Vec<(Handle, ServiceId, u32)>> {
    let mut canonical: Vec<PathBuf> = Vec::new();
    for path in expected_paths {
        if let Ok(resolved) = std::fs::canonicalize(path) {
            if !canonical.iter().any(|existing| {
                existing
                    .as_os_str()
                    .eq_ignore_ascii_case(resolved.as_os_str())
            }) {
                canonical.push(resolved);
            }
        } else if path.is_absolute()
            && !canonical
                .iter()
                .any(|existing| existing.as_os_str().eq_ignore_ascii_case(path.as_os_str()))
        {
            canonical.push(path.clone());
        }
    }
    if canonical.is_empty() {
        return Ok(Vec::new());
    }
    let snapshot = Handle(unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }?);
    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let rights = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE;
    let local_owner = owner(unsafe { GetCurrentProcess() })?;
    let mut buffer = vec![0; 32768];
    let mut next = unsafe { Process32FirstW(snapshot.0, &mut entry) };
    let mut found = Vec::new();
    while next.is_ok() {
        let end = entry
            .szExeFile
            .iter()
            .position(|&ch| ch == 0)
            .unwrap_or(entry.szExeFile.len());
        let image = OsString::from_wide(&entry.szExeFile[..end]);
        let name_match = if allow_renamed_in_dir {
            is_server_image_prefix(&image.to_string_lossy())
        } else {
            canonical.iter().any(|p| {
                p.file_name()
                    .is_some_and(|filename| image.eq_ignore_ascii_case(filename))
            })
        };
        if name_match {
            match unsafe { OpenProcess(rights, false, entry.th32ProcessID) } {
                Ok(process) => {
                    let process = Handle(process);
                    if !exited(process.0) && owner(process.0)? == local_owner {
                        if let Some(path) = process_path(process.0, &mut buffer) {
                            let matched = if allow_renamed_in_dir {
                                matches_update_target(&path, &canonical)
                            } else {
                                canonical.iter().any(|target| matches(&path, target))
                            };
                            if matched {
                                let id = ServiceId::read(entry.th32ProcessID, process.0)?;
                                found.push((process, id, entry.th32ProcessID));
                            }
                        } else if !exited(process.0) {
                            return Err(io::Error::other("无法核对后台服务的可执行文件路径。"));
                        }
                    }
                }
                Err(error) if error.code() == ERROR_INVALID_PARAMETER.to_hresult() => {}
                Err(error) => return Err(io::Error::other(error)),
            }
        }
        next = unsafe { Process32NextW(snapshot.0, &mut entry) };
    }
    match next {
        Err(error) if error.code() == ERROR_NO_MORE_FILES.to_hresult() => Ok(found),
        Err(error) => Err(io::Error::other(error)),
        Ok(()) => Ok(found),
    }
}

fn owned(expected: &Path) -> io::Result<Vec<(Handle, ServiceId)>> {
    Ok(owned_for_paths(&[expected.to_path_buf()], false)?
        .into_iter()
        .map(|(handle, id, _)| (handle, id))
        .collect())
}

fn exited(process: HANDLE) -> bool {
    unsafe { WaitForSingleObject(process, 0) == WAIT_OBJECT_0 }
}

pub(super) fn status(expected: &Path) -> Status {
    owned(expected).map_or(Status::Pending, |processes| {
        let mut pending = false;
        for (process, id) in processes {
            let status = state(&id);
            if exited(process.0) {
                continue;
            }
            match status {
                Status::Pending => pending = true,
                ready => return ready,
            }
        }
        if pending {
            Status::Pending
        } else {
            Status::Missing
        }
    })
}

pub(super) fn await_ready(child: &mut Child, required: Status) -> io::Result<()> {
    let handle = HANDLE(child.as_raw_handle());
    let id = ServiceId::read(child.id(), handle)?;
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let ready = state(&id) == required;
        if let Some(exit) = child.try_wait()? {
            let msg = if exit.success() {
                format!(
                    "后台服务未就绪便退出（{exit}）；检测到另一份 YiIMEServer.exe 仍在占用单实例锁，请先退出旧版服务或点击「启用并注册输入法」清理重启。"
                )
            } else {
                format!(
                    "后台服务启动异常退出（{exit}）；请查看 %LOCALAPPDATA%\\Yima\\logs 或便携目录 logs\\ 下的最新日志排查。"
                )
            };
            return Err(io::Error::other(msg));
        }
        if ready {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "后台服务启动超时，未确认就绪。",
            ));
        }
        std::thread::sleep(Duration::from_millis(80));
    }
}

pub(super) fn stop(expected: &Path) -> io::Result<()> {
    let deadline = Instant::now() + Duration::from_secs(6);
    for (process, id) in owned(expected)? {
        if exited(process.0) {
            continue;
        }
        // Use only the cooperative endpoint of the exact image and retained process handle.
        // Older releases lack this endpoint and must be closed from their own control center.
        match id.open(Signal::Stop, true).and_then(|event| event.signal()) {
            Err(_) if exited(process.0) => continue,
            Err(error) => {
                return Err(io::Error::other(format!(
                    "无法请求本目录的后台服务安全退出；若它是旧版，请先用旧版控制中心退出。{error}"
                )));
            }
            Ok(()) => {}
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if unsafe { WaitForSingleObject(process.0, remaining.as_millis() as u32) } != WAIT_OBJECT_0
        {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "后台服务未在时限内安全退出；未强制终止。",
            ));
        }
    }
    Ok(())
}

/// 热更新 / 全新注册时停止旧服务（覆盖当前目录与原注册目录的 `YiIMEServer.exe`）：
/// 优先通过 `Signal::Stop` 协作退出；若旧版不支持或文件被替换后卡死，则在已提权上下文中回退强退，
/// 确保新服务与新状态栏能干净启动。
pub(super) fn stop_for_update(expected: &Path, extra_paths: &[PathBuf]) -> io::Result<()> {
    let mut targets = Vec::with_capacity(1 + extra_paths.len());
    targets.push(expected.to_path_buf());
    targets.extend(extra_paths.iter().cloned());
    let deadline = Instant::now() + Duration::from_secs(4);
    for (process, id, pid) in owned_for_paths(&targets, true)? {
        if exited(process.0) {
            continue;
        }
        let signaled = id
            .open(Signal::Stop, true)
            .and_then(|event| event.signal())
            .is_ok();
        let waited_cleanly = if signaled {
            let remaining = deadline.saturating_duration_since(Instant::now());
            let waited = unsafe { WaitForSingleObject(process.0, remaining.as_millis() as u32) };
            waited == WAIT_OBJECT_0
        } else {
            false
        };
        if !waited_cleanly && !exited(process.0) {
            let term = unsafe { OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, false, pid) }
                .map_err(|error| {
                    io::Error::other(format!("无法打开旧服务进程进行清理：{error}"))
                })?;
            let term = Handle(term);
            if !exited(term.0) {
                unsafe { TerminateProcess(term.0, 0) }.map_err(|error| {
                    io::Error::other(format!("无法结束旧服务进程 (PID {pid})：{error}"))
                })?;
                if unsafe { WaitForSingleObject(term.0, 3000) } != WAIT_OBJECT_0 {
                    return Err(io::Error::new(
                        io::ErrorKind::TimedOut,
                        format!("旧服务进程 (PID {pid}) 未在时限内退出。"),
                    ));
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{is_server_image_prefix, matches_update_target};
    use std::path::PathBuf;

    #[test]
    fn server_image_prefix_matches_both_yiime_and_legacy_yima() {
        assert!(is_server_image_prefix("YiIMEServer.exe"));
        assert!(is_server_image_prefix("yiimeserver.exe.old"));
        assert!(is_server_image_prefix("YiIMEServer-bak.exe"));
        assert!(is_server_image_prefix("YimaServer.exe"));
        assert!(!is_server_image_prefix("YiIMEConfig.exe"));
        assert!(!is_server_image_prefix("YiIME.exe"));
    }

    #[test]
    fn update_target_matches_current_renamed_and_ignores_unrelated_images() {
        let dir = std::env::temp_dir().join(format!("yima-upd-target-{}", std::process::id()));
        let other = std::env::temp_dir().join(format!("yima-upd-other-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        let cur = dir.join("YiIMEServer.exe");
        let bak = dir.join("YiIMEServer.exe.old");
        let old_ver = dir.join("YiIMEServer-old.exe");
        let cfg = dir.join("YiIMEConfig.exe");
        let unrelated = other.join("YiIMEServer.exe");
        for p in [&cur, &bak, &old_ver, &cfg, &unrelated] {
            std::fs::write(p, b"").unwrap();
        }
        let targets: Vec<PathBuf> = vec![std::fs::canonicalize(&cur).unwrap()];
        assert!(matches_update_target(&cur, &targets));
        assert!(matches_update_target(&bak, &targets));
        assert!(matches_update_target(&old_ver, &targets));
        assert!(!matches_update_target(&cfg, &targets));
        assert!(!matches_update_target(&unrelated, &targets));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&other);
    }
}
