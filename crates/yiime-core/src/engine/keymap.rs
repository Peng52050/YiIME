//! 表驱动 6 级键位所有权编译器（`CompiledKeymap`，对齐 `WAX.1`）：
//! 严格按 `L0（全局逃生） > L1（子模式独占） > L2（方案核心编码键） > L3（引导分隔） > L4（翻页选重） > L5（标点透传）`
//! 编译生成 `[KeyAction; 128]` ASCII 查找表与空缓冲 `u128` 吃键位图（供 TSF 共享内存直读），
//! 从类型与数据结构上保证任何翻页、二三选、以词定字绝不抢占方案核心编码键。

/// 键位所有权层级（数值越小优先级越高）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum KeyLayer {
    Escape = 0,
    SubMode = 1,
    CodeInput = 2,
    Guide = 3,
    Navigation = 4,
    Punctuation = 5,
}

/// 二维状态机输入阶段（`WBT.2`：`KeyPhase × ASCII 128 → KeyIntent`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyPhase {
    Idle,
    Composing,
    SubMode,
    ExplicitRaw,
}

/// 标点顶字策略（`WBT.3`：`SmartCommit` 为新默认，显式英文令牌自动豁免）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PunctCommitPolicy {
    #[default]
    SmartCommit,
    AlwaysCommit,
    RawFallback,
}

impl PunctCommitPolicy {
    pub fn from_config_str(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "always" | "always_commit" => Self::AlwaysCommit,
            "raw" | "raw_fallback" | "off" => Self::RawFallback,
            _ => Self::SmartCommit,
        }
    }

    pub const fn as_u8(self) -> u8 {
        match self {
            Self::SmartCommit => 0,
            Self::AlwaysCommit => 1,
            Self::RawFallback => 2,
        }
    }

    pub const fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::AlwaysCommit,
            2 => Self::RawFallback,
            _ => Self::SmartCommit,
        }
    }
}

/// 仲裁后的统一按键意图（供 Windows / macOS / Linux 三端共用，消除分叉）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyIntent {
    EncodeChar(char),
    Separator,
    SubModeEnter(KeyAction),
    Navigate(KeyAction),
    CommitAndPunct { convert_fullwidth: bool },
    AppendRawAscii(char),
    Passthrough,
}

/// 调用 `classify_key` 时的轻量动态上下文。
#[derive(Debug, Clone, Copy, Default)]
pub struct KeyClassifyContext {
    pub can_page_dir: bool,
    pub pending_shuangpin_initial: bool,
    pub mixed_code_continues: bool,
    pub explicit_ascii_token: bool,
    pub converts_fullwidth: bool,
    pub has_rime_punct: bool,
    pub offers_custom_spelling: bool,
}

/// 轻量显式英文/路径/URL 令牌识别（`SmartCommit` 保护 `C++`、`GitHub-CLI`、`https://`、`www.` 不被标点误顶）。
pub fn is_explicit_ascii_token(buffer: &str, has_shifted_upper: bool) -> bool {
    is_explicit_ascii_token_for(buffer, has_shifted_upper, '\0')
}

/// 结合下一按键 `next_char` 识别 URL/协议前缀（如 `https` + `:`、`www` + `.`）。
pub fn is_explicit_ascii_token_for(buffer: &str, has_shifted_upper: bool, next_char: char) -> bool {
    if has_shifted_upper {
        return true;
    }
    let lower = buffer.to_ascii_lowercase();
    if lower.starts_with("http:")
        || lower.starts_with("https:")
        || lower.starts_with("ftp:")
        || lower.starts_with("www.")
        || lower.starts_with("mailto:")
    {
        return true;
    }
    if next_char == ':' && matches!(lower.as_str(), "http" | "https" | "ftp" | "mailto") {
        return true;
    }
    if next_char == '.' && lower == "www" {
        return true;
    }
    if lower.contains('@') || lower.contains("://") {
        return true;
    }
    // 类似 `v1.2` 的版本号前缀（单字母 `v` 后紧跟数字）。
    if let Some(rest) = lower.strip_prefix('v')
        && rest.bytes().next().is_some_and(|b| b.is_ascii_digit())
    {
        return true;
    }
    false
}

