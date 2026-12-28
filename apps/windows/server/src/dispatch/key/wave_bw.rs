//! `Wave BW` Windows 按键分派辅助（从 `input.rs` 抽离以保持基线行数）。

use yiime_platform::protocol::KeyEvent;

use super::{Effect, codes};
use crate::dispatch::Router;

impl Router {
    /// `WBW.8`：切换方案/语言前按 `[wave_bw] commit_sentence_on_switch` 决定是否先上屏当前显示句子。
    pub(super) fn maybe_commit_sentence_before_switch(&mut self) -> Option<String> {
        if self.composing() && self.engine.commit_sentence_on_switch() {
            let text = self.commit_highlighted();
            if !text.is_empty() {
                return Some(text);
            }
        }
        None
    }

    /// `WBW.8`：组句态左右 `Ctrl` 独立单击二三选（`VK_LCONTROL=0xA2` / `VK_RCONTROL=0xA3`）。
    pub(super) fn maybe_ctrl_quick_select(&mut self, event: &KeyEvent) -> Option<Effect> {
        if self.composing()
            && !self.panel_open()
            && self.config.ctrl_quick_select
            && matches!(event.virtual_key, 0xA2 | 0xA3)
            && event.character.is_none()
            && !event.repeat
            && !event.modifiers.ctrl
            && !event.modifiers.shift
            && !event.modifiers.alt
            && !event.modifiers.win
        {
            let slot = if event.virtual_key == 0xA2 { 2 } else { 3 };
            if let Some(index) = self.slot_index(slot) {
                return Some(Effect::Changed(self.commit_index(index)));
            }
        }
        None
    }

    /// `WBW.5`：句中单个词原地修改交互（`Shift+Up` 标词 → `←`/`→` 定位 → `↓` 确认更换 → `↑`/`Esc` 退出）。
    pub(super) fn maybe_sentence_word_edit_key(&mut self, event: &KeyEvent) -> Option<Effect> {
        if !self.composing() || self.panel_open() {
            self.engine.clear_sentence_word_cursor();
            return None;
        }
        let word_count = self
            .engine
            .query()
            .ok()
            .and_then(|q| q.segmentations.first().map(|s| s.syllables.len()))
            .unwrap_or(0);
        if word_count <= 1 {
            self.engine.clear_sentence_word_cursor();
            return None;
        }
        if self.engine.sentence_word_cursor().is_none() {
            if event.virtual_key == codes::UP && event.modifiers.shift && !event.modifiers.ctrl {
                let idx = self.engine.enter_sentence_word_edit(word_count)?;
                self.notice = Some(format!(
                    "改词段 {}/{word_count}（←/→ 移位 · ↓ 确认 · ↑/Esc 退出）",
                    idx + 1
                ));
                return Some(Effect::Navigated);
            }
            return None;
        }
        match event.virtual_key {
            codes::LEFT => {
                let idx = self.engine.move_sentence_word_cursor(-1, word_count)?;
                self.notice = Some(format!(
                    "改词段 {}/{word_count}（←/→ 移位 · ↓ 确认 · ↑/Esc 退出）",
                    idx + 1
                ));
                Some(Effect::Navigated)
            }
            codes::RIGHT => {
                let idx = self.engine.move_sentence_word_cursor(1, word_count)?;
                self.notice = Some(format!(
                    "改词段 {}/{word_count}（←/→ 移位 · ↓ 确认 · ↑/Esc 退出）",
                    idx + 1
                ));
                Some(Effect::Navigated)
            }
            codes::DOWN => {
                if let Some(idx) = self.engine.sentence_word_cursor() {
                    self.notice = Some(format!(
                        "已选中词段 {}/{word_count}，请按数字或空格换词",
                        idx + 1
                    ));
                }
                self.engine.clear_sentence_word_cursor();
                Some(Effect::Navigated)
            }
            codes::UP => {
                if let Some(idx) = self.engine.sentence_word_cursor() {
                    self.notice = Some(format!(
                        "改词段 {}/{word_count} 字母模式（敲字母/退格修改 · ↓/Enter/Esc 结束）",
                        idx + 1
                    ));
                }
                self.engine.clear_sentence_word_cursor();
                Some(Effect::Navigated)
            }
            codes::ESCAPE => {
                self.engine.clear_sentence_word_cursor();
                self.notice = None;
                Some(Effect::Navigated)
            }
            _ => None,
        }
    }
}
