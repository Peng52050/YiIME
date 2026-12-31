//! 形码方案：一张码表加上按键规则（满码唯一自动上屏、顶字）。
//!
//! 纯形码与混输分别设置规则；混输缺省不自动上屏或顶字，保留连续拼音输入。

use yiime_dictionary::CodeTable;

/// 形码编码长度与顶功方式。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CodeInputMode {
    /// 沿用方案缺省满码长度与 `auto_commit` / `top`。
    #[default]
    Auto,
    /// 3 码定长：3 码唯一自动上屏，第 4 码顶前字上屏。
    Fixed3,
    /// 4 码定长：4 码唯一自动上屏，第 5 码顶前字上屏。
    Fixed4,
    /// 5 码定长：5 码唯一自动上屏，第 6 码顶前字上屏（`WBC.6`）。
    Fixed5,
    /// 《顶功·集萃》集合互斥顶功：按大码/小码集合与逐位模板（如 `ABBB`/`AUBB`/`AUBU`）触发顶字。
    DingSet,
    /// 稀疏/无前缀自动顶：缓冲内有候选且续敲 `c` 后无任何前缀命中时顶前字上屏并用 `c` 起头。
    DingSparse,
    /// 《顶功·集萃》无格式顶功（小锋顶/二三四混顶/全码整句）：不分区全键编码、DP 自动切分并支持长窗口回溯顶字。
    DingNoPattern,
}

impl CodeInputMode {
    pub fn parse_str(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "fixed_3" | "fixed3" => Self::Fixed3,
            "fixed_4" | "fixed4" => Self::Fixed4,
            "fixed_5" | "fixed5" => Self::Fixed5,
            "ding_set" | "dingset" => Self::DingSet,
            "ding_sparse" | "dingsparse" => Self::DingSparse,
            "no_pattern" | "ding_no_pattern" | "nopattern" | "无格式顶功" => {
                Self::DingNoPattern
            }
            _ => Self::Auto,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Fixed3 => "fixed_3",
            Self::Fixed4 => "fixed_4",
            Self::Fixed5 => "fixed_5",
            Self::DingSet => "ding_set",
            Self::DingSparse => "ding_sparse",
            Self::DingNoPattern => "no_pattern",
        }
    }

    pub fn fixed_len(self) -> Option<usize> {
        match self {
            Self::Fixed3 => Some(3),
            Self::Fixed4 => Some(4),
            Self::Fixed5 => Some(5),
            _ => None,
        }
    }

    pub fn is_fixed_family(self) -> bool {
        matches!(
            self,
            Self::Auto | Self::Fixed3 | Self::Fixed4 | Self::Fixed5
        )
    }

    pub fn is_ding_family(self) -> bool {
        matches!(self, Self::DingSet | Self::DingSparse | Self::DingNoPattern)
    }
}

/// 形主音辅（`ShapePrimary`）三档对称形音混输模式（`WBX.7`）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ShapeMixTier {
    /// 传统混输（保持旧版 `phonetic == true` 守卫行为）。
    #[default]
    Off,
    /// 五笔免引导直混：无需 `z` 前缀同段直混，保留 30 键扩展编码键与形码回显。
    Wubi,
    /// 逸码/奕码顶功保真双通道混输：混输下保留四二顶 / 二码顶 / 无格式顶功与 30 键扩展键。
    YimaDing,
    /// 共生过渡直混：形音双路对称召回并回显形码拆字编码，合法拼音前缀不被误顶。
    CoEvolving,
}

impl ShapeMixTier {
    pub fn parse_str(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "wubi" | "wubi_direct" | "direct" => Self::Wubi,
            "yima" | "yima_yi" | "yima_ding" | "ding" => Self::YimaDing,
            "co_evolving" | "coevolving" | "co-evolving" | "symbiotic" => Self::CoEvolving,
            _ => Self::Off,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Wubi => "wubi",
            Self::YimaDing => "yima_ding",
            Self::CoEvolving => "co_evolving",
        }
    }

    pub fn is_active(self) -> bool {
        !matches!(self, Self::Off)
    }

    pub fn preserves_ding(self) -> bool {
        matches!(self, Self::YimaDing)
    }

    pub fn echoes_shape_code(self) -> bool {
        self.is_active()
    }
}

/// 纯形码空码动作策略（`empty_action`）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum EmptyCodeAction {
    /// 保留空码（需手动退格；若开启旧 `clear_on_empty` 满码后再敲清除）。
    #[default]
    Keep,
    /// 已有空码时再敲编码键立即清空错码并用新键重起。
    Clear,
    /// 将会导致空码的新键拦截不录入（保留当前有效候选）。
    Block,
    /// 将会导致空码的新键把当前已有有效候选顶上屏，并用新键起头。
    CommitPrev,
}

impl EmptyCodeAction {
    pub fn parse_str(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "clear" => Self::Clear,
            "block" => Self::Block,
            "commit_prev" | "commitprev" => Self::CommitPrev,
            _ => Self::Keep,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Keep => "keep",
            Self::Clear => "clear",
            Self::Block => "block",
            Self::CommitPrev => "commit_prev",
        }
    }
}

/// 《顶功·集萃》七大顶功分类。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DingCategory {
    /// 一码顶（如一四顶 `ABBB`）。
    OneKey,
    /// 二码顶（逸码 V20 预设为连续 `AUB*`；兼容旧方案 `AUBU`）。
    #[default]
    TwoKey,
    /// 三码顶（如三四顶 `AUUB`）。
    ThreeKey,
    /// 四码顶（如四五顶 `AUUUB`）。
    FourKey,
    /// 非连续顶功（如声形交替/非连续大小码）。
    NonContiguous,
    /// 混合顶功（如三码定长 + 四二顶 `AUBB`）。
    Hybrid,
    /// 前缀码（无前缀冲突稀疏自动顶）。
    PrefixCode,
    /// 无格式顶功（不分区全键编码 + DP 整句混顶）。
    NoPattern,
}

impl DingCategory {
    pub const ALL: [Self; 8] = [
        Self::OneKey,
        Self::TwoKey,
        Self::ThreeKey,
        Self::FourKey,
        Self::NonContiguous,
        Self::Hybrid,
        Self::PrefixCode,
        Self::NoPattern,
    ];

    pub const fn key(self) -> &'static str {
        match self {
            Self::OneKey => "one_key",
            Self::TwoKey => "two_key",
            Self::ThreeKey => "three_key",
            Self::FourKey => "four_key",
            Self::NonContiguous => "non_contiguous",
            Self::Hybrid => "hybrid",
            Self::PrefixCode => "prefix_code",
            Self::NoPattern => "no_pattern",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::OneKey => "一码顶",
            Self::TwoKey => "二码顶",
            Self::ThreeKey => "三码顶",
            Self::FourKey => "四码顶",
            Self::NonContiguous => "非连续顶功",
            Self::Hybrid => "混合顶功",
            Self::PrefixCode => "前缀码",
            Self::NoPattern => "无格式顶功",
        }
    }

    pub fn parse_str(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "one_key" | "1" | "一码顶" => Self::OneKey,
            "two_key" | "2" | "二码顶" => Self::TwoKey,
            "three_key" | "3" | "三码顶" => Self::ThreeKey,
            "four_key" | "4" | "四码顶" => Self::FourKey,
            "non_contiguous" | "noncontiguous" | "非连续顶功" => Self::NonContiguous,
            "hybrid" | "混合顶功" => Self::Hybrid,
            "prefix_code" | "prefix" | "前缀码" => Self::PrefixCode,
            "no_pattern" | "nopattern" | "无格式顶功" => Self::NoPattern,
            _ => Self::TwoKey,
        }
    }

    pub const fn default_pattern(self) -> &'static str {
        match self {
            Self::OneKey => "ABBB",
            Self::TwoKey => "AUBU", // 未声明版本的通用规则沿用历史默认
            Self::ThreeKey => "AUUB",
            Self::FourKey => "AUUUB",
            Self::NonContiguous => "ABAB",
            Self::Hybrid => "AUBB",
            Self::PrefixCode => "UUUU",
            Self::NoPattern => "UUUU",
        }
    }
}