/// ASCII 按键经 6 级编译器仲裁后的唯一归属动作。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum KeyAction {
    #[default]
    Unbound,
    CodeInput,
    ReverseStart,
    AuxTrigger,
    Separator,
    SymbolGuide,
    WordMake,
    PagePrev,
    PageNext,
    SelectSecond,
    SelectThird,
    PickCharFirst,
    PickCharLast,
    PunctCommit,
}

/// 编译期输入：方案家族、核心编码扩展键、引导与选重配置。
#[derive(Debug, Clone, Default)]
pub struct KeymapSpec {
    pub scheme_label: String,
    pub family: crate::code_scheme::ActiveInputFamily,
    pub code_keys: Vec<char>,
    pub initial_keys: Vec<char>,
    pub reverse_starts: Vec<char>,
    pub aux_trigger: Option<char>,
    pub separator: Option<char>,
    pub symbol_guide: Option<char>,
    pub word_make: Option<char>,
    pub page_keys: Option<(char, char)>,
    pub extra_page_keys: Vec<(char, char)>,
    pub select_second: Option<char>,
    pub select_third: Option<char>,
    pub pick_char_pair: Option<(char, char)>,
    pub punct_commits: bool,
    pub punct_policy: PunctCommitPolicy,
}

/// 不可变表驱动按键映射（切方案仅原子替换 `Arc<CompiledKeymap>`）。
#[derive(Debug, Clone)]
pub struct CompiledKeymap {
    ascii: [KeyAction; 128],
    eat_bitmap_lo: u64,
    eat_bitmap_hi: u64,
    composing_bitmap_lo: u64,
    composing_bitmap_hi: u64,
    family: crate::code_scheme::ActiveInputFamily,
    shape_mix_tier: crate::code_scheme::ShapeMixTier,
    punct_policy: PunctCommitPolicy,
    separator: Option<char>,
    notices: Vec<String>,
}

impl Default for CompiledKeymap {
    fn default() -> Self {
        Self::compile(&KeymapSpec::default())
    }
}

impl CompiledKeymap {
    pub fn compile(spec: &KeymapSpec) -> Self {
        Self::compile_with_shape_mix_tier(spec, crate::code_scheme::ShapeMixTier::Off)
    }

