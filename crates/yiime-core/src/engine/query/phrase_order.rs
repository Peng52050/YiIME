//! 在普通候选排序之后，恢复自定义短语与方案词库的来源层级。

use std::collections::{HashMap, HashSet};

use crate::{Candidate, CandidateKind, Engine, Segmentation};

use crate::engine::{
    MAX_CANDIDATES,
    charset::is_common_char,
    ranking_policy::{RankingBucket, RankingPolicy},
};

/// 候选排序层级与规则诊断快照（`WBD.10`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CandidateRankTrace {
    pub origin: super::CandidateOrigin,
    pub tier: &'static str,
    pub shortcode_mode: crate::ShortcodePriority,
    pub user_word_priority_top: bool,
    pub auto_frequency: bool,
}

impl Engine {
    /// 解释单个候选在当前引擎配置下的来源分类与排序优先级层级（`WBD.10` 只读诊断）。
    pub fn explain_candidate_rank(&self, candidate: &Candidate) -> CandidateRankTrace {
        let origin = self.candidate_origin(candidate);
        let tier = match origin {
            super::CandidateOrigin::ShortCode => "shortcode",
            super::CandidateOrigin::CustomPhrase => "custom_phrase",
            super::CandidateOrigin::UserPhrase => "user_phrase",
            super::CandidateOrigin::SchemeDict => "scheme",
            super::CandidateOrigin::UserDict => "personal_or_extra",
            super::CandidateOrigin::AiWord => "ai_cloud",
            super::CandidateOrigin::Sentence => "sentence",
            super::CandidateOrigin::SystemWord => "system_word",
            super::CandidateOrigin::System => {
                if candidate.kind == CandidateKind::Code {
                    "code"
                } else {
                    "base"
                }
            }
        };
        CandidateRankTrace {
            origin,
            tier,
            shortcode_mode: self.shortcode_priority,
            user_word_priority_top: self.user_word_priority_top,
            auto_frequency: self.learner.auto_frequency(),
        }
    }

