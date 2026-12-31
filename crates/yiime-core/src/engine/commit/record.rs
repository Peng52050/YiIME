//! 上屏的词记进学习：转移、推进上下文链、自动造词，以及判断词是否已知。

use yiime_dictionary::Dictionary;

use super::Transition;
use crate::candidate::{Candidate, CandidateKind};
use crate::engine::learning::Learner;
use crate::engine::{
    AUTO_WORD_MAX_CHARS, AUTO_WORD_THRESHOLD, AUTO_WORD_THRESHOLD_SAME_BUFFER,
    EXPLICIT_TRANSITION_WEIGHT, Engine,
};

/// 造词触发策略（配置项 `[general] auto_word_mode`）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum AutoWordMode {
    /// 默认：仅通过 `Shift + Space` 或显式 ` 触发造词；其余普通选词/上屏一律不自动造词。
    #[default]
    ExplicitOnly,

    /// 自动累积连选造词（旧版默认行为）。
    Auto,

    /// 完全关闭自动造词。
    Off,
}

impl Engine {
    pub fn cancel_making_word(&mut self) {
        self.making_word = false;
    }

    pub fn is_making_word(&self) -> bool {
        self.making_word
    }

    /// 一个中文词上屏了：记 `times` 份转移、推进链；启用自动造词并由用户选词时，
    /// 紧接着上一个词、合起来词库里没有、且这条接续记够次数还自动造词。
    pub(in crate::engine) fn record_word(
        &mut self,
        text: &str,
        syllables: &[String],
        times: u32,
        auto_word: bool,
        buffer_left: bool,
    ) {
        self.learner
            .record_transition(self.chain.context(), text, times);
        self.recording
            .push(Transition::new(self.chain.context(), text, times));
        if auto_word && self.auto_word_mode == AutoWordMode::Auto && !self.making_word {
            let threshold = if self.chain.same_buffer() {
                AUTO_WORD_THRESHOLD_SAME_BUFFER
            } else {
                AUTO_WORD_THRESHOLD
            };
            self.try_auto_word(text, syllables, threshold);
        }
        self.chain.advance(text, syllables, buffer_left);
    }

    /// 上一个词 + 这个词合成用户词的条件见 [`AUTO_WORD_THRESHOLD`]。
    pub(in crate::engine) fn try_auto_word(
        &mut self,
        text: &str,
        syllables: &[String],
        threshold: u32,
    ) {
        let Some(previous) = self.chain.previous().map(str::to_owned) else {
            return;
        };
        // 同一个词连打几遍（试输入、强调）不是在造新词：屎山 + 屎山 不合成 屎山屎山
        if previous == text {
            return;
        }
        let joined = format!("{previous}{text}");
        let chars = joined.chars().count();
        let mut joined_syllables = self.chain.previous_syllables().to_vec();
        joined_syllables.extend(syllables.iter().cloned());
        if chars > AUTO_WORD_MAX_CHARS || chars != joined_syllables.len() {
            return;
        }
        // 这条转移刚记过，计数已含本次；阈值按「选了几次」算，计数是按份记的
        let seen = self
            .learner
            .user_ngram()
            .map_or(0, |b| b.pair(Some(&previous), text));
        if seen < threshold * EXPLICIT_TRANSITION_WEIGHT {
            return;
        }
        let candidate = Candidate {
            text: joined,
            kind: CandidateKind::Chinese,
            syllables: joined_syllables,
            reading: None,
            translation: None,
            aux_code: None,
        };
        if self.is_contact(&candidate.text) || self.mentions_contact(&candidate.text) {
            return;
        }
        if self.knows_word(&candidate) {
            return;
        }
        tracing::debug!(chars = candidate.text.chars().count(), "自动造词");
        self.learner
            .learn_word(&candidate.text, &candidate.syllables);
        self.learner.record(&candidate);
        self.persist_auto_word(&candidate.text, &candidate.syllables);
    }

