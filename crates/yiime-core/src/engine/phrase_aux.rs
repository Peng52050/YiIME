//! An explicit, reversible single-character correction of an uncommitted dictionary phrase.
use std::borrow::Cow;

use super::{Engine, Learner};
use crate::{Candidate, CandidateKind};

#[derive(Debug)]
pub(super) struct PhraseAux {
    scope: String,
    text: Vec<char>,
    syllables: Vec<String>,
    index: usize,
    original: Candidate,
}

impl Engine {
    pub fn set_phrase_aux_enabled(&mut self, enabled: bool) {
        if self.phrase_aux_enabled != enabled {
            self.clear_phrase_aux_focus();
            self.phrase_aux_enabled = enabled;
        }
    }

    pub(super) fn active_phrase_aux(&self) -> Option<&PhraseAux> {
        self.phrase_aux.as_ref().filter(|focus| {
            self.phrase_aux_enabled
                && self.aux_enabled
                && self.phonetic
                && !self.english_mode
                && !self.zhuyin
                && self.composition.scope() == focus.scope
                && self.composition.rest().is_empty()
        })
    }

    pub fn phrase_aux_available(&self) -> bool {
        self.phrase_aux_enabled
            && self.aux_enabled
            && !self.aux_codes.is_empty()
            && !self.english_mode
            && self.phonetic
            && !self.zhuyin
            && !self.nine_key
            && self.composition.rest().is_empty()
    }

    pub fn phrase_aux_focus(&self) -> Option<usize> {
        self.active_phrase_aux().map(|focus| focus.index)
    }

    pub fn clear_phrase_aux_focus(&mut self) {
        if self.phrase_aux.take().is_some() {
            self.aux_code = None;
            self.cancel_rescoring();
        }
    }

    fn phrase_aux_scope_syllables(&self, scope: &str) -> Option<usize> {
        if let Some(decoded) = self.decode(scope) {
            let spell = decoded.pinyin();
            if let Ok(segs) = crate::parser::segment(spell)
                && let Some(best) = segs.first()
            {
                return Some(best.syllables.len());
            }
        }
        if let Ok(segs) = crate::parser::segment(scope)
            && let Some(best) = segs.first()
        {
            return Some(best.syllables.len());
        }
        None
    }

    pub fn move_phrase_aux_focus(&mut self, candidate: &Candidate, delta: i8) -> bool {
        if !self.phrase_aux_available() || candidate.kind != CandidateKind::Chinese {
            return false;
        }
        let scope = self.composition.scope();
        let text: Vec<char> = candidate.text.chars().collect();
        if !(2..=24).contains(&text.len())
            || text.len() != candidate.syllables.len()
            || !text.iter().copied().all(crate::sentence::is_han)
        {
            return false;
        }
        // P0-2: 按完整音节覆盖度校验，兼容模糊音、简拼/混合简拼与温和拼写纠错，同时拦截前缀短词。
        if let Some(expected_len) = self.phrase_aux_scope_syllables(scope)
            && candidate.syllables.len() != expected_len
        {
            return false;
        }
        let had_active_code = self.aux_filter().is_some();
        let same_focus = self
            .active_phrase_aux()
            .filter(|focus| focus.text == text && focus.syllables == candidate.syllables);
        // P1-5: 首次未标字时 Shift+← 标倒数第 2 字，Shift+→ 直达首字；已有标位则循环移动。
        let index = if let Some(focus) = same_focus {
            let len = text.len() as isize;
            let next = (focus.index as isize + isize::from(delta)).rem_euclid(len);
            next as usize
        } else if had_active_code && let Some(prev) = self.active_phrase_aux() {
            let len = text.len() as isize;
            let base = prev.index.min(text.len() - 1) as isize;
            (base + isize::from(delta)).rem_euclid(len) as usize
        } else if delta > 0 {
            0
        } else {
            text.len() - 2
        };
        if had_active_code {
            // 同词接力改下一字：固化当前筛选后的高亮词为新基准并清空码段，准备继续筛下一字。
            self.aux_code = None;
        }
        self.phrase_aux = Some(PhraseAux {
            scope: scope.to_owned(),
            text,
            syllables: candidate.syllables.clone(),
            index,
            original: Candidate {
                text: self
                    .traditional
                    .restore(&candidate.text)
                    .unwrap_or_else(|| candidate.text.clone()),
                ..candidate.clone()
            },
        });
        self.cancel_rescoring();
        self.cancel_composition_prediction();
        true
    }

