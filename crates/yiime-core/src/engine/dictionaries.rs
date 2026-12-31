//! 5 槽具名分层词库（`WAX.6` / `WAZ.12`）：主单字底座、基础词组包、通用大词库、个人/分类词库、方案词库正交隔离。
//! 通过 [`LayeredLexicon`] 维护强类型槽位边界，彻底消除 `Vec + scheme_dictionary_count` 隐式算术；
//! 屏蔽词与查词汇总均基于 O(1) 掩码控制，切回方案无需重读磁盘。

use super::{Engine, Learner};
use crate::EmojiTable;
use yiime_dictionary::{DictTier, Dictionary, WordList};

/// 强类型 5 槽分层词库容器（单块连续 `Vec` + 具名边界，零双份存储且 100% 兼容 `extra_dictionaries(&self) -> &[Dictionary]`）。
/// 物理区间不变量：`[0..base_end]` = Base，`[base_end..general_end]` = General，
/// `[general_end..user_end]` = Personal/Domain，`[user_end..]` = Scheme。
pub(in crate::engine) struct LayeredLexicon {
    base_chars: Dictionary,
    extras: Vec<Dictionary>,
    base_end: usize,
    general_end: usize,
    user_end: usize,
    general_masked: bool,
    base_phrases_masked: bool,
}

impl LayeredLexicon {
    pub(in crate::engine) fn new(base_chars: Dictionary) -> Self {
        Self {
            base_chars,
            extras: Vec::new(),
            base_end: 0,
            general_end: 0,
            user_end: 0,
            general_masked: false,
            base_phrases_masked: false,
        }
    }

    #[inline]
    pub(in crate::engine) fn base_chars(&self) -> &Dictionary {
        &self.base_chars
    }

    #[inline]
    pub(in crate::engine) fn base_chars_mut(&mut self) -> &mut Dictionary {
        &mut self.base_chars
    }

    pub(in crate::engine) fn replace_base_chars(&mut self, mut dictionary: Dictionary) {
        dictionary.set_chars_only(self.base_chars.is_chars_only());
        self.base_chars = dictionary;
    }

    pub(in crate::engine) fn set_general_masked(&mut self, masked: bool) -> bool {
        if self.general_masked == masked {
            return false;
        }
        self.general_masked = masked;
        true
    }

    #[inline]
    pub(in crate::engine) fn general_masked(&self) -> bool {
        self.general_masked
    }

    pub(in crate::engine) fn set_base_phrases_masked(&mut self, masked: bool) -> bool {
        if self.base_phrases_masked == masked {
            return false;
        }
        self.base_phrases_masked = masked;
        true
    }

    #[inline]
    pub(in crate::engine) fn base_phrases_masked(&self) -> bool {
        self.base_phrases_masked
    }

    #[inline]
    pub(in crate::engine) fn base_phrases(&self) -> &[Dictionary] {
        &self.extras[..self.base_end]
    }

    #[inline]
    pub(in crate::engine) fn general(&self) -> &[Dictionary] {
        &self.extras[self.base_end..self.general_end]
    }

    #[inline]
    pub(in crate::engine) fn user_and_domain(&self) -> &[Dictionary] {
        &self.extras[self.general_end..self.user_end]
    }

    #[inline]
    pub(in crate::engine) fn scheme(&self) -> &[Dictionary] {
        &self.extras[self.user_end..]
    }

    #[inline]
    pub(in crate::engine) fn non_scheme(&self) -> &[Dictionary] {
        &self.extras[..self.user_end]
    }

    #[inline]
    pub(in crate::engine) fn all_extras(&self) -> &[Dictionary] {
        &self.extras
    }

    /// 迭代当前未被 O(1) 掩码屏蔽的非方案附加词库。
    pub(in crate::engine) fn active_non_scheme(&self) -> impl Iterator<Item = &Dictionary> {
        let base = if self.base_phrases_masked {
            &[][..]
        } else {
            self.base_phrases()
        };
        let general = if self.general_masked {
            &[][..]
        } else {
            self.general()
        };
        base.iter()
            .chain(general.iter())
            .chain(self.user_and_domain().iter())
    }