/// 内置顶功方案预设（仅内置逸码 / 奕码 / 易码，其他不内置）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DingPreset {
    pub id: &'static str,
    pub name: &'static str,
    pub category: DingCategory,
    pub mode: &'static str,
    pub major_keys: &'static str,
    pub minor_keys: &'static str,
    pub pattern: &'static str,
    pub unique_auto_commit_len: usize,
    pub no_conflict_top: bool,
    pub forbid_minor_start: bool,
    pub top: bool,
    pub auto_commit: bool,
}

impl DingPreset {
    pub fn to_rule(&self) -> DingRule {
        DingRule {
            category: self.category,
            major_keys: self.major_keys.to_owned(),
            minor_keys: self.minor_keys.to_owned(),
            pattern: self.pattern.to_owned(),
            unique_auto_commit_len: self.unique_auto_commit_len,
            no_conflict_top: self.no_conflict_top,
            forbid_minor_start: self.forbid_minor_start,
        }
    }
}

pub const BUILTIN_DING_PRESETS: &[DingPreset] = &[
    DingPreset {
        id: "yima",
        name: "逸码 V20（二码顶）",
        category: DingCategory::TwoKey,
        mode: "ding_set",
        major_keys: "abcdfghjklmnpqstvwxyz",
        minor_keys: "eruio",
        pattern: "AUB*",
        unique_auto_commit_len: 0,
        no_conflict_top: false,
        forbid_minor_start: true,
        top: true,
        auto_commit: false,
    },
    DingPreset {
        id: "yima_yi",
        name: "奕码（四二顶 ↹ 三定）",
        category: DingCategory::Hybrid,
        mode: "ding_set",
        major_keys: "bcdfghjklmnpqrstvwxyz",
        minor_keys: "aeiou",
        pattern: "AUBB",
        unique_auto_commit_len: 3,
        no_conflict_top: true,
        forbid_minor_start: false,
        top: true,
        auto_commit: true,
    },
    DingPreset {
        id: "yima_yi_fixed3",
        name: "奕码（三定）",
        category: DingCategory::ThreeKey,
        mode: "fixed_3",
        major_keys: "bcdfghjklmnpqrstvwxyz",
        minor_keys: "aeiou",
        pattern: "AUUB",
        unique_auto_commit_len: 3,
        no_conflict_top: false,
        forbid_minor_start: false,
        top: true,
        auto_commit: true,
    },
    DingPreset {
        id: "yima_easy_fixed3",
        name: "易码（三定）",
        category: DingCategory::ThreeKey,
        mode: "fixed_3",
        major_keys: "bcdfghjklmnpqrstvwxyz",
        minor_keys: "aeiou",
        pattern: "AUUB",
        unique_auto_commit_len: 3,
        no_conflict_top: false,
        forbid_minor_start: false,
        top: true,
        auto_commit: true,
    },
    DingPreset {
        id: "yima_easy",
        name: "易码（42顶）",
        category: DingCategory::Hybrid,
        mode: "ding_set",
        major_keys: "bcdfghjklmnpqrstvwxyz",
        minor_keys: "aeiou",
        pattern: "AUBB",
        unique_auto_commit_len: 3,
        no_conflict_top: true,
        forbid_minor_start: false,
        top: true,
        auto_commit: true,
    },
];

/// 《顶功·集萃》大小码集合与逐位模板规则（`A`=大码，`B`=小码，`U`=全集 `A∪B`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DingRule {
    pub category: DingCategory,
    pub major_keys: String,
    pub minor_keys: String,
    pub pattern: String,
    /// 满几码唯一自动上屏（`0` 表示沿用方案满码长度）。
    pub unique_auto_commit_len: usize,
    /// 无重码提前顶字（当前缓冲仅剩唯一候选且续敲新键无命中时立即顶出）。
    pub no_conflict_top: bool,
    /// 禁止小码起头（缓冲为空时敲小码直接作为标点/直输，不进顶功编码）。
    pub forbid_minor_start: bool,
}

impl Default for DingRule {
    fn default() -> Self {
        Self {
            category: DingCategory::TwoKey,
            major_keys: "bcdfghjklmnpqrstvwxyz".to_owned(),
            minor_keys: "aeiou".to_owned(),
            pattern: "AUBU".to_owned(),
            unique_auto_commit_len: 0,
            no_conflict_top: false,
            forbid_minor_start: false,
        }
    }
}

impl DingRule {
    pub fn normalized(&self) -> Self {
        let mut major = String::new();
        for c in self.major_keys.trim().chars() {
            let c = c.to_ascii_lowercase();
            if c.is_ascii_graphic() && !major.contains(c) {
                major.push(c);
            }
        }
        let mut minor = String::new();
        for c in self.minor_keys.trim().chars() {
            let c = c.to_ascii_lowercase();
            if c.is_ascii_graphic() && !minor.contains(c) {
                minor.push(c);
            }
        }
        let pattern: String = self
            .pattern
            .trim()
            .chars()
            .filter(|c| !c.is_whitespace())
            .map(|c| c.to_ascii_uppercase())
            .collect();
        Self {
            category: self.category,
            major_keys: major,
            minor_keys: minor,
            pattern,
            unique_auto_commit_len: self.unique_auto_commit_len,
            no_conflict_top: self.no_conflict_top,
            forbid_minor_start: self.forbid_minor_start,
        }
    }

    /// 校验集合非空互斥且模板仅包含 `A`/`B`/`U`。
    pub fn validate(&self) -> Result<(), String> {
        self.validate_for_mode(CodeInputMode::DingSet)
    }

    /// 按模式校验大小码集合：无格式顶功（`NoPattern` / `DingNoPattern`）允许不分区且小码集为空。
    pub fn validate_for_mode(&self, mode: CodeInputMode) -> Result<(), String> {
        let norm = self.normalized();
        if mode == CodeInputMode::DingNoPattern || self.category == DingCategory::NoPattern {
            if norm.major_keys.is_empty() && norm.minor_keys.is_empty() {
                return Err("编码按键集合不能为空".to_owned());
            }
            return Ok(());
        }
        if norm.major_keys.is_empty() {
            return Err("大码集合（A）不能为空".to_owned());
        }
        if norm.minor_keys.is_empty() {
            return Err("小码集合（B）不能为空".to_owned());
        }
        let overlap: String = norm
            .major_keys
            .chars()
            .filter(|c| norm.minor_keys.contains(*c))
            .collect();
        if !overlap.is_empty() {
            return Err(format!("大码集合与小码集合存在重复按键：{overlap}"));
        }
        if norm.pattern.is_empty() {
            return Err("顶功逐位模板不能为空（例：ABBB、AUBB、AUBU）".to_owned());
        }
        let slots = norm.pattern.strip_suffix("B*").unwrap_or(&norm.pattern);
        if slots.is_empty() {
            return Err("重复小码之前至少需要一个固定位".to_owned());
        }
        if let Some(bad) = slots.chars().find(|c| !matches!(c, 'A' | 'B' | 'U')) {
            return Err(format!(
                "模板包含非法字符 '{bad}'：仅允许 A、B、U，或尾部 B*"
            ));
        }
        Ok(())
    }

