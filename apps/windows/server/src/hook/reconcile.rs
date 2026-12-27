//! `YiIPC v2` Hook reconciliation & focus-jitter guard helpers (`WBK.2` / `WBK.5`).

use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Sender};

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
use yiime_platform::protocol::{ClientMessage, SessionKey};

use super::binding::Binding;
use crate::ipc::Work;

static LAST_FOCUS_HWND: AtomicUsize = AtomicUsize::new(0);
static LAST_FOCUS_THREAD: AtomicU32 = AtomicU32::new(0);

/// WBK.5 / M-06: 忽略同线程子窗口焦点抖动（如自动补全弹窗 / 工具条），仅真正跨线程或顶层切窗才作废组句。
pub(super) fn should_invalidate_object_focus(
    prev_thread: u32,
    next_thread: u32,
    prev_hwnd: usize,
    next_hwnd: usize,
) -> bool {
    if prev_hwnd == next_hwnd {
        return false;
    }
    if prev_thread != 0 && prev_thread == next_thread {
        return false;
    }
    true
}

pub(super) fn record_foreground_hwnd(hwnd: HWND) {
    let fg_thread = unsafe { GetWindowThreadProcessId(hwnd, None) };
    LAST_FOCUS_HWND.store(hwnd.0 as usize, Ordering::Relaxed);
    LAST_FOCUS_THREAD.store(fg_thread, Ordering::Relaxed);
}

pub(super) fn should_invalidate_for_object_hwnd(hwnd: HWND) -> bool {
    let raw = hwnd.0 as usize;
    let next_thread = unsafe { GetWindowThreadProcessId(hwnd, None) };
    let prev_hwnd = LAST_FOCUS_HWND.swap(raw, Ordering::Relaxed);
    let prev_thread = LAST_FOCUS_THREAD.swap(next_thread, Ordering::Relaxed);
    should_invalidate_object_focus(prev_thread, next_thread, prev_hwnd, raw)
}

pub(super) fn handle_win_focus_event(event: u32, hwnd: HWND) {
    use windows::Win32::UI::WindowsAndMessaging::{EVENT_OBJECT_FOCUS, EVENT_SYSTEM_FOREGROUND};

    if event == EVENT_SYSTEM_FOREGROUND {
        record_foreground_hwnd(hwnd);
        super::binding::invalidate();
        return;
    }
    if event == EVENT_OBJECT_FOCUS
        && !hwnd.is_invalid()
        && super::binding::FocusTarget::current().is_some_and(|target| {
            let thread = unsafe { GetWindowThreadProcessId(hwnd, None) };
            target.is_focus_thread(thread)
        })
        && should_invalidate_for_object_hwnd(hwnd)
    {
        super::binding::invalidate();
    }
}

pub(super) fn send_reconcile_terminated(work_tx: &Sender<Work>, binding: Binding) {
    let (ack_tx, _) = mpsc::channel();
    let key = SessionKey::new(
        binding.target().process,
        binding.target().foreground().0 as usize as u64,
        0,
    );
    let _ = work_tx.send(Work::Client(
        ClientMessage::ReconcileTerminatedV2 {
            session: binding.session(),
            key,
            comp_gen: 0,
            edit_seq: 0,
            host_flushed_utf16: 0,
            flushed_op_seq: 1,
        },
        ack_tx,
    ));
}

pub(super) fn send_commit_ack(work_tx: &Sender<Work>, binding: Binding) {
    let (ack_tx, _) = mpsc::channel();
    let _ = work_tx.send(Work::Client(
        ClientMessage::CommitAckV2 {
            session: binding.session(),
            commit_id: 0,
            acked_commit_seq: 0,
        },
        ack_tx,
    ));
}

#[cfg(test)]
mod tests {
    use super::should_invalidate_object_focus;

    #[test]
    fn wbk5_ignores_same_hwnd_and_same_thread_child_jitter() {
        assert!(!should_invalidate_object_focus(10, 10, 100, 100));
        assert!(!should_invalidate_object_focus(10, 10, 100, 200));
        assert!(should_invalidate_object_focus(10, 20, 100, 200));
        assert!(should_invalidate_object_focus(0, 20, 0, 200));
    }
}
