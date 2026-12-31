//! 候选生成：按输入模式分派查询。各模式的实现在兄弟文件里，共用的候选构造留在这里。

use std::time::Instant;

use converting::trim_sentence_alternates;

use crate::engine::Learner;
use crate::engine::keys::is_raw;
use crate::engine::learning::CandidateOrigin;
use crate::ranking::{self, Scored};
use crate::{Candidate, CandidateKind, Engine, ParseError};

mod abbreviating;
mod aux_hint;
mod code;
mod converting;
mod custom_spelling;
mod diagnosing;
mod direct_aux;
mod english_mix;
mod fusing;
mod generating;
pub mod input_graph;
mod lookup;
mod modes;
pub mod next_words;
mod nine_key;
pub mod page_cache;
pub mod paging_pool;
mod phonetic;
mod phrase_order;
pub use phrase_order::CandidateRankTrace;
pub mod reading_match;
mod result;
mod snapshot;

pub(in crate::engine) use code::NoPatternPath;
pub(in crate::engine) use direct_aux::DirectAuxSnapshot;
pub(in crate::engine) use nine_key::KeypadWordIndex;

pub(crate) use english_mix::{EnglishHead, EnglishTail};
pub use result::Query;
pub(super) use result::{join_marked, join_spelled};
pub(super) use snapshot::QuerySnapshot;

/// 写入 64 槽多版本页缓存的简体基准查询结果（繁体映射在出缓存后执行，避免丢失 `restore` 表）。
#[derive(Debug, Clone)]
pub(in crate::engine) struct CachedQuery {
    query: Query,
    snapshot: Option<QuerySnapshot>,
    corrected_alternates: Vec<String>,
}

fn fnv_feed(h: &mut u64, bytes: &[u8]) {
    for &b in bytes {
        *h ^= u64::from(b);
        *h = h.wrapping_mul(0x0100_0000_01b3);
    }
}

fn estimate_cached_query_bytes(entry: &CachedQuery) -> usize {
    entry
        .query
        .candidates
        .items
        .iter()
        .map(|c| {
            std::mem::size_of::<Candidate>()
                + c.text.len()
                + c.syllables.iter().map(String::len).sum::<usize>()
                + c.reading.as_ref().map_or(0, String::len)
                + c.aux_code.as_ref().map_or(0, String::len)
        })
        .sum::<usize>()
        + entry
            .corrected_alternates
            .iter()
            .map(String::len)
            .sum::<usize>()
        + entry.query.tail.len()
        + 256
}

impl Engine {
    fn page_cache_key(&self) -> Option<(page_cache::PageCacheKey, bool)> {
        let scope = self.composition.scope();
        let l1_choice_only = self.choice.is_some()
            && self.choice_model_is_single_stage()
            && self.allows_neural_reranking()
            && self.sentence_scorer.is_none()
            && self.rescorer.is_none();
        // WBP.6: 无论是否挂载多阶段神经模型/重排器，L0 分页缓存常驻启用，确保首帧词典候选 < 0.3ms 秒出。
        if scope.is_empty()
            || self.aux_filter().is_some()
            || (self.direct_aux_active() && scope.len() >= 3)
            || self.in_rime_choices()
            || (self.has_semicolon_phrases() && scope.starts_with(';'))
            || (self.has_symbol_guide() && self.symbol_guide.is_active(scope))
            || (self.letter_guide_runv_enabled()
                && super::slash_symbols::query_runv_with_keys(scope, self.letter_guide_runv_keys)
                    .is_some())
            || (self.slash_dynamic_time && scope.starts_with('/'))
            || crate::shortcut::clipboard::requested(scope)
            || self.modes().is_expression(scope, self.zhuyin)
            || self.modes().is_question(scope, self.zhuyin)
        {
            return None;
        }
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        let flags: u64 = u64::from(self.english_mode)
            | (u64::from(self.nine_key) << 1)
            | (u64::from(self.single_char_lock) << 2)
            | (u64::from(self.composition.single_chars()) << 3)
            | (u64::from(self.charset_filter) << 4)
            | (u64::from(self.user_word_priority_top) << 6)
            | (u64::from(self.shuangpin.is_some()) << 7)
            | (u64::from(self.shuangpin_full_pinyin) << 8)
            | (u64::from(self.shuangpin_raw_preedit) << 9)
            | (u64::from(self.shuangpin_raw_window) << 10)
            | (u64::from(self.zhuyin) << 11)
            | (u64::from(self.aux_weighting) << 12)
            | (u64::from(self.chinese_first) << 13)
            | (u64::from(self.english_in_chinese) << 14)
            | (u64::from(self.spelling_correction) << 15)
            | (u64::from(self.show_english_pronunciation) << 16)
            | (u64::from(self.auto_space) << 17)
            | (u64::from(self.shift_letter_compose) << 18)
            | (u64::from(self.super_abbreviation) << 19)
            | (u64::from(self.uv_equivalence) << 20)
            | (u64::from(self.tolerant_spelling) << 21)
            | (u64::from(self.phonetic) << 22)
            | (u64::from(self.code.is_some()) << 23)
            | (u64::from(self.calendar_group_first) << 24)
            | (u64::from(self.slash_dynamic_time) << 25)
            | ((self.emoji_limit as u64 & 0xf) << 26)
            | ((self.kaomoji_limit as u64 & 0xf) << 30)
            | ((self.symbol_limit as u64 & 0xf) << 34)
            | ((self.shortcode_priority.as_u64() & 0x3) << 38)
            | ((self.english_max_in_chinese as u64 & 0x3) << 40)
            | ((self.english_min_position as u64 & 0xf) << 42)
            | (u64::from(l1_choice_only) << 46);
        fnv_feed(&mut h, self.composition.rest().as_bytes());
        fnv_feed(&mut h, &[0xff]);
        fnv_feed(&mut h, self.held_text().as_bytes());
        fnv_feed(&mut h, &[0xff]);
        if let Some(aux) = self.aux_segment() {
            fnv_feed(&mut h, &(aux.trigger as u32).to_le_bytes());
            fnv_feed(&mut h, aux.code.as_bytes());
        }
        fnv_feed(&mut h, &[0xff]);
        let ctx = self.chain.context();
        if let Some(prev) = ctx.previous {
            fnv_feed(&mut h, prev.as_bytes());
        }
        fnv_feed(&mut h, &[0xff]);
        if let Some(earlier) = ctx.earlier {
            fnv_feed(&mut h, earlier.as_bytes());
        }
        fnv_feed(&mut h, &[0xff]);
        if !l1_choice_only && let Some(before) = self.rescoring_before.as_deref() {
            fnv_feed(&mut h, before.as_bytes());
        }
        fnv_feed(&mut h, &[0xff]);
        fnv_feed(&mut h, self.scheme_scope.as_bytes());
        let version = page_cache::combine_versions(&[
            self.page_cache_epoch.get(),
            flags,
            self.composition.cursor() as u64,
            self.next_marks_per_page as u64,
            self.blocked.len() as u64,
            self.custom_phrases.len() as u64,
            h,
        ]);
        Some((
            page_cache::PageCacheKey {
                scope: scope.to_owned(),
                version,
            },
            l1_choice_only,
        ))
    }

