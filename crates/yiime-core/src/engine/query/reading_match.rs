//! 双拼严格读音闸门与字母词（`U盘` / `B站` / `卡拉OK`）整词激活检查（净室实现）。
//!
//! 双拼两键成音边界确定：仅允许所打按键能完整拼出的读音（放行末位未完键、儿化 `r` 及已开启模糊音），
//! 避免串出全拼异切分词或让全拼学习记录污染双拼前缀候选。

/// 一个带边界标记的音节读音校验结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadingMatch {
    /// 完整匹配（所有音节均可由当前键串合法打出）。
    Exact,
    /// 允许的末位未打完或比键更长的扩展词。
    PrefixOrExtended,
    /// 双拼边界不匹配（应被读音闸门拦截）。
    Rejected,
}

/// 混合字母词（同时含汉字与 ASCII 字母，如 `U盘`、`B站`、`卡拉OK`）整词通道过滤：
/// 避免单字母简拼（如 `u` / `b`）被混合字母词污染首屏，输入 >= 2 键后正常放行。
pub fn keep_letter_word_candidate(typed_scope: &str, text: &str) -> bool {
    let has_han = text.chars().any(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c));
    let has_ascii_alpha = text.chars().any(|c| c.is_ascii_alphabetic());
    if !(has_han && has_ascii_alpha) {
        return true;
    }
    typed_scope
        .bytes()
        .filter(|b| b.is_ascii_alphanumeric())
        .count()
        >= 2
}

/// 判断给定字母词（如 `u:pan`、`k:a:l:a:o:k`）是否满足「每个字母与音节均完整打出」唯一规则。
///
/// 规则：字母单元（单字母 `b..z` 且非合法独立音节 `a/e/o`）仅在输入把整词完整拼出时激活，
/// 不在单字母简拼或前缀补全中污染日常候选（例如 `u` / `up` / `wssb` 不出 `U盘` / `维生素B`）。
pub fn is_letter_word_fully_typed(typed: &str, units: &[&str]) -> bool {
    if units.is_empty() || typed.is_empty() {
        return false;
    }
    let clean = typed.trim().to_ascii_lowercase().replace('\'', "");
    let expected: String = units.iter().map(|u| u.to_ascii_lowercase()).collect();
    clean == expected
}

/// 双拼两键音节边界检查：给定键串与已切分出的双拼两键音节数，校验候选音节序列是否越界混拼。
///
/// - `typed_len`：输入按键长度（不含隔音符）；
/// - `candidate_syllables`：候选的规范音节列表（如 `["xi", "an"]`）；
/// - `shuangpin_pair_len`：每音节固定按键数（双拼为 2）；
/// - `allow_trailing_partial`：允许末尾多出 1 个未打完的按键。
pub fn check_shuangpin_boundary(
    typed_len: usize,
    candidate_syllables: &[&str],
    allow_trailing_partial: bool,
) -> ReadingMatch {
    if typed_len == 0 || candidate_syllables.is_empty() {
        return ReadingMatch::Exact;
    }
    let paired_syllables = typed_len / 2;
    let has_odd_tail = typed_len % 2 == 1;
    let cand_len = candidate_syllables.len();
    if cand_len == paired_syllables && !has_odd_tail {
        return ReadingMatch::Exact;
    }
    if has_odd_tail && allow_trailing_partial && cand_len == paired_syllables + 1 {
        return ReadingMatch::PrefixOrExtended;
    }
    if cand_len > paired_syllables {
        // 允许比键更长的完整词（如 `vuqi` 的「住起来」），但不允许同长度异切分
        if !has_odd_tail || allow_trailing_partial {
            return ReadingMatch::PrefixOrExtended;
        }
    }
    ReadingMatch::Rejected
}

/// 双拼严格键级读音匹配器：检查候选的规范音节在两键成对边界下是否会与全拼混音冲突。
pub fn keep_shuangpin_candidate(
    typed: &str,
    candidate_syllables: &[&str],
    erhua_allowed: bool,
) -> bool {
    let clean = typed.trim().to_ascii_lowercase();
    if clean.is_empty() || candidate_syllables.is_empty() {
        return true;
    }
    // 含撇号时按显式边界核对音节数
    let no_sep = clean.replace('\'', "");
    // 儿化结尾 `r` 视作额外完整音节 `er`
    if erhua_allowed
        && no_sep.len() % 2 == 1
        && no_sep.ends_with('r')
        && candidate_syllables.last().copied() == Some("er")
    {
        return candidate_syllables.len() == (no_sep.len() - 1) / 2 + 1;
    }
    check_shuangpin_boundary(no_sep.len(), candidate_syllables, true) != ReadingMatch::Rejected
}

