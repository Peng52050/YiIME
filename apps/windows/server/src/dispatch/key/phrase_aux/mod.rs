//! 方向键选待上屏词组中的字；只改目标，不把词或字提交到应用。

use yiime_core::candidate::arrows::Focus;
use yiime_platform::protocol::KeyEvent;

use super::{Effect, codes};
use crate::dispatch::Router;

impl Router {
    pub(super) fn apply_phrase_aux_arrow(&mut self, event: &KeyEvent) -> Option<Effect> {
        let delta = match event.virtual_key {
            codes::LEFT => -1,
            codes::RIGHT => 1,
            _ => return None,
        };
        if !event.modifiers.shift
            || event.modifiers.has_command_key()
            || event.modifiers.caps
            || event.modifiers.english_mode
            || event.character.is_some()
            || self.translation.is_some()
            || self.config.preedit.hides_window()
        {
            return None;
        }
        if !self.engine.phrase_aux_available() {
            return None;
        }
        let Some(candidate) = self.layout_candidate(self.highlight) else {
            return None;
        };
        if !self.engine.move_phrase_aux_focus(&candidate, delta) {
            // P1-6: 启用态下 Shift+←/→ 专用于字位导航，不支持逐字定位时轻提示且不回落移动拼音光标。
            self.notice = Some("单字或非纯汉字词无需选位，可直接按引导键筛辅码".to_owned());
            return Some(Effect::Navigated);
        }
        // 目标绑定高亮候选；迟到的预测不能替用户换掉此项。
        self.navigated = true;
        self.focus = Focus::Candidates;
        Some(Effect::Navigated)
    }

    pub(super) fn enter_highlighted_aux(&mut self) -> Effect {
        let selected = self
            .engine
            .phrase_aux_focus()
            .and_then(|_| self.layout_candidate(self.highlight));
        self.engine.enter_aux();
        let Some(selected) = selected else {
            return Effect::Changed(None);
        };
        // 引导键刚入态，没有新辅码参与筛选。重建预编辑，保留用户已定的候选身份。
        self.recompose();
        if let Some(index) = (0..self.candidate_count()).find(|&index| {
            self.layout_candidate(index).is_some_and(|candidate| {
                candidate.kind == selected.kind
                    && candidate.text == selected.text
                    && candidate.syllables == selected.syllables
            })
        }) {
            self.highlight = index;
            self.navigated = true;
        }
        Effect::Navigated
    }
}

#[cfg(test)]
mod tests;
