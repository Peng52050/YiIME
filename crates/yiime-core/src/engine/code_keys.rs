//! 形码的按键规则：纯形码与混输分别启用自动上屏和顶字，标点与空码只用于纯形码。
//!
//! 判断在 Core，动作分两种：顶字上屏的是壳里的高亮候选（用户可能挪过高亮），所以只告诉壳该不该顶；
//! 自动上屏发生在刚敲完一键、还没有可挪的高亮时，Core 直接按首选上屏。

use super::Engine;
use super::ding_42_selection::Ding42Selection;
use crate::candidate::{Candidate, CandidateKind};
use crate::code_scheme::{CodeInputMode, CodeScheme, EmptyCodeAction};

impl Engine {
    /// 当前纯形码方案是否显式支持顶功切换。
    pub fn supports_ding_toggle(&self) -> bool {
        !self.phonetic
            && self.code.as_ref().is_some_and(|scheme| {
                scheme.toggle_ding_mode
                    && scheme.supports_hybrid_toggle
                    && scheme.ding_42
                    && scheme.ding_rule.pattern == "AUBB"
                    && !scheme.wubi_phrases
                    && matches!(
                        scheme.input_mode,
                        CodeInputMode::DingSet | CodeInputMode::Fixed3
                    )
                    && scheme.ding_rule.category == crate::DingCategory::Hybrid
                    && scheme.ding_rule.validate().is_ok()
            })
    }

    /// 配对规则是否处于临时切换后的模式（未写入任何配置）。
    pub fn ding_toggle_overridden(&self) -> bool {
        self.code
            .as_ref()
            .is_some_and(|scheme| scheme.ding_previous_mode.is_some())
    }

    /// 会话内切换，不改写方案或用户配置；再次切换时恢复原来的模式与规则。
    pub fn toggle_ding_42_fixed3(&mut self) -> Option<(&'static str, &'static str)> {
        if self.english_mode || !self.composition.is_empty() || !self.supports_ding_toggle() {
            return None;
        }
        let scheme = self.code.as_mut()?;
        if let Some(previous) = scheme.ding_previous_mode.take() {
            scheme.set_input_mode(previous);
        } else {
            scheme.ding_previous_mode = Some(scheme.input_mode);
            scheme.set_input_mode(if scheme.input_mode == CodeInputMode::Fixed3 {
                CodeInputMode::DingSet
            } else {
                CodeInputMode::Fixed3
            });
        }
        if scheme.input_mode == CodeInputMode::Fixed3 {
            Some(("fixed_3", "奕码 · 三定（最长 3 码）"))
        } else {
            Some(("ding_set", "奕码 · 四二顶（四键顶前二）"))
        }
    }

    /// 返回当前生效方案的家族分类（`WBT.1`：严格隔离全拼/双拼/形码/混输/注音）。
    pub fn active_input_family(&self) -> crate::code_scheme::ActiveInputFamily {
        if self.zhuyin {
            crate::code_scheme::ActiveInputFamily::Zhuyin
        } else if let Some(layout) = self.shuangpin.as_deref() {
            crate::code_scheme::ActiveInputFamily::Shuangpin {
                semicolon_final: layout.uses_semicolon(),
            }
        } else if self.code.is_some() && !self.phonetic {
            crate::code_scheme::ActiveInputFamily::CodeOnly
        } else if self.code.is_some() && self.phonetic {
            crate::code_scheme::ActiveInputFamily::MixedPhoneticCode
        } else {
            crate::code_scheme::ActiveInputFamily::FullPinyin
        }
    }

    /// 构造当前生效方案的 30 键位强契约（`WBT.1`）。
    pub fn alphabet_contract(&self) -> crate::code_scheme::AlphabetContract {
        let family = self.active_input_family();
        match family {
            crate::code_scheme::ActiveInputFamily::FullPinyin => {
                crate::code_scheme::AlphabetContract::full_pinyin()
            }
            crate::code_scheme::ActiveInputFamily::Shuangpin { semicolon_final } => {
                crate::code_scheme::AlphabetContract::shuangpin(semicolon_final)
            }
            crate::code_scheme::ActiveInputFamily::CodeOnly
            | crate::code_scheme::ActiveInputFamily::MixedPhoneticCode => {
                if let Some(scheme) = self.code.as_ref() {
                    let extras: Vec<char> =
                        [';', '\'', ',', '.', '/', '-', '=', '\\', '`', '[', ']']
                            .into_iter()
                            .filter(|&c| scheme.table.has_extra_key(c))
                            .collect();
                    crate::code_scheme::AlphabetContract::from_ding_rule(
                        &scheme.ding_rule,
                        family,
                        "",
                        &extras,
                    )
                } else {
                    crate::code_scheme::AlphabetContract::full_pinyin()
                }
            }
            crate::code_scheme::ActiveInputFamily::Zhuyin => {
                crate::code_scheme::AlphabetContract::from_rime_triple(family, "-;,. /", "", "")
            }
        }
    }