    fn rebuild_slots(&mut self, non_scheme: Vec<Dictionary>, mut scheme: Vec<Dictionary>) {
        let mut base = Vec::new();
        let mut general = Vec::new();
        let mut other = Vec::new();
        for dict in non_scheme {
            match dict.tier() {
                DictTier::Base => base.push(dict),
                DictTier::General => general.push(dict),
                _ => other.push(dict),
            }
        }
        for dict in &mut scheme {
            dict.set_tier(DictTier::Scheme);
        }
        let base_end = base.len();
        let general_end = base_end + general.len();
        let user_end = general_end + other.len();
        let mut extras = Vec::with_capacity(user_end + scheme.len());
        extras.extend(base);
        extras.extend(general);
        extras.extend(other);
        extras.extend(scheme);
        self.extras = extras;
        self.base_end = base_end;
        self.general_end = general_end;
        self.user_end = user_end;
    }

    pub(in crate::engine) fn set_all_with_scheme_tail(
        &mut self,
        mut dictionaries: Vec<Dictionary>,
        scheme_count: usize,
    ) {
        let scheme_count = scheme_count.min(dictionaries.len());
        let split_at = dictionaries.len() - scheme_count;
        let scheme = dictionaries.split_off(split_at);
        self.rebuild_slots(dictionaries, scheme);
    }

    pub(in crate::engine) fn set_non_scheme(&mut self, dictionaries: Vec<Dictionary>) {
        let scheme = self.extras.split_off(self.user_end);
        self.rebuild_slots(dictionaries, scheme);
    }

    pub(in crate::engine) fn set_scheme(&mut self, mut dictionaries: Vec<Dictionary>) {
        self.extras.truncate(self.user_end);
        for dict in &mut dictionaries {
            dict.set_tier(DictTier::Scheme);
        }
        self.extras.extend(dictionaries);
    }

    pub(in crate::engine) fn take_scheme(&mut self) -> Vec<Dictionary> {
        self.extras.split_off(self.user_end)
    }

