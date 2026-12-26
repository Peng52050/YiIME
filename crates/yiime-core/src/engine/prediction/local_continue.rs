//! 本地零延迟一键续写（`WBH.2`）：
//! 当输入 >= 2 音节且当前首选为中文词/句时，基于本地词库与用户学习强转移零阻塞生成续写提示；
//! `Tab` 采纳整段续写，`Shift+Tab` 仅采纳紧随首选后的第一个续写词（断网可用，不挤占 1–9 主候选）。

use super::Engine;
use crate::candidate::{Candidate, CandidateKind};

impl Engine {
    /// 纯本地零阻塞生成首选续写提示（不联网、不改候选排序）。
    pub fn local_continuation_hint(&self, lead: &Candidate) -> Option<String> {
        if self.english_mode || self.zhuyin || self.in_custom_reverse() || self.in_symbol_guide() {
            return None;
        }
        if !matches!(
            lead.kind,
            CandidateKind::Chinese | CandidateKind::Sentence | CandidateKind::Code
        ) {
            return None;
        }
        if lead.syllables.len() < 2 && lead.text.chars().count() < 2 {
            return None;
        }
        let next = self
            .choice
            .as_ref()
            .and_then(|c| c.model.next_words(&lead.text, false, 1).into_iter().next())?;
        if next.text.is_empty() {
            return None;
        }
        Some(format!("{}{}", lead.text, next.text))
    }
}

/// 从完整续写串中截取紧随 `lead` 之后的第一个续写单元（供 `Shift+Tab` 单级采纳）。
pub fn first_word_continuation(lead: &str, full: &str) -> String {
    let Some(tail) = full.strip_prefix(lead) else {
        return full.to_owned();
    };
    let trimmed = tail.trim_start();
    let leading_ws = &tail[..tail.len() - trimmed.len()];
    if trimmed.is_empty() {
        return lead.to_owned();
    }
    let first = if let Some((head, _)) = trimmed.split_once(char::is_whitespace) {
        head
    } else if trimmed.chars().count() > 2 {
        let end = trimmed
            .char_indices()
            .nth(2)
            .map_or(trimmed.len(), |(idx, _)| idx);
        &trimmed[..end]
    } else {
        trimmed
    };
    format!("{lead}{leading_ws}{first}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use yiime_dictionary::Dictionary;

    #[test]
    fn first_word_continuation_splits_chinese_and_spaced_tails() {
        assert_eq!(first_word_continuation("今天", "今天天气不错"), "今天天气");
        assert_eq!(first_word_continuation("今天", "今天很好"), "今天很好");
        assert_eq!(
            first_word_continuation("hello", "hello world again"),
            "hello world"
        );
    }

    #[test]
    fn local_continuation_hint_works_offline_and_skips_short_english() {
        let dict = Dictionary::parse("今天\tjin tian\t5000\n").unwrap();
        let mut engine = Engine::new(dict);
        engine.set_english_mode(true);
        let en = Candidate {
            text: "hello".to_owned(),
            kind: CandidateKind::English,
            syllables: Vec::new(),
            reading: None,
            translation: None,
            aux_code: None,
        };
        assert_eq!(engine.local_continuation_hint(&en), None);
        engine.set_english_mode(false);
        let short = Candidate {
            text: "你".to_owned(),
            kind: CandidateKind::Chinese,
            syllables: vec!["ni".to_owned()],
            reading: None,
            translation: None,
            aux_code: None,
        };
        assert_eq!(engine.local_continuation_hint(&short), None);
    }
}