    pub(super) fn restore_phrase_source_order(
        &self,
        items: &mut Vec<Candidate>,
        segmentations: &[Segmentation],
        complete: bool,
    ) {
        let exact_codes: HashSet<&str> = if items.iter().any(|c| c.kind == CandidateKind::Code) {
            self.code_hits(self.composition.scope(), MAX_CANDIDATES)
                .into_iter()
                .filter(|hit| hit.exact)
                .map(|hit| hit.text)
                .collect()
        } else {
            HashSet::new()
        };
        let mut scheme_freqs: HashMap<(&str, Vec<&str>), (u32, usize)> = HashMap::new();
        let mut reserve = Vec::new();
        let limit = items.len().max(MAX_CANDIDATES);
        if complete && !self.lexicon.scheme().is_empty() {
            let single = self.single_char_lock || self.composition.single_chars();
            // 先完整切分，再简拼/前缀切分，并在方案词库内部记录最高静态词频与首次声明词库序（同频按声明先后决胜）。
            let ordered_segs = segmentations
                .iter()
                .filter(|seg| seg.incomplete_count() == 0)
                .chain(
                    segmentations
                        .iter()
                        .filter(|seg| seg.incomplete_count() > 0),
                );
            for seg in ordered_segs {
                let patterns = seg.patterns();
                for (dict_idx, dict) in self.lexicon.scheme().iter().enumerate() {
                    for word in dict.lookup_exact(&patterns) {
                        let syllables: Vec<_> = word.syllables().collect();
                        if super::super::wave_bw::is_candidate_blocked(&self.blocked, word.text)
                            || (single && word.text.chars().count() != 1)
                            || (self.charset_filter && !word.text.chars().all(is_common_char))
                        {
                            continue;
                        }
                        let key = (word.text, syllables.clone());
                        let is_new = !scheme_freqs.contains_key(&key);
                        scheme_freqs
                            .entry(key)
                            .and_modify(|(f, idx)| {
                                *f = (*f).max(word.frequency);
                                *idx = (*idx).min(dict_idx);
                            })
                            .or_insert((word.frequency, dict_idx));
                        if is_new {
                            reserve.push((word, syllables));
                        }
                    }
                }
            }
        }
        let has_domain_extra = self
            .lexicon
            .active_non_scheme()
            .any(|dict| RankingPolicy::is_secondary_tier(dict.tier()));
        if exact_codes.is_empty()
            && scheme_freqs.is_empty()
            && !has_domain_extra
            && !items
                .iter()
                .any(|item| matches!(item.kind, CandidateKind::Custom(n) if n > 0))
        {
            return;
        }

        // 低频的方案精确项可能在普通排序的候选上限之外，按合并后的最大静态频次（平频按词库声明序）补回后再按来源截断。
        let present: HashSet<_> = items
            .iter()
            .filter(|c| c.kind == CandidateKind::Chinese)
            .map(|c| {
                (
                    c.text.as_str(),
                    c.syllables.iter().map(String::as_str).collect::<Vec<_>>(),
                )
            })
            .collect();
        reserve.sort_by_key(|(word, syllables)| {
            let (max_freq, dict_idx) = scheme_freqs
                .get(&(word.text, syllables.clone()))
                .copied()
                .unwrap_or((word.frequency, usize::MAX));
            (std::cmp::Reverse(max_freq), dict_idx)
        });
        let restored: Vec<_> = reserve
            .into_iter()
            .filter(|(word, syllables)| !present.contains(&(word.text, syllables.clone())))
            .take(MAX_CANDIDATES)
            .map(|(word, syllables)| Candidate {
                text: word.text.to_owned(),
                kind: CandidateKind::Chinese,
                syllables: syllables.into_iter().map(str::to_owned).collect(),
                reading: None,
                translation: None,
                aux_code: None,
            })
            .collect();
        drop(present);
        items.extend(restored);
        let scope = self.composition.scope();
        let scope_len = scope.len();
        let non_scheme_empty = self.lexicon.non_scheme().is_empty();
        // WBD.13：按音节切片缓存非方案词库查询结果，消除逐候选重复 lookup_exact 热点。
        let mut non_scheme_cache: HashMap<Vec<String>, HashMap<String, u8>> = HashMap::new();
        let mut non_scheme_bucket = |candidate: &Candidate| -> u8 {
            if non_scheme_empty || candidate.syllables.is_empty() {
                return RankingBucket::BASE_OR_NORMAL_SHORTCODE;
            }
            let entry = non_scheme_cache
                .entry(candidate.syllables.clone())
                .or_insert_with(|| {
                    let patterns: Vec<_> = candidate
                        .syllables
                        .iter()
                        .map(|s| yiime_dictionary::SyllablePattern::complete(s))
                        .collect();
                    let mut map: HashMap<String, u8> = HashMap::new();
                    for m in self.lexicon.base_chars().lookup_exact(&patterns) {
                        map.entry(m.text.to_owned())
                            .or_insert(RankingBucket::BASE_OR_NORMAL_SHORTCODE);
                    }
                    for dict in self.lexicon.active_non_scheme() {
                        let bucket = RankingPolicy::non_scheme_bucket(dict.tier());
                        for m in dict.lookup_exact(&patterns) {
                            map.entry(m.text.to_owned())
                                .and_modify(|prev| *prev = (*prev).min(bucket))
                                .or_insert(bucket);
                        }
                    }
                    map
                });
            entry
                .get(&candidate.text)
                .copied()
                .unwrap_or(RankingBucket::BASE_OR_NORMAL_SHORTCODE)
        };
        let mut tagged: Vec<_> = std::mem::take(items)
            .into_iter()
            .map(|candidate| {
                // `user_word_priority_top` 启用时，显式自造词 / 自定义短语稳居方案词库之上，不被 restore_phrase_source_order 逆转。
                let origin = self
                    .user_word_priority_top
                    .then(|| self.candidate_origin(&candidate));
                let order = self.top_rank_order();
                let pos_of = |l: crate::engine::ranking_policy::TopRankLayer| {
                    order.iter().position(|&x| x == l).unwrap_or(3)
                };
                let key = if let CandidateKind::Custom(n) = candidate.kind
                    && n > 0
                {
                    let custom_pos = pos_of(crate::engine::ranking_policy::TopRankLayer::CustomPhrase);
                    (RankingBucket::PINNED_TOP, (custom_pos as u32) * 1_000_000 + n as u32, 0usize)
                } else if origin == Some(super::CandidateOrigin::UserPhrase)
                    && (scope_len <= 1 || self.consumed_by(&candidate).0 >= scope_len)
                {
                    (RankingBucket::USER_PHRASE_TOP, 0u32, 0usize)
                } else {
                    match candidate.kind {
                        // 第 3 级：自定义短语/简码（与 top_rank_order 同源）
                        CandidateKind::Custom(_) => {
                            let restored = self.traditional.restore(&candidate.text);
                            let sc_text = restored.as_deref().unwrap_or(&candidate.text);
                            let is_global = self.global_shortcodes.contains(scope, sc_text);
                            let is_scheme_phrase = !is_global
                                && self.shortcodes.contains(scope, sc_text)
                                && !crate::engine::extras::is_single_or_single_with_symbols(
                                    sc_text,
                                );
                            let bucket = RankingPolicy::shortcode_bucket(
                                self.shortcode_priority,
                                is_global,
                                is_scheme_phrase,
                            );
                            let sub = if is_global && bucket == RankingBucket::PINNED_TOP {
                                (pos_of(crate::engine::ranking_policy::TopRankLayer::T1Global) as u32) * 1_000_000
                            } else {
                                0u32
                            };
                            (bucket, sub, 0usize)
                        }
                        // 第 4 级：自定义方案词库（Personal=5 / Base=6 / General=7 / Domain=8）
                        CandidateKind::Chinese if !scheme_freqs.is_empty() => {
                            let syls: Vec<&str> =
                                candidate.syllables.iter().map(String::as_str).collect();
                            let is_same_code_gb2312_single = {
                                let mut chars = candidate.text.chars();
                                matches!((chars.next(), chars.next()), (Some(ch), None) if crate::engine::gb2312::is_gb2312_han(ch))
                                    && (scope_len <= 1 || self.consumed_by(&candidate).0 >= scope_len)
                            };
                            if let Some(&(freq, dict_idx)) =
                                scheme_freqs.get(&(candidate.text.as_str(), syls))
                            {
                                (
                                    RankingPolicy::scheme_candidate_bucket(
                                        is_same_code_gb2312_single,
                                    ),
                                    u32::MAX.saturating_sub(freq),
                                    dict_idx,
                                )
                            } else {
                                let bucket = non_scheme_bucket(&candidate);
                                if is_same_code_gb2312_single
                                    && bucket <= RankingBucket::BASE_OR_NORMAL_SHORTCODE
                                {
                                    (
                                        RankingPolicy::promote_gb2312_single_bucket(bucket),
                                        u32::MAX,
                                        usize::MAX,
                                    )
                                } else {
                                    (bucket, 0u32, 0usize)
                                }
                            }
                        }
                        // 精确形码置于方案词库之后、系统自动词库之前（避免混输下稳压所有高频方案词）
                        CandidateKind::Code if exact_codes.contains(candidate.text.as_str()) => {
                            (RankingBucket::PERSONAL_OR_EXACT_CODE, 0u32, 0usize)
                        }
                        // 第 5–8 级：Personal=5、Base=6、General=7、Domain=8
                        CandidateKind::Chinese => (non_scheme_bucket(&candidate), 0u32, 0usize),
                        _ => (RankingBucket::BASE_OR_NORMAL_SHORTCODE, 0u32, 0usize),
                    }
                };
                (key, candidate)
            })
            .collect();
        tagged.sort_by_key(|(key, _)| *key);
        let mut seen = HashSet::new();
        items.extend(
            tagged
                .into_iter()
                .filter_map(|(_, candidate)| {
                    seen.insert(candidate.text.clone()).then_some(candidate)
                })
                .take(limit),
        );
    }
}

#[cfg(test)]
mod tests;