    /// 统一二维状态机分类入口（`WBT.2`：供 Windows / macOS / Linux 三端共用）。
    pub fn classify_key(
        &self,
        keymap: &super::CompiledKeymap,
        c: char,
        can_page_dir: bool,
        mixed_code_continues: bool,
        converts_fullwidth: bool,
        has_rime_punct: bool,
    ) -> super::KeyIntent {
        let phase = if self.composition.is_empty() {
            super::KeyPhase::Idle
        } else if self.in_custom_reverse()
            || self.in_symbol_guide()
            || self.in_semicolon_phrase()
            || self.aux_code.is_some()
            || self.expression_mode()
            || self.question_mode()
        {
            super::KeyPhase::SubMode
        } else if self.raw_mode() {
            super::KeyPhase::ExplicitRaw
        } else {
            super::KeyPhase::Composing
        };
        let explicit_ascii_token = super::is_explicit_ascii_token_for(
            self.composition.text(),
            self.composition.has_shifted(),
            c,
        );
        keymap.classify_key(
            phase,
            c,
            super::KeyClassifyContext {
                can_page_dir,
                pending_shuangpin_initial: self.takes_semicolon(),
                mixed_code_continues,
                explicit_ascii_token,
                converts_fullwidth,
                has_rime_punct,
                offers_custom_spelling: self.offers_custom_spelling(),
            },
        )
    }

    /// 当前形码方案是否把非字母符号键 `c`（最多 4 个扩展键，总计 <= 30 键）当作编码/顶屏键使用。
    /// 在反查、符号引导、辅码、算式、问字、直输等瞬态子模式下自动让渡（对齐 `WAX.3` / `WBT.1`）。
    pub fn code_accepts_extra_key(&self, c: char) -> bool {
        !self.english_mode
            && !self.phonetic
            && self.aux_code.is_none()
            && !self.expression_mode()
            && !self.question_mode()
            && !self.raw_mode()
            && !self.in_custom_reverse()
            && !self.in_symbol_guide()
            && self.wubi_temp_pinyin(self.composition.text()).is_none()
            && self.code.as_ref().is_some_and(|scheme| {
                let explicitly_in_ding = scheme.ding_rule.major_keys.contains(c)
                    || scheme.ding_rule.minor_keys.contains(c);
                let easy_semicolon_blocked =
                    c == ';' && !explicitly_in_ding && scheme.blocks_unlisted_semicolon;
                !easy_semicolon_blocked && scheme.uses_extra_code_key(c)
            })
    }

    /// 标准逸码不占用无映射键，且可禁止空缓冲的小码起头。
    pub fn standard_yima_passes_key(&self, c: char) -> bool {
        let Some(scheme) = self.code.as_ref().filter(|scheme| scheme.standard_yima()) else {
            return false;
        };
        if self.phonetic
            || self.english_mode
            || self.aux_code.is_some()
            || self.raw_mode()
            || self.expression_mode()
            || self.question_mode()
            || self.in_custom_reverse()
            || self.in_symbol_guide()
            || self.wubi_temp_pinyin(self.composition.text()).is_some()
            || (self.composition.is_empty() && self.is_idle_single_reverse_key(c))
        {
            return false;
        }
        let c = c.to_ascii_lowercase();
        let rule = &scheme.ding_rule;
        let minor = rule.minor_keys.contains(c);
        // 不接管标点等其他命令键；码表或顶功集合已声明的扩展键属于形码路径。
        (c.is_ascii_lowercase() || scheme.uses_extra_code_key(c))
            && ((!rule.major_keys.contains(c) && !minor)
                || (minor && rule.forbid_minor_start && self.composition.is_empty()))
    }

    /// 标准逸码顶出只允许提交当前完整高亮词，不能取尚未打完的前缀候选。
    pub fn code_accepts_highlighted_top(&self, candidate: &Candidate) -> bool {
        !self.requires_exact_ding_top()
            || (candidate.kind == CandidateKind::Code
                && candidate
                    .aux_code
                    .as_deref()
                    .is_none_or(|code| code == self.composition.scope())
                && self
                    .code_hits(self.composition.scope(), super::MAX_CANDIDATES)
                    .iter()
                    .any(|hit| hit.exact && self.traditional.convert(hit.text) == candidate.text))
    }

    pub fn requires_exact_ding_top(&self) -> bool {
        !self.phonetic
            && self.code_input().is_some_and(|scheme| {
                scheme.standard_yima()
                    || (scheme.supports_hybrid_toggle
                        && scheme.ding_42
                        && scheme.input_mode == CodeInputMode::Fixed3)
            })
    }

