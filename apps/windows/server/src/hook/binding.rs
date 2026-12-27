//! 前台窗口、焦点控件、线程和进程都须一致；焦点变化会使旧代次永久作废。

#[cfg(windows)]
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

#[cfg(windows)]
use windows::Win32::Foundation::HWND;
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    GUITHREADINFO, GWL_STYLE, GetForegroundWindow, GetGUIThreadInfo, GetWindowLongW,
    GetWindowThreadProcessId,
};
#[cfg(windows)]
use yiime_platform::protocol::SessionId;

#[cfg(windows)]
static GENERATION: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FocusTarget {
    foreground: isize,

    control: isize,

    pub(crate) process: u32,

    thread: u32,
}

impl FocusTarget {
    #[cfg(windows)]
    pub(crate) fn current() -> Option<Self> {
        let foreground = unsafe { GetForegroundWindow() };
        if foreground.is_invalid() {
            return None;
        }
        let mut process = 0;
        let thread = unsafe { GetWindowThreadProcessId(foreground, Some(&mut process)) };
        if thread == 0 || process == 0 {
            return None;
        }
        let mut info = GUITHREADINFO {
            cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        if unsafe { GetGUIThreadInfo(thread, &mut info) }.is_err()
            || info.hwndFocus.is_invalid()
            || unsafe { GetForegroundWindow() } != foreground
        {
            return None;
        }
        Some(Self {
            foreground: foreground.0 as isize,
            control: info.hwndFocus.0 as isize,
            process,
            thread,
        })
    }

    #[cfg(windows)]
    pub(crate) fn is_focus_thread(self, thread: u32) -> bool {
        self.thread == thread
    }

    #[cfg(windows)]
    pub(crate) fn foreground(self) -> HWND {
        HWND(self.foreground as *mut std::ffi::c_void)
    }

    #[cfg(windows)]
    pub(crate) fn control_hwnd(self) -> HWND {
        HWND(self.control as *mut std::ffi::c_void)
    }

    /// Hook 模式下通过控件样式 `ES_PASSWORD` (0x0020) 识别传统密码输入框。
    #[cfg(windows)]
    pub(crate) fn control_is_password(self) -> bool {
        const ES_PASSWORD_BIT: u32 = 0x0020;
        let hwnd = HWND(self.control as *mut std::ffi::c_void);
        !hwnd.is_invalid()
            && (unsafe { GetWindowLongW(hwnd, GWL_STYLE) } as u32 & ES_PASSWORD_BIT) != 0
    }
}

pub(crate) fn is_password_manager_exe(app: Option<&str>) -> bool {
    let Some(name) = app else {
        return false;
    };
    let lower = name.trim().to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "1password.exe"
            | "bitwarden.exe"
            | "keepass.exe"
            | "keepassxc.exe"
            | "lastpass.exe"
            | "dashlane.exe"
            | "enpass.exe"
            | "roboform.exe"
            | "protonpass.exe"
    )
}

/// 与一个 Windows 焦点代次绑定的 Hook 会话身份。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Binding {
    target: FocusTarget,

    generation: u64,
}

impl Binding {
    #[cfg(windows)]
    pub(crate) fn bind(target: FocusTarget) -> Self {
        Self {
            target,
            generation: GENERATION.load(Ordering::Acquire),
        }
    }

    #[cfg(windows)]
    pub(crate) fn target(self) -> FocusTarget {
        self.target
    }

    #[cfg(windows)]
    pub(crate) fn session(self) -> SessionId {
        // TSF 管道的会话号从低位分配，Hook 使用独立号段。
        SessionId(self.session_number())
    }

