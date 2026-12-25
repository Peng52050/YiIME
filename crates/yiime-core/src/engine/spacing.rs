//! 自动空格（`[general] auto_space`）的上下文：光标前一个字符是什么，接下来交给应用的文本前面要不要补空格。
//! 上屏译词（[`Engine::word_space_before`]）与连续选英文词（[`Engine::english_space_before`]）
//! 各有一条不看开关的词间空格。

use super::Engine;
use crate::spacing::{needs_english_space, needs_space, needs_word_space, word_boundary_before};

impl Engine {
    /// 同步宿主光标前一个 Unicode 字符（仅空闲且无暂存标点时生效，组句期间忽略）。
    /// 供支持文档读取的宿主（如 macOS `TSMDocumentAccess`）在切应用、移动光标或 ABC 切回后刷新上下文，
    /// 让 `auto_space` 与 `english_punct_after_alnum` 跨应用、跨光标移动保持准确。
    pub fn set_context_char(&mut self, ch: Option<char>) {
        if !self.composition.is_empty() || self.pending_alnum_punct.is_some() {
            return;
        }
        self.context_char = ch;
        self.context_known_empty = ch.is_none();
        self.punctuation
            .set_after_digit(ch.is_some_and(|c| c.is_ascii_digit()));
    }

    /// 壳把 `next` 交给应用之前调（上屏候选、原样上屏、直通字符都算）。与上文是中西文交界时把补的空格记成一次直通
    /// （退格撤销按它计数）并返回 true，壳在 `next` 前面插一个空格；没开自动空格、不知道上文时返回 false。
    pub fn auto_space_before(&mut self, next: &str) -> bool {
        let Some(first) = next.chars().next() else {
            return false;
        };
        if !self.auto_space
            || self.private
            || !self
                .previous_char()
                .is_some_and(|prev| needs_space(prev, first))
        {
            return false;
        }
        self.note_passthrough(' ');
        true
    }

    /// 上屏译词前调：译词与上文都是西文这类用空格分词的文字时（见 [`needs_word_space`]）补一个空格，
    /// 不看自动空格开没开（`hola` 接着上屏 `mundo` 得 `hola mundo`）。补了就记成一次直通并返回 true。
    pub(super) fn word_space_before(&mut self, next: &str) -> bool {
        let Some(first) = next.chars().next() else {
            return false;
        };
        if !self
            .previous_char()
            .is_some_and(|prev| needs_word_space(prev, first))
        {
            return false;
        }
        self.note_passthrough(' ');
        true
    }

    /// 连续选英文词前调：紧挨着的上一次也是选词上屏、且末字与 `next` 首字都是西文词字符时
    /// （见 [`needs_english_space`]）补一个空格，不看自动空格开没开（`very` 接着选 `busy` 得 `very busy`）。
    /// 直通字符（`.`、数字、`Shift+字母`）、标点、原样上屏与焦点离开后都不补，避免 `github. com` / `3 px`。
    pub(super) fn english_space_before(&mut self, next: &str) -> bool {
        let Some(first) = next.chars().next() else {
            return false;
        };
        if !self
            .previous_candidate_char()
            .is_some_and(|prev| needs_english_space(prev, first))
        {
            return false;
        }
        self.note_passthrough(' ');
        true
    }

    /// 最近一条没被退格删掉的上屏若来自选词，返回它的西文末字；直通字符、标点、删了一半或没记录时返回 `None`。
    ///
    /// 壳送来应用光标前文（`rescoring_before`）且没有尚未落地的暂留选词时，以前文核对：
    /// Windows TSF 不拦截组句外的空格 / 回车 / 退格 / Shift 大写，前文末尾若不再是某个已选英文词
    /// （如 `"very "`、`"C"`、`""`、`"very\r\n"`），不再误补空格；退格删回前一个已选英文词（`"very"`）时仍可续补。
    fn previous_candidate_char(&self) -> Option<char> {
        if self.held.is_empty()
            && let Some(before) = self.rescoring_before.as_deref()
        {
            let mut first_live = true;
            for commit in self.recent_commits.iter().rev() {
                if commit.is_erased() {
                    continue;
                }
                if commit.erased > 0 {
                    return None;
                }
                if let Some(word) = commit.english_tail.as_deref()
                    && before.ends_with(word)
                    && (first_live || word_boundary_before(before, word))
                {
                    return word.chars().last();
                }
                if first_live
                    && commit.english_tail.is_none()
                    && !commit.text.is_empty()
                    && before.ends_with(&commit.text)
                {
                    return None;
                }
                first_live = false;
            }
            return None;
        }
        for commit in self.recent_commits.iter().rev() {
            match commit.erased {
                0 => return commit.english_tail.as_deref()?.chars().last(),
                erased if erased >= commit.chars => continue,
                _ => return None,
            }
        }
        None
    }

    /// 光标前一个字符：优先采用宿主/会话同步的最新上下文；明确位于文首或刚被退格清空时返回 `None`；
    /// 否则回退到最近上屏记录与组句开始时读到的前文。
    pub fn previous_char(&self) -> Option<char> {
        if let Some(ch) = self.context_char {
            return Some(ch);
        }
        if self.context_known_empty {
            return None;
        }
        for commit in self.recent_commits.iter().rev() {
            match commit.erased {
                0 => return commit.tail,
                erased if erased >= commit.chars => continue,
                _ => return None,
            }
        }
        if self.composition.is_empty() {
            return None;
        }
        self.rescoring_before.as_deref()?.chars().last()
    }
}