    /// 返回 64 槽多版本查询页缓存命中/未命中统计。
    pub fn page_cache_stats(&self) -> (u64, u64) {
        self.page_cache.borrow().stats()
    }

    /// 仅清空可重建的 64 槽查询页缓存快照（空闲期裁剪堆内存，不动词典与 LM mmap 热页）。
    pub fn clear_page_cache(&self) {
        self.page_cache.borrow_mut().clear();
    }

    /// 若主词库内嵌 `TOPN` 预排索引，在 `O(log K)` 内返回 1–6 键纯 ASCII 前缀的 top 候选 `(文本, 词频)`。
    /// 供短输入快轨与首屏提示复用，无 `TOPN` 段或非短前缀时平滑返回 `None`。
    pub fn topn_short_prefix(&self, prefix: &str) -> Option<Vec<(&str, u32)>> {
        if self.aux_filter().is_some()
            || (self.direct_aux_active() && prefix.len() >= 3)
            || self.shuangpin.is_some()
            || self.zhuyin
            || self.english_mode
            || self.nine_key
            || prefix.is_empty()
            || prefix.len() > 6
            || !prefix.bytes().all(|b| b.is_ascii_lowercase())
        {
            return None;
        }
        self.lexicon.base_chars().topn_prefix(prefix)
    }

    /// 构造惰性分页窗口（对齐 `WR.2`）：复用查询去重与 `first_page_target(page_size)` 配额。
    pub fn paging_window(
        &self,
        page_size: usize,
    ) -> Result<paging_pool::PagingPool<Candidate>, ParseError> {
        let query = self.query()?;
        let scope = self.composition.scope().to_owned();
        let version = self.page_cache_epoch.get();
        let target = paging_pool::PagingPool::<Candidate>::first_page_target(page_size);
        let mut pool = paging_pool::PagingPool::new(paging_pool::PagingKey { scope, version });
        let total = query.candidates.items.len();
        let take_n = total.min(target);
        pool.extend(
            query.candidates.items.into_iter().take(take_n),
            take_n >= total,
        );
        Ok(pool)
    }
}