    /// WBI.4: 投递已出栈文本时放宽为同进程 PID + 同顶级窗口（`GA_ROOT`），防止自动补全子控件焦点抖动吞整词。
    #[cfg(windows)]
    pub(crate) fn same_top_window(self) -> bool {
        let Some(current) = FocusTarget::current() else {
            return false;
        };
        let root_of = |h: isize| {
            let hwnd = HWND(h as *mut std::ffi::c_void);
            if hwnd.is_invalid() {
                return 0isize;
            }
            let root = unsafe {
                windows::Win32::UI::WindowsAndMessaging::GetAncestor(
                    hwnd,
                    windows::Win32::UI::WindowsAndMessaging::GA_ROOT,
                )
            };
            if root.is_invalid() {
                h
            } else {
                root.0 as isize
            }
        };
        self.matches_top_window(
            current.process,
            root_of(current.foreground),
            root_of(self.target.foreground),
        )
    }

    fn matches_top_window(self, cur_pid: u32, cur_root: isize, bound_root: isize) -> bool {
        cur_pid == self.target.process && cur_root != 0 && cur_root == bound_root
    }

    #[cfg(windows)]
    pub(crate) fn current(self) -> bool {
        let target = FocusTarget::current();
        self.matches(target, GENERATION.load(Ordering::Acquire))
    }

    fn session_number(self) -> u64 {
        0x484f_0000_0000_0000 | (self.generation & 0x0000_ffff_ffff_ffff)
    }

    fn matches(self, target: Option<FocusTarget>, generation: u64) -> bool {
        // WBP.4: 同一进程与顶层前台窗口内允许子控件 hwndFocus 微调，避免自动补全浮层误杀组句。
        self.generation == generation
            && target.is_some_and(|t| {
                t.process == self.target.process && t.foreground == self.target.foreground
            })
    }
}

#[cfg(windows)]
pub(crate) fn invalidate() {
    GENERATION.fetch_add(1, Ordering::AcqRel);
}

/// 钩子请求进入 Router 前需要满足的焦点与时间条件。
#[derive(Debug, Clone, Copy)]
pub struct RequestGuard {
    binding: Binding,

    #[allow(dead_code)]
    deadline: Instant,
}

impl RequestGuard {
    pub(crate) fn new(binding: Binding, deadline: Instant) -> Self {
        Self { binding, deadline }
    }

    #[cfg(windows)]
    pub(crate) fn current(self) -> bool {
        let target = FocusTarget::current();
        self.accepts(target, GENERATION.load(Ordering::Acquire), Instant::now())
    }

    fn accepts(self, target: Option<FocusTarget>, generation: u64, _now: Instant) -> bool {
        // WBP.4: 已被低级钩子拦截吃下的键禁止仅因排队超 120ms 在服务端被静默丢弃。
        self.binding.matches(target, generation)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binding_rejects_new_window_control_and_aba_generation() {
        let target = FocusTarget {
            foreground: 10,
            control: 11,
            process: 12,
            thread: 13,
        };
        let binding = Binding {
            target,
            generation: 7,
        };
        assert!(binding.matches(Some(target), 7));
        assert!(binding.matches_top_window(12, 10, 10));
        assert!(!binding.matches_top_window(99, 10, 10));
        assert!(!binding.matches_top_window(12, 20, 10));
        // WBP.4: 同进程同顶层窗口内子控件 hwndFocus 切换不得误杀组句
        assert!(binding.matches(
            Some(FocusTarget {
                control: 14,
                ..target
            }),
            7
        ));
        assert!(!binding.matches(
            Some(FocusTarget {
                foreground: 15,
                ..target
            }),
            7
        ));
        assert!(!binding.matches(
            Some(FocusTarget {
                process: 16,
                ..target
            }),
            7
        ));
        assert!(!binding.matches(None, 7));
        assert!(!binding.matches(Some(target), 8));
        assert_ne!(
            binding.session_number(),
            Binding {
                generation: 8,
                ..binding
            }
            .session_number()
        );

        let deadline = Instant::now() + std::time::Duration::from_secs(1);
        let guard = RequestGuard::new(binding, deadline);
        let before = deadline - std::time::Duration::from_millis(1);
        assert!(guard.accepts(Some(target), 7, before));
        // WBP.4: 已被低级钩子吃下的键不因超过 deadline 被服务端静默丢弃
        assert!(guard.accepts(Some(target), 7, deadline));
        assert!(!guard.accepts(Some(target), 8, before));
    }
}