    /// 按指定 `ShapePrimary` 混输档位编译按键表（`WBX.7`）：
    /// 启用任意活跃档位时，混输家族保留最多 4 个 30 键扩展编码键。
    pub fn compile_with_shape_mix_tier(
        spec: &KeymapSpec,
        shape_mix_tier: crate::code_scheme::ShapeMixTier,
    ) -> Self {
        let mut ascii = [KeyAction::Unbound; 128];
        let mut eat_bitmap_lo = 0u64;
        let mut eat_bitmap_hi = 0u64;
        let mut composing_bitmap_lo = 0u64;
        let mut composing_bitmap_hi = 0u64;
        let mut notices = Vec::new();

        let mark_eat = |c: char, lo: &mut u64, hi: &mut u64| {
            if c.is_ascii() {
                let b = c as u32;
                if b < 64 {
                    *lo |= 1u64 << b;
                } else {
                    *hi |= 1u64 << (b - 64);
                }
            }
        };

        // L2: 核心编码键最高业务优先级（严格按方案家族隔离，全拼锁定纯 26 字母零符号；
        // ShapePrimary 混输三档下保留形码 30 键扩展符号）。
        let accepts_extra_code = match spec.family {
            crate::code_scheme::ActiveInputFamily::FullPinyin => false,
            crate::code_scheme::ActiveInputFamily::MixedPhoneticCode => shape_mix_tier.is_active(),
            _ => true,
        };
        for c in 'a'..='z' {
            ascii[c as usize] = KeyAction::CodeInput;
            mark_eat(c, &mut eat_bitmap_lo, &mut eat_bitmap_hi);
            mark_eat(c, &mut composing_bitmap_lo, &mut composing_bitmap_hi);
        }
        let mut extra_count = 0usize;
        if accepts_extra_code {
            for &c in &spec.code_keys {
                if !c.is_ascii() || c.is_ascii_alphabetic() {
                    continue;
                }
                if extra_count >= crate::code_scheme::MAX_EXTRA_CODE_KEYS {
                    notices.push(format!(
                        "方案「{}」扩展编码键超出最大 {} 键（26+{}）上限，已忽略多余键「{c}」",
                        spec.scheme_label,
                        crate::code_scheme::MAX_ENCODING_KEYS,
                        crate::code_scheme::MAX_EXTRA_CODE_KEYS
                    ));
                    continue;
                }
                if ascii[c as usize] != KeyAction::CodeInput {
                    ascii[c as usize] = KeyAction::CodeInput;
                    mark_eat(c, &mut composing_bitmap_lo, &mut composing_bitmap_hi);
                    extra_count += 1;
                    // Rime initials 语义：若显式提供了 initial_keys，则仅 initials 置入空闲态 eat_bitmap。
                    if spec.initial_keys.is_empty() || spec.initial_keys.contains(&c) {
                        mark_eat(c, &mut eat_bitmap_lo, &mut eat_bitmap_hi);
                    }
                }
            }
        }

        // L3: 引导与分隔键（若首键与 L2 重叠则记录前瞻提示，不覆盖 L2）。
        for &c in &spec.reverse_starts {
            if !c.is_ascii() {
                continue;
            }
            if ascii[c as usize] == KeyAction::CodeInput {
                notices.push(format!(
                    "方案「{}」的编码键与反查起手「{c}」重叠，已启用前瞻待定与无损回退",
                    spec.scheme_label
                ));
            } else if ascii[c as usize] == KeyAction::Unbound {
                ascii[c as usize] = KeyAction::ReverseStart;
                mark_eat(c, &mut eat_bitmap_lo, &mut eat_bitmap_hi);
            }
        }
        for (opt, act, label) in [
            (spec.aux_trigger, KeyAction::AuxTrigger, "辅码触发"),
            (spec.separator, KeyAction::Separator, "隔音/分隔"),
            (spec.symbol_guide, KeyAction::SymbolGuide, "符号引导"),
            (spec.word_make, KeyAction::WordMake, "引导造词"),
        ] {
            if let Some(c) = opt
                && c.is_ascii()
            {
                if ascii[c as usize] == KeyAction::CodeInput {
                    notices.push(format!(
                        "方案「{}」编码键优先占用「{c}」，已自动挂起{label}",
                        spec.scheme_label
                    ));
                } else if ascii[c as usize] == KeyAction::Unbound {
                    ascii[c as usize] = act;
                    if matches!(act, KeyAction::SymbolGuide | KeyAction::WordMake) {
                        mark_eat(c, &mut eat_bitmap_lo, &mut eat_bitmap_hi);
                    }
                }
            }
        }

        // L4: 翻页、二三选与以词定字（严禁抢占 L2/L3）。
        if let Some((prev, next)) = spec.page_keys {
            for (c, act, name) in [
                (prev, KeyAction::PagePrev, "上一页"),
                (next, KeyAction::PageNext, "下一页"),
            ] {
                if c.is_ascii() {
                    if ascii[c as usize] == KeyAction::CodeInput {
                        notices.push(format!(
                            "方案「{}」编码键占用「{c}」，已自动让渡{name}键",
                            spec.scheme_label
                        ));
                    } else if ascii[c as usize] == KeyAction::Unbound {
                        ascii[c as usize] = act;
                    }
                }
            }
        }
        for &(prev, next) in &spec.extra_page_keys {
            for (c, act) in [(prev, KeyAction::PagePrev), (next, KeyAction::PageNext)] {
                if c.is_ascii() && ascii[c as usize] == KeyAction::Unbound {
                    ascii[c as usize] = act;
                }
            }
        }
        for (opt, act, label) in [
            (spec.select_second, KeyAction::SelectSecond, "二选快捷键"),
            (spec.select_third, KeyAction::SelectThird, "三选快捷键"),
        ] {
            if let Some(c) = opt
                && c.is_ascii()
            {
                if ascii[c as usize] != KeyAction::Unbound {
                    notices.push(format!(
                        "方案「{}」已有更高优先级占用「{c}」，已自动挂起{label}",
                        spec.scheme_label
                    ));
                } else {
                    ascii[c as usize] = act;
                }
            }
        }
        if let Some((first, last)) = spec.pick_char_pair {
            for (c, act, label) in [
                (first, KeyAction::PickCharFirst, "以词定字(首)"),
                (last, KeyAction::PickCharLast, "以词定字(尾)"),
            ] {
                if c.is_ascii() {
                    if ascii[c as usize] != KeyAction::Unbound {
                        notices.push(format!(
                            "方案「{}」已有更高优先级占用「{c}」，已自动挂起{label}",
                            spec.scheme_label
                        ));
                    } else {
                        ascii[c as usize] = act;
                    }
                }
            }
        }

        // L5: 标点顶屏标识（WBT.2：开启顶字策略时覆盖全部剩余 ASCII 可见标点）。
        let punct_policy =
            if spec.punct_commits || spec.punct_policy != PunctCommitPolicy::RawFallback {
                spec.punct_policy
            } else {
                PunctCommitPolicy::RawFallback
            };
        if punct_policy != PunctCommitPolicy::RawFallback {
            for b in 0x21u8..=0x7Eu8 {
                let c = b as char;
                if c.is_ascii_punctuation() && ascii[b as usize] == KeyAction::Unbound {
                    ascii[b as usize] = KeyAction::PunctCommit;
                }
            }
        }

        Self {
            ascii,
            eat_bitmap_lo,
            eat_bitmap_hi,
            composing_bitmap_lo,
            composing_bitmap_hi,
            family: spec.family,
            shape_mix_tier,
            punct_policy,
            separator: spec.separator,
            notices,
        }
    }

