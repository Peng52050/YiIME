//! 鼠标旁独立瞬态切换提示发射与方案切换 HUD 文案（`WBH.3` / `WBY.4` / `WBY.5`）：
//! 独立于悬浮状态条（`status_bar.enabled`）与 `ime_active` 焦点门禁，
//! 支持 0.8s 中英文图标、1.8s 方案类型胶囊、合并单胶囊 `[中] 奕码  形·42顶` 与诚实失败回显。

use std::time::{Duration, Instant};

use crate::dispatch::{Router, TransientPopupView};

pub(in crate::dispatch) const MODE_BUBBLE_TTL: Duration = Duration::from_millis(1000);

impl Router {
    fn popup_anchor(&self) -> Option<(i32, i32)> {
        self.last_rect.map(|r| (r.left, r.bottom))
    }

    fn popup_dark(&self) -> bool {
        matches!(self.config.appearance, yiime_platform::Appearance::Dark)
    }

    /// 真实中/英文模式切换后按 `[transient_popup] show_mode_icon` 独立弹出 0.8s 图标。
    pub(in crate::dispatch) fn emit_mode_icon_popup(&self, english: bool) {
        if !self.config.transient_popup.show_mode_icon {
            return;
        }
        self.emit_mode_icon_popup_force(english);
    }

    /// 无副作用强制弹出 0.8s 模式图标（供设置页「预览图标」按钮使用）。
    pub(in crate::dispatch) fn emit_mode_icon_popup_force(&self, english: bool) {
        let view = TransientPopupView::mode_icon(
            english,
            &self.config.transient_popup,
            self.popup_anchor(),
            self.popup_dark(),
        );
        self.status.show_transient_popup(view);
    }

    /// 无副作用强制弹出 1.8s 方案名称与类型胶囊（供设置页「预览方案」按钮使用）。
    pub(in crate::dispatch) fn emit_scheme_pill_popup_force(
        &self,
        scheme_name: String,
        type_tag: Option<String>,
    ) {
        let view = TransientPopupView::scheme_pill(
            scheme_name,
            type_tag,
            &self.config.transient_popup,
            self.popup_anchor(),
            self.popup_dark(),
        );
        self.status.show_transient_popup(view);
    }

    /// 语言与方案同一次操作同时变化时发射合并单胶囊（`[中] 奕码  形·42顶`）。
    pub(in crate::dispatch) fn emit_merged_pill_popup(
        &self,
        scheme_name: String,
        type_tag: Option<String>,
    ) {
        if !self.config.transient_popup.show_scheme_toast
            && !self.config.transient_popup.show_mode_icon
        {
            return;
        }
        let lang_badge = if self.english { "EN" } else { "中" };
        let view = TransientPopupView::merged_pill(
            lang_badge,
            self.english,
            scheme_name,
            type_tag,
            &self.config.transient_popup,
            self.popup_anchor(),
            self.popup_dark(),
        );
        self.status.show_transient_popup(view);
    }

    /// 当前方案展示名（结合 `scheme_meta` 或默认方案名）。
    pub(in crate::dispatch) fn current_scheme_display_name(&self) -> String {
        let primary = self.active_primary_scheme();
        let canonical = primary.canonical_key();
        let name = self.scheme_slot.scheme_name(self.config.scheme);
        let badge_key = primary.badge_lookup_key();
        let badge = badge_key
            .as_deref()
            .and_then(|k| self.config.status_bar.badges.get(k))
            .and_then(|v| yiime_platform::StatusBarConfig::clamp_badge(v));
        match (badge, name.is_empty()) {
            (Some(b), false) if b != name => format!("{b} · {name}"),
            (_, false) => name,
            (Some(b), true) => b,
            (None, true) => canonical,
        }
    }