    pub(in crate::engine) fn summary(&self) -> LexiconSlotSummary {
        LexiconSlotSummary {
            base_chars_entries: self.base_chars.len(),
            base_phrases_dicts: self.base_phrases().len(),
            general_dicts: self.general().len(),
            user_and_domain_dicts: self.user_and_domain().len(),
            scheme_dicts: self.scheme().len(),
            general_masked: self.general_masked,
            base_phrases_masked: self.base_phrases_masked,
        }
    }
}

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
        self.lexicon.base_chars()
    }

    /// 同步 `LexiconRegistry` 绑定状态（`WCI.5`）：确保挂载/卸载真实驱动资产引用计数。
    fn sync_slot_registry(&mut self, slot_name: &str, count: usize, tier: u8, enabled: bool) {
        let prefix = format!("{slot_name}:");
        for idx in 0..count {
            let source_id = format!("{prefix}{idx}");
            let asset_sha256 = format!("{slot_name}-slot-{idx}");
            self.lexicon_registry
                .register_asset(super::lexicon_role::LexiconAssetMeta {
                    sha256: asset_sha256.clone(),
                    format_ver: 2,
                    norm_ver: 1,
                    byte_size: 0,
                    rel_path: source_id.clone(),
                    verified: true,
                });
            self.lexicon_registry
                .bind(super::lexicon_role::LexiconBinding {
                    source_id,
                    asset_sha256,
                    role: super::lexicon_role::LexiconRole::Decode,
                    scope: "*".to_owned(),
                    tier,
                    enabled,
                    bias: 0,
                    pending_reclaim: false,
                });
        }
        // 清理该槽位多余的旧索引绑定
        let mut idx = count;
        while self
            .lexicon_registry
            .unbind(&format!("{prefix}{idx}"), false)
            .is_some()
        {
            idx += 1;
        }
    }

    /// 运行期热替换主单字读音底座（`dict-chars.yi` / `dict.yi`），补装或升级免重启（`WAX.6`）。
    pub fn replace_base_dictionary(&mut self, dictionary: Dictionary) {
        self.lexicon.replace_base_chars(dictionary);
        self.sync_slot_registry("base_chars", 1, 6, true);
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
        if self.lexicon.set_general_masked(masked) {
            self.forget_span_cache();
            self.invalidate_choice_snapshot();
        }
    }

    pub fn general_masked(&self) -> bool {
        self.lexicon.general_masked()
    }

    /// O(1) 开关基础词组包槽位（`DictTier::Base`）。
    pub fn set_base_phrases_enabled(&mut self, on: bool) {
        if self.lexicon.set_base_phrases_masked(!on) {
            self.forget_span_cache();
            self.invalidate_choice_snapshot();
        }
    }

    pub fn base_phrases_enabled(&self) -> bool {
        !self.lexicon.base_phrases_masked()
    }

    /// 原子替换个人与分类领域词库槽，物理上不触碰方案词库尾部。
    pub fn replace_user_and_domain_dictionaries(&mut self, dictionaries: Vec<Dictionary>) {
        self.replace_base_extra_dictionaries(dictionaries);
    }

    /// 原子替换方案词库槽，保留通用/个人/分类词库。
    pub fn replace_scheme_dictionaries(&mut self, dictionaries: Vec<Dictionary>) {
        self.replace_scheme_extra_dictionaries(dictionaries);
    }

    /// 零拷贝移出当前方案词库槽（供上层 `Router` 写入 LRU-2 热缓存，`WAX.7` / `WAZ.12`）。
    pub fn take_scheme_dictionaries(&mut self) -> Vec<Dictionary> {
        let taken = self.lexicon.take_scheme();
        if !taken.is_empty() {
            self.sync_slot_registry("scheme", 0, 4, false);
            self.forget_span_cache();
            self.invalidate_choice_snapshot();
        }
        taken
    }

    pub fn lexicon_slot_summary(&self) -> LexiconSlotSummary {
        self.lexicon.summary()
    }

    /// 设置屏蔽词：候选文本里含有其中任何一个就整条丢掉（优惠券 也挡掉 优惠券领取）。
    ///
    /// 自定义短语不受影响——那是用户自己写下的原文，屏蔽词管的是词库带进来的东西。
    pub fn set_blocked_words(&mut self, words: Vec<String>) {
        self.blocked = words.into_iter().filter(|w| !w.is_empty()).collect();
        self.invalidate_choice_snapshot();
    }

    /// 从 `blocked-words.tsv` 读取并合并屏蔽词（文件不存在返回 `Ok(0)`）。
    pub fn load_blocked_words_tsv(&mut self, path: &std::path::Path) -> std::io::Result<usize> {
        let content = match std::fs::read_to_string(path) {
            Ok(s) => s,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
            Err(e) => return Err(e),
        };
        let mut added = 0usize;
        for word in super::wave_bw::parse_blocked_words_tsv(&content) {
            if self.add_blocked_word(&word) {
                added += 1;
            }
        }
        Ok(added)
    }

    /// 原子写出当前屏蔽词到 `blocked-words.tsv`。
    pub fn save_blocked_words_tsv(&self, path: &std::path::Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let body = super::wave_bw::format_blocked_words_tsv(&self.blocked);
        crate::storage::write_atomic_str(path, &body)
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
        let removed = self.blocked.len() != before;
        if removed {
            self.invalidate_choice_snapshot();
        }
        removed
    }

    /// 换掉全部附加词库（导入、移除、开关之后）。格子缓存随之作废。
    pub fn set_extra_dictionaries(&mut self, dictionaries: Vec<Dictionary>) {
        self.set_extra_dictionaries_with_scheme_tail(dictionaries, 0);
    }

    /// 最后 `scheme_count` 项是当前绑定的方案词库，标记为 [`yiime_dictionary::DictTier::Scheme`]，按优先级高于通用附加词库。
    pub fn set_extra_dictionaries_with_scheme_tail(
        &mut self,
        dictionaries: Vec<Dictionary>,
        scheme_count: usize,
    ) {
        self.lexicon
            .set_all_with_scheme_tail(dictionaries, scheme_count);
        let non_scheme_len = self.lexicon.non_scheme().len();
        let scheme_len = self.lexicon.scheme().len();
        self.sync_slot_registry("non_scheme", non_scheme_len, 7, true);
        self.sync_slot_registry("scheme", scheme_len, 4, true);
        self.forget_span_cache();
        self.invalidate_choice_snapshot();
    }

    /// 重读通用附加词库，保留仍在使用的方案词库。
    pub fn replace_base_extra_dictionaries(&mut self, dictionaries: Vec<Dictionary>) {
        self.lexicon.set_non_scheme(dictionaries);
        let non_scheme_len = self.lexicon.non_scheme().len();
        self.sync_slot_registry("non_scheme", non_scheme_len, 7, true);
        self.forget_span_cache();
        self.invalidate_choice_snapshot();
    }

    /// 只替换方案词库尾部，保留后台构建期间可能已经更新的通用词库。
    pub fn replace_scheme_extra_dictionaries(&mut self, dictionaries: Vec<Dictionary>) {
        self.lexicon.set_scheme(dictionaries);
        let scheme_len = self.lexicon.scheme().len();
        self.sync_slot_registry("scheme", scheme_len, 4, true);
        self.forget_span_cache();
        self.invalidate_choice_snapshot();
    }

    pub fn extra_dictionaries(&self) -> &[Dictionary] {
        self.lexicon.all_extras()
    }

    /// 开关基础词库里的词：关掉时主词库只出单字，词与整句里的词全靠附加词库（用户导入、下载的）。
    /// 单字照常出，关掉也打得出字。格子缓存随之作废。
    pub fn set_base_words(&mut self, on: bool) {
        if self.lexicon.base_chars().is_chars_only() != on {
            return;
        }
        self.lexicon.base_chars_mut().set_chars_only(!on);
        self.forget_span_cache();
    }

    /// 查词用的全部词库：主词库、附加词库（按 O(1) 槽位掩码跳过已屏蔽的 `General` / `Base`）、内置符号、通讯录、用户词。
    pub(super) fn all_dictionaries(&self) -> Vec<&Dictionary> {
        let mut all = Vec::with_capacity(self.lexicon.all_extras().len() + 3);
        all.push(self.lexicon.base_chars());
        all.extend(self.lexicon.active_non_scheme());
        all.extend(self.lexicon.scheme().iter());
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waz12_layered_lexicon_slots_masking_and_scheme_swap_stay_isolated() {
        let base_chars = Dictionary::parse("你\tni\t1000\n").unwrap();
        let mut base_phrases = Dictionary::parse("你好\tni hao\t500\n").unwrap();
        base_phrases.set_tier(DictTier::Base);
        let mut general = Dictionary::parse("通用\ttong yong\t400\n").unwrap();
        general.set_tier(DictTier::General);
        let mut personal = Dictionary::parse("个人\tge ren\t300\n").unwrap();
        personal.set_tier(DictTier::Personal);
        let mut scheme = Dictionary::parse("方案\tfang an\t200\n").unwrap();
        scheme.set_tier(DictTier::Scheme);

        let mut eng = Engine::new(base_chars);
        // 故意打乱非方案输入顺序，验证 LayeredLexicon 强类型分桶不变量。
        eng.set_extra_dictionaries_with_scheme_tail(
            vec![personal, general, base_phrases, scheme],
            1,
        );
        let s = eng.lexicon_slot_summary();
        assert_eq!(s.base_phrases_dicts, 1);
        assert_eq!(s.general_dicts, 1);
        assert_eq!(s.user_and_domain_dicts, 1);
        assert_eq!(s.scheme_dicts, 1);
        assert_eq!(eng.all_dictionaries().len(), 5);

        eng.set_general_masked(true);
        assert_eq!(eng.all_dictionaries().len(), 4);
        eng.set_base_phrases_enabled(false);
        assert_eq!(eng.all_dictionaries().len(), 3);

        // 移出方案槽不影响个人/通用/基础词组槽。
        let taken = eng.take_scheme_dictionaries();
        assert_eq!(taken.len(), 1);
        assert_eq!(eng.lexicon_slot_summary().scheme_dicts, 0);
        assert_eq!(eng.lexicon_slot_summary().user_and_domain_dicts, 1);
        assert_eq!(eng.lexicon_slot_summary().general_dicts, 1);
        assert_eq!(eng.lexicon_slot_summary().base_phrases_dicts, 1);

        // 放回双词库方案包，验证整包计数精确。
        let mut s2 = Dictionary::parse("方案二\tfang an er\t150\n").unwrap();
        s2.set_tier(DictTier::Scheme);
        let mut bundle = taken;
        bundle.push(s2);
        eng.replace_scheme_dictionaries(bundle);
        assert_eq!(eng.lexicon_slot_summary().scheme_dicts, 2);
    }
}