impl Engine {
    /// 解析当前缓冲区并生成排好序的候选。**不带译文**，译文由 [`Self::annotate`] 补。
    ///
    /// 光标停在拼音中间时只按光标前的那段算候选（`ni|hao` 出 你），光标后的拼音留着，
    /// 上屏之后接着组句；见 [`crate::Composition::scope`]。
    pub fn query(&self) -> Result<Query, ParseError> {
        let query_start = Instant::now();
        self.trace_exact_scans.set(0);
        self.trace_prefix_scans.set(0);
        self.trace_user_scans.set(0);
        self.trace_scan_truncated.set(false);
        self.last_rescored.set(false);
        self.last_choice.set(None);
        self.last_choice_scores.borrow_mut().clear();
        self.last_reranked.borrow_mut().clear();
        self.corrected_alternates.borrow_mut().clear();
        self.direct_aux_consumptions.borrow_mut().scope.clear();
        self.direct_aux_consumptions
            .borrow_mut()
            .consumptions
            .clear();
        self.forget_stale_compose();
        let cache_key = self.page_cache_key();
        let l1_choice_only = cache_key.as_ref().is_some_and(|(_, l1)| *l1);
        let mut l1_cache_hit = false;
        let l1_cached = if let Some((key, _)) = &cache_key {
            self.page_cache.borrow_mut().get(key)
        } else {
            None
        };
        if !l1_choice_only
            && !self.choice.as_ref().is_some_and(|c| c.has_ready_snapshot())
            && let Some(mut hit) = l1_cached
        {
            *self.corrected_alternates.borrow_mut() = hit.corrected_alternates;
            *self.last_query.borrow_mut() = hit.snapshot;
            self.traditional.apply(&mut hit.query.candidates);
            let total_us = query_start.elapsed().as_micros().min(u64::MAX as u128) as u64;
            static NEXT_CACHE_QUERY_ID: std::sync::atomic::AtomicU64 =
                std::sync::atomic::AtomicU64::new(1);
            let qid = NEXT_CACHE_QUERY_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            self.last_trace.set(crate::engine::trace::QueryTrace {
                query_id: qid,
                input_len: self.composition.scope().len().min(u16::MAX as usize) as u16,
                candidate_count: hit.query.candidates.items.len().min(u32::MAX as usize) as u32,
                path_count: hit.query.segmentations.len().min(u32::MAX as usize) as u32,
                total_us,
                cache_hit: true,
                fast_path: true,
                ..Default::default()
            });
            return Ok(hit.query);
        }
        let snapshot_allowed = self.aux_filter().is_none() && !self.direct_aux_active();
        let mut query = if l1_choice_only && let Some(hit) = l1_cached {
            l1_cache_hit = true;
            *self.corrected_alternates.borrow_mut() = hit.corrected_alternates;
            hit.query
        } else if snapshot_allowed
            && let Some((cached, corrected, reranked)) = self.take_choice_snapshot()
        {
            *self.corrected_alternates.borrow_mut() = corrected;
            *self.last_reranked.borrow_mut() = reranked;
            cached
        } else {
            let mut query = match self.query_inner() {
                Ok(query) => query,
                Err(error) => {
                    if !self.has_custom_phrase_code(self.composition.scope())
                        && !self.has_shortcode(self.composition.scope())
                    {
                        return Err(error);
                    }
                    Query::custom_only(
                        &self.composition.typed_text(),
                        self.composition.cursor(),
                        self.shuangpin.is_some() || self.zhuyin,
                        self.shuangpin.is_some() && self.shuangpin_raw_preedit,
                        self.shuangpin.is_some() && self.shuangpin_raw_window,
                        self.composition.scope(),
                        self.marked_rest(self.composition.rest()),
                    )
                }
            };
            // Rime 多选标点态零开销短路：跳过重排、词库扫描、简码插入、单字锁定与常用字过滤，
            // 既避免按键卡顿，也防止 `"〔〕"` 等多字符符号被纯单字锁误删。
            if self.in_rime_choices() {
                let total_us = query_start.elapsed().as_micros().min(u64::MAX as u128) as u64;
                static NEXT_RIME_QUERY_ID: std::sync::atomic::AtomicU64 =
                    std::sync::atomic::AtomicU64::new(1);
                let qid = NEXT_RIME_QUERY_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                self.last_trace.set(crate::engine::trace::QueryTrace {
                    query_id: qid,
                    input_len: self.composition.scope().len().min(u16::MAX as usize) as u16,
                    candidate_count: query.candidates.items.len().min(u32::MAX as usize) as u32,
                    total_us,
                    fast_path: true,
                    ..Default::default()
                });
                return Ok(query);
            }
            query.aux = self.aux_segment();
            query.held = self.held_text();
            // 屏蔽词先过一遍：排在后面几步（重排、补单字、留联系人）之前，省得给不出的词排序
            if !self.blocked.is_empty() {
                query.candidates.items.retain(|item| {
                    !super::wave_bw::is_candidate_blocked(&self.blocked, &item.text)
                });
            }
            // 辅码态只出命中码的词：自定义短语没有码，不出
            if self.aux_filter().is_none() {
                self.insert_custom_phrases(&mut query.candidates.items);
            }
            if self.shortcode_priority != super::ShortcodePriority::Top {
                self.insert_shortcodes(&mut query.candidates.items);
            }
            self.order_by_context(&mut query.candidates.items);
            if l1_choice_only && let Some((key, _)) = &cache_key {
                let entry = CachedQuery {
                    query: query.clone(),
                    snapshot: None,
                    corrected_alternates: self.corrected_alternates.borrow().clone(),
                };
                let est_bytes = estimate_cached_query_bytes(&entry);
                self.page_cache.borrow_mut().insert_budgeted(
                    key.clone(),
                    entry,
                    est_bytes,
                    self.trace_scan_truncated.get(),
                );
            }
            query
        };
        if self.aux_filter().is_none()
            && query.syllable_aux.iter().all(Option::is_none)
            && let Some(pending_request) = self.rerank_choices(&mut query.candidates.items)
            && snapshot_allowed
        {
            self.save_choice_snapshot(pending_request, &query);
        }
        self.lift_contact(&mut query.candidates.items);
        if let Some(layout) = self.shuangpin.as_deref()
            && !self.shuangpin_full_pinyin
            && self.aux_filter().is_none()
            && !self.direct_aux_active()
            && !self.composition.scope().is_empty()
        {
            let scope = self.composition.scope();
            let readings = layout.decode_mixed(scope, &self.fuzzy);
            if !readings.is_empty() {
                query.candidates.items.retain(|c| {
                    if c.kind != CandidateKind::Chinese || c.syllables.is_empty() {
                        return true;
                    }
                    if matches!(
                        self.candidate_origin(c),
                        CandidateOrigin::ShortCode | CandidateOrigin::CustomPhrase
                    ) {
                        return true;
                    }
                    let syls: Vec<&str> = c.syllables.iter().map(String::as_str).collect();
                    reading_match::keep_shuangpin_for_decoded(&readings, &syls)
                });
            }
        }
        // 混合字母词（如 U盘 / B站）在单键简拼下不污染首屏（豁免简码、自定义短语与用户词）。
        if !self.composition.scope().is_empty() && self.aux_filter().is_none() {
            let scope = self.composition.scope();
            query.candidates.items.retain(|c| {
                if c.kind != CandidateKind::Chinese
                    || reading_match::keep_letter_word_candidate(scope, &c.text)
                {
                    return true;
                }
                matches!(
                    self.candidate_origin(c),
                    CandidateOrigin::ShortCode
                        | CandidateOrigin::CustomPhrase
                        | CandidateOrigin::UserPhrase
                        | CandidateOrigin::SchemeDict
                        | CandidateOrigin::UserDict
                )
            });
        }
        trim_sentence_alternates(&mut query.candidates.items);
        // 降权放在重排、提联系人与整句截断之后：挪动格数与用户看到的候选顺序一致，不会被知意拉回首位
        self.apply_demotions(&mut query.candidates.items);
        if self.single_char_lock || self.composition.single_chars() {
            ranking::keep_only_single_chars(&mut query.candidates.items);
        }
        if self.charset_filter {
            super::charset::filter_candidates(&mut query.candidates.items);
        }
        if self.should_prioritize_single_chars() {
            let (singles, others): (Vec<_>, Vec<_>) = std::mem::take(&mut query.candidates.items)
                .into_iter()
                .partition(|c| {
                    c.text.chars().count() == 1
                        && matches!(c.kind, CandidateKind::Chinese | CandidateKind::Code)
                });
            query.candidates.items = singles;
            query.candidates.items.extend(others);
        } else if self.user_word_priority_top && self.aux_filter().is_none() {
            let target_syls = query
                .segmentations
                .first()
                .filter(|_| query.tail.is_empty())
                .map(|s| s.syllables.len())
                .unwrap_or(0);
            let scope = self.composition.scope();
            let scope_len = scope.len();
            let scope_chars = scope.chars().count();
            let scope_has_punct = scope.bytes().any(|b| b.is_ascii_punctuation());
            let exact_codes = self.exact_code_texts(scope, &query.candidates.items);
            // WCA.2 + WCE.1: 按唯一音节数组与当前 scope 记忆化查询，避免重复 lookup_exact / code lookup(scope, 64)。
            type ExactOriginSets = (
                std::collections::HashSet<String>,
                std::collections::HashSet<String>,
                std::collections::HashSet<String>,
            );
            let mut chinese_origin_cache: std::collections::HashMap<Vec<String>, ExactOriginSets> =
                std::collections::HashMap::new();
            let code_origin_set = query
                .candidates
                .items
                .iter()
                .any(|c| c.kind == CandidateKind::Code)
                .then(|| self.user_code_word_set(scope))
                .flatten();
            let mut tagged: Vec<(u8, Candidate)> = std::mem::take(&mut query.candidates.items)
                .into_iter()
                .map(|c| {
                    let covers = (target_syls == 0
                        && (c.syllables.len() == scope_chars || c.kind == CandidateKind::Code))
                        || (target_syls > 0 && c.syllables.len() == target_syls);
                    let is_boost_gb2312_single = self.shortcode_priority
                        == super::ShortcodePriority::Boost
                        && self.is_same_code_gb2312_single(
                            &c,
                            scope_len,
                            scope_has_punct,
                            &exact_codes,
                        );
                    let origin = if c.kind == CandidateKind::Chinese {
                        let restored = self.traditional.restore(&c.text);
                        let lookup_text = restored.as_deref().unwrap_or(&c.text);
                        if !scope.is_empty() && self.contains_shortcode(scope, lookup_text) {
                            CandidateOrigin::ShortCode
                        } else if !covers || c.syllables.is_empty() {
                            CandidateOrigin::System
                        } else {
                            let (user_set, scheme_set, extra_set) = chinese_origin_cache
                                .entry(c.syllables.clone())
                                .or_insert_with(|| self.exact_origin_sets(&c.syllables));
                            if user_set.contains(lookup_text) {
                                CandidateOrigin::UserPhrase
                            } else if scheme_set.contains(lookup_text) {
                                CandidateOrigin::SchemeDict
                            } else if extra_set.contains(lookup_text) {
                                CandidateOrigin::UserDict
                            } else {
                                CandidateOrigin::System
                            }
                        }
                    } else {
                        self.candidate_origin_with_code_set(&c, code_origin_set.as_ref())
                    };
                    let tier = match origin {
                        CandidateOrigin::ShortCode
                            if self.shortcode_priority == super::ShortcodePriority::Top =>
                        {
                            0
                        }
                        CandidateOrigin::CustomPhrase => 1,
                        CandidateOrigin::ShortCode
                            if self.shortcode_priority == super::ShortcodePriority::Boost =>
                        {
                            let sc_text = self.traditional.restore(&c.text);
                            let sc_key = sc_text.as_deref().unwrap_or(&c.text);
                            if self.global_shortcodes.contains(scope, sc_key) {
                                0
                            } else if super::extras::is_single_or_single_with_symbols(sc_key) {
                                1
                            } else {
                                5
                            }
                        }
                        _ if is_boost_gb2312_single => 2,
                        CandidateOrigin::UserPhrase if covers => 3,
                        CandidateOrigin::SchemeDict if covers => 4,
                        CandidateOrigin::UserDict if covers => 5,
                        _ => 6,
                    };
                    (tier, c)
                })
                .collect();
            tagged.sort_by_key(|(tier, _)| *tier);
            query.candidates.items = tagged.into_iter().map(|(_, c)| c).collect();
        }
        // 整句截完、重排完才数得准第一页上排了什么（截之前可能还有十几条整句）；只有拼音输入有切分。
        // 辅码筛词时顺序按码的匹配程度排过，不再挪
        let several = self.aux_filter().is_none()
            && query
                .segmentations
                .first()
                .is_some_and(|best| best.syllables.len() > 1);
        // 选过的词不挪：盖住的是输入的哪一段这里不知道，开头每一段都问一遍（只问单字前面那几个词）；
        // 双拼 / 注音的选择按解码后的全拼记，这里也查解码后的全拼。
        let letters = self.choice_input_key(self.composition.scope());
        ranking::keep_single_char_on_first_page(&mut query.candidates.items, several, |c| {
            letters
                .char_indices()
                .map(|(at, ch)| at + ch.len_utf8())
                .any(|end| self.learner.choice_weight(&letters[..end], &c.text) > 0)
                || (self.nine_key
                    && !c.syllables.is_empty()
                    && self.learner.choice_weight(&c.syllables.concat(), &c.text) > 0)
        });
        if self.aux_filter().is_none() && query.syllable_aux.iter().all(Option::is_none) {
            self.restore_phrase_source_order(
                &mut query.candidates.items,
                &query.segmentations,
                query.tail.is_empty(),
            );
        }
        // 屏蔽词过滤、备选整句截断、单字首页保底与来源重排都会变动前排中文词；
        // 最后统一对齐 `[general] english_min_position`，避免英文锚点被压到 bucket 6 后面。
        self.place_english(&mut query.candidates.items);
        if self.aux_filter().is_none() {
            super::wave_bw::boost_classifiers_after_digit(
                &mut query.candidates.items,
                self.previous_char(),
            );
        } // CA-12
        // 用户明确关闭「词库置顶」时保留其正常排序，否则简码（全局 ≥ 方案）在重排之后最高；
        // 直接辅码（syllable_aux）场景下仍优先保留精确简码命中，仅显式辅码过滤态（aux_filter）让路。
        if self.shortcode_priority == super::ShortcodePriority::Top && self.aux_filter().is_none() {
            self.insert_shortcodes(&mut query.candidates.items);
        }
        // TTL 短期锁定在 `Top` 简码插入之后应用，保证手动调频后短期锁定词绝不被同码简码重新顶回首位后面。
        self.apply_ttl_pin(&mut query.candidates.items);
        if self.wave_bw.mispronunciation_tolerance {
            super::wave_bw::insert_mispronunciation_candidates(
                &mut query.candidates.items,
                self.composition.scope(),
            );
        }
        // 问字/Unicode 码点输入（如 `U4e00` → 一）不参与大写开头英文词置顶，
        // 否则原文 `U4e00` 会被当成英文词排到码点汉字前面。
        if !self.question_mode() {
            super::wave_bw::promote_leading_capital_word(
                &mut query.candidates.items,
                self.composition.text(),
            );
        }
        if let Some(seg) = query.segmentations.first() {
            super::wave_bw::apply_sentence_window(
                &mut query.candidates.items,
                self.wave_bw.page_size.max(1),
                seg.last_is_partial(),
                seg.syllables.len(),
                None,
                self.wave_bw.sentence_window,
            );
        }
        self.insert_next_marks(&mut query.candidates.items);
        if let Some(code) = self.aux_filter() {
            if self.phrase_aux_focus().is_some() {
                // Other candidate providers or weighting cannot escape the explicit single-position lock.
                query.candidates.items.retain(|candidate| {
                    candidate.kind == CandidateKind::Chinese
                        && self
                            .phrase_aux_match(
                                &candidate.text,
                                candidate.syllables.iter().map(String::as_str),
                                code,
                            )
                            .is_some()
                });
                let synthesized =
                    self.synthesize_phrase_aux_candidates(code, &query.candidates.items);
                query.candidates.items.extend(synthesized);
                if query.candidates.items.is_empty()
                    && let Some(original) = self.original_phrase_aux()
                    && !super::wave_bw::is_candidate_blocked(&self.blocked, &original.text)
                {
                    query.candidates.items.push(original);
                }
            } else if !self.aux_weighting {
                query.candidates.items.retain(|candidate| {
                    candidate.kind == CandidateKind::Chinese
                        && self.matching_code(&candidate.text, code).is_some()
                });
            }
        }
        // 手动排序（Ctrl+J/K/L/P）具有最高优先级：放在全部置顶来源与过滤之后，可调整任意置顶词条顺序。
        self.apply_sequences(&mut query.candidates.items);
        // 复用 QueryScratch 对最终候选执行幂等去重（保留最高优先级首条）。
        {
            use std::fmt::Write as _;
            let mut scratch = self.query_scratch.borrow_mut();
            let mut key = String::with_capacity(32);
            scratch.reset();
            query.candidates.items.retain(|c| {
                key.clear();
                let _ = write!(key, "{:?}:{}", c.kind, c.text);
                scratch.insert_unique(&key)
            });
        }
        query.spelled = result::spelling_for(&query.segmentations, query.candidates.items.first());
        // 给输入日志留个摘要：上屏时才知道选了什么，这里才知道看到了什么
        let custom_spelling = query
            .correction
            .as_ref()
            .is_some_and(|c| matches!(c.edit, crate::correction::Edit::WholeRule { .. }));
        let pinyin = match (&query.correction, &query.typed_display) {
            (Some(correction), _) if custom_spelling => correction.original.clone(),
            (Some(correction), _) => correction.segmentation.joined("'"),
            (None, Some(display)) if self.nine_key => display.clone(),
            (None, _) => join_marked(&query.segmentations, &query.tail),
        };
        let cache_snapshot = QuerySnapshot {
            scope: self.composition.scope().to_owned(),
            pinyin,
            corrected: query.correction.is_some(),
            custom_spelling,
            candidates: query
                .candidates
                .items
                .iter()
                // 输入日志不记通讯录里的名字
                .filter(|c| !self.is_contact(&c.text))
                .take(QuerySnapshot::MAX_CANDIDATES)
                .map(|c| c.text.clone())
                .collect(),
            lead_sentence: query
                .candidates
                .items
                .iter()
                .find(|c| matches!(c.kind, CandidateKind::Sentence | CandidateKind::Generated))
                .map(|c| c.text.clone()),
            rescored: self.last_rescored.get(),
            choice: self.last_choice.get(),
            // 剪贴板不会进日志：判定只看键串里有没有 cb，不读剪贴板
            clipboard: crate::shortcut::clipboard::requested(self.composition.scope()),
        };
        *self.last_query.borrow_mut() = Some(cache_snapshot.clone());
        if !l1_choice_only && let Some((key, _)) = cache_key {
            let entry = CachedQuery {
                query: query.clone(),
                snapshot: Some(cache_snapshot),
                corrected_alternates: self.corrected_alternates.borrow().clone(),
            };
            let est_bytes = estimate_cached_query_bytes(&entry);
            self.page_cache.borrow_mut().insert_budgeted(
                key,
                entry,
                est_bytes,
                self.trace_scan_truncated.get(),
            );
        }
        // 繁体输出：出 Core 的最后一步才换，并记下「繁体 → 简体」给上屏还原用。
        // 放在输入日志摘要之后，日志与学习数据一律记简体
        self.traditional.apply(&mut query.candidates);
        let mut reranked: Vec<String> = self.last_reranked.borrow().clone();
        if self.traditional.is_on() {
            for text in &mut reranked {
                *text = self.traditional.convert(text);
            }
        }
        let total_us = query_start.elapsed().as_micros().min(u64::MAX as u128) as u64;
        let parse_us = query.timings.parse.as_micros().min(u64::MAX as u128) as u64;
        let lookup_us = query.timings.lookup.as_micros().min(u64::MAX as u128) as u64;
        let rank_us = query.timings.rank.as_micros().min(u64::MAX as u128) as u64;
        let post_us =
            total_us.saturating_sub(parse_us.saturating_add(lookup_us).saturating_add(rank_us));
        static NEXT_QUERY_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let qid = NEXT_QUERY_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.last_trace.set(crate::engine::trace::QueryTrace {
            query_id: qid,
            input_len: self.composition.scope().len().min(u16::MAX as usize) as u16,
            candidate_count: query.candidates.items.len().min(u32::MAX as usize) as u32,
            path_count: query.segmentations.len().min(u32::MAX as usize) as u32,
            exact_scans: self.trace_exact_scans.get(),
            prefix_scans: self.trace_prefix_scans.get(),
            user_scans: self.trace_user_scans.get(),
            total_us,
            parse_us,
            lookup_us,
            rank_us,
            post_us,
            cache_hit: l1_cache_hit,
            deadline_exceeded: false,
            cancelled: false,
            scan_truncated: self.trace_scan_truncated.get(),
            topk_truncated: false,
            fast_path: l1_cache_hit,
            error: false,
            ..Default::default()
        });
        self.record_step_trace_if_enabled(
            qid,
            self.composition.scope().len(),
            query.candidates.items.len(),
            query.segmentations.len(),
            parse_us,
            lookup_us,
            rank_us,
            post_us,
        );
        query.reranked = reranked;
        Ok(query)
    }

