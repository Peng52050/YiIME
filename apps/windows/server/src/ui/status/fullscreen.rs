//! 前台是全屏应用（游戏、看视频、演示）时收起状态条，退出全屏再放出来。
//! 按 F11 进全屏不换前台窗口、没有事件可等，状态条显示期间每秒看一次。

use core::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_STYLE, GetClassNameW, GetForegroundWindow, GetShellWindow, GetWindowLongW, GetWindowRect,
    IsZoomed, KillTimer, SW_HIDE, SW_SHOWNA, SetTimer, ShowWindow, WS_CAPTION,
};

/// 状态条窗口上的定时器编号。
pub(super) const TIMER_ID: usize = 1;

const FALLBACK_INTERVAL_MS: u32 = 1000;
const HOOK_BACKSTOP_INTERVAL_MS: u32 = 15_000;

static EVENT_HOOK_ACTIVE: AtomicBool = AtomicBool::new(false);

pub(super) fn set_event_hook_active(active: bool) {
    EVENT_HOOK_ACTIVE.store(active, Ordering::Relaxed);
}

/// 显示状态条，前台正全屏就先收着；钩子就绪时改为 15 秒兜底，否则保持每秒检查。
pub(super) fn show(hwnd: HWND, hidden: &Cell<bool>) {
    let interval = if EVENT_HOOK_ACTIVE.load(Ordering::Relaxed) {
        HOOK_BACKSTOP_INTERVAL_MS
    } else {
        FALLBACK_INTERVAL_MS
    };
    unsafe { SetTimer(Some(hwnd), TIMER_ID, interval, None) };
    hidden.set(false);
    on_timer(hwnd, hidden, false);
    if !hidden.get() {
        let _ = unsafe { ShowWindow(hwnd, SW_SHOWNA) };
    }
}

/// 收起状态条（逸码不在前台 / 关掉了），不再检查。
pub(super) fn hide(hwnd: HWND, hidden: &Cell<bool>) {
    let _ = unsafe { KillTimer(Some(hwnd), TIMER_ID) };
    hidden.set(false);
    let _ = unsafe { ShowWindow(hwnd, SW_HIDE) };
}

/// 每秒一次：进全屏收起，出全屏放回。`defer_reveal` 为真（刚切前台、正在等新窗确认是否用逸码）时暂不放回，
/// 避免退出全屏游戏落到非逸码窗口时状态条先闪现再收起。
pub(super) fn on_timer(hwnd: HWND, hidden: &Cell<bool>, defer_reveal: bool) {
    let fullscreen = foreground_is_fullscreen();
    if fullscreen == hidden.get() {
        return;
    }
    if !fullscreen && defer_reveal {
        return;
    }
    hidden.set(fullscreen);
    let command = if fullscreen { SW_HIDE } else { SW_SHOWNA };
    let _ = unsafe { ShowWindow(hwnd, command) };
}

/// 前台窗口盖满了它所在的整个显示器（连任务栏一起）。带标题栏的最大化窗口不算：
/// 任务栏自动隐藏时它也盖满整屏，但用户要的是照常显示。
fn foreground_is_fullscreen() -> bool {
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_invalid() || is_desktop_shell_window(hwnd) {
        return false;
    }
    let zoomed_with_caption = unsafe { IsZoomed(hwnd) }.as_bool()
        && unsafe { GetWindowLongW(hwnd, GWL_STYLE) } as u32 & WS_CAPTION.0 == WS_CAPTION.0;
    if zoomed_with_caption {
        return false;
    }
    let mut window = RECT::default();
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        if GetWindowRect(hwnd, &mut window).is_err() {
            return false;
        }
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return false;
        }
    }
    let screen = info.rcMonitor;
    window.left <= screen.left
        && window.top <= screen.top
        && window.right >= screen.right
        && window.bottom >= screen.bottom
}

/// 桌面壳窗口（含壁纸/多屏场景的 `WorkerW`）不应误判为全屏游戏而收起状态条。
fn is_desktop_shell_window(hwnd: HWND) -> bool {
    if hwnd == unsafe { GetShellWindow() } {
        return true;
    }
    let mut class = [0u16; 64];
    let len = unsafe { GetClassNameW(hwnd, &mut class) };
    if len <= 0 {
        return false;
    }
    let name = String::from_utf16_lossy(&class[..len as usize]);
    is_desktop_shell_window_class(&name)
}

fn is_desktop_shell_window_class(name: &str) -> bool {
    matches!(name, "Progman" | "WorkerW")
}

#[cfg(test)]
mod tests {
    use super::is_desktop_shell_window_class;

    #[test]
    fn desktop_shell_classes_are_exempt_from_fullscreen() {
        assert!(is_desktop_shell_window_class("Progman"));
        assert!(is_desktop_shell_window_class("WorkerW"));
        assert!(!is_desktop_shell_window_class("Notepad"));
        assert!(!is_desktop_shell_window_class("UnityWndClass"));
    }
}