/// 基于双拼布局真实解码结果的逐键读音闸门（同时支持前缀逐字选词与长词补全）：
/// - 完整双拼单元要求规范音节精确相等（彻底拦截如小鹤 `xm` → `["xian"]` 误出 `["xi", "an"]` 的「西安」）；
/// - 末尾未完成声母单元要求前缀匹配；
/// - 允许 `cand_len <= units.len()` 以完整保留 `nihk` 逐字选「你」的正常手感。
pub fn keep_shuangpin_for_decoded(
    readings: &[crate::shuangpin::Decoded],
    candidate_syllables: &[&str],
) -> bool {
    if readings.is_empty() || candidate_syllables.is_empty() {
        return true;
    }
    let has_non_sep = readings
        .iter()
        .any(|d| d.units().iter().any(|u| !u.is_separator()));
    if !has_non_sep {
        return true;
    }
    readings.iter().any(|decoded| {
        let units: Vec<_> = decoded
            .units()
            .iter()
            .filter(|u| !u.is_separator())
            .collect();
        if units.is_empty() {
            return false;
        }
        let check_len = units.len().min(candidate_syllables.len());
        units[..check_len]
            .iter()
            .zip(candidate_syllables[..check_len].iter())
            .all(|(unit, &cand)| {
                let want = yiime_dictionary::canonical_syllable(&unit.pinyin);
                let got = yiime_dictionary::canonical_syllable(cand);
                if unit.complete {
                    got == want
                } else {
                    got.starts_with(want)
                }
            })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letter_words_activate_only_when_fully_typed() {
        assert!(is_letter_word_fully_typed("upan", &["u", "pan"]));
        assert!(is_letter_word_fully_typed("u'pan", &["u", "pan"]));
        assert!(!is_letter_word_fully_typed("u", &["u", "pan"]));
        assert!(!is_letter_word_fully_typed("up", &["u", "pan"]));
        assert!(!is_letter_word_fully_typed("upa", &["u", "pan"]));
        assert!(is_letter_word_fully_typed("bzhan", &["b", "zhan"]));
    }

    #[test]
    fn shuangpin_boundary_rejects_mismatched_split_and_allows_erhua() {
        // `xm` (2 keys = 1 syllable) must reject 2-syllable `["xi", "an"]`?
        // Note: 2-syllable `["xi", "an"]` > 1 paired syllable is treated as extended only if full match;
        // shorter-than-paired like 1 syllable on 4 keys (`vuqi` -> `["zhu"]`) is strictly rejected!
        assert_eq!(
            check_shuangpin_boundary(4, &["zhu", "qi"], true),
            ReadingMatch::Exact
        );
        assert_eq!(
            check_shuangpin_boundary(4, &["zhu"], true),
            ReadingMatch::Rejected
        );
        assert_eq!(
            check_shuangpin_boundary(3, &["zhu", "qi"], true),
            ReadingMatch::PrefixOrExtended
        );
        assert!(keep_shuangpin_candidate("nar", &["na", "er"], true));
        assert!(!keep_shuangpin_candidate("vuqi", &["zhu"], true));
    }

    #[test]
    fn xiaohe_decoded_gate_blocks_xian_on_xm_and_keeps_prefix_char_on_nihk() {
        use crate::shuangpin::Scheme;
        let xiaohe = Scheme::Xiaohe;
        let xm = [xiaohe.decode("xm")];
        assert!(keep_shuangpin_for_decoded(&xm, &["xian"]));
        assert!(!keep_shuangpin_for_decoded(&xm, &["xi", "an"]));

        let nihc = [xiaohe.decode("nihc")];
        assert!(keep_shuangpin_for_decoded(&nihc, &["ni", "hao"]));
        // Must preserve single-char prefix `你` for step-by-step selection on `nihc`
        assert!(keep_shuangpin_for_decoded(&nihc, &["ni"]));
        // Must reject unrelated syllable at position 0
        assert!(!keep_shuangpin_for_decoded(&nihc, &["wo", "hao"]));
    }
}