    /// 第三个字母进缓冲前，记录壳确认是手动导航的二码选择。
    /// 用户导航到的前缀或其他来源不会降级为默认自动选字。
    pub fn protect_ding_42_selection(
        &mut self,
        third: char,
        navigated: bool,
        selected: Option<&Candidate>,
    ) {
        let Some(scheme) = self.code_input() else {
            return;
        };
        let scope = self.composition.scope();
        if self.phonetic
            || !scheme.ding_42_active()
            || scope.len() != 2
            || !scope.chars().all(|ch| scheme.uses_code_key(ch))
            || !scheme.uses_code_key(third)
        {
            return;
        }
        self.ding_42_selection = navigated.then(|| {
            let word = selected.and_then(|candidate| {
                if candidate.kind != CandidateKind::Code
                    || candidate
                        .aux_code
                        .as_deref()
                        .is_some_and(|code| code != scope)
                {
                    return None;
                }
                let hits = self.code_hits(scope, super::MAX_CANDIDATES);
                let mut matching = hits.iter().filter(|hit| {
                    hit.exact && self.traditional.convert(hit.text) == candidate.text
                });
                let exact = matching.next()?;
                // 简繁转换可能把两条不同词变成同一个显示文本，不能因此选错。
                matching.next().is_none().then(|| exact.text.to_owned())
            });
            Ding42Selection {
                scheme: scheme.key.clone(),
                after_third: format!("{scope}{third}"),
                word,
            }
        });
    }

    /// 基础 42 顶：第四个连续字母抵达时，提交前二并保留后二。
    /// 用户明确导航至二码项时优先复核其身份，否则只接受精确唯一项。
    /// 返回 Some 时已消费新键，壳不得再次 push。
    pub fn commit_ding_42(&mut self, c: char) -> Option<String> {
        self.commit_protected_ding_42(c, false)
    }

    pub fn commit_protected_ding_42(
        &mut self,
        c: char,
        navigated_after_third: bool,
    ) -> Option<String> {
        let scheme = self.code_input()?;
        let scope = self.composition.scope();
        let explicitly_in_ding =
            scheme.ding_rule.major_keys.contains(c) || scheme.ding_rule.minor_keys.contains(c);
        let easy_semicolon_blocked =
            c == ';' && !explicitly_in_ding && scheme.blocks_unlisted_semicolon;
        if self.phonetic
            || self.in_custom_reverse()
            || self.in_symbol_guide()
            || self.wubi_temp_pinyin(scope).is_some()
            || !scheme.ding_42_active()
            || !scheme.top
            || scope.len() != 3
            || !scope.chars().all(|ch| scheme.uses_code_key(ch))
            || !scheme.uses_code_key(c)
            || easy_semicolon_blocked
        {
            return None;
        }
        let prefix = &scope[..2];
        if navigated_after_third {
            return None;
        }
        let hits = self.code_hits(prefix, super::MAX_CANDIDATES);
        let text = if let Some(saved) = &self.ding_42_selection {
            if saved.scheme != scheme.key || saved.after_third != scope {
                return None;
            }
            let word = saved.word.as_deref()?;
            hits.iter().find(|hit| hit.exact && hit.text == word)?.text
        } else {
            if self.has_shortcode(prefix) || self.has_custom_phrase_code(prefix) {
                return None;
            }
            let mut exact = hits.iter().filter(|hit| hit.exact);
            let first = exact.next()?;
            if exact.next().is_some() {
                return None;
            }
            first.text
        };
        let candidate = Candidate {
            text: self.traditional.convert_remember(text),
            kind: CandidateKind::Code,
            syllables: Vec::new(),
            reading: None,
            translation: None,
            aux_code: scheme.show_code.then(|| prefix.to_owned()),
        };
        let third = scope.as_bytes()[2] as char;
        self.ding_42_selection = None;
        self.composition.backspace();
        let committed = self.commit(&candidate);
        self.push(third);
        self.push(c);
        Some(committed)
    }

    fn commit_top_candidate(&mut self, candidate: &Candidate) -> String {
        self.ding_42_selection = None;
        self.invalidate_choice_snapshot();
        let text = self.commit_with(
            candidate,
            super::input_log::InputSource::from(candidate.kind),
            None,
        );
        self.take_held() + &text
    }

