//! 组句的展示状态：缓冲变化时重查候选并重建 [`Composed`]；云联想在 [`prediction`]，高亮 / 翻页在 [`navigation`]，
//! 给 DLL 与自绘窗的帧在 [`frame`]。

mod frame;
mod navigation;
mod prediction;
mod state;

use yiime_core::candidate::arrows::Focus;
use yiime_core::{Candidate, CandidateLayout, Query};
use yiime_platform::protocol::PreeditSegment;

pub(super) use self::state::{Composed, TypedKeys};
use super::Router;

impl Router {
    /// 缓冲变化后：按 Engine 状态重建 [`Composed`]，发一次云联想请求，归零高亮与整句补全。
    pub(super) fn recompose(&mut self) {
        let was_empty = self.composed.is_none();
        self.composed = None;
        self.highlight = 0;
        self.navigated = false;
        self.grid = None;
        self.sentence = None;
        if self.engine.composition().is_empty() {
            self.focus = Focus::default();
            // 清空时也要撤掉 worker 中的待发请求，避免无用请求占掉最短间隔。
            self.engine.cancel_prediction();
            self.stop_rescoring();
            return;
        }
        if was_empty {
            self.comp_gen = self.comp_gen.wrapping_add(1).max(1);
        }
        self.engine.cancel_composition_prediction();
        self.attach_loaded_model();
        self.engine
            .set_next_marks_per_page(self.config.next_marks_per_page);
        self.engine
            .set_choice_confidence_gate(f64::from_bits(self.config.model_confidence_gate_bits));
        let built = self.engine.query().ok().map(|mut query| {
            crate::logging::log_query_trace(self.config.log_level, &self.engine.last_trace());
            let (preedit, cursor, typed_keys) = marked_parts(&query);
            let items = std::mem::take(&mut query.candidates.items);
            (items, preedit, cursor, typed_keys, Box::new(query))
        });
        let rime_choices = self.engine.in_rime_choices();
        self.composed = Some(match built {
            Some((items, preedit, cursor, typed_keys, spelling)) => {
                let layout =
                    CandidateLayout::new(items, self.config.page_size, self.config.cloud_slots);
                if !rime_choices && self.config.cloud_enabled && self.engine.prediction_enabled() {
                    self.engine.request_prediction(None, layout.local());
                }
                Composed::Candidates {
                    preedit,
                    cursor,
                    typed_keys,
                    layout,
                    spelling,
                    shape_edit_scope: if self.engine.uses_shape_only() {
                        self.focused
                            .zip(self.engine.code_scheme().map(|scheme| scheme.key.clone()))
                    } else {
                        None
                    },
                    manual_sequence: None,
                }
            }
            None => {
                self.cancel_prediction();
                let composition = self.engine.composition();
                let text = composition.text().to_owned();
                let cursor = text[..composition.cursor()].chars().count();
                Composed::Raw { text, cursor }
            }
        });
        if !rime_choices {
            self.schedule_rescoring();
        }
    }

    /// 手动调频/置顶后重算候选并锁定目标词的新位置，防止跳回首选或意外收起多行网格。
    pub(super) fn recompose_locking(&mut self, target_word: &str, preserve_grid: bool) {
        self.recompose();
        let Some(Composed::Candidates { layout, .. }) = self.composed.as_ref() else {
            return;
        };
        let found = (0..layout.len()).find(|&idx| {
            layout
                .candidate(idx)
                .is_some_and(|cand| cand.text == target_word)
        });
        if let Some(pos) = found {
            self.highlight = pos;
            self.navigated = true;
            if preserve_grid {
                self.grid = Some(yiime_core::Grid::at(layout, pos));
            }
        }
    }

    pub(super) fn candidate_count(&self) -> usize {
        match &self.composed {
            Some(Composed::Candidates { layout, .. }) => layout.len(),
            Some(Composed::Vietnamese { candidates, .. }) => candidates.len(),
            _ => 0,
        }
    }

    /// 候选布局里第 `index` 个（跨页下标）。
    pub(super) fn layout_candidate(&self, index: usize) -> Option<Candidate> {
        match &self.composed {
            Some(Composed::Candidates { layout, .. }) => layout.candidate(index).cloned(),
            Some(Composed::Vietnamese { candidates, .. }) => candidates.get(index).cloned(),
            _ => None,
        }
    }

    pub(super) fn word_feedback(&mut self, text: impl Into<String>) {
        self.word_notice = Some((
            text.into(),
            std::time::Instant::now() + std::time::Duration::from_secs(2),
        ));
    }

    pub(super) fn word_receipt(&mut self, made: &yiime_core::MadeWord) {
        self.word_feedback(format!("已造词：{} [{}]", made.text, made.code));
    }

    pub(super) fn commit_index(&mut self, index: usize) -> Option<String> {
        if let Some(Composed::Vietnamese { candidates, .. }) = &self.composed {
            let text = candidates.get(index)?.text.clone();
            let phrase_prefix = self.vietnamese.phrase_prefix();
            let phrase =
                phrase_prefix != self.vietnamese.current() && text.starts_with(phrase_prefix);
            if phrase {
                self.vietnamese.choose_phrase(&text, ' ');
            } else {
                self.vietnamese.commit_word(Some(&text), ' ');
            }
            self.sync_vietnamese_preedit();
            return Some(String::new());
        }
        let candidate = self.layout_candidate(index)?;
        let in_rime_choices = self.engine.in_rime_choices();
        let english = self.engine.rime_choices_english();
        let commits_symbol = (self.engine.in_symbol_guide() || in_rime_choices)
            && candidate.kind == yiime_core::CandidateKind::Shortcut;
        let text = if self.engine.is_making_word() {
            let (text, made) = self.engine.commit_make_word(&candidate);
            if let Some(made) = made {
                self.word_receipt(&made);
            } else if !self.engine.is_making_word() && !self.is_private() {
                self.word_feedback("本次未收录：请检查词语读音和用户词库写入权限");
            }
            text
        } else {
            self.engine.commit(&candidate)
        };
        let pair_on_single = commits_symbol && text == candidate.text;
        let pair_on_complete = !self.engine.is_making_word()
            && text == candidate.text
            && text.chars().nth(1).is_some();
        if (pair_on_single || pair_on_complete)
            && let Some(edit) = self
                .engine
                .committed_symbol_pair(&text, self.english || english)
        {
            return Some(self.apply_pair_edit(edit));
        }
        Some(text)
    }
}

/// 一次查询的拼音行分段与光标，以及输入框另显示原始按键时的那一串。
/// 光标用 Core 的映射：自动补的 `'` 会让显示串比敲的长。
pub(super) fn marked_parts(query: &Query) -> (Vec<PreeditSegment>, usize, Option<TypedKeys>) {
    let preedit = query.marked_segments().iter().map(Into::into).collect();
    let typed_keys = query.shuangpin_raw_preedit.then(|| TypedKeys {
        text: query.marked_text(),
        cursor: query.marked_cursor(),
    });
    (preedit, query.segments_cursor(), typed_keys)
}

#[cfg(test)]
mod tests;
