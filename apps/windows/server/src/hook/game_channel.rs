//! 免黑名单自动游戏通道 + 15 秒布防状态机 + `WM_CHAR` 兜底（`WBH.4`）：
//! 1. 通过 `EnumProcessModulesEx` 检测前台进程是否加载了 `yiime_tsf.dll`（未加载或被反作弊拦截均视为游戏通道候选）；
//! 2. 未布防时零按键拦截（不抢 `WASD`/技能键），按 `Enter` 或点击 I-beam 光标区域进入 15 秒布防态；
//! 3. 切窗或 60 秒无输入自动撤防；
//! 4. 上屏优先 `SendInput(KEYEVENTF_UNICODE)`，被反作弊/UIPI 拦截（返回 0）时自动逐码元回退 `PostMessageW(hwnd_focus, WM_CHAR, ...)`。

use std::time::{Duration, Instant};

#[cfg(windows)]
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
#[cfg(windows)]
use windows::Win32::UI::Input::KeyboardAndMouse::{INPUT, SendInput};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CHAR};

pub const GAME_ARM_TTL: Duration = Duration::from_secs(15);
pub const GAME_IDLE_TTL: Duration = Duration::from_secs(60);

/// 自动游戏通道的布防与接管状态机（纯状态逻辑，便于单测）。
#[derive(Debug, Default, Clone)]
pub struct GameChannelState {
    armed_until: Option<Instant>,
    active: bool,
    last_activity: Option<Instant>,
    bound_hwnd: isize,
}

impl GameChannelState {
    /// 切窗：立即撤防并退出接管态。
    pub fn on_window_changed(&mut self, hwnd: isize) {
        if self.bound_hwnd != hwnd {
            self.disarm();
            self.bound_hwnd = hwnd;
        }
    }

    /// 撤防并清空接管状态。
    pub fn disarm(&mut self) {
        self.armed_until = None;
        self.active = false;
        self.last_activity = None;
    }

    /// 按 `Enter` 或点击 I-beam 光标进入 15 秒布防态。
    pub fn arm(&mut self, now: Instant) {
        self.armed_until = Some(now + GAME_ARM_TTL);
    }

    /// 判断此刻该按键是否应进入接管（未布防时 `WASD` 等游戏键 100% 透传）。
    pub fn should_intercept(&mut self, now: Instant, is_alnum: bool) -> bool {
        if self.active {
            if self
                .last_activity
                .is_some_and(|at| now.duration_since(at) >= GAME_IDLE_TTL)
            {
                self.disarm();
                return false;
            }
            self.last_activity = Some(now);
            return true;
        }
        if let Some(until) = self.armed_until {
            if now >= until {
                self.disarm();
                return false;
            }
            if is_alnum {
                self.active = true;
                self.armed_until = None;
                self.last_activity = Some(now);
                return true;
            }
        }
        false
    }

    pub fn is_armed(&self) -> bool {
        self.armed_until.is_some()
    }

    pub fn is_active(&self) -> bool {
        self.active
    }
}

/// 枚举前台进程已加载模块，若未包含 `yiime_tsf.dll`（或因反作弊权限无法枚举），判定为游戏通道候选。
#[cfg(windows)]
pub fn process_missing_tsf_dll(pid: u32) -> bool {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::ProcessStatus::{
        EnumProcessModulesEx, GetModuleBaseNameW, LIST_MODULES_ALL,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_VM_READ,
    };

    if pid == 0 {
        return false;
    }
    let Ok(proc_handle) =
        (unsafe { OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, false, pid) })
    else {
        // 反作弊保护进程拒绝读取模块快照：按需要游戏通道兜底。
        return true;
    };
    let mut modules = [windows::Win32::Foundation::HMODULE::default(); 256];
    let mut needed = 0u32;
    let ok = unsafe {
        EnumProcessModulesEx(
            proc_handle,
            modules.as_mut_ptr(),
            std::mem::size_of_val(&modules) as u32,
            &mut needed,
            LIST_MODULES_ALL,
        )
    };
    let missing = if ok.is_err() {
        true
    } else {
        let count = (needed as usize / std::mem::size_of::<windows::Win32::Foundation::HMODULE>())
            .min(modules.len());
        let mut name_buf = [0u16; 128];
        let mut found = false;
        for &module in &modules[..count] {
            let len = unsafe { GetModuleBaseNameW(proc_handle, Some(module), &mut name_buf) };
            if len > 0 {
                let name = String::from_utf16_lossy(&name_buf[..len as usize]).to_ascii_lowercase();
                if name == "yiime_tsf.dll" || name == "yima_tsf.dll" {
                    found = true;
                    break;
                }
            }
        }
        !found
    };
    let _ = unsafe { CloseHandle(proc_handle) };
    missing
}

/// 优先 `SendInput(KEYEVENTF_UNICODE)` 上屏；返回 0（被反作弊/UIPI 拦截）时回退 `PostMessageW(hwnd_focus, WM_CHAR, ...)`。
#[cfg(windows)]
pub fn send_unicode_with_wm_char_fallback(hwnd_focus: HWND, inputs: &[INPUT], text: &str) {
    if inputs.is_empty() {
        return;
    }
    // SAFETY: `inputs` is a valid slice matching `size_of::<INPUT>()`.
    let sent = unsafe { SendInput(inputs, std::mem::size_of::<INPUT>() as i32) };
    if sent == 0 && !hwnd_focus.is_invalid() {
        tracing::debug!("SendInput(unicode) blocked; falling back to WM_CHAR");
        for unit in text.encode_utf16() {
            // SAFETY: posting standard `WM_CHAR` UTF-16 code unit to target focus HWND.
            let _ = unsafe {
                PostMessageW(Some(hwnd_focus), WM_CHAR, WPARAM(unit as usize), LPARAM(0))
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unarmed_game_channel_passes_wasd_through_and_arms_for_15s() {
        let mut st = GameChannelState::default();
        let t0 = Instant::now();
        st.on_window_changed(100);
        assert!(!st.should_intercept(t0, true));

        st.arm(t0);
        assert!(st.is_armed());
        assert!(st.should_intercept(t0 + Duration::from_secs(5), true));
        assert!(st.is_active());

        // 切窗自动撤防
        st.on_window_changed(200);
        assert!(!st.is_active());
        assert!(!st.is_armed());
    }

    #[test]
    fn arm_expires_after_15s_and_idle_expires_after_60s() {
        let mut st = GameChannelState::default();
        let t0 = Instant::now();
        st.arm(t0);
        assert!(!st.should_intercept(t0 + GAME_ARM_TTL + Duration::from_millis(1), true));
        assert!(!st.is_armed());

        st.arm(t0);
        assert!(st.should_intercept(t0 + Duration::from_secs(1), true));
        assert!(!st.should_intercept(t0 + Duration::from_secs(1) + GAME_IDLE_TTL, true));
        assert!(!st.is_active());
    }
}