    /// 无格式顶功（二三四混顶 / 小锋顶）：在允许同前缀多码长共存下，按 DP 最优切分结合前瞻窗口
    /// 或无后续合法切分路径，自动把已定界的最左段顶上屏并保留余串继续组句（回溯顶屏）。
    /// 返回 `Some` 时仅消费已定界前缀，`c` 仍需调用方照常 `push(c)`。
    pub fn try_no_pattern_top(&mut self, c: char) -> Option<String> {
        if self.phonetic
            || self.english_mode
            || self.aux_code.is_some()
            || self.making_word
            || self.raw_mode()
            || self.expression_mode()
            || self.question_mode()
            || self.in_custom_reverse()
            || self.in_symbol_guide()
        {
            return None;
        }
        let scheme = self.code.as_ref()?.clone();
        if !scheme.no_pattern_active() || !scheme.table.accepts_key(c) {
            return None;
        }
        let scope = self.composition.scope().to_owned();
        if scope.is_empty() {
            return None;
        }
        let next_keys = format!("{scope}{c}");
        let next_paths = self.no_pattern_dp(&next_keys, &scheme);
        if next_paths.is_empty() {
            let cur_paths = self.no_pattern_dp(&scope, &scheme);
            let best = cur_paths.first()?;
            let word: String = best.segments.iter().map(|s| s.text.as_str()).collect();
            if word.is_empty() {
                return None;
            }
            let codes: String = best
                .segments
                .iter()
                .map(|s| s.code.as_str())
                .collect::<Vec<_>>()
                .join("'");
            let candidate = Candidate {
                text: self.traditional.convert_remember(&word),
                kind: CandidateKind::Code,
                syllables: Vec::new(),
                reading: None,
                translation: None,
                aux_code: scheme.show_code.then_some(codes),
            };
            let committed = self.commit_top_candidate(&candidate);
            return Some(committed);
        }
        let best = &next_paths[0];
        if best.segments.len() < 2 {
            return None;
        }
        let seg0 = &best.segments[0];
        if !seg0.exact || seg0.end == 0 || seg0.end > scope.len() {
            return None;
        }
        let window_limit = scheme.effective_code_length().saturating_mul(2).max(6);
        let unambiguous_head = next_paths
            .iter()
            .all(|p| p.segments.first().is_some_and(|s| s.end == seg0.end))
            && next_keys
                .get(..seg0.end + 1)
                .is_some_and(|ext| self.code_hits(ext, 1).is_empty());
        if next_keys.len() < window_limit && !unambiguous_head {
            return None;
        }
        let candidate = Candidate {
            text: self.traditional.convert_remember(&seg0.text),
            kind: CandidateKind::Code,
            syllables: Vec::new(),
            reading: None,
            translation: None,
            aux_code: Some(seg0.code.clone()),
        };
        let committed = self.commit_top_candidate(&candidate);
        Some(committed)
    }

    /// 敲 `c` 之前要不要先顶字：方案开着顶字、编码已满码长且有候选、`c` 是合法编码键。
    /// 是的话壳先把高亮候选上屏，再把 `c` 收进缓冲区，它就是下一段编码的第一个键。
    pub fn code_tops(&self, c: char) -> bool {
        let Some(scheme) = self.code_input() else {
            return false;
        };
        if !scheme.uses_code_key(c) {
            return false;
        }
        let scope = self.composition.scope();
        if !self.phonetic && scheme.no_pattern_active() {
            return false;
        }
        if !self.phonetic && scheme.standard_yima() {
            let c = c.to_ascii_lowercase();
            return scheme.top
                && scheme.standard_yima_end(scope)
                && scheme.ding_rule.allows(0, c)
                && !scheme.ding_rule.allows(scope.len(), c)
                && self.code_hits(scope, 1).iter().any(|hit| hit.exact);
        }
        if !self.phonetic
            && scheme.supports_hybrid_toggle
            && scheme.ding_42
            && scheme.input_mode == CodeInputMode::Fixed3
        {
            return scope.len() == 3 && self.code_hits(scope, 1).iter().any(|hit| hit.exact);
        }
        if !self.phonetic && scheme.ding_42_active() {
            return false; // 已由 commit_ding_42 按前二分段，禁止用传统顶字逻辑提交整段。
        }
        if self.code_hits(scope, 1).is_empty() {
            return false;
        }
        if self.phonetic {
            if self.shuangpin.is_some() || self.is_valid_pinyin_prefix(scope) {
                return false;
            }
            return scheme.mixed_top && scope.len() >= scheme.effective_code_length();
        }
        let by_mode = match scheme.input_mode {
            CodeInputMode::Fixed3 | CodeInputMode::Fixed4 | CodeInputMode::Fixed5 => {
                scope.len() >= scheme.effective_code_length()
            }
            CodeInputMode::DingSet => {
                if scheme.ding_rule.category == crate::DingCategory::PrefixCode {
                    self.code_hits(&format!("{scope}{c}"), 1).is_empty()
                } else {
                    !scheme.ding_rule.allows(scope.chars().count(), c)
                }
            }
            CodeInputMode::DingSparse => self.code_hits(&format!("{scope}{c}"), 1).is_empty(),
            CodeInputMode::DingNoPattern => false,
            CodeInputMode::Auto => scheme.top && scope.len() >= scheme.code_length,
        };
        if by_mode {
            return true;
        }
        let transient_fixed3 =
            scheme.input_mode == CodeInputMode::Fixed3 && scheme.ding_previous_mode.is_some();
        if scheme.ding_rule.no_conflict_top && !transient_fixed3 {
            let hits = self.code_hits(scope, 2);
            if matches!(hits.as_slice(), [only] if only.exact)
                && self.code_hits(&format!("{scope}{c}"), 1).is_empty()
            {
                return true;
            }
        }
        scheme.empty_action == EmptyCodeAction::CommitPrev
            && self.code_hits(&format!("{scope}{c}"), 1).is_empty()
    }