    /// 返回最近一次查询的轻量栈上追踪记录（供服务端唯一出口采样记录）。
    pub fn last_trace(&self) -> crate::engine::trace::QueryTrace {
        self.last_trace.get()
    }

    pub(super) fn query_inner(&self) -> Result<Query, ParseError> {
        let start = Instant::now();
        // 引导键辅码态里光标可能被挪到拼音中间改错字，但码段始终套在整段拼音末尾，
        // 候选与显示都不按光标截成半段（见 `problems/aux-code-follows-caret.md`）。
        let (keys, rest) = if self.aux_code.is_some() {
            (self.composition.text(), String::new())
        } else {
            (
                self.composition.scope(),
                self.marked_rest(self.composition.rest()),
            )
        };
        if self.in_rime_choices() {
            return self
                .query_rime_punctuation_choices(keys, rest, start)
                .ok_or(ParseError::NoSegmentation);
        }
        if self.english_mode {
            return Ok(self.query_english(keys, rest, start));
        }
        // 九宫格的数字不是英文直输段，要赶在原样上屏那条路之前分岔
        if self.nine_key {
            return Ok(self.query_nine_key(keys, rest, start));
        }
        if self.has_semicolon_phrases() && keys.starts_with(';') {
            return Ok(self.query_semicolon_phrases(keys, rest, start));
        }
        if self.has_symbol_guide() && self.symbol_guide.is_active(keys) {
            return Ok(self.query_symbol_guide(keys, rest, start));
        }
        if self.letter_guide_runv_enabled()
            && let Some(items) =
                super::slash_symbols::query_runv_with_keys(keys, self.letter_guide_runv_keys)
        {
            return Ok(self.query_runv_mode(keys, rest, items, start));
        }
        if self.modes().is_expression(keys, self.zhuyin) {
            return Ok(self.query_expression(keys, rest, start));
        }
        if !self.has_custom_phrase()
            && !self.zhuyin
            && let Some((cat, body)) = self.custom_reverse_route(keys)
        {
            return Ok(self.query_reverse_category(cat, body, keys, rest, start));
        }
        if self.modes().is_question(keys, self.zhuyin) {
            return Ok(self.query_question(keys, rest, start));
        }
        if is_raw(
            keys,
            self.modes(),
            self.shuangpin.as_deref(),
            self.zhuyin,
            &self.fuzzy,
            if self.direct_aux_active() {
                self.aux_gather_key
            } else {
                None
            },
        ) {
            return Ok(self.query_raw(keys, rest, start));
        }
        if let Some(query) = self.query_custom_spelling(keys, start) {
            return Ok(query);
        }
        // 形码与拼音是两条平行的管线，在进切分之前分岔。放在这里是为了让 `?` 问字与
        // `-` 直输段仍然先分派出去：形码下 `v` / `u` / `i` 是字根键，模式键已由 `modes()` 让位。
        match self.code.is_some() {
            // 只用形码：拼音侧整个不走（`[general] scheme = "none"`）
            true if !self.phonetic => Ok(self.query_code(keys, rest, start)),
            // 混输：两边都出候选
            true => self.query_mixed(keys, rest, start),
            false => self.query_phonetic(keys, rest, start),
        }
    }
}

