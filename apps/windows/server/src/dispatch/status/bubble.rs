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

    /// `WBW.8`：外部模型/云插件异常（Key 失效/额度耗尽）轻量提示，3 秒自动消隐且绝不阻断打字。
    pub(in crate::dispatch) fn show_plugin_error_notice(&mut self, reason: &str) {
        let text = format!("插件提示：{reason}");
        self.notice = Some(text.clone());
        self.word_notice = Some((text, Instant::now() + Duration::from_secs(3)));
        let frame = self.self_drawn_frame();
        self.reconcile_candidates(&frame);
    }

    /// WBK.6 / M-07: 生成方案切换 HUD 文案，误触进入纯形码模式时附加高辨识警示。
    pub(in crate::dispatch) fn format_scheme_switch_hud(&self, display: Option<&str>) -> String {
        let msg = yiime_platform::scheme_switch_notice(display);
        if self.engine.uses_shape_only() {
            format!("⚠ 纯形码模式 · {msg}（再按 Ctrl+Shift+H 切回）")
        } else {
            msg
        }
    }

    pub(in crate::dispatch) fn cycle_scheme_with_hud(&mut self) {
        let label = self.cycle_scheme();
        let key = format!("scheme:{}", self.config.scheme.key());
        let badge = self
            .config
            .status_bar
            .badges
            .get(&key)
            .and_then(|v| yiime_platform::StatusBarConfig::clamp_badge(v));
        let display = match (label.as_deref(), badge) {
            (Some(name), Some(b)) if b != name => Some(format!("{b} · {name}")),
            (Some(name), _) => Some(name.to_owned()),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        };
        let msg = self.format_scheme_switch_hud(display.as_deref());
        self.show_scheme_switch_toast(msg);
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