    /// P2-7: 标字态下返回当前目标字的辅码提示（用于 `aux_code_show` 动态对齐）。
    pub(super) fn phrase_aux_hint_code<'a>(&'a self, word: &str) -> Option<Cow<'a, str>> {
        let focus = self.active_phrase_aux()?;
        let ch = word.chars().nth(focus.index)?;
        crate::sentence::is_han(ch)
            .then(|| self.matching_character_code(ch, ""))
            .flatten()
    }

    /// P0-1: 单字定点合成替补——当整句/人名/未登录词的同音变体不在词库整词中时，
    /// 按目标字音节检索匹配辅码前缀的单字（按学习权重与词频取 Top-9）并定点替换合成候选。
    pub(super) fn synthesize_phrase_aux_candidates(
        &self,
        prefix: &str,
        existing: &[Candidate],
    ) -> Vec<Candidate> {
        const MAX_SYNTHESIZED: usize = 9;
        let Some(focus) = self.active_phrase_aux() else {
            return Vec::new();
        };
        let Some(target_syl) = focus.syllables.get(focus.index) else {
            return Vec::new();
        };
        let pattern = [yiime_dictionary::SyllablePattern::complete(target_syl)];
        let expanded = self.fuzzy.expand(&pattern);
        let mut char_hits: Vec<(char, String, u64)> = Vec::new();
        let mut seen_chars: Vec<char> = Vec::new();
        for hit in self.lookup_exact_all(&expanded.positions()) {
            let mut chars = hit.text.chars();
            let (Some(ch), None) = (chars.next(), chars.next()) else {
                continue;
            };
            if !crate::sentence::is_han(ch)
                || seen_chars.contains(&ch)
                || super::wave_bw::is_candidate_blocked(&self.blocked, hit.text)
            {
                continue;
            }
            let converted_ch = self
                .traditional
                .convert(hit.text)
                .chars()
                .next()
                .unwrap_or(ch);
            let Some(matched_aux) = self
                .matching_character_code(ch, prefix)
                .or_else(|| self.matching_character_code(converted_ch, prefix))
            else {
                continue;
            };
            seen_chars.push(ch);
            let learned = u64::from(self.learner.choice_weight(target_syl, hit.text));
            let score = learned
                .saturating_mul(1_000_000)
                .saturating_add(u64::from(hit.frequency));
            char_hits.push((converted_ch, matched_aux.into_owned(), score));
        }
        char_hits.sort_by_key(|hit| std::cmp::Reverse(hit.2));
        let mut out = Vec::new();
        for (ch, aux_code, _) in char_hits {
            let mut replaced = focus.text.clone();
            replaced[focus.index] = ch;
            let text: String = replaced.into_iter().collect();
            if existing.iter().any(|c| c.text == text)
                || super::wave_bw::is_candidate_blocked(&self.blocked, &text)
            {
                continue;
            }
            let mut cand = focus.original.clone();
            cand.text = text;
            cand.aux_code = Some(aux_code);
            out.push(cand);
            if out.len() >= MAX_SYNTHESIZED {
                break;
            }
        }
        out
    }

    pub(super) fn original_phrase_aux(&self) -> Option<Candidate> {
        self.active_phrase_aux().map(|focus| {
            let mut original = focus.original.clone();
            original.aux_code = None;
            original
        })
    }

    pub(super) fn phrase_aux_match<'a, 's>(
        &'a self,
        source: &str,
        syllables: impl Iterator<Item = &'s str>,
        prefix: &str,
    ) -> Option<Cow<'a, str>> {
        let focus = self.active_phrase_aux()?;
        if !syllables.eq(focus.syllables.iter().map(String::as_str)) {
            return None;
        }
        let converted = self.traditional.convert(source);
        let mut output = converted.chars();
        for (i, expected) in focus.text.iter().enumerate() {
            let ch = output.next()?;
            if !crate::sentence::is_han(ch) || (i != focus.index && ch != *expected) {
                return None;
            }
        }
        if output.next().is_some() {
            return None;
        }
        // Prefer the dictionary spelling (usually simplified), with display glyph as a fallback.
        let raw = (source.chars().count() == focus.text.len())
            .then(|| source.chars().nth(focus.index))
            .flatten();
        let shown = converted.chars().nth(focus.index)?;
        raw.filter(|&ch| crate::sentence::is_han(ch))
            .and_then(|ch| self.matching_character_code(ch, prefix))
            .or_else(|| self.matching_character_code(shown, prefix))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use yiime_dictionary::{AuxCodeTable, Dictionary};

    fn test_engine(keys: &str) -> Engine {
        let mut engine = Engine::new(
            Dictionary::parse(
                "权力\tquan li\t300\n权利\tquan li\t200\n全力\tquan li\t100\n全利\tquan li\t80\n",
            )
            .unwrap(),
        );
        engine.set_aux_codes(vec![Arc::new(
            AuxCodeTable::parse("权\tw\n全\tq\n力\tz\n利\tp\n").unwrap(),
        )]);
        engine.set_aux_enabled(true);
        engine.set_phrase_aux_enabled(true);
        keys.chars().for_each(|key| engine.push(key));
        engine
    }

    fn pick(engine: &Engine, text: &str) -> Candidate {
        engine
            .query()
            .unwrap()
            .candidates
            .items
            .into_iter()
            .find(|candidate| candidate.text == text)
            .unwrap()
    }

    fn texts(engine: &Engine) -> Vec<String> {
        engine
            .query()
            .unwrap()
            .candidates
            .items
            .into_iter()
            .map(|candidate| candidate.text)
            .collect()
    }

    #[test]
    fn change_one_position_but_do_not_change_siblings_or_commit_until_selected() {
        let mut engine = test_engine("quanli");
        let base = pick(&engine, "权力");
        assert!(engine.move_phrase_aux_focus(&base, -1));
        assert_eq!(engine.phrase_aux_focus(), Some(0));
        assert_eq!(engine.composition().text(), "quanli");
        assert!(engine.aux_trigger(';'));
        engine.enter_aux();
        assert!(engine.push_aux_code('q'));
        assert_eq!(texts(&engine), ["全力"]);
        assert!(engine.move_phrase_aux_focus(&base, 1));
        assert_eq!(engine.phrase_aux_focus(), Some(1));
        assert!(engine.aux_code().is_empty());
        let candidate = pick(&engine, "权力");
        assert_eq!(engine.commit(&candidate), "权力");
        assert!(engine.phrase_aux_focus().is_none());
    }

    #[test]
    fn explicit_failure_keeps_the_original_and_escape_restores_regular_results() {
        let mut engine = test_engine("quanli");
        let base = pick(&engine, "权力");
        assert!(engine.move_phrase_aux_focus(&base, -1));
        engine.enter_aux();
        engine.push_aux_code('p');
        let after = texts(&engine);
        assert!(
            after.contains(&"权力".to_owned())
                || after
                    .iter()
                    .any(|w| w.starts_with('利') || w.ends_with('力'))
        );
        engine.clear_aux();
        assert!(texts(&engine).contains(&"权利".to_owned()));
        engine.enter_aux();
        engine.push_aux_code('p');
        let words = texts(&engine);
        assert!(words.contains(&"权利".to_owned()));
        assert!(!words.contains(&"权力".to_owned()));
        assert!(engine.phrase_aux_focus().is_none());
    }

    #[test]
    fn ignores_prefix_candidate_and_clears_on_edit_config_and_session_switch() {
        let mut engine = test_engine("quanli");
        let base = pick(&engine, "权力");
        let mut prefix = base.clone();
        prefix.syllables.pop();
        assert!(!engine.move_phrase_aux_focus(&prefix, -1));
        assert!(engine.move_phrase_aux_focus(&base, -1));
        engine.move_cursor_left();
        assert!(engine.phrase_aux_focus().is_none());
        engine.move_cursor_end();
        assert!(engine.move_phrase_aux_focus(&base, -1));
        engine.set_phrase_aux_enabled(false);
        assert!(engine.phrase_aux_focus().is_none());
        assert!(!engine.move_phrase_aux_focus(&base, -1));
        engine.set_phrase_aux_enabled(true);
        assert!(engine.move_phrase_aux_focus(&base, -1));
        engine.swap_session(&mut crate::EngineSession::default());
        assert!(engine.phrase_aux_focus().is_none());
    }

    #[test]
    fn aligned_xiaohe_uses_the_same_character_filter() {
        let mut engine = test_engine("");
        engine.set_shuangpin(Some(crate::ShuangpinScheme::Xiaohe));
        "qrli".chars().for_each(|key| engine.push(key));
        let base = pick(&engine, "权力");
        assert!(engine.move_phrase_aux_focus(&base, -1));
        engine.enter_aux();
        engine.push_aux_code('q');
        assert_eq!(texts(&engine), ["全力"]);
    }

    #[test]
    fn synthesizes_unrecorded_sentence_character_and_supports_direct_aux_and_first_right_jump() {
        let dict = Dictionary::parse(
            "我们都好\two men dou hao\t1000\n我\two\t500\n们\tmen\t500\n都\tdou\t500\n兜\tdou\t400\n好\thao\t500\n",
        )
        .unwrap();
        let mut engine = Engine::new(dict);
        engine.set_aux_codes(vec![Arc::new(
            AuxCodeTable::parse("都\tf\n兜\tp\n").unwrap(),
        )]);
        engine.set_aux_enabled(true);
        engine.set_phrase_aux_enabled(true);
        engine.set_delimiter_single_char_first(
            crate::engine::DelimiterSingleCharMode::AuxAndTrailing,
        );
        "womendouhao".chars().for_each(|k| engine.push(k));
        let base = pick(&engine, "我们都好");

        // P1-5: first Shift+Right jumps directly to index 0
        assert!(engine.move_phrase_aux_focus(&base, 1));
        assert_eq!(engine.phrase_aux_focus(), Some(0));
        // Wrap backwards from 0 -> last (3), then left to index 2 ("都")
        assert!(engine.move_phrase_aux_focus(&base, -1));
        assert_eq!(engine.phrase_aux_focus(), Some(3));
        assert!(engine.move_phrase_aux_focus(&base, -1));
        assert_eq!(engine.phrase_aux_focus(), Some(2));

        // P0-3: never prioritize single chars during phrase_aux
        assert!(!engine.should_prioritize_single_chars());

        // P0-1: synthesize "我们兜好" even though dictionary lacks the full phrase
        assert!(engine.aux_trigger(';'));
        engine.enter_aux();
        assert!(engine.push_aux_code('p'));
        assert!(texts(&engine).contains(&"我们兜好".to_owned()));

        // P1-4: direct aux mode still allows phrase_aux focus + trigger
        engine.clear_aux();
        engine.set_shuangpin(Some(crate::ShuangpinScheme::Xiaohe));
        engine.set_aux_mode(crate::AuxCodeMode::Direct);
        assert!(engine.direct_aux_active());
        assert!(engine.phrase_aux_available());
        // WCL.2: 直接辅码生效态下，只要键盘方案不占用 `;`，仍允许 `;` 进入引导键辅码态
        assert!(engine.aux_trigger(';'));
    }
}