    /// 方案开着自动上屏、编码刚好满码长且这个全码只有一个词时把它上屏，返回上屏的文本（与 [`Self::commit`] 一样）。
    /// 壳在每次把字母收进缓冲区之后调。同码的自定义短语排在它前面时不自动上屏，留给用户选。
    pub fn commit_unique_code(&mut self) -> Option<String> {
        let scheme = self.code.as_ref()?;
        if !self.phonetic && scheme.ding_42_active() {
            return None;
        }
        let scope = self.composition.scope();
        if !self.phonetic && scheme.no_pattern_active() {
            let paths = self.no_pattern_dp(scope, scheme);
            if paths.iter().any(|p| p.segments.len() >= 2) {
                return None;
            }
        }
        let enabled = if self.phonetic {
            if self.shuangpin.is_some() || self.is_valid_pinyin_prefix(scope) {
                return None;
            }
            scheme.mixed_auto_commit
        } else {
            if scheme.supports_hybrid_toggle && scheme.ding_42 {
                scheme.auto_commit && scheme.input_mode == CodeInputMode::Fixed3
            } else {
                scheme.auto_commit
                    || matches!(
                        scheme.input_mode,
                        CodeInputMode::Fixed3 | CodeInputMode::Fixed4 | CodeInputMode::Fixed5
                    )
            }
        };
        let target_len = if !self.phonetic
            && scheme.input_mode.fixed_len().is_none()
            && scheme.ding_rule.unique_auto_commit_len > 0
        {
            scheme.ding_rule.unique_auto_commit_len
        } else {
            scheme.effective_code_length()
        };
        let standard = !self.phonetic && scheme.standard_yima();
        if !enabled
            || (standard && !scheme.standard_yima_end(scope))
            || (!standard && scope.len() != target_len)
        {
            return None;
        }
        self.code_input()?;
        let show_code = self.making_word || scheme.show_code;
        let has_override = self.has_custom_phrase_code(scope) || self.has_shortcode(scope);
        let hits = self.code_hits(scope, 2);
        let exact_unique = matches!(hits.as_slice(), [only] if only.exact);
        let decision = crate::resolve_commitment(crate::CommitmentInput {
            scope_len: scope.len(),
            target_len: if standard { scope.len() } else { target_len },
            hit_count: hits.len(),
            exact_unique,
            has_higher_priority_override: has_override,
            next_has_hits: true,
            auto_commit: enabled,
            empty_action: scheme.empty_action,
        });
        if decision != crate::CommitmentDecision::CommitUnique {
            return None;
        }
        // 复用已查到的唯一精确命中，避免满码自动上屏重跑完整 query()（含时间戳与快捷表）。
        let unique = match hits.as_slice() {
            [only] if only.exact => Some((
                self.traditional.convert(only.text),
                show_code.then(|| only.pinyin.to_owned()),
            )),
            _ => None,
        };
        let may_expand = standard
            && (crate::shortcut::needs_clock(scope, '\0')
                || self.emoji.is_some()
                || self.kaomoji.is_some()
                || unique
                    .as_ref()
                    .is_some_and(|(t, _)| crate::shortcut::has_keyword_shortcut(t)));
        let first = match (!may_expand, unique) {
            (true, Some((text, aux_code))) => Candidate {
                text,
                kind: CandidateKind::Code,
                syllables: Vec::new(),
                reading: None,
                translation: None,
                aux_code,
            },
            _ => {
                let items = self.query().ok()?.candidates.items;
                if standard && items.len() != 1 {
                    return None;
                }
                items
                    .into_iter()
                    .next()
                    .filter(|c| c.kind == CandidateKind::Code)?
            }
        };
        Some(self.commit(&first))
    }

    /// 满码空码（敲错全码、码表无候选）后再敲字母：纯形码且开启 `clear_on_empty` 时先清空错码再收进这个字母重起，
    /// 不必连按退格（#1001）。混输与 `z` 临时拼音不触发。
    pub fn code_clears_empty(&self, c: char) -> bool {
        let Some(scheme) = self.code_input() else {
            return false;
        };
        if self.phonetic
            || self.in_custom_reverse()
            || self.in_symbol_guide()
            || self.wubi_temp_pinyin(self.composition.scope()).is_some()
            || !scheme.table.accepts_key(c)
        {
            return false;
        }
        let scope = self.composition.scope();
        if scheme.empty_action == EmptyCodeAction::Clear {
            return !scope.is_empty() && self.code_hits(scope, 1).is_empty();
        }
        scheme.clear_on_empty
            && scope.len() >= scheme.effective_code_length()
            && self.code_hits(scope, 1).is_empty()
    }

