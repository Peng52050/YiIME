//! 四态焦点机（`WBK.5` / `M-06`）：
//! `Focused` ↔ `GraceParked(120ms)` → `Terminated` / `Reconciling`。
//! 微失焦（自动补全弹窗 / 同线程子窗口焦点抖动）进入 120ms 宽限态并保留缓冲，
//! 宽限内回焦转入 `Reconciling -> Focused` 无缝续接；超期才原子 `commit_pending()`。

use std::time::{Duration, Instant};

pub(crate) const FOCUS_GRACE_DURATION: Duration = Duration::from_millis(120);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FocusState {
    Focused,
    GraceParked { since: Instant },
    Terminated,
    Reconciling,
}

impl Default for FocusState {
    fn default() -> Self {
        Self::Terminated
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FocusMachine {
    state: FocusState,
}

impl FocusMachine {
    #[cfg(test)]
    pub(crate) fn state(self) -> FocusState {
        self.state
    }

    #[cfg(test)]
    pub(crate) fn is_grace_parked(self) -> bool {
        matches!(self.state, FocusState::GraceParked { .. })
    }

    /// 获得焦点：若仍在 120ms 微失焦宽限期内，转入 `Reconciling` 后落回 `Focused` 并返回 `true`（保留缓冲）。
    pub(crate) fn on_focus_gain(&mut self, now: Instant) -> bool {
        let within_grace = match self.state {
            FocusState::GraceParked { since } => {
                now.saturating_duration_since(since) < FOCUS_GRACE_DURATION
            }
            FocusState::Focused | FocusState::Reconciling => true,
            FocusState::Terminated => false,
        };
        if within_grace && matches!(self.state, FocusState::GraceParked { .. }) {
            self.state = FocusState::Reconciling;
        }
        self.state = FocusState::Focused;
        within_grace
    }

    /// 失去焦点：从 `Focused` 进入 `GraceParked(120ms)`，不立即抢先上屏。
    pub(crate) fn on_focus_loss(&mut self, now: Instant) {
        match self.state {
            FocusState::Focused | FocusState::Reconciling => {
                self.state = FocusState::GraceParked { since: now };
            }
            FocusState::GraceParked { .. } | FocusState::Terminated => {}
        }
    }

    /// 检查宽限是否超期；超期则转入 `Terminated` 并返回 `true`（调用方原子 `commit_pending()`）。
    pub(crate) fn expire_grace(&mut self, now: Instant) -> bool {
        if let FocusState::GraceParked { since } = self.state
            && now.saturating_duration_since(since) >= FOCUS_GRACE_DURATION
        {
            self.state = FocusState::Terminated;
            return true;
        }
        false
    }

    /// 硬终止（停用 / 切模式 / 明确终止回调）：直接进入 `Terminated`。
    pub(crate) fn terminate(&mut self) {
        self.state = FocusState::Terminated;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn micro_blur_within_120ms_preserves_composition() {
        let t0 = Instant::now();
        let mut fm = FocusMachine::default();
        assert!(!fm.on_focus_gain(t0));
        assert_eq!(fm.state(), FocusState::Focused);

        // 微失焦进入 GraceParked
        fm.on_focus_loss(t0);
        assert!(fm.is_grace_parked());
        assert!(!fm.expire_grace(t0 + Duration::from_millis(80)));
        assert!(fm.is_grace_parked());

        // 119ms 内回焦：保留缓冲，不触发提前上屏
        assert!(fm.on_focus_gain(t0 + Duration::from_millis(119)));
        assert_eq!(fm.state(), FocusState::Focused);
    }

    #[test]
    fn real_blur_past_120ms_transitions_to_terminated() {
        let t0 = Instant::now();
        let mut fm = FocusMachine::default();
        fm.on_focus_gain(t0);
        fm.on_focus_loss(t0);
        assert!(fm.expire_grace(t0 + FOCUS_GRACE_DURATION));
        assert_eq!(fm.state(), FocusState::Terminated);
        // 幂等：再次检查不重复触发
        assert!(!fm.expire_grace(t0 + Duration::from_millis(500)));
        // 终态后回焦不再声称保留旧缓冲
        assert!(!fm.on_focus_gain(t0 + Duration::from_millis(500)));
        assert_eq!(fm.state(), FocusState::Focused);
    }
}
