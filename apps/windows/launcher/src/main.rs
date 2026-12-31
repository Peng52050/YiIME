//! YiIME 便携版主控程序（`YiIME.exe`）：
//! - 双击（无参数）：显示轻量原生控制窗口，实时展示 TSF 注册状态与 `YiIMEServer.exe` 运行状态，
//!   一键完成输入法注册加载、服务启停、打开 `YiIMEConfig.exe`、停用卸载。
//! - 命令行：`--register` / `--unregister` / `--start` / `--stop` / `--settings`。
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod owned_process;

#[cfg(windows)]
#[path = "../../lifecycle_events.rs"]
mod lifecycle_events;

#[cfg(windows)]
mod operations;

#[cfg(windows)]
mod rm_locks;

#[cfg(windows)]
mod app {
    use crate::operations::{InstallOperation, PanelJob};
    use std::ffi::c_void;
    use std::path::{Path, PathBuf};
    use std::process::{Command, ExitCode};
    use std::sync::{Mutex, OnceLock};

    use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        COLOR_WINDOW, CreateFontW, FONT_CHARSET, FONT_CLIP_PRECISION, FONT_OUTPUT_PRECISION,
        FONT_QUALITY, FW_NORMAL, FW_SEMIBOLD, HBRUSH, HFONT,
    };
    use windows::Win32::Security::{
        GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    use windows::Win32::UI::Shell::{SHELLEXECUTEINFOW, ShellExecuteExW, ShellExecuteW};
    use windows::Win32::UI::WindowsAndMessaging::{
        BS_AUTOCHECKBOX, BS_DEFPUSHBUTTON, BS_PUSHBUTTON, CW_USEDEFAULT, CreateWindowExW,
        DefWindowProcW, DispatchMessageW, GetMessageW, GetSystemMetrics, HMENU, ICON_BIG,
        ICON_SMALL, IDC_ARROW, IDYES, LoadCursorW, LoadIconW, MB_DEFBUTTON2, MB_ICONERROR,
        MB_ICONINFORMATION, MB_ICONQUESTION, MB_OK, MB_YESNO, MSG, MessageBoxW, PostQuitMessage,
        RegisterClassW, SM_CXSCREEN, SM_CYSCREEN, SW_SHOW, SW_SHOWNORMAL, SendMessageW, SetTimer,
        SetWindowTextW, ShowWindow, TranslateMessage, WINDOW_EX_STYLE, WM_CLOSE, WM_COMMAND,
        WM_DESTROY, WM_SETFONT, WM_TIMER, WNDCLASSW, WS_CAPTION, WS_CHILD, WS_MINIMIZEBOX,
        WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
    };
    use windows::core::{HSTRING, PCWSTR, w};

    const CLSID_INPROC_KEY: &str = r"CLSID\{4FDCA82D-E923-49BF-9E75-BB906B93B8BB}\InprocServer32";
    const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const RUN_VALUE: &str = "YiIMEServer";
    const BM_GETCHECK: u32 = 0x00F0;
    const BM_SETCHECK: u32 = 0x00F1;
    const BST_CHECKED: usize = 1;

    const ID_BTN_REGISTER: isize = 1001;
    const ID_BTN_SETTINGS: isize = 1002;
    const ID_BTN_RESTART: isize = 1003;
    const ID_BTN_UNREGISTER: isize = 1004;
    const ID_CHK_AUTOSTART: isize = 1005;
    const ID_BTN_HOOK_MODE: isize = 1006;
    const ID_CHK_STARTUP_DIR: isize = 1007;
    const ID_BTN_OPEN_STARTUP: isize = 1008;
    const ID_BTN_DEFENDER_EXCL: isize = 1009;
    const TIMER_REFRESH: usize = 1;

    struct UiHandles {
        status_tsf: isize,
        status_srv: isize,
        status_op: isize,
        chk_autostart: isize,
        chk_startup_dir: isize,
    }

    static UI: OnceLock<UiHandles> = OnceLock::new();
    static OP_STATUS: Mutex<Option<String>> = Mutex::new(None);

    fn set_op_status(text: impl Into<String>) {
        if let Ok(mut guard) = OP_STATUS.lock() {
            *guard = Some(text.into());
        }
    }

    fn is_elevated() -> bool {
        let mut token = HANDLE::default();
        // SAFETY: `GetCurrentProcess()` returns a pseudo-handle valid for the lifetime of the process; `token` is initialized on success.
        if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }.is_err() {
            return false;
        }
        let mut elev = TOKEN_ELEVATION::default();
        let mut len = 0u32;
        let ok = unsafe {
            GetTokenInformation(
                token,
                TokenElevation,
                Some((&mut elev as *mut TOKEN_ELEVATION).cast::<c_void>()),
                std::mem::size_of::<TOKEN_ELEVATION>() as u32,
                &mut len,
            )
        }
        .is_ok();
        // SAFETY: `token` was successfully opened by `OpenProcessToken` and is closed exactly once before returning.
        let _ = unsafe { CloseHandle(token) };
        ok && elev.TokenIsElevated != 0
    }

    /// 以管理员权限重新拉起自身。返回 `Some(true)` 表示提权进程已启动；
    /// `None` 表示用户取消 UAC；`Some(false)` 表示拉起失败。
    fn relaunch_elevated(params: &str) -> Option<bool> {
        let exe = std::env::current_exe().ok()?;
        let dir = exe.parent()?;
        let file = HSTRING::from(exe.as_os_str());
        let args = HSTRING::from(params);
        let cwd = HSTRING::from(dir.as_os_str());
        let mut sei = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: windows::Win32::UI::Shell::SEE_MASK_DEFAULT,
            lpVerb: w!("runas"),
            lpFile: PCWSTR(file.as_ptr()),
            lpParameters: PCWSTR(args.as_ptr()),
            lpDirectory: PCWSTR(cwd.as_ptr()),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        if let Err(error) = unsafe { ShellExecuteExW(&mut sei) } {
            const ERROR_CANCELLED: i32 = 1223;
            if error.code().0 & 0xFFFF == ERROR_CANCELLED {
                return None;
            }
            return Some(false);
        }
        Some(true)
    }

    #[derive(PartialEq, Eq)]
    enum RegisterOutcome {
        Failed,
        ServiceNotStarted,
        ServiceReady,
    }

    fn panel_operation(run: impl FnOnce() + Send + 'static) {
        let Some(job) = PanelJob::begin() else { return };
        if std::thread::Builder::new()
            .name("yiime-launcher".into())
            .spawn(move || {
                let _job = job;
                let Some(_operation) = InstallOperation::try_begin() else {
                    msg_err("另一份逸码正在操作，请稍后再试。");
                    return;
                };
                run();
            })
            .is_err()
        {
            msg_err("无法启动操作，请重试。");
        }
    }

    pub fn run() -> ExitCode {
        let args: Vec<String> = std::env::args().skip(1).collect();
        if let Some(cmd) = args.first().map(String::as_str) {
            let _operation = if matches!(
                cmd,
                "--register"
                    | "--enable"
                    | "--unregister"
                    | "--disable"
                    | "--start"
                    | "--serve"
                    | "--stop"
                    | "--hook"
                    | "--hook-mode"
                    | "--deploy"
                    | "--autostart-on"
                    | "--autostart-off"
            ) {
                let Some(operation) = InstallOperation::try_begin() else {
                    return ExitCode::FAILURE;
                };
                Some(operation)
            } else {
                None
            };
            return match cmd {
                "--register" | "--enable" => {
                    if register_and_start() == RegisterOutcome::ServiceReady {
                        ExitCode::SUCCESS
                    } else {
                        ExitCode::FAILURE
                    }
                }
                "--unregister" | "--disable" => {
                    if unregister_and_release(false) {
                        ExitCode::SUCCESS
                    } else {
                        ExitCode::FAILURE
                    }
                }
                "--start" | "--serve" => {
                    if run_server(&[]) {
                        ExitCode::SUCCESS
                    } else {
                        ExitCode::FAILURE
                    }
                }
                "--stop" => {
                    if stop_server() {
                        ExitCode::SUCCESS
                    } else {
                        ExitCode::FAILURE
                    }
                }
                "--hook" | "--hook-mode" => {
                    if start_hook_mode(false) {
                        ExitCode::SUCCESS
                    } else {
                        ExitCode::FAILURE
                    }
                }
                "--deploy" => {
                    if run_server_wait(&["--deploy"]) {
                        ExitCode::SUCCESS
                    } else {
                        ExitCode::FAILURE
                    }
                }
                "--settings" | "--config" => {
                    if open_config() {
                        ExitCode::SUCCESS
                    } else {
                        ExitCode::FAILURE
                    }
                }
                "--autostart-on" => {
                    if set_autostart(true) {
                        ExitCode::SUCCESS
                    } else {
                        ExitCode::FAILURE
                    }
                }
                "--autostart-off" => {
                    if set_autostart(false) {
                        ExitCode::SUCCESS
                    } else {
                        ExitCode::FAILURE
                    }
                }
                "--elevated-launch" => show_panel(false),
                "--elevated-register" => show_panel(true),
                _ => show_panel(false),
            };
        }
        // 默认打开控制中心：不主动请求管理员权限、不自动注册 TSF，由用户点击按钮后按需提权操作。
        show_panel(false)
    }

    /// 供显式需要管理员权限的注册流程调用。
    #[allow(dead_code)]
    fn launch_panel_with_auto_reinstall() -> ExitCode {
        if !is_elevated() {
            match relaunch_elevated("--elevated-launch") {
                Some(true) => return ExitCode::SUCCESS,
                None => {
                    set_op_status("操作状态：已取消管理员授权，未自动重新注册");
                    return show_panel(false);
                }
                Some(false) => {
                    set_op_status("操作状态：请求管理员权限失败，可重试或使用免注册模式");
                    return show_panel(false);
                }
            }
        }
        show_panel(true)
    }

    fn bin_dir() -> Option<PathBuf> {
        let root = std::env::current_exe().ok()?.parent()?.to_path_buf();
        let sub = root.join("bin");
        if sub.join("YiIMEServer.exe").is_file() || sub.join("yiime_tsf.dll").is_file() {
            Some(sub)
        } else {
            Some(root)
        }
    }

    fn server_exe() -> Option<PathBuf> {
        let p = bin_dir()?.join("YiIMEServer.exe");
        p.is_file().then_some(p)
    }

    fn config_exe() -> Option<PathBuf> {
        let p = bin_dir()?.join("YiIMEConfig.exe");
        p.is_file().then_some(p)
    }

    fn tsf_dll() -> Option<PathBuf> {
        let p = bin_dir()?.join("yiime_tsf.dll");
        p.is_file().then_some(p)
    }

    fn registered_dll_path() -> Option<PathBuf> {
        let key = windows_registry::CLASSES_ROOT.open(CLSID_INPROC_KEY).ok()?;
        let current = key.get_string("").ok()?;
        let trimmed = current.trim();
        (!trimmed.is_empty()).then(|| PathBuf::from(trimmed))
    }

    fn is_tsf_registered() -> bool {
        let Some(expected) = tsf_dll() else {
            return false;
        };
        let Some(current) = registered_dll_path() else {
            return false;
        };
        match (
            std::fs::canonicalize(&current),
            std::fs::canonicalize(&expected),
        ) {
            (Ok(a), Ok(b)) => a
                .to_string_lossy()
                .eq_ignore_ascii_case(&b.to_string_lossy()),
            _ => current
                .to_string_lossy()
                .eq_ignore_ascii_case(&expected.to_string_lossy()),
        }
    }

    fn autostart_matches(value: &str, expected: &Path) -> bool {
        let value = value.trim();
        let path = if let Some(rest) = value.strip_prefix('"') {
            let Some((exe, args)) = rest.split_once('"') else {
                return false;
            };
            let args = args.trim();
            if !args.is_empty() && args != "--serve-only" {
                return false;
            }
            exe
        } else {
            let (exe, args) = value
                .split_once("--serve-only")
                .map_or((value, ""), |(e, a)| (e.trim(), a.trim()));
            if !args.is_empty() {
                return false;
            }
            exe
        };
        if !Path::new(path).is_absolute() || path.contains('"') {
            return false;
        }
        match (std::fs::canonicalize(path), std::fs::canonicalize(expected)) {
            (Ok(a), Ok(b)) => a.as_os_str().eq_ignore_ascii_case(b.as_os_str()),
            _ => Path::new(path)
                .as_os_str()
                .eq_ignore_ascii_case(expected.as_os_str()),
        }
    }

    fn is_autostart_enabled() -> bool {
        let Some(expected) = server_exe() else {
            return false;
        };
        windows_registry::CURRENT_USER
            .open(RUN_KEY)
            .and_then(|key| key.get_string(RUN_VALUE))
            .is_ok_and(|value| autostart_matches(&value, &expected))
    }

    fn set_autostart(enable: bool) -> bool {
        let Some(expected) = server_exe() else {
            msg_err("未找到 bin\\YiIMEServer.exe，无法配置开机自启。");
            return false;
        };
        let key = match windows_registry::CURRENT_USER.open(RUN_KEY) {
            Ok(_) => windows_registry::CURRENT_USER.create(RUN_KEY),
            Err(error) if missing_registry_value(&error) && !enable => return true,
            Err(error) if missing_registry_value(&error) => {
                windows_registry::CURRENT_USER.create(RUN_KEY)
            }
            Err(error) => Err(error),
        };
        let Ok(key) = key else {
            msg_err("无法访问当前用户的开机启动项。");
            return false;
        };
        let cmd = format!("\"{}\" --serve-only", expected.display());
        if enable {
            key.set_string(RUN_VALUE, cmd).is_ok()
        } else {
            match key.get_string(RUN_VALUE) {
                Ok(_) => key.remove_value(RUN_VALUE).is_ok(),
                Err(error) if missing_registry_value(&error) => true,
                Err(_) => false,
            }
        }
    }

    fn startup_dir() -> Option<PathBuf> {
        let appdata = std::env::var_os("APPDATA")?;
        Some(
            PathBuf::from(appdata)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs")
                .join("Startup"),
        )
    }

    fn startup_lnk_path() -> Option<PathBuf> {
        Some(startup_dir()?.join("YiIME.lnk"))
    }

    fn is_startup_dir_enabled() -> bool {
        startup_lnk_path().is_some_and(|p| p.is_file())
    }

    fn set_startup_dir(enable: bool) -> bool {
        let Some(lnk) = startup_lnk_path() else {
            msg_err("无法定位当前用户的 Windows 自启动目录（APPDATA 未设置）。");
            return false;
        };
        if !enable {
            if lnk.exists() {
                return std::fs::remove_file(&lnk).is_ok();
            }
            return true;
        }
        let Some(exe) = server_exe() else {
            msg_err("未找到 bin\\YiIMEServer.exe，无法创建自启动快捷方式。");
            return false;
        };
        let Some(dir) = exe.parent() else {
            return false;
        };
        if let Some(parent) = lnk.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let esc = |s: &str| s.replace('\'', "''");
        let script = format!(
            "$ws=New-Object -ComObject WScript.Shell; $s=$ws.CreateShortcut('{}'); $s.TargetPath='{}'; $s.Arguments='--serve-only'; $s.WorkingDirectory='{}'; $s.Description='YiIME Background Server'; $s.Save()",
            esc(&lnk.to_string_lossy()),
            esc(&exe.to_string_lossy()),
            esc(&dir.to_string_lossy()),
        );
        let ps_exe = std::env::var_os("SystemRoot")
            .map(|r| {
                Path::new(&r)
                    .join("System32")
                    .join("WindowsPowerShell")
                    .join("v1.0")
                    .join("powershell.exe")
            })
            .unwrap_or_else(|| PathBuf::from("powershell.exe"));
        Command::new(&ps_exe)
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &script])
            .status()
            .is_ok_and(|s| s.success() && lnk.is_file())
    }

    fn open_startup_dir() {
        if let Some(dir) = startup_dir() {
            let _ = std::fs::create_dir_all(&dir);
            let file = HSTRING::from(dir.as_os_str());
            unsafe {
                let _ = ShellExecuteW(
                    None,
                    w!("open"),
                    &file,
                    PCWSTR::null(),
                    PCWSTR::null(),
                    SW_SHOWNORMAL,
                );
            }
        }
    }

    fn add_defender_exclusion() {
        let Some(root) = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
        else {
            return;
        };
        let esc = root.to_string_lossy().replace('\'', "''");
        let args = format!(
            "-NoProfile -WindowStyle Hidden -Command \"Add-MpPreference -ExclusionPath '{}'\"",
            esc
        );
        let ps_exe = std::env::var_os("SystemRoot")
            .map(|r| {
                Path::new(&r)
                    .join("System32")
                    .join("WindowsPowerShell")
                    .join("v1.0")
                    .join("powershell.exe")
            })
            .unwrap_or_else(|| PathBuf::from("powershell.exe"));
        let ok = if is_elevated() {
            Command::new(&ps_exe)
                .args([
                    "-NoProfile",
                    "-WindowStyle",
                    "Hidden",
                    "-Command",
                    &format!("Add-MpPreference -ExclusionPath '{esc}'"),
                ])
                .status()
                .is_ok_and(|s| s.success())
        } else {
            let params = HSTRING::from(args);
            let mut info = SHELLEXECUTEINFOW {
                cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
                fMask: windows::Win32::UI::Shell::SEE_MASK_NOCLOSEPROCESS,
                lpVerb: w!("runas"),
                lpFile: w!("powershell.exe"),
                lpParameters: PCWSTR(params.as_ptr()),
                nShow: SW_SHOWNORMAL.0,
                ..Default::default()
            };
            unsafe {
                ShellExecuteExW(&mut info).is_ok() && !info.hProcess.is_invalid() && {
                    let mut code = 1u32;
                    let _ = windows::Win32::System::Threading::WaitForSingleObject(
                        info.hProcess,
                        15_000,
                    );
                    let ok = windows::Win32::System::Threading::GetExitCodeProcess(
                        info.hProcess,
                        &mut code,
                    )
                    .is_ok()
                        && code == 0;
                    let _ = windows::Win32::Foundation::CloseHandle(info.hProcess);
                    ok
                }
            }
        };
        if ok {
            set_op_status("操作状态：已请求将便携版目录加入 Windows Defender 排除项");
            msg_info(&format!(
                "已将目录加入 Windows Defender 排除项（防误删 yiime_tsf.dll）：\n{}",
                root.display()
            ));
        } else {
            msg_err("添加排除项失败或已取消管理员授权。");
        }
    }

    fn ensure_tsf_dll_backup_or_restore() {
        let Some(bin) = bin_dir() else { return };
        let dll = bin.join("yiime_tsf.dll");
        let Some(root) = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
        else {
            return;
        };
        let bak_dir = root.join("data").join("backup");
        let bak = bak_dir.join("yiime_tsf.dll.bak");
        if dll.is_file() {
            let _ = crate::rm_locks::clear_pending_delete_on_reboot(&dll);
            let stamp = |p: &Path| {
                std::fs::metadata(p)
                    .ok()
                    .map(|m| (m.len(), m.modified().ok()))
            };
            if stamp(&dll) != stamp(&bak) {
                let _ = std::fs::create_dir_all(&bak_dir);
                let _ = std::fs::copy(&dll, &bak);
            }
        } else if bak.is_file() {
            if std::fs::copy(&bak, &dll).is_ok() {
                set_op_status("操作状态：检测到 yiime_tsf.dll 缺失，已从本地备份自动恢复");
            }
        } else {
            set_op_status("操作状态：警告——bin\\yiime_tsf.dll 缺失，可能被杀软隔离！");
        }
        // 检查 OneDrive 目录提醒（仅在 DLL 带有脱机/按需下载云占位属性时提示）
        let root_str = root.to_string_lossy().to_ascii_lowercase();
        if root_str.contains("onedrive") {
            use std::os::windows::fs::MetadataExt;
            const FILE_ATTRIBUTE_OFFLINE: u32 = 0x0000_1000;
            const FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;
            let dll_offline = std::fs::metadata(&dll).is_ok_and(|meta| {
                let attrs = meta.file_attributes();
                attrs & (FILE_ATTRIBUTE_OFFLINE | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS) != 0
            });
            if dll_offline {
                set_op_status("操作状态：OneDrive 路径建议设为「始终保留在此设备上」");
            }
        }
    }

    #[cfg(test)]
    #[test]
    fn autostart_matches_serve_only_and_rejects_other_arguments() {
        let expected = Path::new(r"C:\Apps\Yima\bin\YiIMEServer.exe");
        assert!(autostart_matches(
            r#""c:\apps\yima\bin\yiimeserver.exe""#,
            expected
        ));
        assert!(autostart_matches(
            r#""C:\Apps\Yima\bin\YiIMEServer.exe" --serve-only"#,
            expected
        ));
        assert!(!autostart_matches(
            r#""D:\Apps\Yima\bin\YiIMEServer.exe""#,
            expected
        ));
        assert!(!autostart_matches(
            r#""C:\Apps\Yima\bin\YiIMEServer.exe" --hook-mode"#,
            expected
        ));
        assert!(!autostart_matches("YiIMEServer.exe", expected));
    }

    fn missing_registry_value(error: &windows::core::Error) -> bool {
        matches!(error.code().0 as u32, 0x8007_0002 | 0x8007_0003)
    }

    fn service_status() -> crate::owned_process::Status {
        use crate::owned_process::Status;
        server_exe().map_or(Status::Missing, |exe| crate::owned_process::status(&exe))
    }

    fn start_hook_mode(show_guide: bool) -> bool {
        let ok = stop_server() && run_server(&["--hook-mode"]);
        if ok && show_guide {
            msg_info(
                "已启动「免注册临时模式」（无需管理员权限，不写注册表）。\n\n\
                 • 请保持系统输入法为英文状态，即可直接中文打字；\n\
                 • 单击 Shift 切换中/英文；停止服务会退出临时模式；\n\
                 • 注：受 Windows 安全机制限制，此模式无法在管理员权限窗口中使用。",
            );
        }
        ok
    }

    fn run_server(args: &[&str]) -> bool {
        let Some(exe) = server_exe() else {
            msg_err("未找到 bin\\YiIMEServer.exe，请确认便携包目录完整。");
            return false;
        };
        let mut cmd = Command::new(&exe);
        if let Some(dir) = exe.parent() {
            cmd.current_dir(dir);
        }
        use crate::owned_process::{Status, await_ready};
        let required = if args.contains(&"--hook-mode") {
            Status::Hook
        } else {
            Status::Tsf
        };
        match service_status() {
            status if status == required => return true,
            Status::Missing => {}
            _ => {
                msg_err(
                    "本目录的后台服务已存在，但启动尚未确认或模式不同。请先停止服务，再重新启动。",
                );
                return false;
            }
        }
        match cmd
            .arg("--serve-only")
            .arg("--restart-wait")
            .args(args)
            .spawn()
            .and_then(|mut child| await_ready(&mut child, required))
        {
            Ok(()) => true,
            Err(error) => {
                msg_err(&error.to_string());
                false
            }
        }
    }

    fn collect_old_server_paths() -> Vec<PathBuf> {
        let mut extras = Vec::new();
        if let Some(old_dll) = registered_dll_path()
            && let Some(dir) = old_dll.parent()
        {
            let sibling = dir.join("YiIMEServer.exe");
            if sibling.is_absolute() {
                extras.push(sibling);
            }
        }
        extras
    }

    fn register_and_start() -> RegisterOutcome {
        set_op_status("操作状态：正在清理旧服务与旧注册信息…");
        let old_servers = collect_old_server_paths();
        if let Some(exe) = server_exe()
            && let Err(error) = crate::owned_process::stop_for_update(&exe, &old_servers)
        {
            set_op_status(format!("操作状态：清理旧服务失败：{error}"));
            return RegisterOutcome::Failed;
        }
        set_op_status("操作状态：正在全新注册输入法并重建状态栏图标…");
        if !run_server_wait(&["--register-portable", "--register-only", "--silent"]) {
            set_op_status("操作状态：TSF 全新注册失败（请检查管理员权限或杀软拦截）");
            return RegisterOutcome::Failed;
        }
        crate::rm_locks::release_com_and_broadcast();
        set_op_status("操作状态：正在启动新版后台服务并刷新状态栏…");
        if run_server(&[]) {
            set_op_status("操作状态：已完成旧服务清理、全新注册与状态栏刷新");
            RegisterOutcome::ServiceReady
        } else {
            set_op_status("操作状态：已完成注册，但后台服务启动失败");
            RegisterOutcome::ServiceNotStarted
        }
    }

    fn run_server_wait(args: &[&str]) -> bool {
        let Some(exe) = server_exe() else {
            msg_err("未找到 bin\\YiIMEServer.exe，请确认便携包目录完整。");
            return false;
        };
        let mut cmd = Command::new(&exe);
        if let Some(dir) = exe.parent() {
            cmd.current_dir(dir);
        }
        cmd.args(args).status().is_ok_and(|s| s.success())
    }

    fn stop_server() -> bool {
        let Some(exe) = server_exe() else {
            msg_err("未找到本目录的后台服务程序。");
            return false;
        };
        match crate::owned_process::stop(&exe) {
            Ok(()) => true,
            Err(error) => {
                msg_err(&error.to_string());
                false
            }
        }
    }

    /// 只注销本目录的 TSF 注册，不关闭任何占用 DLL 的第三方程序。
    fn unregister_and_release(show_dialog: bool) -> bool {
        if show_dialog {
            let confirm = HSTRING::from(
                "确定要停用并卸载逸输入法吗？\n\n点击「是」将注销输入法并停止逸输入法后台服务（不会关闭您的其他应用）。",
            );
            let ans = unsafe {
                MessageBoxW(
                    None,
                    &confirm,
                    w!("逸输入法 (YiIME)"),
                    MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
                )
            };
            if ans != IDYES {
                return false;
            }
        }
        let ok = run_server_wait(&["--unregister-portable", "--silent"]);
        if !ok {
            if show_dialog {
                msg_err("未能注销当前目录的逸输入法。未关闭任何程序。");
            }
            return false;
        }
        crate::rm_locks::release_com_and_broadcast();
        if !stop_server() {
            if show_dialog {
                msg_err("已注销当前目录的逸输入法，但未能停止其后台服务。");
            }
            return false;
        }
        if let Some(dll) = tsf_dll() {
            let mut locks = crate::rm_locks::query_with_retry(&dll);
            if !locks.is_empty() && show_dialog && crate::rm_locks::has_explorer_lock(&locks) {
                let list = crate::rm_locks::format_locks(&locks);
                let ask = HSTRING::from(format!(
                    "已注销并停止服务，但以下程序仍占用 yiime_tsf.dll：\n\n{list}\n\n检测到资源管理器占用，是否一键重启资源管理器以尝试立即释放？"
                ));
                let choice =
                    unsafe { MessageBoxW(None, &ask, w!("yima"), MB_YESNO | MB_ICONQUESTION) };
                if choice == IDYES {
                    let _ = crate::rm_locks::restart_explorer();
                    locks = crate::rm_locks::query_with_retry(&dll);
                }
            }
            if !locks.is_empty() {
                if show_dialog {
                    let list = crate::rm_locks::format_locks(&locks);
                    let info = format!(
                        "已注销当前目录的逸输入法。\n\n以下程序仍在占用 yiime_tsf.dll：\n\n{list}\n\n请关闭上述程序或注销重启即可释放；便携版已禁止在重启时自动删除自身 DLL，以防下次开机后任务栏「中」消失。"
                    );
                    msg_info(&info);
                }
                return true;
            }
        }
        if show_dialog {
            msg_info("已停用并彻底注销当前目录的逸码，DLL 已无进程占用。");
        }
        true
    }

    fn msg_info(text: &str) {
        let body = HSTRING::from(text);
        unsafe {
            MessageBoxW(None, &body, w!("yima"), MB_OK | MB_ICONINFORMATION);
        }
    }

    fn open_config() -> bool {
        let Some(exe) = config_exe() else {
            msg_err("未找到 bin\\YiIMEConfig.exe，请确认便携包目录完整。");
            return false;
        };
        let file = HSTRING::from(exe.as_os_str());
        let dir = exe.parent().map(|d| HSTRING::from(d.as_os_str()));
        let dir_ptr = dir.as_ref().map_or(PCWSTR::null(), |s| PCWSTR(s.as_ptr()));
        let ret = unsafe {
            ShellExecuteW(
                None,
                w!("open"),
                &file,
                PCWSTR::null(),
                dir_ptr,
                SW_SHOWNORMAL,
            )
        };
        if (ret.0 as isize) <= 32 {
            msg_err(&format!(
                "启动 bin\\YiIMEConfig.exe 失败（错误码 {}）。",
                ret.0 as isize
            ));
            return false;
        }
        true
    }

    fn msg_err(text: &str) {
        let body = HSTRING::from(text);
        unsafe {
            MessageBoxW(None, &body, w!("yima"), MB_OK | MB_ICONERROR);
        }
    }

    fn refresh_status() {
        let Some(ui) = UI.get() else {
            return;
        };
        let tsf_text = if is_tsf_registered() {
            "系统输入法 (TSF)：已注册启用"
        } else {
            "系统输入法 (TSF)：未注册（点击下方按钮启用）"
        };
        use crate::owned_process::Status;
        let srv_text = if PanelJob::busy() {
            "后台服务 (YiIMEServer)：正在处理，请稍候"
        } else {
            match service_status() {
                Status::Tsf => "后台服务 (YiIMEServer)：已就绪",
                Status::Hook => "后台服务 (YiIMEServer)：已就绪（免注册临时模式）",
                Status::Pending => "后台服务 (YiIMEServer)：进程存在，未确认就绪",
                Status::Missing => "后台服务 (YiIMEServer)：未运行",
            }
        };
        let op_text = OP_STATUS
            .lock()
            .ok()
            .and_then(|guard| guard.clone())
            .unwrap_or_else(|| "操作状态：就绪".to_owned());
        unsafe {
            let _ = SetWindowTextW(HWND(ui.status_tsf as *mut _), &HSTRING::from(tsf_text));
            let _ = SetWindowTextW(HWND(ui.status_srv as *mut _), &HSTRING::from(srv_text));
            let _ = SetWindowTextW(HWND(ui.status_op as *mut _), &HSTRING::from(op_text));
            let checked = if is_autostart_enabled() {
                BST_CHECKED
            } else {
                0
            };
            SendMessageW(
                HWND(ui.chk_autostart as *mut _),
                BM_SETCHECK,
                Some(WPARAM(checked)),
                Some(LPARAM(0)),
            );
            let s_checked = if is_startup_dir_enabled() {
                BST_CHECKED
            } else {
                0
            };
            SendMessageW(
                HWND(ui.chk_startup_dir as *mut _),
                BM_SETCHECK,
                Some(WPARAM(s_checked)),
                Some(LPARAM(0)),
            );
        }
    }

    fn make_font(height: i32, bold: bool) -> HFONT {
        unsafe {
            CreateFontW(
                height,
                0,
                0,
                0,
                if bold {
                    FW_SEMIBOLD.0 as i32
                } else {
                    FW_NORMAL.0 as i32
                },
                0,
                0,
                0,
                FONT_CHARSET(1),
                FONT_OUTPUT_PRECISION(0),
                FONT_CLIP_PRECISION(0),
                FONT_QUALITY(5),
                0,
                w!("Microsoft YaHei UI"),
            )
        }
    }

    fn set_font(hwnd: HWND, font: HFONT) {
        unsafe {
            SendMessageW(
                hwnd,
                WM_SETFONT,
                Some(WPARAM(font.0 as usize)),
                Some(LPARAM(1)),
            );
        }
    }

    fn show_panel(auto_reinstall: bool) -> ExitCode {
        let instance = unsafe { GetModuleHandleW(None) }.unwrap_or_default();
        let class_name = w!("YiIMELauncherWindow");
        let icon = unsafe {
            LoadIconW(
                Some(instance.into()),
                PCWSTR(std::ptr::without_provenance::<u16>(1)),
            )
        }
        .ok();

        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: instance.into(),
            hIcon: icon.unwrap_or_default(),
            hCursor: unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap_or_default(),
            hbrBackground: HBRUSH((COLOR_WINDOW.0 + 1) as *mut _),
            lpszClassName: class_name,
            ..Default::default()
        };
        unsafe { RegisterClassW(&wc) };

        let width = 410;
        let height = 456;
        let x = (unsafe { GetSystemMetrics(SM_CXSCREEN) } - width) / 2;
        let y = (unsafe { GetSystemMetrics(SM_CYSCREEN) } - height) / 2;

        let Ok(hwnd) = (unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class_name,
                w!("逸输入法 (YiIME) 便携版控制中心"),
                WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_VISIBLE,
                if x > 0 { x } else { CW_USEDEFAULT },
                if y > 0 { y } else { CW_USEDEFAULT },
                width,
                height,
                None,
                None,
                Some(instance.into()),
                None,
            )
        }) else {
            return ExitCode::FAILURE;
        };

        if let Some(ico) = icon {
            unsafe {
                SendMessageW(
                    hwnd,
                    0x0080,
                    Some(WPARAM(ICON_BIG as usize)),
                    Some(LPARAM(ico.0 as isize)),
                );
                SendMessageW(
                    hwnd,
                    0x0080,
                    Some(WPARAM(ICON_SMALL as usize)),
                    Some(LPARAM(ico.0 as isize)),
                );
            }
        }

        let title_font = make_font(-20, true);
        let body_font = make_font(-15, false);

        unsafe {
            if let Ok(lbl) = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!("逸输入法 (YiIME) 便携版"),
                WS_CHILD | WS_VISIBLE,
                24,
                18,
                350,
                28,
                Some(hwnd),
                None,
                Some(instance.into()),
                None,
            ) {
                set_font(lbl, title_font);
            }

            let status_tsf = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!("系统输入法 (TSF)：检测中…"),
                WS_CHILD | WS_VISIBLE,
                24,
                56,
                350,
                22,
                Some(hwnd),
                None,
                Some(instance.into()),
                None,
            )
            .unwrap_or_default();
            set_font(status_tsf, body_font);

            let status_srv = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!("后台服务 (YiIMEServer)：检测中…"),
                WS_CHILD | WS_VISIBLE,
                24,
                82,
                350,
                22,
                Some(hwnd),
                None,
                Some(instance.into()),
                None,
            )
            .unwrap_or_default();
            set_font(status_srv, body_font);

            let status_op = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!("操作状态：准备中…"),
                WS_CHILD | WS_VISIBLE,
                24,
                108,
                356,
                22,
                Some(hwnd),
                None,
                Some(instance.into()),
                None,
            )
            .unwrap_or_default();
            set_font(status_op, body_font);

            let chk_autostart = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("BUTTON"),
                w!("系统启动时自动加载（注册表 Run，--serve-only）"),
                WS_CHILD
                    | WS_VISIBLE
                    | WS_TABSTOP
                    | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(BS_AUTOCHECKBOX as u32),
                24,
                300,
                356,
                24,
                Some(hwnd),
                Some(HMENU(ID_CHK_AUTOSTART as *mut _)),
                Some(instance.into()),
                None,
            )
            .unwrap_or_default();
            set_font(chk_autostart, body_font);

            let chk_startup_dir = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("BUTTON"),
                w!("加入系统自启动目录（Startup 快捷方式，推荐）"),
                WS_CHILD
                    | WS_VISIBLE
                    | WS_TABSTOP
                    | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(BS_AUTOCHECKBOX as u32),
                24,
                328,
                356,
                24,
                Some(hwnd),
                Some(HMENU(ID_CHK_STARTUP_DIR as *mut _)),
                Some(instance.into()),
                None,
            )
            .unwrap_or_default();
            set_font(chk_startup_dir, body_font);

            if let Ok(btn_open) = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("BUTTON"),
                w!("打开自启动目录"),
                WS_CHILD
                    | WS_VISIBLE
                    | WS_TABSTOP
                    | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(BS_PUSHBUTTON as u32),
                24,
                362,
                168,
                32,
                Some(hwnd),
                Some(HMENU(ID_BTN_OPEN_STARTUP as *mut _)),
                Some(instance.into()),
                None,
            ) {
                set_font(btn_open, body_font);
            }
            if let Ok(btn_def) = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("BUTTON"),
                w!("Defender 白名单"),
                WS_CHILD
                    | WS_VISIBLE
                    | WS_TABSTOP
                    | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(BS_PUSHBUTTON as u32),
                206,
                362,
                168,
                32,
                Some(hwnd),
                Some(HMENU(ID_BTN_DEFENDER_EXCL as *mut _)),
                Some(instance.into()),
                None,
            ) {
                set_font(btn_def, body_font);
            }

            let _ = UI.set(UiHandles {
                status_tsf: status_tsf.0 as isize,
                status_srv: status_srv.0 as isize,
                status_op: status_op.0 as isize,
                chk_autostart: chk_autostart.0 as isize,
                chk_startup_dir: chk_startup_dir.0 as isize,
            });

            let buttons = [
                ("启用并注册输入法", 24, 148, 168, 40, ID_BTN_REGISTER, true),
                (
                    "打开设置 (YiIMEConfig)",
                    206,
                    148,
                    168,
                    40,
                    ID_BTN_SETTINGS,
                    false,
                ),
                ("启动 / 重启服务", 24, 200, 168, 40, ID_BTN_RESTART, false),
                (
                    "停用并卸载输入法",
                    206,
                    200,
                    168,
                    40,
                    ID_BTN_UNREGISTER,
                    false,
                ),
                (
                    "临时免注册模式（免管理员）",
                    24,
                    252,
                    350,
                    38,
                    ID_BTN_HOOK_MODE,
                    false,
                ),
            ];
            for (label, bx, by, bw, bh, id, primary) in buttons {
                let style = WS_CHILD
                    | WS_VISIBLE
                    | WS_TABSTOP
                    | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(if primary {
                        BS_DEFPUSHBUTTON as u32
                    } else {
                        BS_PUSHBUTTON as u32
                    });
                if let Ok(btn) = CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    w!("BUTTON"),
                    &HSTRING::from(label),
                    style,
                    bx,
                    by,
                    bw,
                    bh,
                    Some(hwnd),
                    Some(HMENU(id as *mut _)),
                    Some(instance.into()),
                    None,
                ) {
                    set_font(btn, body_font);
                }
            }

            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetTimer(Some(hwnd), TIMER_REFRESH, 1500, None);
        }

        ensure_tsf_dll_backup_or_restore();
        if !auto_reinstall && OP_STATUS.lock().ok().and_then(|g| g.clone()).is_none() {
            set_op_status(if is_tsf_registered() {
                "操作状态：就绪（未自动重新注册，按需点击按钮）"
            } else {
                "操作状态：未自动注册，请点击「启用并注册输入法」"
            });
        }
        refresh_status();

        if auto_reinstall {
            panel_operation(|| {
                let result = register_and_start();
                if result == RegisterOutcome::Failed {
                    let body = HSTRING::from(
                        "无法完成系统输入法 (TSF) 全新注册（可能是 yiime_tsf.dll 缺失、被占用或被安全软件拦截）。\n\n是否改用「免注册临时模式」直接启动输入法？",
                    );
                    let fallback =
                        unsafe { MessageBoxW(None, &body, w!("yima"), MB_YESNO | MB_ICONQUESTION) }
                            == IDYES;
                    if fallback {
                        let _ = start_hook_mode(true);
                    }
                }
            });
        }

        let mut msg = MSG::default();
        unsafe {
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        ExitCode::SUCCESS
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_TIMER => {
                refresh_status();
                LRESULT(0)
            }
            WM_COMMAND => {
                let id = (wparam.0 & 0xFFFF) as isize;
                match id {
                    ID_BTN_REGISTER => {
                        if !is_elevated() {
                            match relaunch_elevated("--elevated-register") {
                                Some(true) => {
                                    unsafe { PostQuitMessage(0) };
                                    return LRESULT(0);
                                }
                                None => {
                                    set_op_status("操作状态：已取消管理员授权，未开始注册");
                                    refresh_status();
                                    return LRESULT(0);
                                }
                                Some(false) => {
                                    set_op_status("操作状态：无法拉起管理员进程，将尝试直接注册");
                                }
                            }
                        }
                        panel_operation(|| {
                            let result = register_and_start();
                            if result == RegisterOutcome::ServiceReady {
                                msg_info(
                                    "YiIME 便携版已注册，后台服务已就绪。\n请按 Win + Space 切换到「YiIME」。",
                                );
                            } else if result == RegisterOutcome::ServiceNotStarted {
                                msg_err(
                                    "已注册输入法，但后台服务未能启动。请使用「启动 / 重启服务」重试。",
                                );
                            } else {
                                let body = HSTRING::from(
                                    "无法完成系统输入法 (TSF) 注册（可能是未授予管理员权限、yiime_tsf.dll 缺失或被安全软件拦截）。\n\n是否改用「免注册临时模式」直接启动输入法？（无需管理员、不写注册表，保持系统英文态即可打字）",
                                );
                                let fallback = unsafe {
                                    MessageBoxW(None, &body, w!("yima"), MB_YESNO | MB_ICONQUESTION)
                                } == IDYES;
                                if fallback {
                                    let _ = start_hook_mode(true);
                                }
                            }
                        });
                    }
                    ID_BTN_HOOK_MODE => {
                        panel_operation(|| {
                            let _ = start_hook_mode(true);
                        });
                    }
                    ID_BTN_SETTINGS => {
                        let _ = open_config();
                    }
                    ID_BTN_RESTART => {
                        panel_operation(|| {
                            let old_servers = collect_old_server_paths();
                            if let Some(exe) = server_exe()
                                && let Err(error) =
                                    crate::owned_process::stop_for_update(&exe, &old_servers)
                            {
                                msg_err(&error.to_string());
                                return;
                            }
                            let _ = run_server(&[]);
                        });
                    }
                    ID_BTN_UNREGISTER => {
                        panel_operation(|| {
                            let _ = unregister_and_release(true);
                        });
                    }
                    ID_CHK_AUTOSTART => {
                        if let Some(ui) = UI.get() {
                            let state = unsafe {
                                SendMessageW(
                                    HWND(ui.chk_autostart as *mut _),
                                    BM_GETCHECK,
                                    Some(WPARAM(0)),
                                    Some(LPARAM(0)),
                                )
                            };
                            panel_operation(move || {
                                let _ = set_autostart(state.0 as usize == BST_CHECKED);
                            });
                        }
                    }
                    ID_CHK_STARTUP_DIR => {
                        if let Some(ui) = UI.get() {
                            let state = unsafe {
                                SendMessageW(
                                    HWND(ui.chk_startup_dir as *mut _),
                                    BM_GETCHECK,
                                    Some(WPARAM(0)),
                                    Some(LPARAM(0)),
                                )
                            };
                            panel_operation(move || {
                                let enable = state.0 as usize == BST_CHECKED;
                                if set_startup_dir(enable) {
                                    set_op_status(if enable {
                                        "操作状态：已写入 Windows 自启动目录（YiIME.lnk）"
                                    } else {
                                        "操作状态：已从 Windows 自启动目录清除"
                                    });
                                }
                            });
                        }
                    }
                    ID_BTN_OPEN_STARTUP => {
                        open_startup_dir();
                    }
                    ID_BTN_DEFENDER_EXCL => {
                        panel_operation(|| {
                            add_defender_exclusion();
                        });
                    }
                    _ => {}
                }
                refresh_status();
                LRESULT(0)
            }
            WM_CLOSE => {
                unsafe { PostQuitMessage(0) };
                LRESULT(0)
            }
            WM_DESTROY => {
                unsafe { PostQuitMessage(0) };
                LRESULT(0)
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }
}

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    app::run()
}

#[cfg(not(windows))]
fn main() {}