    /// 纯形码且 `empty_action = Block` 时，若敲下 `c` 会导致当前缓冲无候选，拦截该按键。
    pub fn code_blocks_empty(&self, c: char) -> bool {
        let Some(scheme) = self.code.as_ref() else {
            return false;
        };
        if self.phonetic
            || self.english_mode
            || self.aux_code.is_some()
            || self.expression_mode()
            || self.question_mode()
            || self.raw_mode()
            || self.in_custom_reverse()
            || self.in_symbol_guide()
            || scheme.empty_action != EmptyCodeAction::Block
            || !scheme.table.accepts_key(c)
        {
            return false;
        }
        let next = format!("{}{c}", self.composition.scope());
        self.wubi_temp_pinyin(&next).is_none() && self.code_hits(&next, 1).is_empty()
    }

    /// 纯形码下以 `[reverse_lookup] pinyin_prefix`（缺省 `z`）引出的临时拼音反查：
    /// 对 `wubi_phrases` 方案或码表中不以该前缀起码的任意形码方案均生效（`zhao` → 查拼音 `hao` 并回显编码，#355）。
    pub(in crate::engine) fn wubi_temp_pinyin<'a>(&self, keys: &'a str) -> Option<&'a str> {
        if !self.reverse_cfg.enabled
            || self.phonetic
            || self.english_mode
            || self.aux_code.is_some()
        {
            return None;
        }
        let scheme = self.code.as_ref()?;
        let pfx = self.reverse_cfg.pinyin_prefix.as_str();
        if pfx.is_empty() {
            return None;
        }
        let body = keys.strip_prefix(pfx)?;
        let allowed_prefix = scheme.wubi_phrases
            || ((pfx != "z" || !self.reverse_tables.is_empty())
                && scheme.table.lookup(pfx, 1).is_empty());
        (allowed_prefix
            && !body.is_empty()
            && body.bytes().all(|b| b.is_ascii_lowercase() || b == b'\''))
        .then_some(body)
    }

    /// 只用形码、缓冲区里是一段编码。壳据此按五笔的习惯处理两件事：
    /// 会转全角的标点总是先把高亮候选上屏再补标点（不看 `[general] punct_commits`），
    /// 编码查不到词（空码）时空格与标点把编码清掉，不把字母原样打进正文。
    pub fn composing_code(&self) -> bool {
        !self.phonetic && self.code_input().is_some()
    }

    /// 这些规则生效的前提：不在英文 / 辅码态、非 `z` 临时拼音、
    /// 光标在末尾、缓冲区全是字母（问字的 `?`、直输段的 `-` 都不算编码）。
    fn code_input(&self) -> Option<&CodeScheme> {
        let scheme = self.code.as_ref()?;
        let text = self.composition.text();
        let plain = !self.english_mode
            && self.compose_sub_mode() == super::ComposeSubMode::Normal
            && self.composition.cursor() == text.len()
            && !text.is_empty()
            && text.chars().all(|c| scheme.table.accepts_key(c));
        plain.then_some(scheme)
    }
}

#[cfg(test)]
mod no_pattern_tests {
    use super::*;
    use crate::code_scheme::DingCategory;
    use yiime_dictionary::CodeTable;

    fn no_pattern_engine(tsv: &str) -> Engine {
        let table = CodeTable::parse(tsv).unwrap();
        let mut scheme = CodeScheme::new("xiaofeng_test", table);
        scheme.input_mode = CodeInputMode::DingNoPattern;
        scheme.ding_rule.category = DingCategory::NoPattern;
        scheme.ding_rule.major_keys = "abcdefghijklmnopqrstuvwxyz".into();
        scheme.ding_rule.minor_keys.clear();
        scheme.top = true;
        let dict = yiime_dictionary::Dictionary::parse("你\tni\t1000\n").unwrap();
        let mut engine = Engine::new(dict);
        engine.set_code_scheme(Some(scheme));
        engine.set_phonetic(false);
        engine
    }

    #[test]
    fn no_pattern_settled_prefix_tops_without_ab_split() {
        // 全字母可用、无 A/B 分区：`abc` 后敲 `d`，若 `abcd` 无任何前缀则立刻顶出 `他`
        let mut eng = no_pattern_engine("他\tabc\t500\n的\tdefg\t500\n");
        for ch in ['a', 'b', 'c'] {
            assert!(eng.try_no_pattern_top(ch).is_none());
            eng.push(ch);
        }
        assert_eq!(eng.try_no_pattern_top('d').as_deref(), Some("他"));
        eng.push('d');
        assert_eq!(eng.composition().scope(), "d");
    }