    /// 当前方案的动态类型与规则子标签（尊重 `[scheme_meta.<id>] display_label` 与 `show_type_on_switch`）。
    pub(in crate::dispatch) fn active_scheme_type_tag(&self) -> Option<String> {
        let primary = self.active_primary_scheme();
        let key = primary.canonical_key();
        let meta = self
            .config
            .scheme_meta
            .get(&key)
            .or_else(|| {
                primary
                    .code_id()
                    .and_then(|c| self.config.scheme_meta.get(c))
            })
            .or_else(|| {
                primary
                    .phonetic_id()
                    .and_then(|p| self.config.scheme_meta.get(p))
            });
        if let Some(m) = meta {
            if !m.show_type_on_switch {
                return None;
            }
            if !m.display_label.trim().is_empty() {
                return Some(m.display_label.trim().to_owned());
            }
        }
        let code_tag = self.engine.code_scheme().map(|code| {
            if code.ding_42 {
                "形·42顶".to_owned()
            } else if code.code_length == 3 && !code.top {
                "形·三顶定".to_owned()
            } else if code.top {
                "形·顶功".to_owned()
            } else if code.code_length > 0 {
                format!("形·{}码定长", code.code_length)
            } else {
                "形".to_owned()
            }
        });
        match self.engine.scheme_profile() {
            yiime_core::SchemeProfile::ShapeOnly => code_tag.or_else(|| Some("形".to_owned())),
            yiime_core::SchemeProfile::Mixed => Some(
                code_tag
                    .map(|t| t.replacen('形', "混", 1))
                    .unwrap_or_else(|| "混".to_owned()),
            ),
            yiime_core::SchemeProfile::PhoneticOnly => Some("音".to_owned()),
        }
    }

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

    pub(in crate::dispatch) fn switch_scheme_with_hud(
        &mut self,
        request: yiime_platform::SwitchRequest,
        language_changed: bool,
    ) -> yiime_platform::SwitchResult {
        let retained_name = self.current_scheme_display_name();
        let result = self.switch_scheme_tx(request);
        if result.ok {
            let name = self.current_scheme_display_name();
            let tag = self.active_scheme_type_tag();
            if language_changed {
                self.emit_merged_pill_popup(name.clone(), tag.clone());
            } else if self.config.transient_popup.show_scheme_toast {
                self.emit_scheme_pill_popup_force(name.clone(), tag.clone());
            }
            let msg = self.format_scheme_switch_hud((!name.is_empty()).then_some(name.as_str()));
            self.show_scheme_switch_toast(msg);
        } else {
            let reason = result
                .error_reason
                .clone()
                .unwrap_or_else(|| "目标方案不可用".to_owned());
            let failure_view = TransientPopupView::scheme_failure(
                retained_name.clone(),
                reason.clone(),
                &self.config.transient_popup,
                self.popup_anchor(),
                self.popup_dark(),
            );
            self.show_scheme_switch_toast(failure_view.display_summary());
            self.status.show_transient_popup(failure_view);
        }
        result
    }

    /// `WBX.3`: 最近双方案闪切。
    pub(in crate::dispatch) fn toggle_recent_scheme_with_hud(
        &mut self,
    ) -> Option<yiime_platform::SwitchResult> {
        let target_key = self.recent_other_scheme()?;
        let target = yiime_platform::PrimarySchemeId::from_catalog_id(&target_key);
        let req = yiime_platform::SwitchRequest::new(target, "hotkey_recent");
        Some(self.switch_scheme_with_hud(req, false))
    }

    pub(in crate::dispatch) fn cycle_scheme_with_hud(&mut self) {
        self.cycle_scheme_dir_with_hud(false);
    }

    pub(in crate::dispatch) fn cycle_scheme_prev_with_hud(&mut self) {
        self.cycle_scheme_dir_with_hud(true);
    }

    fn cycle_scheme_dir_with_hud(&mut self, reverse: bool) {
        let retained_name = self.current_scheme_display_name();
        let label = if reverse {
            self.cycle_scheme_prev()
        } else {
            self.cycle_scheme()
        };
        if label.is_none() {
            let failure_view = TransientPopupView::scheme_failure(
                retained_name,
                "无可切换方案",
                &self.config.transient_popup,
                self.popup_anchor(),
                self.popup_dark(),
            );
            self.show_scheme_switch_toast(failure_view.display_summary());
            self.status.show_transient_popup(failure_view);
            return;
        }
        let primary = self.active_primary_scheme();
        let badge = primary
            .badge_lookup_key()
            .and_then(|key| self.config.status_bar.badges.get(&key))
            .and_then(|v| yiime_platform::StatusBarConfig::clamp_badge(v));
        let display = match (label.as_deref(), badge) {
            (Some(name), Some(b)) if b != name => Some(format!("{b} · {name}")),
            (Some(name), _) => Some(name.to_owned()),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        };
        let pill_name = display
            .clone()
            .unwrap_or_else(|| self.current_scheme_display_name());
        let tag = self.active_scheme_type_tag();
        if self.config.transient_popup.show_scheme_toast {
            self.emit_scheme_pill_popup_force(pill_name, tag);
        }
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
