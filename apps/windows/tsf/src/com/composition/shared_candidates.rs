//! `Shared` 的进程内候选窗与翻译状态控制方法，从 `shared.rs` 拆出以保持单文件简洁。

use windows::Win32::Foundation::HWND;

use yiime_ipc::protocol::ScreenRect;

use crate::com::candidates::CandidateWindow;
use crate::com::log::log;

use super::shared::Shared;

impl Shared {
    /// 这一段落在系统界面宿主里：候选窗改由本进程画，不把光标位置报给 Server（它那扇会被盖住）。
    pub(crate) fn show_remote_candidates(&self, anchor: ScreenRect, host: u64) {
        if !self.last_frame.borrow().windows_candidate_window_visible() {
            self.hide_remote_candidates();
            return;
        }
        // 换宿主（开始屏幕 → 任务栏搜索等）：旧窗的 owner 是旧宿主，z-band 跟着旧的走，重建。
        let same_host = self
            .candidate_window
            .borrow()
            .as_ref()
            .is_some_and(|window| window.host().0 as u64 == host);
        if !same_host {
            self.hide_remote_candidates();
            // 先放掉旧窗：它的 `Drop` 会清掉点击状态，不能让它清到新窗头上。
            *self.candidate_window.borrow_mut() = None;
            match CandidateWindow::new(HWND(host as _), self.client.clone()) {
                Ok(window) => {
                    window.set_style(self.candidate_style.get());
                    *self.candidate_window.borrow_mut() = Some(window);
                    log(&format!("tsf candidate window created host={host:#x}"));
                }
                Err(error) => log(&format!(
                    "failed to create tsf candidate window, keeping server drawing: {error}"
                )),
            }
        }
        self.immersive.set(self.candidate_window.borrow().is_some());
        self.candidate_anchor.set(Some(anchor));
        self.refresh_remote();
    }

    /// 按最近一帧与锚点重画进程内候选窗；没在组句 / 没有锚点时收起。
    pub(crate) fn refresh_remote(&self) {
        if !self.immersive.get() {
            return;
        }
        let anchor = self.candidate_anchor.get();
        let window = self.candidate_window.borrow();
        let Some(window) = window.as_ref() else {
            return;
        };
        let frame = self.last_frame.borrow();
        // 符号面板由 Server 画（这一帧的候选是空壳），本进程这扇窗让位。
        match anchor {
            Some(anchor) if frame.windows_candidate_window_visible() => {
                window.show(&frame, rect(anchor));
            }
            _ => window.hide(),
        }
    }

    /// 候选是不是正由本进程这扇窗画。
    pub(crate) fn remote_active(&self) -> bool {
        self.immersive.get() && self.candidate_window.borrow().is_some()
    }

    /// 收起进程内候选窗（组句结束 / 换回普通宿主）。
    pub(crate) fn hide_remote_candidates(&self) {
        self.immersive.set(false);
        if let Some(window) = self.candidate_window.borrow().as_ref() {
            window.hide();
        }
    }

    pub(crate) fn text_box(&self) -> bool {
        self.text_box.get()
    }

    pub(crate) fn translating(&self) -> bool {
        self.translating.get()
    }

    pub(crate) fn set_translating(&self, value: bool) {
        if self.translating.replace(value) != value {
            crate::com::service::on_composing_keys_changed();
        }
    }

    /// 通知 Server 收起候选窗口。引擎正被别处借着或没连上时静默跳过。
    pub(crate) fn hide_candidates(&self) {
        if let Ok(mut guard) = self.client.try_borrow_mut()
            && let Some(client) = guard.as_mut()
        {
            let _ = client.hide_candidates();
        }
    }
}

/// 协议里的屏幕矩形换成 Win32 矩形（进程内候选窗摆位用）。
fn rect(anchor: ScreenRect) -> windows::Win32::Foundation::RECT {
    windows::Win32::Foundation::RECT {
        left: anchor.left,
        top: anchor.top,
        right: anchor.right,
        bottom: anchor.bottom,
    }
}