    /// 二维状态机统一分类入口（`KeyPhase × ASCII 128 → KeyIntent`，`WBT.2`）。
    pub fn classify_key(&self, phase: KeyPhase, c: char, ctx: KeyClassifyContext) -> KeyIntent {
        if !c.is_ascii() || c.is_ascii_control() {
            return KeyIntent::Passthrough;
        }
        match phase {
            KeyPhase::ExplicitRaw => {
                if c == ' ' {
                    KeyIntent::CommitAndPunct {
                        convert_fullwidth: false,
                    }
                } else {
                    KeyIntent::AppendRawAscii(c)
                }
            }
            KeyPhase::SubMode => KeyIntent::EncodeChar(c),
            KeyPhase::Idle => match self.action_for(c) {
                KeyAction::CodeInput if self.eats_ascii(c) => KeyIntent::EncodeChar(c),
                act @ (KeyAction::ReverseStart | KeyAction::SymbolGuide | KeyAction::WordMake) => {
                    KeyIntent::SubModeEnter(act)
                }
                _ => KeyIntent::Passthrough,
            },
            KeyPhase::Composing => {
                // 双拼 `;` 动态上下文：仅末尾有落单声母时归 L2 编码，否则放行至 L5 顶字。
                if c == ';'
                    && matches!(
                        self.family,
                        crate::code_scheme::ActiveInputFamily::Shuangpin {
                            semicolon_final: true
                        }
                    )
                {
                    return if ctx.pending_shuangpin_initial {
                        KeyIntent::EncodeChar(c)
                    } else if self.punct_policy == PunctCommitPolicy::RawFallback {
                        KeyIntent::AppendRawAscii(c)
                    } else {
                        KeyIntent::CommitAndPunct {
                            convert_fullwidth: ctx.converts_fullwidth || ctx.has_rime_punct,
                        }
                    };
                }
                // 音形混输：ShapeMixTier::Off 下非字母扩展键仅在确实命中形码续码时归 L2；
                // 启用 ShapePrimary 时已按 L2 编译进 ascii 表并直接命中 KeyAction::CodeInput。
                if matches!(
                    self.family,
                    crate::code_scheme::ActiveInputFamily::MixedPhoneticCode
                ) && !self.shape_mix_tier.is_active()
                    && c.is_ascii_punctuation()
                    && ctx.mixed_code_continues
                {
                    return KeyIntent::EncodeChar(c);
                }
                let act = self.action_for(c);
                match act {
                    KeyAction::CodeInput => KeyIntent::EncodeChar(c),
                    KeyAction::Separator if Some(c) == self.separator => KeyIntent::Separator,
                    KeyAction::PagePrev | KeyAction::PageNext => {
                        if !matches!(c, '-' | '=') || ctx.can_page_dir {
                            KeyIntent::Navigate(act)
                        } else if self.punct_policy != PunctCommitPolicy::RawFallback
                            && !ctx.offers_custom_spelling
                        {
                            KeyIntent::CommitAndPunct {
                                convert_fullwidth: ctx.converts_fullwidth || ctx.has_rime_punct,
                            }
                        } else {
                            KeyIntent::AppendRawAscii(c)
                        }
                    }
                    KeyAction::SelectSecond
                    | KeyAction::SelectThird
                    | KeyAction::PickCharFirst
                    | KeyAction::PickCharLast => KeyIntent::Navigate(act),
                    _ if c.is_ascii_punctuation() => {
                        if Some(c) == self.separator {
                            return KeyIntent::Separator;
                        }
                        if ctx.offers_custom_spelling {
                            return KeyIntent::AppendRawAscii(c);
                        }
                        match self.punct_policy {
                            PunctCommitPolicy::AlwaysCommit => KeyIntent::CommitAndPunct {
                                convert_fullwidth: ctx.converts_fullwidth || ctx.has_rime_punct,
                            },
                            PunctCommitPolicy::SmartCommit => {
                                if ctx.explicit_ascii_token {
                                    KeyIntent::AppendRawAscii(c)
                                } else {
                                    KeyIntent::CommitAndPunct {
                                        convert_fullwidth: ctx.converts_fullwidth
                                            || ctx.has_rime_punct,
                                    }
                                }
                            }
                            // 英文直输段：无论会不会转全角，标点都原样进缓冲区
                            PunctCommitPolicy::RawFallback => KeyIntent::AppendRawAscii(c),
                        }
                    }
                    _ => KeyIntent::EncodeChar(c),
                }
            }
        }
    }