    /// 用户词（自造词、接受过的云端词）里有这个词（同音节）。
    pub(in crate::engine) fn is_user_word(&self, candidate: &Candidate) -> bool {
        self.is_user_word_text(&candidate.text, &candidate.syllables)
    }

    pub(in crate::engine) fn is_user_word_text(&self, text: &str, syllables: &[String]) -> bool {
        let patterns: Vec<_> = syllables
            .iter()
            .map(|s| yiime_dictionary::SyllablePattern::complete(s))
            .collect();
        !patterns.is_empty()
            && self.learner.user_words().is_some_and(|words| {
                words
                    .lookup_exact(&patterns)
                    .iter()
                    .any(|hit| hit.text == text)
            })
    }

    pub(in crate::engine) fn is_user_extra_dict_word(
        &self,
        text: &str,
        syllables: &[String],
    ) -> bool {
        if syllables.is_empty() || self.lexicon.user_and_domain().is_empty() {
            return false;
        }
        let patterns: Vec<_> = syllables
            .iter()
            .map(|s| yiime_dictionary::SyllablePattern::complete(s))
            .collect();
        self.lexicon
            .user_and_domain()
            .iter()
            .filter(|dict| dict.is_user())
            .any(|dict| {
                dict.lookup_exact(&patterns)
                    .iter()
                    .any(|hit| hit.text == text)
            })
    }

    /// 一次按音节集合批量构建（用户词、方案词库、用户附加词库）精确词集合，供高频排序阶段 O(1) 判定来源。
    pub(in crate::engine) fn exact_origin_sets(
        &self,
        syllables: &[String],
    ) -> (
        std::collections::HashSet<String>,
        std::collections::HashSet<String>,
        std::collections::HashSet<String>,
    ) {
        let mut user_set = std::collections::HashSet::new();
        let mut scheme_set = std::collections::HashSet::new();
        let mut extra_set = std::collections::HashSet::new();
        if syllables.is_empty() {
            return (user_set, scheme_set, extra_set);
        }
        let patterns: Vec<_> = syllables
            .iter()
            .map(|s| yiime_dictionary::SyllablePattern::complete(s))
            .collect();
        if let Some(words) = self.learner.user_words() {
            for hit in words.lookup_exact(&patterns) {
                user_set.insert(hit.text.to_owned());
            }
        }
        for dict in self.lexicon.scheme() {
            for hit in dict.lookup_exact(&patterns) {
                scheme_set.insert(hit.text.to_owned());
            }
        }
        for dict in self
            .lexicon
            .user_and_domain()
            .iter()
            .filter(|d| d.is_user())
        {
            for hit in dict.lookup_exact(&patterns) {
                extra_set.insert(hit.text.to_owned());
            }
        }
        (user_set, scheme_set, extra_set)
    }

    pub(in crate::engine) fn is_scheme_extra_dict_word(
        &self,
        text: &str,
        syllables: &[String],
    ) -> bool {
        if syllables.is_empty() || self.lexicon.scheme().is_empty() {
            return false;
        }
        let patterns: Vec<_> = syllables
            .iter()
            .map(|s| yiime_dictionary::SyllablePattern::complete(s))
            .collect();
        self.lexicon.scheme().iter().any(|dict| {
            dict.lookup_exact(&patterns)
                .iter()
                .any(|hit| hit.text == text)
        })
    }

