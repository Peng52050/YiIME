//! `Tab` / `Shift+Tab` 本地与云端两级续写采纳（`WBH.2`）。

use crate::dispatch::Router;

impl Router {
    /// 当矩阵未展开时，响应 `Tab`（整段）或 `Shift+Tab`（仅首词）采纳续写。
    pub(super) fn try_accept_tab_continuation(&mut self, shift: bool) -> Option<String> {
        if self.grid.is_some() || self.engine.english_mode() {
            return None;
        }
        if shift {
            // 既有契约：存在云端整句预测时 Shift+Tab 保留翻上一页，不消费 self.sentence。
            if self.sentence.is_some() {
                return None;
            }
            let lead = self.layout_candidate(0)?;
            let full = self.engine.local_continuation_hint(&lead)?;
            let first = yiime_core::first_word_continuation(&lead.text, &full);
            return Some(self.engine.accept_prediction(&first));
        }
        if let Some(sentence) = self.sentence.take() {
            return Some(self.engine.accept_prediction(&sentence));
        }
        let lead = self.layout_candidate(0)?;
        let full = self.engine.local_continuation_hint(&lead)?;
        Some(self.engine.accept_prediction(&full))
    }
}