    #[inline]
    pub fn composing_allows(&self, c: char) -> bool {
        if !c.is_ascii() {
            return false;
        }
        let b = c as u32;
        if b < 64 {
            (self.composing_bitmap_lo & (1u64 << b)) != 0
        } else {
            (self.composing_bitmap_hi & (1u64 << (b - 64))) != 0
        }
    }

    #[inline]
    pub fn composing_bitmap(&self) -> (u64, u64) {
        (self.composing_bitmap_lo, self.composing_bitmap_hi)
    }

    #[inline]
    pub fn family(&self) -> crate::code_scheme::ActiveInputFamily {
        self.family
    }

    #[inline]
    pub fn shape_mix_tier(&self) -> crate::code_scheme::ShapeMixTier {
        self.shape_mix_tier
    }

    #[inline]
    pub fn punct_policy(&self) -> PunctCommitPolicy {
        self.punct_policy
    }

    #[inline]
    pub fn action_for(&self, c: char) -> KeyAction {
        if c.is_ascii() {
            self.ascii[c as usize]
        } else {
            KeyAction::Unbound
        }
    }

    #[inline]
    pub fn eats_ascii(&self, c: char) -> bool {
        if !c.is_ascii() {
            return false;
        }
        let b = c as u32;
        if b < 64 {
            (self.eat_bitmap_lo & (1u64 << b)) != 0
        } else {
            (self.eat_bitmap_hi & (1u64 << (b - 64))) != 0
        }
    }

    #[inline]
    pub fn eat_bitmap(&self) -> (u64, u64) {
        (self.eat_bitmap_lo, self.eat_bitmap_hi)
    }