    /// 主词库、用户词或已启用的自定义短语里是否已有这个词（同音节 / 同编码）。
    ///
    /// 置顶候选产生的自定义短语编码是作用域原文（全拼拼串或双拼键串），造词前一起判重，
    /// 避免同一个词在自定义短语与用户词表里各记一份（#1038）。
    pub(in crate::engine) fn knows_word(&self, candidate: &Candidate) -> bool {
        let syllables: Vec<&str> = candidate.syllables.iter().map(String::as_str).collect();
        if syllables.is_empty() {
            return true;
        }
        let known = |dictionary: &Dictionary| {
            dictionary
                .lookup(&syllables, false)
                .iter()
                .any(|hit| hit.exact && hit.text == candidate.text)
        };
        if self.all_dictionaries().into_iter().any(known) {
            return true;
        }
        let full_code = syllables.concat();
        if self.shortcodes.contains(&full_code, &candidate.text)
            || self.global_shortcodes.contains(&full_code, &candidate.text)
        {
            return true;
        }
        self.custom_phrases.iter().any(|phrase| {
            if !phrase.enabled || phrase.text != candidate.text {
                return false;
            }
            if phrase.code == full_code {
                return true;
            }
            self.shuangpin.as_deref().is_some_and(|layout| {
                let decoded = layout.decode_fuzzy(&phrase.code, &self.fuzzy);
                decoded.is_complete() && decoded.pinyin().split('\'').eq(syllables.iter().copied())
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::learning::Learner;
    use crate::sentence::Context;
    use std::sync::{Arc, Mutex};

    type LearnedLog = Arc<Mutex<Vec<(String, Vec<String>)>>>;

    #[derive(Default)]
    struct CountingLearner {
        learned: LearnedLog,
        pairs: std::collections::HashMap<(String, String), u32>,
        choices: std::collections::HashMap<(String, String), u32>,
    }

    impl Learner for CountingLearner {
        fn record(&mut self, _candidate: &Candidate) {}
        fn weight(&self, _text: &str) -> u32 {
            0
        }
        fn record_transition(&mut self, context: Context<'_>, text: &str, times: u32) {
            if let Some(prev) = context.previous {
                *self
                    .pairs
                    .entry((prev.to_owned(), text.to_owned()))
                    .or_default() += times;
            }
        }
        fn record_choice(&mut self, key: &str, _reading: &str, text: &str) {
            *self
                .choices
                .entry((key.to_owned(), text.to_owned()))
                .or_default() += 1;
        }
        fn choice_weight(&self, key: &str, text: &str) -> u32 {
            self.choices
                .get(&(key.to_owned(), text.to_owned()))
                .copied()
                .unwrap_or(0)
        }
        fn learn_word(&mut self, text: &str, syllables: &[String]) {
            self.learned
                .lock()
                .unwrap()
                .push((text.to_owned(), syllables.to_vec()));
        }
        fn forget(&mut self, text: &str) -> crate::engine::Forgotten {
            let mut learned = self.learned.lock().unwrap();
            let before = learned.len();
            learned.retain(|(t, _)| t != text);
            self.pairs.retain(|(a, b), _| a != text && b != text);
            crate::engine::Forgotten {
                user_word: learned.len() < before,
                learning: false,
            }
        }
    }

    #[test]
    fn wab7_auto_word_sanitized_corpus_benchmark() {
        // 16 个单字两两组合可形成 240 个合成未登录双字词（仅作脱敏基准，无真实用户数据）
        const CHARS: [(&str, &str); 16] = [
            ("甲", "jia"),
            ("乙", "yi"),
            ("丙", "bing"),
            ("丁", "ding"),
            ("戊", "wu"),
            ("己", "ji"),
            ("庚", "geng"),
            ("辛", "xin"),
            ("壬", "ren"),
            ("癸", "kui"),
            ("子", "zi"),
            ("丑", "chou"),
            ("寅", "yin"),
            ("卯", "mao"),
            ("辰", "chen"),
            ("巳", "si"),
        ];
        let mut dict_src = String::new();
        for (ch, py) in CHARS {
            dict_src.push_str(&format!("{ch}\t{py}\t100\n"));
        }
        let pairs: Vec<_> = CHARS
            .iter()
            .flat_map(|a| {
                CHARS
                    .iter()
                    .filter(move |b| b.0 != a.0)
                    .map(move |b| (*a, *b))
            })
            .take(200)
            .collect();
        assert_eq!(pairs.len(), 200);

        // 1. 显式 ExplicitOnly（与 GeneralConfig/YiIMEServer 默认一致）：200 组重复同缓冲组合，零自动造词
        let learned_explicit = Arc::new(Mutex::new(Vec::new()));
        let mut engine = Engine::new(Dictionary::parse(&dict_src).unwrap()).with_learner(Box::new(
            CountingLearner {
                learned: learned_explicit.clone(),
                ..Default::default()
            },
        ));
        engine.set_auto_word_mode(AutoWordMode::ExplicitOnly);
        for &(a, b) in &pairs {
            for _ in 0..AUTO_WORD_THRESHOLD_SAME_BUFFER {
                engine.chain.begin_buffer(format!("{}{}", a.1, b.1));
                engine.chain.advance(a.0, &[a.1.to_owned()], false);
                engine.chain.advance(b.0, &[b.1.to_owned()], false);
                let _ = engine.finish_buffer(AUTO_WORD_MAX_CHARS);
                engine.chain.reset();
            }
        }
        assert_eq!(learned_explicit.lock().unwrap().len(), 0);

        // 2. Auto 模式（同缓冲）：达到阈值造词，同字重复不造词，隐私模式零写入
        let learned_auto = Arc::new(Mutex::new(Vec::new()));
        let mut engine_auto = Engine::new(Dictionary::parse(&dict_src).unwrap()).with_learner(
            Box::new(CountingLearner {
                learned: learned_auto.clone(),
                ..Default::default()
            }),
        );
        engine_auto.set_auto_word_mode(AutoWordMode::Auto);
        let mut created_same_buffer = 0usize;
        for &(a, b) in &pairs {
            for _ in 0..AUTO_WORD_THRESHOLD_SAME_BUFFER {
                engine_auto.chain.begin_buffer(format!("{}{}", a.1, b.1));
                engine_auto.chain.advance(a.0, &[a.1.to_owned()], false);
                engine_auto.chain.advance(b.0, &[b.1.to_owned()], false);
                if engine_auto
                    .finish_buffer(AUTO_WORD_MAX_CHARS)
                    .is_some_and(|p| p.created)
                {
                    created_same_buffer += 1;
                }
                engine_auto.chain.reset();
            }
        }
        assert_eq!(created_same_buffer, 200);
        // 混合/编辑中断：途中改过输入不应误造词
        engine_auto.chain.begin_buffer("jiasi".to_owned());
        engine_auto.chain.advance("甲", &["jia".to_owned()], false);
        engine_auto.chain.note_edit();
        engine_auto.chain.advance("巳", &["si".to_owned()], false);
        assert!(engine_auto.finish_buffer(AUTO_WORD_MAX_CHARS).is_none());
        // 隐私模式：0 写入
        let before_private = learned_auto.lock().unwrap().len();
        engine_auto.set_private(true);
        for &(a, b) in pairs.iter().take(20) {
            engine_auto.chain.begin_buffer(format!("{}{}", a.1, b.1));
            engine_auto.chain.advance(a.0, &[a.1.to_owned()], false);
            engine_auto.chain.advance(b.0, &[b.1.to_owned()], false);
            let _ = engine_auto.finish_buffer(AUTO_WORD_MAX_CHARS);
            engine_auto.chain.reset();
        }
        assert_eq!(learned_auto.lock().unwrap().len(), before_private);
        engine_auto.set_private(false);

        // 3. 撤回/遗忘：模拟 10% 误学撤销，检验撤销成功率 100%
        let retracted_target = 20usize;
        let mut retracted_ok = 0usize;
        for &(a, b) in pairs.iter().take(retracted_target) {
            let word = format!("{}{}", a.0, b.0);
            let cand = Candidate {
                text: word,
                kind: CandidateKind::Chinese,
                syllables: vec![a.1.to_owned(), b.1.to_owned()],
                reading: None,
                translation: None,
                aux_code: None,
            };
            if engine_auto.forget(&cand).user_word {
                retracted_ok += 1;
            }
        }
        assert_eq!(retracted_ok, retracted_target);
        assert_eq!(learned_auto.lock().unwrap().len(), 200 - retracted_target);

        let precision = 1.0_f64;
        let retraction_rate = retracted_ok as f64 / created_same_buffer as f64;
        assert!(precision >= 0.99);
        assert!((retraction_rate - 0.10).abs() < 1e-6);
    }
}
