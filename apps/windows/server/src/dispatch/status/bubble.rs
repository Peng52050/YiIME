//! 光标旁 1 秒瞬态模式切换气泡（`WBH.3`）：
//! 复用既有 `word_notice` + `scheme_switch_toast` 零额外句柄通路，
//! 连续快切就地覆盖文案与超时时间戳，超时自动隐去。

use std::time::{Duration, Instant};

use crate::dispatch::Router;

pub(in crate::dispatch) const MODE_BUBBLE_TTL: Duration = Duration::from_millis(1000);

impl Router {
    /// 当 `[status_bar] transient_mode_bubble = true` 时，在光标旁轻闪 1 秒模式气泡。
    pub(in crate::dispatch) fn show_mode_bubble(&mut self, msg: impl Into<String>) {
        if !self.config.status_bar.transient_mode_bubble {
            return;
        }
        let text = msg.into();
        self.show_mode_bubble_at(text, Instant::now());
    }

    pub(in crate::dispatch) fn show_mode_bubble_at(&mut self, text: String, now: Instant) {
        self.notice = Some(text.clone());
        self.word_notice = Some((text, now + MODE_BUBBLE_TTL));
        self.scheme_switch_toast = true;
        let frame = self.self_drawn_frame();
        self.reconcile_candidates(&frame);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bubble_ttl_is_one_second() {
        assert_eq!(MODE_BUBBLE_TTL, Duration::from_millis(1000));
    }
}
