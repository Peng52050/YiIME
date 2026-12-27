use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// 方向键挪光标（`SendInput`）落到应用并回传 TSF 选区前的防竞态窗口；快速连敲 `（）` 时用它抵消左移，避免误重插右半边。
pub(super) const RECENT_INJECTED_LEFT_TTL: Duration = Duration::from_millis(250);

#[derive(Default)]
pub(super) struct RecentLefts {
    deadlines: VecDeque<Instant>,
}

impl RecentLefts {
    pub(super) fn record(&mut self, count: u32, now: Instant) {
        self.prune(now);
        let deadline = now + RECENT_INJECTED_LEFT_TTL;
        for _ in 0..count {
            self.deadlines.push_back(deadline);
        }
    }

    pub(super) fn take(&mut self, now: Instant) -> bool {
        self.prune(now);
        self.deadlines.pop_front().is_some()
    }

    pub(super) fn clear(&mut self) {
        self.deadlines.clear();
    }

    fn prune(&mut self, now: Instant) {
        while self
            .deadlines
            .front()
            .is_some_and(|deadline| now > *deadline)
        {
            self.deadlines.pop_front();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_injected_lefts_consume_in_order_and_expire() {
        let mut recent = RecentLefts::default();
        let start = Instant::now();
        recent.record(2, start);

        assert!(recent.take(start + Duration::from_millis(20)));
        assert!(recent.take(start + Duration::from_millis(40)));
        assert!(!recent.take(start + Duration::from_millis(60)));

        recent.record(1, start);
        assert!(!recent.take(start + RECENT_INJECTED_LEFT_TTL + Duration::from_millis(1)));
    }
}