    #[test]
    fn no_pattern_backtrack_window_disambiguates_3_plus_4_and_tops_first_segment() {
        // 核心场景：`abc+defg` (3+4) 与 `abcd+efg` (4+3) 共存时，先保留在 7 键窗口内整句 DP 择优，第 8 键到达时顶出首段
        let mut eng = no_pattern_engine(
            "中\tabc\t5000\n国\tdefg\t5000\n甲\tabcd\t10\n乙\tefg\t10\n人\th\t5000\n",
        );
        for ch in ['a', 'b', 'c', 'd', 'e', 'f', 'g'] {
            assert_eq!(
                eng.try_no_pattern_top(ch),
                None,
                "key {ch} should stay in 7-key DP window"
            );
            eng.push(ch);
        }
        let q = eng.query().unwrap();
        assert_eq!(q.candidates.items[0].text, "中国");
        assert_eq!(q.typed_display.as_deref(), Some("abc'defg"));

        // 第 8 键到达（窗口达 8 码）：自动顶出首段 `中`，缓冲精确保留 `defg` + `h`
        assert_eq!(eng.try_no_pattern_top('h').as_deref(), Some("中"));
        eng.push('h');
        assert_eq!(eng.composition().scope(), "defgh");
        let q2 = eng.query().unwrap();
        assert_eq!(q2.candidates.items[0].text, "国人");
    }

    #[test]
    fn was1_mixed_mode_pinyin_guard_protects_jianma_while_non_pinyin_tops() {
        let table = CodeTable::parse("简码\tjian\t500\n键\tjianm\t500\n甲\txwxw\t500\n").unwrap();
        let mut scheme = CodeScheme::new("mixed_guard_test", table);
        scheme.code_length = 4;
        scheme.mixed_top = true;
        scheme.mixed_auto_commit = true;
        let dict = yiime_dictionary::Dictionary::parse("简码\tjian ma\t1000\n").unwrap();
        let mut eng = Engine::new(dict);
        eng.set_code_scheme(Some(scheme));
        eng.set_phonetic(true);
        assert_eq!(eng.scheme_profile(), super::super::SchemeProfile::Mixed);

        // 合法拼音前缀 jianma 即使命中形码表且开启 mixed_top/mixed_auto_commit，也绝不截断/抢上屏
        for ch in "jianma".chars() {
            assert!(
                !eng.code_tops(ch),
                "valid pinyin prefix must not top on {ch}"
            );
            eng.push(ch);
            assert!(eng.commit_unique_code().is_none());
        }
        assert_eq!(eng.composition().scope(), "jianma");

        // 非合法拼音前缀 xwxw 仍正常允许混输形码顶屏
        eng.clear();
        for ch in "xwxw".chars() {
            eng.push(ch);
        }
        assert!(eng.code_tops('a'));
    }

