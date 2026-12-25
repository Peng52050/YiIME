//! 在普通候选排序之后，恢复自定义短语与方案词库的来源层级。

use std::collections::{HashMap, HashSet};

use crate::{Candidate, CandidateKind, Engine, Segmentation};

use crate::engine::{MAX_CANDIDATES, charset::is_common_char};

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
                        if self
                            .blocked
                            .iter()
                            .any(|blocked| word.text.contains(blocked.as_str()))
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
        let has_domain_extra = self.lexicon.active_non_scheme().any(|dict| {
            matches!(
                dict.tier(),
                yiime_dictionary::DictTier::General | yiime_dictionary::DictTier::Domain
            )
        });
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
                return 6;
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
                        map.entry(m.text.to_owned()).or_insert(6);
                    }
                    for dict in self.lexicon.active_non_scheme() {
                        let bucket = match dict.tier() {
                            yiime_dictionary::DictTier::Personal => 5,
                            yiime_dictionary::DictTier::Base => 6,
                            yiime_dictionary::DictTier::General => 7,
                            yiime_dictionary::DictTier::Domain => 8,
                            yiime_dictionary::DictTier::Scheme => 6,
                        };
                        for m in dict.lookup_exact(&patterns) {
                            map.entry(m.text.to_owned())
                                .and_modify(|prev| *prev = (*prev).min(bucket))
                                .or_insert(bucket);
                        }
                    }
                    map
                });
            entry.get(&candidate.text).copied().unwrap_or(6)
        };
        let mut tagged: Vec<_> = std::mem::take(items)
            .into_iter()
            .map(|candidate| {
                // `user_word_priority_top` 启用时，显式自造词 / 自定义短语稳居方案词库之上，不被 restore_phrase_source_order 逆转。
                let origin = self.user_word_priority_top.then(|| self.candidate_origin(&candidate));
                let key = if origin == Some(super::CandidateOrigin::CustomPhrase) {
                    (0u8, 0u32, 0usize)
                } else if origin == Some(super::CandidateOrigin::UserPhrase) {
                    (2u8, 0u32, 0usize)
                } else {
                    match candidate.kind {
                        // 第 3 级：自定义短语（Top 档硬置顶；Boost 档仅赋予有界权重，不抢占用户自造词与 TtlPin）
                        CandidateKind::Custom(n) if n > 0 => (0u8, n as u32, 0usize),
                        CandidateKind::Custom(_)
                            if self.shortcode_priority == crate::ShortcodePriority::Normal =>
                        {
                            (6u8, 0u32, 0usize)
                        }
                        CandidateKind::Custom(_)
                            if self.shortcode_priority == crate::ShortcodePriority::Boost =>
                        {
                            if self.global_shortcodes.contains(scope, &candidate.text) {
                                (1u8, 0u32, 0usize)
                            } else if self.shortcodes.contains(scope, &candidate.text)
                                && !crate::engine::extras::is_single_or_single_with_symbols(
                                    &candidate.text,
                                )
                            {
                                (4u8, 0u32, 0usize)
                            } else {
                                (3u8, 0u32, 0usize)
                            }
                        }
                        CandidateKind::Custom(_) => {
                            if self.global_shortcodes.contains(scope, &candidate.text) {
                                (0u8, 0u32, 0usize)
                            } else if self.shortcodes.contains(scope, &candidate.text)
                                && !crate::engine::extras::is_single_or_single_with_symbols(
                                    &candidate.text,
                                )
                            {
                                (3u8, 0u32, 0usize)
                            } else {
                                (1u8, 0u32, 0usize)
                            }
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
                                if is_same_code_gb2312_single {
                                    (3u8, u32::MAX.saturating_sub(freq), dict_idx)
                                } else {
                                    (4u8, u32::MAX.saturating_sub(freq), dict_idx)
                                }
                            } else {
                                let bucket = non_scheme_bucket(&candidate);
                                if is_same_code_gb2312_single && bucket <= 6 {
                                    (3u8, u32::MAX, usize::MAX)
                                } else {
                                    (bucket, 0u32, 0usize)
                                }
                            }
                        }
                        // 精确形码置于方案词库之后、系统自动词库之前（避免混输下稳压所有高频方案词）
                        CandidateKind::Code if exact_codes.contains(candidate.text.as_str()) => {
                            (5u8, 0u32, 0usize)
                        }
                        // 第 5–8 级：Personal=5、Base=6、General=7、Domain=8
                        CandidateKind::Chinese => (non_scheme_bucket(&candidate), 0u32, 0usize),
                        _ => (6u8, 0u32, 0usize),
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
mod tests {
    use super::*;
    use crate::{CustomPhrase, ShortcodeTable};
    use yiime_dictionary::Dictionary;

    #[test]
    fn query_orders_the_four_sources_and_retains_only_the_highest_duplicate() {
        let base = Dictionary::parse("基础\tni hao\t90000\n重复\tni hao\t200\n").unwrap();
        let scheme = Dictionary::parse("方案\tni hao\t1\n重复\tni hao\t1\n").unwrap();
        let mut engine = Engine::new(base);
        engine.set_extra_dictionaries_with_scheme_tail(vec![scheme], 1);
        engine
            .set_custom_phrases(vec![
                CustomPhrase::new("nihao", "自定义"),
                CustomPhrase::new("nihao", "重复"),
            ])
            .unwrap();
        engine.set_shortcodes(ShortcodeTable::parse_text("nihao\t简码\nnihao\t重复\n"));
        engine.set_input("nihao");

        let query = engine.query().unwrap();
        let items = query
            .candidates
            .items
            .iter()
            .map(|item| item.text.as_str())
            .collect::<Vec<_>>();
        assert_eq!(&items[..5], ["简码", "重复", "自定义", "方案", "基础"]);
        assert_eq!(items.iter().filter(|&&text| text == "重复").count(), 1);

        engine.set_shortcode_priority(false);
        let query = engine.query().unwrap();
        assert_eq!(query.candidates.items[0].text, "自定义");

        // 三档校验：置前(Top) > 自定义，加权(Boost) 在个人词置前时排在自定义之后且高于普通词，默认(Normal) 仅末尾兜底
        engine.set_user_word_priority_top(true);
        engine.set_shortcode_priority_mode(crate::ShortcodePriority::Boost);
        let boost_items: Vec<_> = engine
            .query()
            .unwrap()
            .candidates
            .items
            .into_iter()
            .map(|c| c.text)
            .collect();
        let pos_custom = boost_items.iter().position(|t| t == "自定义").unwrap();
        let pos_short = boost_items.iter().position(|t| t == "简码").unwrap();
        let pos_scheme = boost_items.iter().position(|t| t == "方案").unwrap();
        assert!(
            pos_custom < pos_short && pos_short < pos_scheme,
            "{boost_items:?}"
        );

        engine.set_shortcode_priority_mode(crate::ShortcodePriority::Normal);
        let normal_items: Vec<_> = engine
            .query()
            .unwrap()
            .candidates
            .items
            .into_iter()
            .map(|c| c.text)
            .collect();
        let pos_short_n = normal_items.iter().position(|t| t == "简码").unwrap();
        let pos_base_n = normal_items.iter().position(|t| t == "基础").unwrap();
        assert!(pos_short_n > pos_base_n, "{normal_items:?}");
        engine.set_user_word_priority_top(false);
        engine.replace_base_extra_dictionaries(Vec::new());
        assert!(
            engine
                .query()
                .unwrap()
                .candidates
                .items
                .iter()
                .any(|c| c.text == "方案")
        );
        engine.set_extra_dictionaries(Vec::new());
        assert!(
            !engine
                .query()
                .unwrap()
                .candidates
                .items
                .iter()
                .any(|c| c.text == "方案")
        );
    }

    #[test]
    fn low_frequency_exact_scheme_entry_is_not_trimmed_by_base_frequency() {
        let mut base = String::new();
        for n in 0..(MAX_CANDIDATES + 40) {
            let ch = char::from_u32(0x4e10 + n as u32).unwrap();
            base.push_str(&format!("基{ch}\tni hao\t900000\n"));
        }
        let mut engine = Engine::new(Dictionary::parse(&base).unwrap());
        let scheme = Dictionary::parse("方案\tni hao\t1\n").unwrap();
        engine.set_extra_dictionaries_with_scheme_tail(vec![scheme], 1);
        engine.set_input("nihao");
        let query = engine.query().unwrap();
        assert_eq!(query.candidates.items[0].text, "方案");
        engine.set_blocked_words(vec!["方案".into()]);
        assert!(
            engine
                .query()
                .unwrap()
                .candidates
                .items
                .iter()
                .all(|item| item.text != "方案")
        );
    }

    #[test]
    fn uncoded_han_phrase_uses_full_pinyin_without_changing_exact_custom_behavior() {
        let base = Dictionary::parse("你\tni\t10\n好\thao\t10\n").unwrap();
        let mut engine = Engine::new(base);
        engine
            .set_custom_phrases(vec![CustomPhrase::new("", "你好")])
            .unwrap();
        engine.set_input("nihao");
        let query = engine.query().unwrap();
        assert_eq!(query.candidates.items[0].text, "你好");
        assert_eq!(query.candidates.items[0].kind, CandidateKind::Custom(1));
        engine.set_blocked_words(vec!["你好".into()]);
        assert_eq!(engine.query().unwrap().candidates.items[0].text, "你好");
    }

    #[test]
    fn indexed_phrases_preserve_ui_identity_and_ignore_disabled_entries() {
        let mut engine = Engine::new(Dictionary::parse("你好\tni hao\t10\n").unwrap());
        let mut disabled = CustomPhrase::new("nihao", "不开启");
        disabled.enabled = false;
        disabled.weight = 999;
        let mut priority = CustomPhrase::new("nihao", "年度 {year}");
        priority.weight = 998;
        engine
            .set_custom_phrases(vec![
                CustomPhrase::new("zz", "另一个编码"),
                CustomPhrase::new("nihao", "同权先到"),
                disabled,
                priority,
                CustomPhrase::new("nihao", "同权后到"),
                CustomPhrase::new("nihao", "年度 {year:04}"),
                CustomPhrase::new("nihaoz", "不应按前缀命中"),
            ])
            .unwrap();
        engine.set_input("nihao");
        let query = engine.query().unwrap();
        let items = &query.candidates.items;
        assert!(items[0].text.starts_with("年度 ") && !items[0].text.contains("{year}"));
        assert_eq!(engine.pin_target(&items[0]).unwrap().1, "年度 {year}");
        assert_eq!(
            (&items[1].text[..], &items[2].text[..]),
            ("同权先到", "同权后到")
        );
        assert_eq!(items[2].kind, CandidateKind::Custom(3));
        assert_eq!(
            items
                .iter()
                .filter(|c| matches!(c.kind, CandidateKind::Custom(_)))
                .count(),
            3
        );
        engine.set_custom_phrases(Vec::new()).unwrap();
        assert!(
            !engine
                .query()
                .unwrap()
                .candidates
                .items
                .iter()
                .any(|c| matches!(c.kind, CandidateKind::Custom(_)))
        );
    }

    #[test]
    fn custom_scheme_dictionary_beats_default_dictionary_on_abbreviated_pinyin() {
        let base = Dictionary::parse("你好\tni hao\t90000\n").unwrap();
        let scheme = Dictionary::parse("拟好\tni hao\t1\n").unwrap();
        let mut engine = Engine::new(base);
        engine.set_extra_dictionaries_with_scheme_tail(vec![scheme], 1);
        engine.set_input("nh");

        let query = engine.query().unwrap();
        assert_eq!(query.candidates.items[0].text, "拟好");
    }

    #[test]
    fn five_tier_ranking_orders_global_scheme_phrase_scheme_freq_and_base_with_dedup() {
        let base = Dictionary::parse("系统高\tni hao\t900000\n方案高\tni hao\t999999\n").unwrap();
        let scheme = Dictionary::parse("方案低\tni hao\t10\n方案高\tni hao\t50000\n").unwrap();
        let mut engine = Engine::new(base);
        engine.set_extra_dictionaries_with_scheme_tail(vec![scheme], 1);
        engine
            .set_custom_phrases(vec![
                CustomPhrase::new("nihao", "自定义"),
                CustomPhrase::new("nihao", "全局简"),
            ])
            .unwrap();
        engine.set_global_shortcodes(ShortcodeTable::parse_text("nihao\t全局简\n"));
        engine.set_shortcodes(ShortcodeTable::parse_text("nihao\t方案简\nnihao\t自定义\n"));
        engine.set_input("nihao");

        let query = engine.query().unwrap();
        let texts: Vec<&str> = query
            .candidates
            .items
            .iter()
            .map(|c| c.text.as_str())
            .collect();
        assert_eq!(
            &texts[..6],
            ["全局简", "方案简", "自定义", "方案高", "方案低", "系统高"]
        );
        assert_eq!(texts.iter().filter(|&&t| t == "全局简").count(), 1);
        assert_eq!(texts.iter().filter(|&&t| t == "方案高").count(), 1);
    }

    #[test]
    fn single_letter_weighted_and_punct_shortcodes_rank_above_system_dict() {
        let base = Dictionary::parse("阿\ta\t900000\n安\tan\t800000\n").unwrap();
        let mut engine = Engine::new(base);
        engine.toggle_charset_filter();
        let raw = "哎\ta\t0\n啊\ta\t2\n啊！\ta\t1\n啊？\ta\t1\n标点简码\ta'\t5\n";
        let preview = ShortcodeTable::preview_import(raw, crate::ShortcodeColumns::WordFirst);
        engine.set_shortcodes(preview.table);

        // 1) 严格五梯队默认顺序：全局简码 ＞ 方案简码〔单字＋单字带符号〕 ＞ 同编码 GB2312 单字 ＞ 方案简码〔词组〕 ＞ 其余
        engine.set_input("a");
        let texts: Vec<String> = engine
            .query()
            .unwrap()
            .candidates
            .items
            .into_iter()
            .map(|c| c.text)
            .collect();
        assert_eq!(&texts[..6], ["啊", "啊！", "啊？", "哎", "阿", "安"]);

        // 2) 带标点编码简码（全局或方案）在非拼音编码下同样直出
        engine.set_input("a'");
        let punct_texts: Vec<String> = engine
            .query()
            .unwrap()
            .candidates
            .items
            .into_iter()
            .map(|c| c.text)
            .collect();
        assert_eq!(punct_texts.first().map(String::as_str), Some("标点简码"));

        // 3) 关闭默认基础词库且未设全局简码时，方案简码单字与单字带符号仍居 GB2312 单字与词组之前
        engine.set_base_words(false);
        engine.set_global_shortcodes(ShortcodeTable::default());
        engine.set_input("a");
        let no_base_texts: Vec<String> = engine
            .query()
            .unwrap()
            .candidates
            .items
            .into_iter()
            .map(|c| c.text)
            .collect();
        assert_eq!(
            &no_base_texts[..6],
            ["啊", "啊！", "啊？", "哎", "阿", "安"]
        );
    }

    #[test]
    fn shortcode_gb2312_five_tier_supports_manual_sequence_override() {
        use crate::SequenceAction;
        let base = Dictionary::parse("阿\ta\t900000\n𠼞\ta\t800000\n安全\ta\t700000\n").unwrap();
        let dir = std::env::temp_dir().join(format!("yiime-wz1-seq-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut engine = Engine::new(base).with_sequence_file(dir.join("sequence.tsv"));
        engine.set_global_shortcodes(ShortcodeTable::parse_text("a\t全局词\n"));
        engine.set_shortcodes(ShortcodeTable::parse_text("a\t啊\na\t啊？\na\t方案词组\n"));
        engine.set_input("a");

        let texts = |e: &Engine| -> Vec<String> {
            e.query()
                .unwrap()
                .candidates
                .items
                .into_iter()
                .map(|c| c.text)
                .collect()
        };
        let initial = texts(&engine);
        assert_eq!(
            &initial[..7],
            ["全局词", "啊", "啊？", "阿", "方案词组", "𠼞", "安全"]
        );

        // Ctrl+J 将 T4 方案简码词组「方案词组」前移到 T3 GB2312 单字「阿」之前
        let target = engine
            .query()
            .unwrap()
            .candidates
            .items
            .into_iter()
            .find(|c| c.text == "方案词组")
            .unwrap();
        assert!(engine.adjust_sequence(&target, SequenceAction::MoveForward));
        let moved = texts(&engine);
        assert_eq!(
            &moved[..7],
            ["全局词", "啊", "啊？", "方案词组", "阿", "𠼞", "安全"]
        );

        // Ctrl+L 重置后恢复默认五梯队顺序
        assert!(engine.adjust_sequence(&target, SequenceAction::Reset));
        assert_eq!(
            &texts(&engine)[..7],
            ["全局词", "啊", "啊？", "阿", "方案词组", "𠼞", "安全"]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn boost_mode_keeps_gb2312_single_above_scheme_shortcode_phrase() {
        let base = Dictionary::parse("的\tde\t90000\n").unwrap();
        let scheme = Dictionary::parse("德\tde\t50\n").unwrap();
        let mut engine = Engine::new(base);
        engine.set_extra_dictionaries_with_scheme_tail(vec![scheme], 1);
        engine.set_shortcode_priority_mode(crate::ShortcodePriority::Boost);
        engine.set_global_shortcodes(ShortcodeTable::parse_text("de\t全局项\n"));
        engine.set_shortcodes(ShortcodeTable::parse_text("de\t得\nde\t第二\n"));
        engine.set_input("de");

        let texts: Vec<String> = engine
            .query()
            .unwrap()
            .candidates
            .items
            .into_iter()
            .map(|c| c.text)
            .collect();
        let pos = |w: &str| texts.iter().position(|t| t == w).unwrap();
        assert!(pos("全局项") < pos("得"));
        assert!(pos("得") < pos("的"));
        assert!(pos("的") < pos("第二"));
        assert!(pos("德") < pos("第二"));
    }

    #[test]
    fn boost_mode_with_user_word_priority_top_without_scheme_dict_keeps_gb2312_single_above_shortcode_phrase()
     {
        let base = Dictionary::parse("的\tde\t90000\n").unwrap();
        let mut engine = Engine::new(base);
        engine.set_user_word_priority_top(true);
        engine.set_shortcode_priority_mode(crate::ShortcodePriority::Boost);
        engine.set_global_shortcodes(ShortcodeTable::parse_text("de\t全局项\n"));
        engine.set_shortcodes(ShortcodeTable::parse_text("de\t得\nde\t第二\n"));
        engine.set_input("de");

        let texts: Vec<String> = engine
            .query()
            .unwrap()
            .candidates
            .items
            .into_iter()
            .map(|c| c.text)
            .collect();
        let pos = |w: &str| texts.iter().position(|t| t == w).unwrap();
        assert!(pos("全局项") < pos("得"));
        assert!(pos("得") < pos("的"));
        assert!(pos("的") < pos("第二"));
    }

    #[test]
    fn multi_scheme_dict_max_freq_reserve_order_independent() {
        let mut a_tsv = String::from("目标词\tni hao\t1\n");
        for i in 0..520 {
            a_tsv.push_str(&format!("填充{i}\tni hao\t2\n"));
        }
        let b_tsv = "目标词\tni hao\t10000\n";
        for swapped in [false, true] {
            let base = Dictionary::parse("占位\tni hao\t999999\n").unwrap();
            let dict_a = Dictionary::parse(&a_tsv).unwrap();
            let dict_b = Dictionary::parse(b_tsv).unwrap();
            let mut engine = Engine::new(base);
            let extras = if swapped {
                vec![dict_b, dict_a]
            } else {
                vec![dict_a, dict_b]
            };
            engine.set_extra_dictionaries_with_scheme_tail(extras, 2);
            engine.set_input("nihao");
            let query = engine.query().unwrap();
            assert_eq!(
                query.candidates.items.first().map(|c| c.text.as_str()),
                Some("目标词"),
                "swapped={swapped}"
            );
        }
    }

    #[test]
    fn custom_scheme_ranks_scheme_above_general_above_domain_without_user_marker() {
        let base = Dictionary::parse("基础\tce shi\t10\n").unwrap();
        let mut domain = Dictionary::parse("领域词\tce shi\t90000\n").unwrap();
        domain.set_tier(yiime_dictionary::DictTier::Domain);
        let mut general = Dictionary::parse("通用词\tce shi\t50\n").unwrap();
        general.set_tier(yiime_dictionary::DictTier::General);
        let scheme = Dictionary::parse("方案词\tce shi\t1\n").unwrap();

        let mut engine = Engine::new(base);
        engine.set_extra_dictionaries_with_scheme_tail(vec![domain, general, scheme], 1);
        engine.set_input("ceshi");
        let query = engine.query().unwrap();
        let texts: Vec<&str> = query
            .candidates
            .items
            .iter()
            .map(|c| c.text.as_str())
            .collect();
        let pos = |w: &str| texts.iter().position(|t| *t == w).unwrap();
        assert!(pos("方案词") < pos("通用词"), "texts={texts:?}");
        assert!(pos("通用词") < pos("领域词"), "texts={texts:?}");
        assert!(
            !engine.is_user_extra_dict_word("领域词", &["ce".into(), "shi".into()]),
            "domain dictionary must never be classified as user dictionary"
        );
    }

    #[test]
    fn general_beats_domain_even_without_scheme_hit_and_ttl_pin_wins() {
        let base = Dictionary::parse("基础\tce shi\t10\n").unwrap();
        let mut domain = Dictionary::parse("领域词\tmu biao\t90000\n").unwrap();
        domain.set_tier(yiime_dictionary::DictTier::Domain);
        let mut general = Dictionary::parse("通用词\tmu biao\t5\n").unwrap();
        general.set_tier(yiime_dictionary::DictTier::General);
        let scheme = Dictionary::parse("无关方案\tce shi\t1\n").unwrap();

        let mut engine = Engine::new(base);
        engine.set_extra_dictionaries_with_scheme_tail(vec![domain, general, scheme], 1);
        engine.set_input("mubiao");
        let texts: Vec<String> = engine
            .query()
            .unwrap()
            .candidates
            .items
            .into_iter()
            .map(|c| c.text)
            .collect();
        let pos = |w: &str| texts.iter().position(|t| t == w).unwrap();
        assert!(pos("通用词") < pos("领域词"), "texts={texts:?}");

        // 对低层级的领域词触发 TTL 短期锁定后，再查同拼音时仍须位于方案词库之前
        let base2 = Dictionary::parse("基础\tce shi\t10\n").unwrap();
        let mut domain2 = Dictionary::parse("锁定词\tce shi\t5\n").unwrap();
        domain2.set_tier(yiime_dictionary::DictTier::Domain);
        let scheme2 = Dictionary::parse("方案词\tce shi\t9000\n").unwrap();
        let mut engine2 = Engine::new(base2);
        engine2.set_extra_dictionaries_with_scheme_tail(vec![domain2, scheme2], 1);
        engine2.record_ttl_pin("ceshi", "锁定词");
        engine2.set_input("ceshi");
        let pinned_texts: Vec<String> = engine2
            .query()
            .unwrap()
            .candidates
            .items
            .into_iter()
            .map(|c| c.text)
            .collect();
        assert_eq!(
            pinned_texts.first().map(String::as_str),
            Some("锁定词"),
            "{pinned_texts:?}"
        );
    }

    #[test]
    fn scheme_phrases_outrank_general_and_domain_gb2312_single_chars() {
        // 主词库无该单字，GB2312 单字「中」「国」仅来自通用扩展 / 分类词库；
        // 自定义方案定义词组与单字均须严格高于 General，General 高于 Domain。
        let base = Dictionary::parse("占位\tzhan wei\t10\n").unwrap();
        let mut domain = Dictionary::parse("国\tz\t99000\n").unwrap();
        domain.set_tier(yiime_dictionary::DictTier::Domain);
        let mut general = Dictionary::parse("中\tz\t99000\n").unwrap();
        general.set_tier(yiime_dictionary::DictTier::General);
        let scheme = Dictionary::parse("自定义词组\tz\t1\n").unwrap();

        let mut engine = Engine::new(base);
        engine.set_extra_dictionaries_with_scheme_tail(vec![domain, general, scheme], 1);
        engine.set_input("z");
        let texts: Vec<String> = engine
            .query()
            .unwrap()
            .candidates
            .items
            .into_iter()
            .map(|c| c.text)
            .collect();
        let pos = |w: &str| texts.iter().position(|t| t == w).unwrap();
        assert!(pos("自定义词组") < pos("中"), "texts={texts:?}");
        assert!(pos("中") < pos("国"), "texts={texts:?}");
    }

    #[test]
    fn wbd10_seven_source_ranking_and_explain_trace() {
        let base = Dictionary::parse("底座词\tni hao\t50000\n").unwrap();
        let mut personal = Dictionary::parse("个人库词\tni hao\t10\n").unwrap();
        personal.set_tier(yiime_dictionary::DictTier::Personal);
        let mut general = Dictionary::parse("通用扩展\tni hao\t90000\n").unwrap();
        general.set_tier(yiime_dictionary::DictTier::General);
        let mut domain = Dictionary::parse("领域词库\tni hao\t95000\n").unwrap();
        domain.set_tier(yiime_dictionary::DictTier::Domain);
        let scheme = Dictionary::parse("方案词条\tni hao\t5\n").unwrap();

        let mut engine = Engine::new(base);
        engine.set_extra_dictionaries_with_scheme_tail(vec![domain, general, personal, scheme], 1);
        engine
            .set_custom_phrases(vec![CustomPhrase::new("nihao", "自定义短语")])
            .unwrap();
        engine.set_shortcodes(ShortcodeTable::parse_text("nihao\t方案简码\n"));
        engine.set_input("nihao");

        let items = engine.query().unwrap().candidates.items;
        let texts: Vec<&str> = items.iter().map(|c| c.text.as_str()).collect();
        let pos = |w: &str| texts.iter().position(|t| *t == w).expect(w);

        assert!(pos("方案简码") < pos("自定义短语"), "{texts:?}");
        assert!(pos("自定义短语") < pos("方案词条"), "{texts:?}");
        assert!(pos("方案词条") < pos("个人库词"), "{texts:?}");
        assert!(pos("个人库词") < pos("底座词"), "{texts:?}");
        assert!(pos("底座词") < pos("通用扩展"), "{texts:?}");
        assert!(pos("通用扩展") < pos("领域词库"), "{texts:?}");

        let sc_trace = engine.explain_candidate_rank(&items[pos("方案简码")]);
        assert_eq!(sc_trace.tier, "shortcode");
        let cp_trace = engine.explain_candidate_rank(&items[pos("自定义短语")]);
        assert_eq!(cp_trace.tier, "custom_phrase");
        let sch_trace = engine.explain_candidate_rank(&items[pos("方案词条")]);
        assert_eq!(sch_trace.tier, "scheme");
        let base_trace = engine.explain_candidate_rank(&items[pos("底座词")]);
        assert_eq!(base_trace.tier, "base");
    }
}