/// 词库命中的中文候选。`aux_code` 是给壳显示的辅码：筛码时是命中当前码段的那条，没在筛码
/// （纯拼音态、辅码态空码段）时是词的首条码；没装码表或这个词没有码时是 `None`。
pub(super) fn chinese_candidate(item: &Scored<'_>, aux_code: Option<&str>) -> Candidate {
    Candidate {
        text: item.hit.text.to_owned(),
        kind: CandidateKind::Chinese,
        syllables: item.hit.syllables().map(str::to_owned).collect(),
        reading: None,
        translation: None,
        aux_code: aux_code.map(str::to_owned),
    }
}

/// 排在开头的英文候选有几条（整段是英文词、不像拼音带出的英文补全）：整句插在它们后面。
pub(super) fn leading_english(items: &[Candidate]) -> usize {
    items
        .iter()
        .take_while(|c| c.kind == CandidateKind::English)
        .count()
}

#[cfg(test)]
mod page_cache_tests {
    use yiime_dictionary::Dictionary;

    use crate::Engine;

    #[test]
    fn engine_query_hits_versioned_page_cache_and_invalidates_on_mutation() {
        let dict = "你\tni\t5000\n尼\tni\t4000\n𠼞\tni\t3000\n";
        let mut engine = Engine::new(Dictionary::parse(dict).unwrap());
        engine.push('n');
        engine.push('i');
        let first = engine.query().unwrap();
        assert!(!engine.last_trace().cache_hit);
        assert_eq!(engine.page_cache_stats(), (0, 1));

        let second = engine.query().unwrap();
        assert!(engine.last_trace().cache_hit);
        assert!(engine.last_trace().fast_path);
        assert_eq!(engine.page_cache_stats(), (1, 1));
        assert_eq!(first.candidates.items.len(), second.candidates.items.len());

        // Switching charset filter must miss and produce a fresh query.
        assert!(engine.toggle_charset_filter());
        let filtered = engine.query().unwrap();
        assert!(!engine.last_trace().cache_hit);
        assert_eq!(engine.page_cache_stats(), (1, 2));
        assert_eq!(filtered.candidates.items.len(), 2);

        // Blocking a word bumps page_cache_epoch and must invalidate.
        engine.set_blocked_words(vec!["尼".to_owned()]);
        let blocked = engine.query().unwrap();
        assert!(!engine.last_trace().cache_hit);
        assert_eq!(engine.page_cache_stats(), (1, 3));
        assert_eq!(blocked.candidates.items.len(), 1);
    }