    #[test]
    fn wbu4_no_pattern_dp_memoizes_three_calls_to_one_and_invalidates_on_cache_clear() {
        let mut eng = no_pattern_engine("中\tabc\t5000\n国\tdefg\t5000\n人\th\t5000\n");
        eng.no_pattern_dp_calls.set(0);
        for ch in ['a', 'b', 'c'] {
            eng.push(ch);
        }
        // 模拟同一键周期内 try_no_pattern_top / commit_unique_code / query_code_counted 连续调用 3 次
        let scheme = eng.code.as_ref().unwrap().clone();
        let _ = eng.no_pattern_dp("abc", &scheme);
        let _ = eng.no_pattern_dp("abc", &scheme);
        let _ = eng.no_pattern_dp("abc", &scheme);
        assert_eq!(
            eng.no_pattern_dp_calls.get(),
            1,
            "same (keys, epoch) must compute no_pattern_dp exactly once"
        );

        // 触发词库/学习失效后必须重算，不读脏结果
        eng.forget_span_cache();
        let _ = eng.no_pattern_dp("abc", &scheme);
        assert_eq!(eng.no_pattern_dp_calls.get(), 2);

        // 抢占取消令牌偏离后立即短路返回空，且不污染正常结果缓存
        let token = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(2));
        eng.set_cancel_token(Some(token), 1);
        eng.forget_span_cache();
        assert!(eng.no_pattern_dp("abc", &scheme).is_empty());
        eng.set_cancel_token(None, 0);
        assert!(!eng.no_pattern_dp("abc", &scheme).is_empty());
    }

    #[test]
    fn wbu7_fast5_transition_keys_and_sentence_stability() {
        const DICT_TSV: &str = "\
一下\tyi xia\t5000\n\
易\tyi\t1000\n\
下\txia\t3000\n\
见面\tjian mian\t5000\n\
要\tyao\t5000\n\
尽早\tjin zao\t5000\n\
明天\tming tian\t5000\n";
        // Fast-5 全拼音输入下，过渡键（yix/jinz/jianm）不得触发同步纠错覆盖原键串，最终词准确命中首选。
        for (input, expected) in [
            ("yixia", "一下"),
            ("jianm", "见面"),
            ("yao", "要"),
            ("jinzao", "尽早"),
            ("xia", "下"),
        ] {
            let dict = yiime_dictionary::Dictionary::parse(DICT_TSV).unwrap();
            let mut eng = Engine::new(dict);
            for ch in input.chars() {
                eng.push(ch);
                let q = eng.query().unwrap();
                if matches!(eng.composition().scope(), "yix" | "jinz" | "jianm") {
                    assert!(
                        q.correction.is_none(),
                        "transition key {} must not trigger synchronous L0 correction",
                        eng.composition().scope()
                    );
                }
            }
            let final_q = eng.query().unwrap();
            assert_eq!(
                final_q.candidates.items.first().map(|c| c.text.as_str()),
                Some(expected),
                "unexpected top candidate for {input}"
            );
        }

        // 3 音节换位拼错（mingtain -> mingtian）仍正常纠正。
        let dict = yiime_dictionary::Dictionary::parse(DICT_TSV).unwrap();
        let mut eng = Engine::new(dict);
        for ch in "mingtain".chars() {
            eng.push(ch);
        }
        let q = eng.query().unwrap();
        assert_eq!(
            q.candidates.items.first().map(|c| c.text.as_str()),
            Some("明天"),
            "3-syllable transposition mingtain must still recover 明天"
        );
    }

    #[test]
    fn was1_phonetic_only_switching_ding_rules_never_drops_jianma() {
        let dict = yiime_dictionary::Dictionary::parse("简码\tjian ma\t1000\n").unwrap();
        let mut eng = Engine::new(dict);
        eng.set_phonetic(true);
        eng.set_code_advanced_rules(
            CodeInputMode::Fixed3,
            crate::DingRule::default(),
            EmptyCodeAction::Keep,
        );
        for ch in "jianma".chars() {
            assert!(!eng.code_tops(ch));
            eng.push(ch);
            assert!(eng.commit_unique_code().is_none());
        }
        assert_eq!(eng.composition().scope(), "jianma");
    }

    #[test]
    fn was1_empty_composition_aux_guard_and_scheme_switch_reset() {
        let dict = yiime_dictionary::Dictionary::parse("啊\ta\t500\n").unwrap();
        let mut eng = Engine::new(dict);
        eng.set_aux_alphabet("aeiuvo");
        eng.aux_code = Some(String::new());
        // 空缓冲区残留辅码态时输入元音 'a'，必须立即清理并返回 false（绝不吞键）
        assert!(!eng.push_aux_code('a'));
        assert!(!eng.in_aux());

        // 切方案时同样强制清理残留辅码态
        eng.push('j');
        eng.aux_code = Some("e".to_owned());
        eng.set_code_scheme(None);
        assert!(!eng.in_aux());
    }

    #[test]
    fn wax3_reverse_lookup_suspends_30_key_extra_keys_and_standard_yima_passthrough() {
        let table = CodeTable::parse("甲\ta\t500\n乙\t;\t500\n丙\t'\t500\n").unwrap();
        let mut scheme = CodeScheme::new("yima_30_test", table);
        scheme.ding_rule.major_keys = "abcdefghijklmnopqrstuvwxyz;,".into();
        let dict = yiime_dictionary::Dictionary::parse("西安\txi an\t1000\n").unwrap();
        let mut eng = Engine::new(dict);
        eng.set_code_scheme(Some(scheme));
        eng.set_phonetic(false);

        // 正常纯形码态接受 30 键扩展符号 ';'
        assert!(eng.code_accepts_extra_key(';'));

        // 进入 `y 独立拼音反查后，必须立即让渡扩展键与小码透传，避免吞掉 ' 隔音与 - = 翻页
        eng.push('`');
        eng.push('y');
        eng.push('x');
        assert!(!eng.code_accepts_extra_key(';'));
        assert!(!eng.code_accepts_extra_key('\''));
        assert!(!eng.standard_yima_passes_key('i'));
    }

    #[test]
    fn wax6_five_slot_lexicon_masks_general_without_dropping_personal_and_hot_swaps_base() {
        let base = yiime_dictionary::Dictionary::parse("你\tni\t1000\n").unwrap();
        let mut personal = yiime_dictionary::Dictionary::parse("专词\tzhuan ci\t500\n").unwrap();
        personal.set_tier(yiime_dictionary::DictTier::Personal);
        let mut general = yiime_dictionary::Dictionary::parse("泛词\tfan ci\t500\n").unwrap();
        general.set_tier(yiime_dictionary::DictTier::General);
        let scheme_dict = yiime_dictionary::Dictionary::parse("方词\tfang ci\t500\n").unwrap();

        let mut eng = Engine::new(base);
        eng.set_extra_dictionaries_with_scheme_tail(vec![personal, general, scheme_dict], 1);
        eng.set_general_masked(true);
        let summary = eng.lexicon_slot_summary();
        assert!(summary.general_masked);
        assert_eq!(summary.user_and_domain_dicts, 1);
        assert_eq!(summary.scheme_dicts, 1);
        assert_eq!(summary.general_dicts, 1);

        // 0ms 热切回非独立方案：无需重新 set_extra_dictionaries
        eng.set_general_masked(false);
        assert!(!eng.lexicon_slot_summary().general_masked);

        // 运行期热替换主单字底座
        let new_base =
            yiime_dictionary::Dictionary::parse("好\thao\t1000\n我\two\t1000\n").unwrap();
        eng.replace_base_dictionary(new_base);
        assert_eq!(eng.lexicon_slot_summary().base_chars_entries, 2);
    }
}
