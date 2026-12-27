//! `Tab` / `Shift+Tab` 本地与云端两级续写决策（`WBH.2`，与 Windows `continuation.rs` 同口径）。

/// 一次 `Tab` / `Shift+Tab` 按键在续写层的决策结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ContinuationDecision {
    /// 不消费续写，交回原有的网格展开 / 翻页逻辑。
    None,
    /// 采纳云端整句补全（`Tab` 且存在 `self.sentence`）。
    CloudSentence(String),
    /// 采纳本地零延迟完整续写（`Tab` 且无云端整句）。
    LocalFull(String),
    /// 仅采纳紧随首选后的第一个本地续写词（`Shift+Tab` 且无云端整句）。
    LocalFirstWord(String),
}

/// 根据当前会话状态决定是否由续写层消费 `Tab` / `Shift+Tab`。
///
/// - 网格已展开或处于英文模式：返回 [`ContinuationDecision::None`]；
/// - `shift == true` 且存在云端整句：保留既有契约（`Shift+Tab` 翻上一页，不消费云端整句）；
/// - `shift == true` 且无云端整句：截取本地续写提示的首个续写单元；
/// - `shift == false`：云端整句优先，否则采纳本地零延迟完整续写。
pub(super) fn decide_tab_continuation(
    grid_open: bool,
    english_mode: bool,
    shift: bool,
    cloud_sentence: Option<&str>,
    lead_text: Option<&str>,
    local_hint: Option<&str>,
    split_first_word: impl FnOnce(&str, &str) -> String,
) -> ContinuationDecision {
    if grid_open || english_mode {
        return ContinuationDecision::None;
    }
    if shift {
        if cloud_sentence.is_some() {
            return ContinuationDecision::None;
        }
        let (Some(lead), Some(hint)) = (lead_text, local_hint) else {
            return ContinuationDecision::None;
        };
        return ContinuationDecision::LocalFirstWord(split_first_word(lead, hint));
    }
    if let Some(sentence) = cloud_sentence {
        return ContinuationDecision::CloudSentence(sentence.to_owned());
    }
    match local_hint {
        Some(hint) => ContinuationDecision::LocalFull(hint.to_owned()),
        None => ContinuationDecision::None,
    }
}

#[cfg(test)]
mod tests {
    use super::{ContinuationDecision, decide_tab_continuation};

    fn fake_split(lead: &str, full: &str) -> String {
        let tail = full.strip_prefix(lead).unwrap_or(full);
        let end = tail
            .char_indices()
            .nth(2)
            .map_or(tail.len(), |(idx, _)| idx);
        format!("{lead}{}", &tail[..end])
    }

    #[test]
    fn skips_when_grid_open_or_english_mode() {
        assert_eq!(
            decide_tab_continuation(
                true,
                false,
                false,
                Some("云端"),
                Some("今天"),
                Some("今天天气不错"),
                fake_split
            ),
            ContinuationDecision::None
        );
        assert_eq!(
            decide_tab_continuation(
                false,
                true,
                false,
                None,
                Some("today"),
                Some("today is good"),
                fake_split
            ),
            ContinuationDecision::None
        );
    }

    #[test]
    fn tab_prefers_cloud_sentence_then_local_full() {
        assert_eq!(
            decide_tab_continuation(
                false,
                false,
                false,
                Some("云端整句"),
                Some("今天"),
                Some("今天天气不错"),
                fake_split
            ),
            ContinuationDecision::CloudSentence("云端整句".to_owned())
        );
        assert_eq!(
            decide_tab_continuation(
                false,
                false,
                false,
                None,
                Some("今天"),
                Some("今天天气不错"),
                fake_split
            ),
            ContinuationDecision::LocalFull("今天天气不错".to_owned())
        );
    }

    #[test]
    fn shift_tab_accepts_first_word_only_when_no_cloud_sentence() {
        assert_eq!(
            decide_tab_continuation(
                false,
                false,
                true,
                Some("云端整句"),
                Some("今天"),
                Some("今天天气不错"),
                fake_split
            ),
            ContinuationDecision::None
        );
        assert_eq!(
            decide_tab_continuation(
                false,
                false,
                true,
                None,
                Some("今天"),
                Some("今天天气不错"),
                fake_split
            ),
            ContinuationDecision::LocalFirstWord("今天天气".to_owned())
        );
    }
}