#[cfg(test)]
mod tests {
    use crate::Engine;
    use crate::punctuation::AlnumPunctAction;
    use yiime_dictionary::Dictionary;

    fn test_engine() -> Engine {
        let dict = Dictionary::parse("我\two\t100\n开发\tkai fa\t100\n").unwrap();
        Engine::new(dict)
    }

    #[test]
    fn english_punct_after_alnum_stages_corrects_flushes_and_discards() {
        let mut engine = test_engine();
        engine.set_full_width_punctuation(true);
        engine.set_english_punct_after_alnum(true);

        // `12:30`：数字后首个 `:` 暂存，敲 `3` 时落实为 ASCII `:`
        engine.note_passthrough('1');
        engine.note_passthrough('2');
        assert_eq!(
            engine.decide_alnum_punctuation(':'),
            AlnumPunctAction::Hold(':')
        );
        assert_eq!(engine.pending_alnum_punct(), Some(':'));
        assert_eq!(engine.flush_pending_alnum_punct(), Some(':'));
        assert_eq!(engine.pending_alnum_punct(), None);
        assert_eq!(engine.previous_char(), Some(':'));

        // `12::`：连续两次按 `:` 纠正为中文 `：`
        engine.note_passthrough('2');
        assert_eq!(
            engine.decide_alnum_punctuation(':'),
            AlnumPunctAction::Hold(':')
        );
        assert_eq!(
            engine.decide_alnum_punctuation(':'),
            AlnumPunctAction::Correct("：")
        );
        assert_eq!(engine.pending_alnum_punct(), None);
        assert_eq!(engine.previous_char(), Some('：'));

        // `3..`：数字后连续两次按 `.` 纠正为中文 `。`（不被 after_digit 拦住）
        engine.note_passthrough('3');
        assert_eq!(
            engine.decide_alnum_punctuation('.'),
            AlnumPunctAction::Hold('.')
        );
        assert_eq!(
            engine.decide_alnum_punctuation('.'),
            AlnumPunctAction::Correct("。")
        );

        // 字母后退格丢弃暂存标点，保留字母上文，再按可再次暂存
        engine.set_context_char(Some('o'));
        assert_eq!(
            engine.decide_alnum_punctuation(','),
            AlnumPunctAction::Hold(',')
        );
        assert!(engine.discard_pending_alnum_punct());
        assert_eq!(engine.previous_char(), Some('o'));
        assert_eq!(
            engine.decide_alnum_punctuation(','),
            AlnumPunctAction::Hold(',')
        );

        // 不可纠正或已设保持半角的符号直接放行 ASCII
        assert!(engine.discard_pending_alnum_punct());
        engine.set_half_width_symbols("`");
        assert_eq!(
            engine.decide_alnum_punctuation('/'),
            AlnumPunctAction::PassAscii
        );
        assert_eq!(
            engine.decide_alnum_punctuation('`'),
            AlnumPunctAction::PassAscii
        );

        // 汉字后不暂存，走常规中文标点
        engine.set_context_char(Some('我'));
        assert_eq!(
            engine.decide_alnum_punctuation(','),
            AlnumPunctAction::Normal
        );

        // 自动补全的中文成对符号闭合（如 `（1）`）不被英文标点规则抢占
        engine.set_pair_punctuation(true, false);
        let opened = engine.punctuate('(').unwrap();
        assert_eq!(opened, "（");
        assert!(engine.pair_punctuation(opened, false).is_some());
        engine.note_passthrough('1');
        assert_eq!(
            engine.decide_alnum_punctuation(')'),
            AlnumPunctAction::Normal
        );
        assert!(!engine.should_pass_ascii_after_alnum(')'));
        assert!(engine.should_pass_ascii_after_alnum(':'));
        assert!(!engine.should_pass_ascii_after_alnum(' '));
    }

    #[test]
    fn auto_space_uses_host_context_char_and_ignores_it_while_composing() {
        let mut engine = test_engine();
        engine.set_auto_space(true);

        // 宿主同步光标前是汉字，空闲敲数字或大写字母自动补前导空格
        engine.set_context_char(Some('我'));
        assert!(engine.auto_space_before("1"));
        engine.note_passthrough('1');
        assert!(!engine.auto_space_before("2"));

        // 宿主同步光标前是英文字母，组句中忽略置空并给中文候选补前导空格
        engine.set_context_char(Some('t'));
        engine.push('k');
        engine.push('a');
        engine.push('i');
        engine.push('f');
        engine.push('a');
        engine.set_context_char(None);
        let list = engine.query().unwrap();
        let candidate = list.candidates.items[0].clone();
        assert_eq!(engine.commit(&candidate), " 开发");

        // 宿主明确确认在文首（None），不误补前导空格
        engine.set_context_char(None);
        assert!(!engine.auto_space_before("1"));
        assert!(!engine.auto_space_before("我"));
    }
}