    /// 30 键编码全集（26 字母 + `; ' , . / - = \ \``）：与用户给出的完整键盘布局对齐。
    pub const KEYBOARD_30_PLUS_KEYS: &'static str = "qwertyuiopasdfghjkl;'zxcvbnm,./-=\\`";

    /// 按新的小码集合（如 `weruio;`）自动从现有大小码并集（至少覆盖 26 字母）中扣除重叠键，
    /// 生成互补的大码集合，避免用户手动两边删改时因重叠校验失败导致「改不动」。
    pub fn with_minor_auto_complement(&self, minor_raw: &str) -> Self {
        let mut minor = String::new();
        for c in minor_raw.trim().chars() {
            let c = c.to_ascii_lowercase();
            if c.is_ascii_graphic() && !c.is_ascii_digit() && !minor.contains(c) {
                minor.push(c);
            }
        }
        let mut universe = String::new();
        for c in self
            .major_keys
            .chars()
            .chain(self.minor_keys.chars())
            .chain('a'..='z')
        {
            let c = c.to_ascii_lowercase();
            if c.is_ascii_graphic() && !c.is_ascii_digit() && !universe.contains(c) {
                universe.push(c);
            }
        }
        let major: String = universe.chars().filter(|c| !minor.contains(*c)).collect();
        let mut next = self.clone();
        next.major_keys = major;
        next.minor_keys = minor;
        next.normalized()
    }

    /// 按新的大码集合自动剔除与小码集合的重叠键，保持大小集合严格互斥。
    pub fn with_major_auto_complement(&self, major_raw: &str) -> Self {
        let mut major = String::new();
        for c in major_raw.trim().chars() {
            let c = c.to_ascii_lowercase();
            if c.is_ascii_graphic() && !c.is_ascii_digit() && !major.contains(c) {
                major.push(c);
            }
        }
        let minor: String = self
            .minor_keys
            .chars()
            .filter(|c| !major.contains(*c))
            .collect();
        let mut next = self.clone();
        next.major_keys = major;
        next.minor_keys = minor;
        next.normalized()
    }

    /// 在第 `pos` 位（0 起）续敲键 `ch` 是否仍符合模板延续（返回 `false` 即触发顶前字）。
    pub fn allows(&self, pos: usize, ch: char) -> bool {
        let ch = ch.to_ascii_lowercase();
        if self.category == DingCategory::NoPattern {
            return self.major_keys.contains(ch) || self.minor_keys.contains(ch);
        }
        let pattern = self.pattern.as_bytes();
        let slot = if self.pattern.ends_with("B*") && pos >= pattern.len() - 2 {
            b'B'
        } else if let Some(slot) = pattern.get(pos) {
            slot.to_ascii_uppercase()
        } else {
            return false;
        };
        match slot {
            b'A' => self.major_keys.contains(ch),
            b'B' => self.minor_keys.contains(ch),
            b'U' => self.major_keys.contains(ch) || self.minor_keys.contains(ch),
            _ => false,
        }
    }
}

/// 编码键位硬上限：26 字母 + 至多 4 个扩展符号键 = 30 键（`WBT.1`）。
pub const MAX_ENCODING_KEYS: usize = 30;
pub const MAX_EXTRA_CODE_KEYS: usize = 4;

/// 当前生效输入方案家族（用于隔离全拼/双拼/形码/混输/注音的 L2 编码键空间）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ActiveInputFamily {
    #[default]
    FullPinyin,
    Shuangpin {
        semicolon_final: bool,
    },
    CodeOnly,
    MixedPhoneticCode,
    Zhuyin,
}

impl ActiveInputFamily {
    pub const fn as_u8(self) -> u8 {
        match self {
            Self::FullPinyin => 0,
            Self::Shuangpin {
                semicolon_final: false,
            } => 1,
            Self::Shuangpin {
                semicolon_final: true,
            } => 2,
            Self::CodeOnly => 3,
            Self::MixedPhoneticCode => 4,
            Self::Zhuyin => 5,
        }
    }

    pub const fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Shuangpin {
                semicolon_final: false,
            },
            2 => Self::Shuangpin {
                semicolon_final: true,
            },
            3 => Self::CodeOnly,
            4 => Self::MixedPhoneticCode,
            5 => Self::Zhuyin,
            _ => Self::FullPinyin,
        }
    }
}

/// 融合 Rime `speller` 三元组（`alphabet` / `initials` / `delimiter`）的 30 键强契约（`WBT.1`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlphabetContract {
    pub family: ActiveInputFamily,
    pub alphabet: String,
    pub initials: String,
    pub delimiter: String,
    pub encoding_mask: u128,
    pub initials_mask: u128,
    pub extra_keys: [Option<char>; MAX_EXTRA_CODE_KEYS],
    pub diagnostics: Vec<String>,
}

impl AlphabetContract {
    const fn mask_of_ascii(c: char) -> u128 {
        if c.is_ascii() { 1u128 << (c as u32) } else { 0 }
    }

    pub fn full_pinyin() -> Self {
        let mut alphabet = String::with_capacity(26);
        let mut mask = 0u128;
        for c in 'a'..='z' {
            alphabet.push(c);
            mask |= Self::mask_of_ascii(c);
        }
        Self {
            family: ActiveInputFamily::FullPinyin,
            initials: alphabet.clone(),
            alphabet,
            delimiter: "'".to_owned(),
            encoding_mask: mask,
            initials_mask: mask,
            extra_keys: [None; MAX_EXTRA_CODE_KEYS],
            diagnostics: Vec::new(),
        }
    }

    pub fn shuangpin(semicolon_final: bool) -> Self {
        let mut c = Self::full_pinyin();
        c.family = ActiveInputFamily::Shuangpin { semicolon_final };
        if semicolon_final {
            c.alphabet.push(';');
            c.encoding_mask |= Self::mask_of_ascii(';');
            c.extra_keys[0] = Some(';');
        }
        c
    }

    /// 由 Rime `speller` 三元组构建并强制校验 `<= 30` 键（26 字母 + 至多 4 个扩展符号键）。
    pub fn from_rime_triple(
        family: ActiveInputFamily,
        raw_alphabet: &str,
        raw_initials: &str,
        raw_delimiter: &str,
    ) -> Self {
        if family == ActiveInputFamily::FullPinyin {
            return Self::full_pinyin();
        }
        let mut alphabet = String::new();
        let mut encoding_mask = 0u128;
        let mut extra_keys = [None; MAX_EXTRA_CODE_KEYS];
        let mut extra_count = 0usize;
        let mut diagnostics = Vec::new();

        for ch in 'a'..='z' {
            alphabet.push(ch);
            encoding_mask |= Self::mask_of_ascii(ch);
        }
        for raw in raw_alphabet.chars() {
            let ch = raw.to_ascii_lowercase();
            if !ch.is_ascii_graphic() || ch.is_ascii_digit() || ch.is_ascii_alphabetic() {
                continue;
            }
            if (encoding_mask & Self::mask_of_ascii(ch)) != 0 {
                continue;
            }
            if extra_count >= MAX_EXTRA_CODE_KEYS {
                diagnostics.push(format!(
                    "超过最大 {MAX_ENCODING_KEYS} 键上限（26 字母 + 至多 {MAX_EXTRA_CODE_KEYS} 扩展键），已忽略多余符号「{ch}」"
                ));
                continue;
            }
            extra_keys[extra_count] = Some(ch);
            extra_count += 1;
            alphabet.push(ch);
            encoding_mask |= Self::mask_of_ascii(ch);
        }

        // `initials ⊆ alphabet`；未显式提供时默认全字母 `a..=z`（扩展符号仅组句态生效，空闲态直出标点）。
        let mut initials = String::new();
        let mut initials_mask = 0u128;
        if raw_initials.trim().is_empty() {
            for ch in 'a'..='z' {
                initials.push(ch);
                initials_mask |= Self::mask_of_ascii(ch);
            }
        } else {
            for raw in raw_initials.chars() {
                let ch = raw.to_ascii_lowercase();
                let bit = Self::mask_of_ascii(ch);
                if bit != 0 && (encoding_mask & bit) != 0 && (initials_mask & bit) == 0 {
                    initials.push(ch);
                    initials_mask |= bit;
                }
            }
            if initials.is_empty() {
                for ch in 'a'..='z' {
                    initials.push(ch);
                    initials_mask |= Self::mask_of_ascii(ch);
                }
            }
        }

        let delimiter = raw_delimiter
            .chars()
            .filter(|c| c.is_ascii_punctuation() && (encoding_mask & Self::mask_of_ascii(*c)) == 0)
            .collect();

        Self {
            family,
            alphabet,
            initials,
            delimiter,
            encoding_mask,
            initials_mask,
            extra_keys,
            diagnostics,
        }
    }

    /// 由 `DingRule` 双向推导 Rime 三元组（`alphabet = major ∪ minor`，`initials = major` 或全集）。
    pub fn from_ding_rule(
        rule: &DingRule,
        family: ActiveInputFamily,
        delimiter: &str,
        extra_table_keys: &[char],
    ) -> Self {
        let mut combined = String::new();
        for ch in rule
            .major_keys
            .chars()
            .chain(rule.minor_keys.chars())
            .chain(extra_table_keys.iter().copied())
        {
            let c = ch.to_ascii_lowercase();
            if c.is_ascii_graphic() && !c.is_ascii_digit() && !combined.contains(c) {
                combined.push(c);
            }
        }
        let initials = if rule.forbid_minor_start && !rule.major_keys.is_empty() {
            rule.major_keys.as_str()
        } else {
            ""
        };
        Self::from_rime_triple(family, &combined, initials, delimiter)
    }

    #[inline]
    pub fn contains_encoding(&self, c: char) -> bool {
        let bit = Self::mask_of_ascii(c.to_ascii_lowercase());
        bit != 0 && (self.encoding_mask & bit) != 0
    }

    #[inline]
    pub fn contains_initial(&self, c: char) -> bool {
        let bit = Self::mask_of_ascii(c.to_ascii_lowercase());
        bit != 0 && (self.initials_mask & bit) != 0
    }

    #[inline]
    pub fn extra_count(&self) -> usize {
        self.extra_keys.iter().filter(|k| k.is_some()).count()
    }

    #[inline]
    pub fn total_keys(&self) -> usize {
        26 + self.extra_count()
    }

    #[inline]
    pub fn extra_keys_vec(&self) -> Vec<char> {
        self.extra_keys.iter().copied().flatten().collect()
    }

    #[inline]
    pub fn encoding_bitmap(&self) -> (u64, u64) {
        (self.encoding_mask as u64, (self.encoding_mask >> 64) as u64)
    }

    #[inline]
    pub fn initials_bitmap(&self) -> (u64, u64) {
        (self.initials_mask as u64, (self.initials_mask >> 64) as u64)
    }

    #[inline]
    pub fn is_valid(&self) -> bool {
        self.total_keys() <= MAX_ENCODING_KEYS && self.diagnostics.is_empty()
    }
}

/// 一套形码方案。内置的 86 五笔与用户自己导入的方案都是它，区别只在码表与开关。
#[derive(Debug, Clone)]
pub struct CodeScheme {
    /// 输入日志里的方案键，回放靠它认出这几行是形码。86 五笔是 `wubi`（沿用老日志的写法）。
    pub key: String,

    pub table: CodeTable,

    // 已载入的另一模式码表；切换只交换两张表，不读盘。
    alternate_table: Option<CodeTable>,

    /// 满码几个字母：两条按键规则与混输下「超出码长只剩拼音」按它算。缺省取码表最常见的编码长度。
    pub code_length: usize,

    /// 编码敲满码长、而且这个全码只对应一个词时，直接上屏。
    pub auto_commit: bool,

    /// 编码已经满码长时再敲一个字母：先把高亮的候选上屏，这个字母起新的一段编码。
    pub top: bool,

    /// 混输时满码唯一自动上屏，独立于纯形码的 `auto_commit`，缺省关闭。
    pub mixed_auto_commit: bool,

    /// 混输时形码候选优先，满码后下一字母顶字并开始新编码，缺省关闭。
    pub mixed_top: bool,

    /// 是否声明兼容 86 五笔取码规则，允许用单字全码生成连续上屏词的编码。
    pub wubi_phrases: bool,

    /// 候选旁是否显示形码编码（纯形码与混输均生效，方便学习或反查五笔编码，缺省关闭）。
    pub show_code: bool,

    /// 纯形码满码空码（敲错全码、无候选）后再敲字母时自动清空错码重起，缺省关闭（避免打断回车输英文）。
    pub clear_on_empty: bool,

    /// 原生定长（`Fixed3`/`Fixed4`/`Fixed5`）可选「闭环唯一提前顶字」（缺省 `false` 保严格定长）：
    /// 仅当当前缓冲仅剩唯一精确命中且续敲新键无任何延伸候选时允许提前顶上屏。
    pub fixed_closed_loop_top: bool,

    /// 定长 / 顶功输入模式。
    pub input_mode: CodeInputMode,

    /// 方案描述声明支持混合顶功与三码定长的会话内切换。
    pub toggle_ding_mode: bool,

    /// 描述文件显式声明四键顶前二，非传统定长模板。
    pub ding_42: bool,

    /// 方案能力标志（替代硬编码方案 ID）：二码顶 / 受保护四二顶 / 配对切换 / 默认不抢占 `;`。
    pub standard_two_key_ding: bool,
    pub protected_ding_42: bool,
    pub supports_hybrid_toggle: bool,
    pub blocks_unlisted_semicolon: bool,
    pub(crate) ding_previous_mode: Option<CodeInputMode>,

    /// 《顶功·集萃》大小码集合与逐位模板规则。
    pub ding_rule: DingRule,

    /// 纯形码空码动作策略。
    pub empty_action: EmptyCodeAction,
}

impl CodeScheme {
    /// 规则全关的方案；按已知内置 ID 预设能力标志默认值，自定义衍生方案可直接覆写。
    pub fn new(key: impl Into<String>, table: CodeTable) -> Self {
        let key = key.into();
        let (
            standard_two_key_ding,
            protected_ding_42,
            supports_hybrid_toggle,
            blocks_unlisted_semicolon,
        ) = (
            key == "yima",
            matches!(key.as_str(), "yima_easy" | "yima_yi"),
            false,
            matches!(key.as_str(), "yima_easy" | "yima_easy_fixed3"),
        );
        Self {
            key,
            code_length: table.full_code_len(),
            table,
            alternate_table: None,
            auto_commit: false,
            top: false,
            mixed_auto_commit: false,
            mixed_top: false,
            wubi_phrases: false,
            show_code: false,
            clear_on_empty: false,
            fixed_closed_loop_top: false,
            input_mode: CodeInputMode::Auto,
            toggle_ding_mode: false,
            ding_42: false,
            standard_two_key_ding,
            protected_ding_42,
            supports_hybrid_toggle,
            blocks_unlisted_semicolon,
            ding_previous_mode: None,
            ding_rule: DingRule::default(),
            empty_action: EmptyCodeAction::Keep,
        }
    }

    /// 从四二顶的主表装入独立三定表，再通过 set_input_mode 选择生效表。
    pub fn set_fixed3_table(&mut self, table: CodeTable) {
        assert_ne!(self.input_mode, CodeInputMode::Fixed3);
        self.alternate_table = Some(table);
    }

    pub fn set_input_mode(&mut self, mode: CodeInputMode) {
        if (self.input_mode == CodeInputMode::Fixed3) != (mode == CodeInputMode::Fixed3)
            && let Some(alternate) = &mut self.alternate_table
        {
            std::mem::swap(&mut self.table, alternate);
        }
        self.input_mode = mode;
    }

    /// 该键是否属于当前形码方案的有效编码键（含码表扩展键与 `ding_rule` 大小码集合中的所有 30+ 键符号）。
    pub fn uses_code_key(&self, c: char) -> bool {
        let c = c.to_ascii_lowercase();
        if !c.is_ascii_graphic() || c.is_ascii_digit() {
            return false;
        }
        self.table.accepts_key(c)
            || self.ding_rule.major_keys.contains(c)
            || self.ding_rule.minor_keys.contains(c)
    }

    /// 是否在非字母扩展编码键中声明了 `c`（码表自身含该键，或用户在 `ding_rule` 大小码集合中显式纳入）。
    pub fn uses_extra_code_key(&self, c: char) -> bool {
        let c = c.to_ascii_lowercase();
        !c.is_ascii_alphabetic()
            && c.is_ascii_graphic()
            && !c.is_ascii_digit()
            && (self.table.has_extra_key(c)
                || self.ding_rule.major_keys.contains(c)
                || self.ding_rule.minor_keys.contains(c))
    }

    pub fn standard_yima(&self) -> bool {
        self.standard_two_key_ding
            && self.input_mode == CodeInputMode::DingSet
            && self.ding_rule.category == DingCategory::TwoKey
            && self.ding_rule.pattern == "AUB*"
    }
    pub fn standard_yima_end(&self, code: &str) -> bool {
        code.len() >= 2
            && code
                .chars()
                .enumerate()
                .all(|(pos, c)| self.ding_rule.allows(pos, c))
    }
    pub fn ding_42_active(&self) -> bool {
        self.ding_42
            && self.protected_ding_42
            && self.input_mode == CodeInputMode::DingSet
            && self.ding_rule.category == DingCategory::Hybrid
            && self.ding_rule.pattern == "AUBB"
    }

    /// `WCA.3` / `DingKernel v2`：按规则形状自动推导顶功状态机能力，
    /// 使复制/改名后的自定义衍生方案与内置 `yima`/`yima_yi`/`yima_easy` 享有完全一致的能力。
    pub fn apply_ding_spec_capabilities(&mut self) {
        if self.input_mode == CodeInputMode::DingSet {
            if self.ding_rule.category == DingCategory::TwoKey && self.ding_rule.pattern == "AUB*" {
                self.standard_two_key_ding = true;
            }
            if self.ding_42
                && self.ding_rule.category == DingCategory::Hybrid
                && self.ding_rule.pattern == "AUBB"
            {
                self.protected_ding_42 = true;
                self.supports_hybrid_toggle = self.toggle_ding_mode;
            }
        }
    }

    /// `WCA.3` / `DingKernel v2`：统一检测顶功与定长形码（内置及自定义）中会导致规则静默失效、
    /// 漏键或与 `scheme.toml` 冲突的配置漂移并输出可读告警。
    pub fn diagnose_ding_config(&self) -> Vec<String> {
        let mut warnings = Vec::new();
        if matches!(
            self.input_mode,
            CodeInputMode::DingSet | CodeInputMode::DingNoPattern
        ) {
            if !self.top {
                warnings.push(
                    "顶功模式已启用但 top=false，字母顶字不会生效；请重新应用顶功预设或开启顶字。"
                        .to_owned(),
                );
            }
            if let Err(err) = self.ding_rule.validate_for_mode(self.input_mode) {
                warnings.push(format!("顶功规则校验失败：{err}"));
            }
            let rule = self.ding_rule.normalized();
            let mut missing = Vec::new();
            for c in 'a'..='z' {
                if !rule.major_keys.contains(c)
                    && !rule.minor_keys.contains(c)
                    && !self.table.lookup(&c.to_string(), 1).is_empty()
                {
                    missing.push(c);
                }
            }
            if !missing.is_empty() {
                let letters: String = missing.into_iter().collect();
                warnings.push(format!(
                    "顶功大小码集合缺少码表实际使用的首字母：{letters}（建议核对 user/config.toml 覆写）"
                ));
            }
        } else if let Some(fixed_len) = self.input_mode.fixed_len() {
            if self.code_length > 0 && self.code_length != fixed_len {
                warnings.push(format!(
                    "定长模式 {}（{fixed_len} 码）与方案默认满码长度 {len} 不一致；请核对 user/config.toml 中 [code.<id>].mode 覆写。",
                    self.input_mode.as_str(),
                    len = self.code_length
                ));
            }
            if self.top && self.input_mode != CodeInputMode::Fixed3 {
                warnings.push(format!(
                    "定长模式 {} 通常关闭字母顶字（top=false），当前为 top=true；若非刻意配置请检查 [code.<id>] 覆写。",
                    self.input_mode.as_str()
                ));
            }
        }
        warnings
    }

    /// 是否处于《顶功·集萃》无格式顶功（二三四混顶/小锋顶）模式。
    pub fn no_pattern_active(&self) -> bool {
        self.input_mode == CodeInputMode::DingNoPattern
            || (self.input_mode == CodeInputMode::DingSet
                && self.ding_rule.category == DingCategory::NoPattern)
    }

    /// 生效的满码长度（受 `fixed_3` / `fixed_4` 覆写）。
    pub fn effective_code_length(&self) -> usize {
        self.input_mode
            .fixed_len()
            .unwrap_or(self.code_length)
            .max(1)
    }

    /// 给候选标注的形码提示：单字取最长全码，2～10 字词按取码规则生成词码。
    pub fn hint_code(&self, text: &str) -> Option<String> {
        let mut chars = text.chars();
        let first = chars.next()?;
        if chars.next().is_none() {
            self.table.full_code(first).map(str::to_owned)
        } else {
            self.phrase_code(text)
        }
    }

    /// 按 86 五笔规则取 2～10 字词码。未声明规则或缺少单字编码时不造词。
    pub fn phrase_code(&self, text: &str) -> Option<String> {
        if !self.wubi_phrases {
            return None;
        }
        let codes = text
            .chars()
            .map(|character| self.table.full_code(character))
            .collect::<Option<Vec<_>>>()?;
        match codes.as_slice() {
            [first, second] => Some(format!("{}{}", first.get(..2)?, second.get(..2)?)),
            [first, second, third] => Some(format!(
                "{}{}{}",
                first.get(..1)?,
                second.get(..1)?,
                third.get(..2)?
            )),
            [first, second, third, .., last] if codes.len() <= 10 => Some(format!(
                "{}{}{}{}",
                first.get(..1)?,
                second.get(..1)?,
                third.get(..1)?,
                last.get(..1)?
            )),
            _ => None,
        }
    }

    /// 显式/引导造词用的词组取码：优先方案声明规则，否则按常见四码规则（前2+后2 / 1+1+2 / 1+1+1+末1）从全码推导，兼容逸码 V20 / 奕码 / 易码等两三码单字方案。
    pub fn derive_explicit_phrase_code(&self, text: &str) -> Option<String> {
        if let Some(code) = self.phrase_code(text) {
            return Some(code);
        }
        let codes = text
            .chars()
            .map(|character| self.table.full_code(character))
            .collect::<Option<Vec<_>>>()?;
        Self::compose_shape_phrase_code(&codes)
    }

    pub(crate) fn compose_shape_phrase_code(codes: &[&str]) -> Option<String> {
        match codes {
            [first, second] => Some(format!(
                "{}{}",
                Self::take_code_prefix(first, 2)?,
                Self::take_code_prefix(second, 2)?
            )),
            [first, second, third] => Some(format!(
                "{}{}{}",
                Self::take_code_prefix(first, 1)?,
                Self::take_code_prefix(second, 1)?,
                Self::take_code_prefix(third, 2)?
            )),
            [first, second, third, .., last] if codes.len() <= 10 => Some(format!(
                "{}{}{}{}",
                Self::take_code_prefix(first, 1)?,
                Self::take_code_prefix(second, 1)?,
                Self::take_code_prefix(third, 1)?,
                Self::take_code_prefix(last, 1)?
            )),
            _ => None,
        }
    }

    fn take_code_prefix(code: &str, max_bytes: usize) -> Option<&str> {
        let end = code.len().min(max_bytes);
        (!code.is_empty() && code.is_char_boundary(end)).then(|| &code[..end])
    }
}

#[cfg(test)]
mod tests {
    use super::CodeScheme;
    use yiime_dictionary::CodeTable;

    #[test]
    fn character_codes_generate_standard_wubi_phrase_codes() {
        let table = CodeTable::parse(
            "中\tkhk\t1\n国\tlgyi\t1\n青\tgef\t1\n简\ttujf\t1\n输\tlwgj\t1\n入\ttty\t1\n法\tifcy\t1\n华\twxfj\t1\n人\twwww\t1\n民\tnav\t1\n共\tawu\t1\n和\ttkg\t1\n",
        )
        .unwrap();
        let mut scheme = CodeScheme::new("wubi", table);
        scheme.wubi_phrases = true;
        assert_eq!(scheme.phrase_code("中国").as_deref(), Some("khlg"));
        assert_eq!(scheme.phrase_code("青简").as_deref(), Some("getu"));
        assert_eq!(scheme.phrase_code("输入法").as_deref(), Some("ltif"));
        assert_eq!(
            scheme.phrase_code("中华人民共和国").as_deref(),
            Some("kwwl")
        );
    }

    #[test]
    fn phrase_codes_use_full_character_codes_not_shortcuts() {
        let table = CodeTable::parse(
            "甲\ta\t100\n甲\tabcd\t10\n乙\tefgh\t10\n丙\tijkl\t10\n丁\tmnop\t10\n戊\tqrst\t10\n",
        )
        .unwrap();
        let mut scheme = CodeScheme::new("custom", table);
        assert_eq!(scheme.phrase_code("甲乙"), None);
        scheme.wubi_phrases = true;
        assert_eq!(scheme.phrase_code("甲乙").as_deref(), Some("abef"));
        assert_eq!(scheme.phrase_code("甲乙丙").as_deref(), Some("aeij"));
        assert_eq!(scheme.phrase_code("甲乙丙丁").as_deref(), Some("aeim"));
        assert_eq!(
            scheme.phrase_code("甲乙丙丁戊甲乙丙丁戊").as_deref(),
            Some("aeiq")
        );
        assert_eq!(scheme.phrase_code("甲"), None);
        assert_eq!(scheme.phrase_code("甲乙丙丁戊甲乙丙丁戊甲"), None);
        assert_eq!(scheme.phrase_code("甲？"), None);
    }
}

/// Trellis 三轴纯函数上屏判定结果（`WTD.1`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommitmentDecision {
    /// 保持在组句缓冲中等待用户继续输入或选词。
    Hold,
    /// 将当前首选顶出上屏（空码顶前字或模板越界顶前字）。
    CommitTop,
    /// 满码唯一自动上屏。
    CommitUnique,
    /// 空码自动清空当前缓冲。
    ClearEmpty,
}

/// Trellis 三轴纯函数上屏判定输入（`WTD.1`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommitmentInput {
    pub scope_len: usize,
    pub target_len: usize,
    pub hit_count: usize,
    pub exact_unique: bool,
    /// 同码存在更高优先级条目（全局/方案简码或自定义短语），严禁抢先自动上屏。
    pub has_higher_priority_override: bool,
    pub next_has_hits: bool,
    pub auto_commit: bool,
    pub empty_action: EmptyCodeAction,
}

/// 统一收敛「顶字 / 唯一满码直出 / 空码处理」的无副作用纯函数（`WTD.1`）。
pub fn resolve_commitment(input: CommitmentInput) -> CommitmentDecision {
    if input.scope_len == 0 {
        return CommitmentDecision::Hold;
    }
    if input.hit_count == 0 {
        return match input.empty_action {
            EmptyCodeAction::Clear => CommitmentDecision::ClearEmpty,
            EmptyCodeAction::CommitPrev => CommitmentDecision::CommitTop,
            EmptyCodeAction::Keep | EmptyCodeAction::Block => CommitmentDecision::Hold,
        };
    }
    if input.has_higher_priority_override {
        return CommitmentDecision::Hold;
    }
    if input.auto_commit && input.exact_unique && input.scope_len >= input.target_len {
        return CommitmentDecision::CommitUnique;
    }
    if !input.next_has_hits
        && input.empty_action == EmptyCodeAction::CommitPrev
        && input.scope_len >= input.target_len
    {
        return CommitmentDecision::CommitTop;
    }
    CommitmentDecision::Hold
}

/// Trellis 声明式顶功格局描述（`WTD.3`）：支持集合差代数与 `DingRule` 双向无损互转。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrammarSpec {
    pub category: DingCategory,
    pub alphabet: String,
    pub major_keys: String,
    pub minor_keys: String,
    pub pattern: String,
    pub max_len: usize,
    /// 连续求解预算：`0` 为纯顶功即时流，`1..N` 为允许按窗口 DP 联打。
    pub sentence_limit: usize,
    pub unique_auto_commit_len: usize,
    pub no_conflict_top: bool,
    pub forbid_minor_start: bool,
}

impl GrammarSpec {
    /// 集合差代数：`alphabet \ exclude`（小写去重保序）。
    pub fn set_diff(alphabet: &str, exclude: &str) -> String {
        let mut out = String::new();
        for ch in alphabet.chars() {
            let c = ch.to_ascii_lowercase();
            if c.is_ascii_graphic()
                && !exclude.chars().any(|e| e.to_ascii_lowercase() == c)
                && !out.contains(c)
            {
                out.push(c);
            }
        }
        out
    }

    pub fn from_ding_rule(rule: &DingRule, max_len: usize, sentence_limit: usize) -> Self {
        let norm = rule.normalized();
        let mut alphabet = norm.major_keys.clone();
        for c in norm.minor_keys.chars() {
            if !alphabet.contains(c) {
                alphabet.push(c);
            }
        }
        Self {
            category: norm.category,
            alphabet,
            major_keys: norm.major_keys,
            minor_keys: norm.minor_keys,
            pattern: norm.pattern,
            max_len,
            sentence_limit,
            unique_auto_commit_len: norm.unique_auto_commit_len,
            no_conflict_top: norm.no_conflict_top,
            forbid_minor_start: norm.forbid_minor_start,
        }
    }

    pub fn to_ding_rule(&self) -> DingRule {
        let minor = if self.minor_keys.is_empty()
            && !self.alphabet.is_empty()
            && self.category != DingCategory::NoPattern
        {
            Self::set_diff(&self.alphabet, &self.major_keys)
        } else {
            self.minor_keys.clone()
        };
        DingRule {
            category: self.category,
            major_keys: self.major_keys.clone(),
            minor_keys: minor,
            pattern: self.pattern.clone(),
            unique_auto_commit_len: self.unique_auto_commit_len,
            no_conflict_top: self.no_conflict_top,
            forbid_minor_start: self.forbid_minor_start,
        }
        .normalized()
    }
}

/// 统一形码规则造词编码器（`WAO.5`）：支持标准 2/3/4+ 字五笔规则及自定义位置规则（如 `Ca1+Cb1+Cc1+Cz1`）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UnityTableEncoder {
    /// 可选自定义 2/3/4+ 字规则（空时采用标准 `a1a2b1b2` / `a1b1c1c2` / `a1b1c1z1`）。
    pub rule_2: Option<String>,
    pub rule_3: Option<String>,
    pub rule_4: Option<String>,
}

impl UnityTableEncoder {
    pub fn standard() -> Self {
        Self::default()
    }

    /// 根据各字全码生成词组编码；支持 `a`/`b`/`c`/`z`（末字）与 `1`..`9`（码位）或 `e`（末码）规则。
    pub fn encode_phrase(&self, word_codes: &[&str]) -> Option<String> {
        if word_codes.len() < 2 || word_codes.iter().any(|c| c.is_empty()) {
            return None;
        }
        let default_rule = match word_codes.len() {
            2 => self.rule_2.as_deref().unwrap_or("Ca1+Ca2+Cb1+Cb2"),
            3 => self.rule_3.as_deref().unwrap_or("Ca1+Cb1+Cc1+Cc2"),
            _ => self.rule_4.as_deref().unwrap_or("Ca1+Cb1+Cc1+Cz1"),
        };
        let mut out = String::new();
        for token in default_rule.split('+') {
            let tok = token.trim().strip_prefix('C').unwrap_or(token.trim());
            let mut chars = tok.chars();
            let who = chars.next()?;
            let pos = chars.next()?;
            let word_idx = match who.to_ascii_lowercase() {
                'a' => 0,
                'b' => 1,
                'c' => 2,
                'd' => 3,
                'z' => word_codes.len() - 1,
                _ => return None,
            };
            let code = word_codes.get(word_idx)?;
            let ch = if pos.eq_ignore_ascii_case(&'e') {
                code.chars().last()
            } else if let Some(d) = pos.to_digit(10)
                && d >= 1
            {
                let idx = (d as usize) - 1;
                code.chars().nth(idx).or_else(|| code.chars().last())
            } else {
                return None;
            }?;
            out.push(ch);
        }
        (!out.is_empty()).then_some(out)
    }
}

/// Trellis 限时沙箱扩展钩子执行预算（`WAO.4`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrellisHookBudget {
    pub max_steps: usize,
    pub max_duration: std::time::Duration,
}

impl Default for TrellisHookBudget {
    fn default() -> Self {
        Self {
            max_steps: 64,
            max_duration: std::time::Duration::from_millis(2),
        }
    }
}

/// Trellis 限时沙箱扩展钩子执行结果（`WAO.4`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrellisHookOutcome {
    Applied(CommitmentDecision),
    Skipped,
    BudgetExceeded,
    Panicked,
}

/// 供方案扩展实现的无副作用顶功决策钩子；受步数、时长与 `catch_unwind` 三重沙箱隔离。
pub trait TrellisSandboxHook {
    fn evaluate(
        &self,
        input: CommitmentInput,
        steps_left: &mut usize,
    ) -> Option<CommitmentDecision>;
}

/// 执行带限时/限步/`catch_unwind` 隔离的 Trellis 决策：任何越界、超时或 panic 均无损回退纯函数 [`resolve_commitment`]。
pub fn resolve_commitment_with_hook(
    input: CommitmentInput,
    hook: Option<&dyn TrellisSandboxHook>,
    budget: TrellisHookBudget,
) -> (CommitmentDecision, TrellisHookOutcome) {
    let fallback = resolve_commitment(input);
    let Some(hook) = hook else {
        return (fallback, TrellisHookOutcome::Skipped);
    };
    if budget.max_steps == 0 || budget.max_duration.is_zero() {
        return (fallback, TrellisHookOutcome::BudgetExceeded);
    }
    let start = std::time::Instant::now();
    let mut steps_left = budget.max_steps;
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        hook.evaluate(input, &mut steps_left)
    }));
    match res {
        Err(_) => (fallback, TrellisHookOutcome::Panicked),
        Ok(_) if start.elapsed() > budget.max_duration || steps_left == 0 => {
            (fallback, TrellisHookOutcome::BudgetExceeded)
        }
        Ok(Some(decision)) => (decision, TrellisHookOutcome::Applied(decision)),
        Ok(None) => (fallback, TrellisHookOutcome::Skipped),
    }
}

#[cfg(test)]
mod trellis_tests {
    use super::*;

    #[test]
    fn resolve_commitment_respects_override_unique_and_empty_actions() {
        let base = CommitmentInput {
            scope_len: 4,
            target_len: 4,
            hit_count: 1,
            exact_unique: true,
            has_higher_priority_override: false,
            next_has_hits: false,
            auto_commit: true,
            empty_action: EmptyCodeAction::Keep,
        };
        assert_eq!(resolve_commitment(base), CommitmentDecision::CommitUnique);
        assert_eq!(
            resolve_commitment(CommitmentInput {
                has_higher_priority_override: true,
                ..base
            }),
            CommitmentDecision::Hold
        );
        assert_eq!(
            resolve_commitment(CommitmentInput {
                hit_count: 0,
                empty_action: EmptyCodeAction::Clear,
                ..base
            }),
            CommitmentDecision::ClearEmpty
        );
        assert_eq!(
            resolve_commitment(CommitmentInput {
                hit_count: 0,
                empty_action: EmptyCodeAction::CommitPrev,
                ..base
            }),
            CommitmentDecision::CommitTop
        );
    }

    #[test]
    fn wao5_unity_table_encoder_handles_standard_and_custom_rules() {
        let enc = UnityTableEncoder::standard();
        assert_eq!(
            enc.encode_phrase(&["abcd", "efgh"]).as_deref(),
            Some("abef")
        );
        assert_eq!(
            enc.encode_phrase(&["abcd", "efgh", "ijkl"]).as_deref(),
            Some("aeij")
        );
        assert_eq!(
            enc.encode_phrase(&["abcd", "efgh", "ijkl", "mnop", "qrst"])
                .as_deref(),
            Some("aeiq")
        );
        let custom = UnityTableEncoder {
            rule_2: Some("Ca1+Cze".to_owned()),
            ..UnityTableEncoder::default()
        };
        assert_eq!(
            custom.encode_phrase(&["abcd", "efgh"]).as_deref(),
            Some("ah")
        );
    }

    #[test]
    fn wao4_trellis_sandbox_hook_enforces_override_budget_and_panic_isolation() {
        struct OverrideHook;
        impl TrellisSandboxHook for OverrideHook {
            fn evaluate(
                &self,
                _input: CommitmentInput,
                steps_left: &mut usize,
            ) -> Option<CommitmentDecision> {
                *steps_left = steps_left.saturating_sub(1);
                Some(CommitmentDecision::CommitTop)
            }
        }
        struct GreedyHook;
        impl TrellisSandboxHook for GreedyHook {
            fn evaluate(
                &self,
                _input: CommitmentInput,
                steps_left: &mut usize,
            ) -> Option<CommitmentDecision> {
                *steps_left = 0;
                Some(CommitmentDecision::ClearEmpty)
            }
        }
        struct PanicHook;
        impl TrellisSandboxHook for PanicHook {
            fn evaluate(
                &self,
                _input: CommitmentInput,
                _steps_left: &mut usize,
            ) -> Option<CommitmentDecision> {
                panic!("boom");
            }
        }

        let base = CommitmentInput {
            scope_len: 4,
            target_len: 4,
            hit_count: 1,
            exact_unique: true,
            has_higher_priority_override: false,
            next_has_hits: false,
            auto_commit: true,
            empty_action: EmptyCodeAction::Keep,
        };
        let (d1, o1) =
            resolve_commitment_with_hook(base, Some(&OverrideHook), TrellisHookBudget::default());
        assert_eq!(
            (d1, o1),
            (
                CommitmentDecision::CommitTop,
                TrellisHookOutcome::Applied(CommitmentDecision::CommitTop)
            )
        );
        let (d2, o2) =
            resolve_commitment_with_hook(base, Some(&GreedyHook), TrellisHookBudget::default());
        assert_eq!(
            (d2, o2),
            (
                CommitmentDecision::CommitUnique,
                TrellisHookOutcome::BudgetExceeded
            )
        );
        let (d3, o3) =
            resolve_commitment_with_hook(base, Some(&PanicHook), TrellisHookBudget::default());
        assert_eq!(
            (d3, o3),
            (
                CommitmentDecision::CommitUnique,
                TrellisHookOutcome::Panicked
            )
        );
    }

    #[test]
    fn wbt1_alphabet_contract_enforces_30_key_cap_and_full_pinyin_purity() {
        let fp = AlphabetContract::full_pinyin();
        assert_eq!(fp.total_keys(), 26);
        assert_eq!(fp.extra_count(), 0);
        assert_eq!(fp.delimiter, "'");
        assert!(fp.contains_encoding('a'));
        assert!(!fp.contains_encoding(';'));

        // 全拼强隔离：即便误传入扩展符号也恒返回纯 26 键
        let fp_isolated =
            AlphabetContract::from_rime_triple(ActiveInputFamily::FullPinyin, "abc;,./", "", "'");
        assert_eq!(fp_isolated.total_keys(), 26);
        assert!(!fp_isolated.contains_encoding(';'));

        // 30 键形码：26 字母 + 4 扩展符号合法，第 5 个拦截并产出诊断
        let c30 =
            AlphabetContract::from_rime_triple(ActiveInputFamily::CodeOnly, "abc;,./", "a..z", "");
        assert_eq!(c30.total_keys(), 30);
        assert!(c30.is_valid());
        assert!(c30.contains_encoding(';'));
        assert!(!c30.contains_initial(';')); // 空闲出标点，组句参编码

        let c31 =
            AlphabetContract::from_rime_triple(ActiveInputFamily::CodeOnly, "abc;,./`", "", "");
        assert_eq!(c31.total_keys(), 30);
        assert!(!c31.is_valid());
        assert!(!c31.contains_encoding('`'));
        assert!(!c31.diagnostics.is_empty());
    }

    #[test]
    fn wbx5_yima_yi_presets_and_scheme_toml_cover_all_26_letters() {
        let full_alpha: std::collections::BTreeSet<char> = ('a'..='z').collect();
        for preset in BUILTIN_DING_PRESETS {
            let rule = preset.to_rule().normalized();
            assert!(
                rule.validate().is_ok(),
                "preset {} failed DingRule::validate",
                preset.id
            );
            let covered: std::collections::BTreeSet<char> = rule
                .major_keys
                .chars()
                .chain(rule.minor_keys.chars())
                .collect();
            assert_eq!(
                covered, full_alpha,
                "preset {} must cover all 26 ASCII letters without omission",
                preset.id
            );
            assert_eq!(
                rule.major_keys.len() + rule.minor_keys.len(),
                26,
                "preset {} must partition 26 letters with zero duplicates",
                preset.id
            );
        }
        let default_rule = DingRule::default().normalized();
        let default_covered: std::collections::BTreeSet<char> = default_rule
            .major_keys
            .chars()
            .chain(default_rule.minor_keys.chars())
            .collect();
        assert_eq!(default_covered, full_alpha);

        // Lock bundled yima_yi / yima_easy / yima_easy_fixed3 scheme.toml against regressing missing 'v'.
        for rel in [
            "../../data/schemes/yima_yi/scheme.toml",
            "../../data/schemes/yima_yi_fixed3/scheme.toml",
            "../../data/schemes/yima_easy/scheme.toml",
            "../../data/schemes/yima_easy_fixed3/scheme.toml",
        ] {
            let toml_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(rel);
            let raw =
                std::fs::read_to_string(&toml_path).unwrap_or_else(|e| panic!("read {rel}: {e}"));
            let mut major = String::new();
            let mut minor = String::new();
            for line in raw.lines() {
                if let Some(rest) = line.trim().strip_prefix("ding_major_keys")
                    && let Some(val) = rest.split('=').nth(1)
                {
                    major = val.trim().trim_matches('"').to_owned();
                } else if let Some(rest) = line.trim().strip_prefix("ding_minor_keys")
                    && let Some(val) = rest.split('=').nth(1)
                {
                    minor = val.trim().trim_matches('"').to_owned();
                }
            }
            let toml_covered: std::collections::BTreeSet<char> =
                major.chars().chain(minor.chars()).collect();
            assert_eq!(
                toml_covered, full_alpha,
                "{rel} must cover all 26 ASCII letters"
            );
            assert!(major.contains('v'), "{rel} major_keys must include 'v'");
        }
    }

    #[test]
    fn wca3_ding_spec_capabilities_and_drift_diagnostics() {
        let table = CodeTable::parse("测试\tvb\n").unwrap();
        let mut custom = CodeScheme::new("custom_yima_clone", table);
        custom.input_mode = CodeInputMode::DingSet;
        custom.ding_rule = DingRule {
            category: DingCategory::TwoKey,
            major_keys: "bcdfghjklmnpqrstwxyz".to_owned(), // 故意漏掉 v 与 a
            minor_keys: "eiou".to_owned(),
            pattern: "AUB*".to_owned(),
            unique_auto_commit_len: 0,
            no_conflict_top: false,
            forbid_minor_start: true,
        };
        custom.top = false;
        assert!(!custom.standard_yima());
        custom.apply_ding_spec_capabilities();
        assert!(custom.standard_yima());
        let warnings = custom.diagnose_ding_config();
        assert!(warnings.iter().any(|w| w.contains("top=false")));
        assert!(warnings.iter().any(|w| w.contains("v")));

        // 定长形码（内置/自定义 Fixed3/Fixed4/Fixed5）同样接受漂移与误开顶字诊断
        let fixed_table = CodeTable::parse("测试\tabcd\n").unwrap();
        let mut fixed = CodeScheme::new("custom_wubi_clone", fixed_table);
        fixed.code_length = 4;
        fixed.input_mode = CodeInputMode::Fixed5;
        fixed.top = true;
        let fixed_warnings = fixed.diagnose_ding_config();
        assert!(fixed_warnings.iter().any(|w| w.contains("fixed_5")));
        assert!(fixed_warnings.iter().any(|w| w.contains("top=true")));
    }
}
