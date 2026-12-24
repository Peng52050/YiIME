//! 5 槽具名分层词库（`WAX.6`）：主单字底座、基础词组包、通用大词库、个人/分类词库、方案词库正交隔离。
//! 屏蔽词与查词汇总均基于 O(1) 掩码控制，切回方案无需重读磁盘。

use super::{Engine, Learner};
use crate::EmojiTable;
use yiime_dictionary::{DictTier, Dictionary, WordList};

/// 5 槽词库加载快照（供设置页 `SchemeHealthReport` 与单测诊断）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LexiconSlotSummary {
    pub base_chars_entries: usize,
    pub base_phrases_dicts: usize,
    pub general_dicts: usize,
    pub user_and_domain_dicts: usize,
    pub scheme_dicts: usize,
    pub general_masked: bool,
    pub base_phrases_masked: bool,
}

impl Engine {
    pub fn dictionary(&self) -> &Dictionary {
        &self.dictionary
    }

    /// 运行期热替换主单字读音底座（`dict-chars.yi` / `dict.yi`），补装或升级免重启（`WAX.6`）。
    pub fn replace_base_dictionary(&mut self, mut dictionary: Dictionary) {
        dictionary.set_chars_only(self.dictionary.is_chars_only());
        self.dictionary = dictionary;
        self.forget_span_cache();
        self.invalidate_choice_snapshot();
    }

    /// 运行期热替换英文词表、音标表与 emoji 表，消除最后两处冷加载死角（`WAX.6`）。
    pub fn set_english_assets(
        &mut self,
        english: Option<WordList>,
        pronunciations: Option<WordList>,
        emoji: Option<EmojiTable>,
    ) {
        self.english = english;
        self.english_pronunciations = pronunciations;
        if let Some(table) = emoji {
            self.set_emoji(table);
        } else {
            self.emoji = None;
            self.companion_words = None;
        }
        self.forget_span_cache();
        self.invalidate_choice_snapshot();
    }

    /// O(1) 非破坏性屏蔽或恢复 `DictTier::General`（独立主词库方案切入 0ms 屏蔽，切回全拼 0ms 恢复）。
    pub fn set_general_masked(&mut self, masked: bool) {
        if self.general_masked != masked {
            self.general_masked = masked;
            self.forget_span_cache();
            self.invalidate_choice_snapshot();
        }
    }

    pub fn general_masked(&self) -> bool {
        self.general_masked
    }

    /// O(1) 开关基础词组包槽位（`DictTier::Base`）。
    pub fn set_base_phrases_enabled(&mut self, on: bool) {
        let masked = !on;
        if self.base_phrases_masked != masked {
            self.base_phrases_masked = masked;
            self.forget_span_cache();
            self.invalidate_choice_snapshot();
        }
    }

    pub fn base_phrases_enabled(&self) -> bool {
        !self.base_phrases_masked
    }

    /// 原子替换个人与分类领域词库槽，物理上不触碰方案词库尾部。
    pub fn replace_user_and_domain_dictionaries(&mut self, dictionaries: Vec<Dictionary>) {
        self.replace_base_extra_dictionaries(dictionaries);
    }

    /// 原子替换方案词库槽，保留通用/个人/分类词库。
    pub fn replace_scheme_dictionaries(&mut self, dictionaries: Vec<Dictionary>) {
        self.replace_scheme_extra_dictionaries(dictionaries);
    }

    /// 零拷贝移出当前方案词库槽（供上层 `Router` 写入 LRU-2 热缓存，`WAX.7`）。
    pub fn take_scheme_dictionaries(&mut self) -> Vec<Dictionary> {
        let count = self
            .scheme_dictionary_count
            .min(self.extra_dictionaries.len());
        let split_at = self.extra_dictionaries.len() - count;
        let taken = self.extra_dictionaries.split_off(split_at);
        self.scheme_dictionary_count = 0;
        if count > 0 {
            self.forget_span_cache();
            self.invalidate_choice_snapshot();
        }
        taken
    }

    pub fn lexicon_slot_summary(&self) -> LexiconSlotSummary {
        let non_scheme_len = self
            .extra_dictionaries
            .len()
            .saturating_sub(self.scheme_dictionary_count);
        let mut base_phrases_dicts = 0usize;
        let mut general_dicts = 0usize;
        let mut user_and_domain_dicts = 0usize;
        for d in &self.extra_dictionaries[..non_scheme_len] {
            match d.tier() {
                DictTier::Base => base_phrases_dicts += 1,
                DictTier::General => general_dicts += 1,
                _ => user_and_domain_dicts += 1,
            }
        }
        LexiconSlotSummary {
            base_chars_entries: self.dictionary.len(),
            base_phrases_dicts,
            general_dicts,
            user_and_domain_dicts,
            scheme_dicts: self.scheme_dictionary_count,
            general_masked: self.general_masked,
            base_phrases_masked: self.base_phrases_masked,
        }
    }

    /// 设置屏蔽词：候选文本里含有其中任何一个就整条丢掉（优惠券 也挡掉 优惠券领取）。
    ///
    /// 自定义短语不受影响——那是用户自己写下的原文，屏蔽词管的是词库带进来的东西。
    pub fn set_blocked_words(&mut self, words: Vec<String>) {
        self.blocked = words.into_iter().filter(|w| !w.is_empty()).collect();
        self.invalidate_choice_snapshot();
    }