    #[test]
    fn wr2_paging_window_and_wt3_mixed_letter_word_and_wr3_topn() {
        let dict = "吧\tba\t5000\nB站\tb\t9000\nB站\tbzhan\t9000\n";
        let mut engine = Engine::new(Dictionary::parse(dict).unwrap());

        // WT.3: 1-key 'b' suppresses mixed letter-word "B站" (non-mode key)
        engine.push('b');
        let one_key = engine.query().unwrap();
        assert!(!one_key.candidates.items.iter().any(|c| c.text == "B站"));
        assert!(one_key.candidates.items.iter().any(|c| c.text == "吧"));

        // WR.2: paging_window slices lazily with exact quota
        let pool = engine.paging_window(5).unwrap();
        assert!(pool.is_exhausted());
        assert_eq!(pool.slice(0, 5).len(), one_key.candidates.items.len());

        // WT.3: full typed "bzhan" keeps "B站"
        for ch in ['z', 'h', 'a', 'n'] {
            engine.push(ch);
        }
        let full = engine.query().unwrap();
        assert!(full.candidates.items.iter().any(|c| c.text == "B站"));

        // WR.3: topn_short_prefix reads embedded TOPN postings when present (or None cleanly)
        let _ = engine.topn_short_prefix("b");
    }

    #[test]
    fn wbu4_l1_debounce_defers_burst_and_fires_after_25ms_pause() {
        let mut d = super::L1Debounce::default();
        let t0 = std::time::Instant::now();
        d.record_key(t0);
        assert!(!d.is_ready(t0 + std::time::Duration::from_millis(10)));
        assert!(!d.is_ready(t0 + std::time::Duration::from_millis(24)));
        assert!(d.is_ready(t0 + std::time::Duration::from_millis(25)));
        // 连续击键重置防抖窗口
        d.record_key(t0 + std::time::Duration::from_millis(20));
        assert!(!d.is_ready(t0 + std::time::Duration::from_millis(35)));
        assert!(d.is_ready(t0 + std::time::Duration::from_millis(45)));
    }
}

/// L1 重计算（全量拼写纠错、超级简拼、神经重排）防抖器（`WBU.4`，缺省 25ms）。
#[derive(Debug, Default)]
pub struct L1Debounce {
    last_key_at: Option<Instant>,
}

impl L1Debounce {
    pub const DEBOUNCE_MS: u64 = 25;

    pub fn record_key(&mut self, now: Instant) {
        self.last_key_at = Some(now);
    }

    pub fn clear(&mut self) {
        self.last_key_at = None;
    }

    pub fn is_ready(&self, now: Instant) -> bool {
        self.last_key_at.is_some_and(|at| {
            now.saturating_duration_since(at) >= std::time::Duration::from_millis(Self::DEBOUNCE_MS)
        })
    }
}