    pub fn notices(&self) -> &[String] {
        &self.notices
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wax1_code_keys_override_paging_and_quick_select_with_notices() {
        let spec = KeymapSpec {
            scheme_label: "30键顶功".to_owned(),
            family: crate::code_scheme::ActiveInputFamily::CodeOnly,
            code_keys: vec![';', ',', '.', '`'],
            reverse_starts: vec!['`'],
            aux_trigger: Some(';'),
            page_keys: Some((',', '.')),
            extra_page_keys: vec![('-', '=')],
            select_second: Some(';'),
            select_third: Some('\''),
            pick_char_pair: Some(('[', ']')),
            punct_commits: true,
            punct_policy: PunctCommitPolicy::SmartCommit,
            ..KeymapSpec::default()
        };
        let km = CompiledKeymap::compile(&spec);
        assert_eq!(km.action_for(';'), KeyAction::CodeInput);
        assert_eq!(km.action_for(','), KeyAction::CodeInput);
        assert_eq!(km.action_for('.'), KeyAction::CodeInput);
        assert_eq!(km.action_for('`'), KeyAction::CodeInput);
        assert_eq!(km.action_for('-'), KeyAction::PagePrev);
        assert_eq!(km.action_for('='), KeyAction::PageNext);
        assert_eq!(km.action_for('['), KeyAction::PickCharFirst);
        assert_eq!(km.action_for(']'), KeyAction::PickCharLast);
        assert!(km.eats_ascii('a'));
        assert!(km.eats_ascii(';'));
        assert!(km.composing_allows(';'));
        assert!(!km.notices().is_empty());

        // 第 5 个扩展键超出 30 键（26+4）硬上限，必须忽略并发出告警
        let over = CompiledKeymap::compile(&KeymapSpec {
            scheme_label: "超限31键".to_owned(),
            family: crate::code_scheme::ActiveInputFamily::CodeOnly,
            code_keys: vec![';', ',', '.', '/', '`'],
            ..KeymapSpec::default()
        });
        assert!(over.composing_allows('/'));
        assert!(!over.composing_allows('`'));
        assert!(over.notices().iter().any(|n| n.contains("30")));
    }

    #[test]
    fn wbt2_full_pinyin_commits_all_symbols_and_protects_ascii_tokens() {
        let km = CompiledKeymap::compile(&KeymapSpec {
            scheme_label: "全拼".to_owned(),
            family: crate::code_scheme::ActiveInputFamily::FullPinyin,
            code_keys: vec![';', ',', '.', '/'], // 必须被全拼家族隔离忽略
            separator: Some('\''),
            page_keys: Some(('[', ']')),
            extra_page_keys: vec![('-', '=')],
            punct_commits: true,
            punct_policy: PunctCommitPolicy::SmartCommit,
            ..KeymapSpec::default()
        });
        assert!(!km.composing_allows(';'));
        assert!(!km.composing_allows(','));
        assert!(!km.composing_allows('.'));
        assert!(!km.composing_allows('/'));
        assert!(km.composing_allows('a'));
        assert!(km.composing_allows('z'));

        for sym in [
            ',', '.', '!', '?', ':', ';', '(', ')', '"', '/', '+', '*', '@',
        ] {
            assert!(
                matches!(
                    km.classify_key(KeyPhase::Composing, sym, KeyClassifyContext::default()),
                    KeyIntent::CommitAndPunct { .. }
                ),
                "symbol {sym} should commit & punct in FullPinyin"
            );
        }
        // `-` `=` 翻不动时降级 L5 顶字
        assert!(matches!(
            km.classify_key(
                KeyPhase::Composing,
                '-',
                KeyClassifyContext {
                    can_page_dir: false,
                    ..Default::default()
                }
            ),
            KeyIntent::CommitAndPunct { .. }
        ));
        assert_eq!(
            km.classify_key(
                KeyPhase::Composing,
                '-',
                KeyClassifyContext {
                    can_page_dir: true,
                    ..Default::default()
                }
            ),
            KeyIntent::Navigate(KeyAction::PagePrev)
        );
        // 显式英文/URL 令牌保护
        assert!(is_explicit_ascii_token("https:", false));
        assert!(is_explicit_ascii_token("www.example", false));
        assert!(is_explicit_ascii_token("c", true));
        assert!(is_explicit_ascii_token("v1", false));
        assert!(!is_explicit_ascii_token("nihao", false));
        assert_eq!(
            km.classify_key(
                KeyPhase::Composing,
                '/',
                KeyClassifyContext {
                    explicit_ascii_token: true,
                    ..Default::default()
                }
            ),
            KeyIntent::AppendRawAscii('/')
        );
        // 双拼 `;` 动态上下文
        let sp = CompiledKeymap::compile(&KeymapSpec {
            family: crate::code_scheme::ActiveInputFamily::Shuangpin {
                semicolon_final: true,
            },
            punct_policy: PunctCommitPolicy::SmartCommit,
            ..KeymapSpec::default()
        });
        assert_eq!(
            sp.classify_key(
                KeyPhase::Composing,
                ';',
                KeyClassifyContext {
                    pending_shuangpin_initial: true,
                    ..Default::default()
                }
            ),
            KeyIntent::EncodeChar(';')
        );
        assert!(matches!(
            sp.classify_key(
                KeyPhase::Composing,
                ';',
                KeyClassifyContext {
                    pending_shuangpin_initial: false,
                    converts_fullwidth: true,
                    ..Default::default()
                }
            ),
            KeyIntent::CommitAndPunct {
                convert_fullwidth: true
            }
        ));
    }

    #[test]
    fn wbi8_disabled_reverse_clears_eat_bitmap_and_uppercase_prefix_sets_bit() {
        let km_off = CompiledKeymap::compile(&KeymapSpec::default());
        assert!(!km_off.eats_ascii('`'));
        assert!(!km_off.eats_ascii('Y'));

        let km_upper = CompiledKeymap::compile(&KeymapSpec {
            reverse_starts: vec!['Y', '`'],
            ..KeymapSpec::default()
        });
        assert!(km_upper.eats_ascii('Y'));
        assert!(km_upper.eats_ascii('`'));
    }

    #[test]
    fn wbx7_mixed_keymap_preserves_30_key_extras_for_shape_primary_tiers() {
        let spec = KeymapSpec {
            scheme_label: "混输30键".to_owned(),
            family: crate::code_scheme::ActiveInputFamily::MixedPhoneticCode,
            code_keys: vec![';', ',', '.', '/'],
            punct_commits: true,
            punct_policy: PunctCommitPolicy::SmartCommit,
            ..KeymapSpec::default()
        };
        let off = CompiledKeymap::compile(&spec);
        assert_eq!(off.shape_mix_tier(), crate::code_scheme::ShapeMixTier::Off);
        assert!(!off.composing_allows(';'));
        assert!(matches!(
            off.classify_key(KeyPhase::Composing, ';', KeyClassifyContext::default()),
            KeyIntent::CommitAndPunct { .. }
        ));

        for tier in [
            crate::code_scheme::ShapeMixTier::Wubi,
            crate::code_scheme::ShapeMixTier::YimaDing,
            crate::code_scheme::ShapeMixTier::CoEvolving,
        ] {
            let km = CompiledKeymap::compile_with_shape_mix_tier(&spec, tier);
            assert_eq!(km.shape_mix_tier(), tier);
            for sym in [';', ',', '.', '/'] {
                assert!(km.composing_allows(sym), "{tier:?} must preserve {sym}");
                assert_eq!(
                    km.classify_key(KeyPhase::Composing, sym, KeyClassifyContext::default()),
                    KeyIntent::EncodeChar(sym),
                    "{tier:?} must route {sym} to EncodeChar"
                );
            }
            // 未声明的符号仍按 L5 标点顶字处理
            assert!(matches!(
                km.classify_key(KeyPhase::Composing, '!', KeyClassifyContext::default()),
                KeyIntent::CommitAndPunct { .. }
            ));
        }
    }
}