    /// 现在的屏蔽词。
    pub fn blocked_words(&self) -> &[String] {
        &self.blocked
    }

    /// 加一条屏蔽词（候选右键或长按「屏蔽这个词」）。已经有了返回 `false`。
    ///
    /// 只改引擎，落盘由壳负责 —— 各平台写配置的路径不同（Windows 走 Server、macOS 直接写、
    /// Android 走 `Session`）。
    pub fn add_blocked_word(&mut self, word: &str) -> bool {
        let word = word.trim();
        if word.is_empty() || self.blocked.iter().any(|w| w == word) {
            return false;
        }
        self.blocked.push(word.to_owned());
        self.invalidate_choice_snapshot();
        true
    }

    /// 去掉一条屏蔽词（设置页里删）。没找到返回 `false`。
    pub fn remove_blocked_word(&mut self, word: &str) -> bool {
        let before = self.blocked.len();
        self.blocked.retain(|w| w != word);
        self.blocked.len() != before
    }

    /// 换掉全部附加词库（导入、移除、开关之后）。格子缓存随之作废。
    pub fn set_extra_dictionaries(&mut self, dictionaries: Vec<Dictionary>) {
        self.set_extra_dictionaries_with_scheme_tail(dictionaries, 0);
    }

    /// 最后 `scheme_count` 项是当前绑定的方案词库，标记为 [`yiime_dictionary::DictTier::Scheme`]，按优先级高于通用附加词库。
    pub fn set_extra_dictionaries_with_scheme_tail(
        &mut self,
        mut dictionaries: Vec<Dictionary>,
        scheme_count: usize,
    ) {
        let scheme_count = scheme_count.min(dictionaries.len());
        let start = dictionaries.len() - scheme_count;
        for dict in &mut dictionaries[start..] {
            dict.set_tier(yiime_dictionary::DictTier::Scheme);
        }
        self.scheme_dictionary_count = scheme_count;
        self.extra_dictionaries = dictionaries;
        self.forget_span_cache();
        self.invalidate_choice_snapshot();
    }

    /// 重读通用附加词库，保留仍在使用的方案词库。
    pub fn replace_base_extra_dictionaries(&mut self, mut dictionaries: Vec<Dictionary>) {
        let start = self
            .extra_dictionaries
            .len()
            .saturating_sub(self.scheme_dictionary_count);
        let tail_len = self.extra_dictionaries.len().saturating_sub(start);
        dictionaries.extend(self.extra_dictionaries.drain(start..));
        self.set_extra_dictionaries_with_scheme_tail(dictionaries, tail_len);
    }

    /// 只替换方案词库尾部，保留后台构建期间可能已经更新的通用词库。
    pub fn replace_scheme_extra_dictionaries(&mut self, dictionaries: Vec<Dictionary>) {
        let base_len = self
            .extra_dictionaries
            .len()
            .saturating_sub(self.scheme_dictionary_count);
        let count = dictionaries.len();
        let mut all = std::mem::take(&mut self.extra_dictionaries);
        all.truncate(base_len);
        all.extend(dictionaries);
        self.set_extra_dictionaries_with_scheme_tail(all, count);
    }

    pub fn extra_dictionaries(&self) -> &[Dictionary] {
        &self.extra_dictionaries
    }

    /// 开关基础词库里的词：关掉时主词库只出单字，词与整句里的词全靠附加词库（用户导入、下载的）。
    /// 单字照常出，关掉也打得出字。格子缓存随之作废。
    pub fn set_base_words(&mut self, on: bool) {
        if self.dictionary.is_chars_only() != on {
            return;
        }
        self.dictionary.set_chars_only(!on);
        self.forget_span_cache();
    }

    /// 查词用的全部词库：主词库、附加词库（按 O(1) 槽位掩码跳过已屏蔽的 `General` / `Base`）、内置符号、通讯录、用户词。
    pub(super) fn all_dictionaries(&self) -> Vec<&Dictionary> {
        let non_scheme_len = self
            .extra_dictionaries
            .len()
            .saturating_sub(self.scheme_dictionary_count);
        let mut all = Vec::with_capacity(self.extra_dictionaries.len() + 2);
        all.push(&self.dictionary);
        for dict in &self.extra_dictionaries[..non_scheme_len] {
            match dict.tier() {
                DictTier::General if self.general_masked => continue,
                DictTier::Base if self.base_phrases_masked => continue,
                _ => all.push(dict),
            }
        }
        all.extend(self.extra_dictionaries[non_scheme_len..].iter());
        all.extend(self.companion_words);
        all.extend(self.contact_book().map(crate::ContactBook::dictionary));
        if let Some(user) = self.learner.user_words() {
            all.push(user);
        }
        all
    }

    /// 全部词库的词频之和，词频归一化成概率时用。补充词库（通用大词库）不算：
    /// 算进去会把所有兜底打分一起压低。
    pub(super) fn total_frequency(&self) -> u64 {
        self.all_dictionaries()
            .iter()
            .filter(|d| !d.is_secondary())
            .map(|d| d.total_frequency())
            .sum()
    }
}
