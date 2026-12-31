use std::fmt;

use serde::{Deserialize, Serialize};
use yiime_core::{AuxCodeMode, DelimiterSingleCharMode, ModeKeys};

use crate::scheme_manifest::SchemeOverlay;

use super::commit_key::{CommitKey, CommitKeys};
use super::highlight_keys::HighlightKeys;
use super::key_combo::KeyCombo;
use super::modifiers::Modifiers;
use super::quick_select::QuickSelectKeys;
use super::switch_key::SwitchKeys;
use super::{Config, PAGE_KEY_OPTIONS, PageKeys};

/// 配置文件 `[shortcut]` 分节：前缀模式键（Core 的 [`ModeKeys`]）加壳层的修饰键组合。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShortcutConfig {
    /// 表达式 / 问字模式键，键名与以前一样直接在分节下（`expression` / `question`）。
    #[serde(flatten)]
    pub mode: ModeKeys,

    /// 中 / 英切换键（Windows、Linux 用），可多选：`["shift", "control", "ctrl+alt+space"]`。详见 [`SwitchKeys`]。
    pub switch_mode: SwitchKeys,

    /// 候选高亮由 `↑` / `↓` 还是 `←` / `→` 移动（Windows 用）。详见 [`HighlightKeys`]。
    pub highlight_keys: HighlightKeys,

    /// 候选中额外启用 Ctrl + F / B / N / P / A / E 导航（macOS）。
    pub extra_candidate_navigation: bool,

    /// 切换当前中英模式的全 / 半角标点（macOS 只切中文模式的），空串禁用，例如 `ctrl+.`。
    #[serde(with = "super::optional_key_combo")]
    pub toggle_punctuation: Option<KeyCombo>,

    /// 主翻页键以外同时启用的符号键对（macOS、Windows）。
    pub extra_page_keys: PageKeys,

    /// 数字键配这些修饰键：上屏候选的第一个译词。
    pub translation: Modifiers,

    /// 数字键配这些修饰键：上屏候选的第二个译词（候选右侧有两个译词时）。
    pub translation_second: Modifiers,

    /// macOS：回车优先上屏高亮候选的第一条非中文译词；没有可用译词时仍走原回车逻辑。
    pub enter_translation: bool,

    /// 把应用里选中的文字译成学习语言（需要云服务开着）。
    pub translate_selection: KeyCombo,

    /// 组句中按需调用 AI（缺省 Ctrl+Alt+J，macOS 是 ⌃⌥J）。
    pub predict: KeyCombo,

    /// 没在打字时打开符号面板的翻译组（缺省 Ctrl+Alt+Y，macOS 是 ⌃⌥Y；需要云服务开着）。
    pub translate_panel: KeyCombo,

    /// 组句中按这个键，朗读当前高亮的候选；缺省不绑定，要在设置里或配置里显式指定才生效，空串关闭。
    #[serde(with = "super::optional_key_combo")]
    pub pronounce: Option<KeyCombo>,

    /// 呼出剪贴板面板（实验功能，Windows 用），见 [`super::ClipboardConfig`]。
    pub clipboard: KeyCombo,

    /// 在简体与上次用的繁体字形之间切换（Windows 用），空串禁用（缺省），例如 `ctrl+shift+f`。
    /// 缺省不开：只要逸码是当前输入法，这个组合在所有应用里都会被拿走，编辑器的「在文件中查找」也用它。
    #[serde(with = "super::optional_key_combo")]
    pub toggle_traditional: Option<KeyCombo>,

    /// 组句中切换单字模式（Windows 用，#848）：候选只留单字，再按一次恢复，上屏完自动回到正常候选。
    /// 空串禁用。只在组句时拿走这个组合，没在打字时应用照常收到（缺省 Ctrl + D 不影响书签、复制行）。
    #[serde(with = "super::optional_key_combo")]
    pub single_chars: Option<KeyCombo>,

    /// 组句中按词跳（macOS、Windows 用）：首选整句的第一个词先定下来，候选换成从下一个词起的，改长句中间的词不用挪光标。
    /// 空串禁用。只在组句时拿走这个组合（缺省 Ctrl + V，没在打字时照常粘贴）。
    #[serde(with = "super::optional_key_combo")]
    pub next_word: Option<KeyCombo>,

    /// 组句中按 `Ctrl + 字母`（macOS 为 `⌃ + 字母`）将光标跳到对应首字母的音节前（macOS、Windows 用）。
    /// 缺省开；已启用的显式组合键（单字模式、按词跳、Emacs 候选键等）优先；未匹配到音节时交还应用。
    pub syllable_jump: bool,

    /// 以词定字（Windows 用）：组句中按下取高亮候选的第一个字，带 Shift 取最后一个字。
    /// 缺省关（空串）：这是要额外记的组合键，不给用户硬塞。不能与翻页键撞。
    #[serde(with = "super::optional_key_combo")]
    pub pick_char: Option<KeyCombo>,

    /// 以词定字内置键对（与翻页键内置选项相同：`""` 关闭 / `"[]"` / `",."` / `"-="`），
    /// 前键取首字、后键取尾字；不能与当前翻页键冲突。
    pub pick_char_keys: PickCharKeys,

    /// 组句时上屏高亮候选的键（Windows、Linux 用），缺省不带 Shift 的空格。详见 [`CommitKey`]。
    pub commit_candidate: CommitKey,

    /// 组句时原样上屏敲的字母的键（Windows、Linux 用），缺省不带 Shift 的回车。
    pub commit_raw: CommitKey,

    /// 组句时直接上屏当前页第 2 个候选的符号键（如 `;`），空串关闭（缺省）。
    #[serde(with = "super::quick_select::serde_key")]
    pub select_second: Option<char>,

    /// 组句时直接上屏当前页第 3 个候选的符号键（如 `'`），空串关闭（缺省）。
    #[serde(with = "super::quick_select::serde_key")]
    pub select_third: Option<char>,

    /// 手动排序（Super Sequence）：前移、后移、恢复默认、置顶，空串禁用对应动作。
    #[serde(with = "super::optional_key_combo")]
    pub sequence_forward: Option<KeyCombo>,
    #[serde(with = "super::optional_key_combo")]
    pub sequence_backward: Option<KeyCombo>,
    #[serde(with = "super::optional_key_combo")]
    pub sequence_reset: Option<KeyCombo>,
    #[serde(with = "super::optional_key_combo")]
    pub sequence_pin: Option<KeyCombo>,

    /// 字集过滤快捷键（大字集 / 小字集切换，默认 `ctrl+g`，空串禁用）。
    #[serde(with = "super::optional_key_combo")]
    pub charset_filter: Option<KeyCombo>,

    /// 一键轮切输入方案快捷键（借鉴小小 `switch=CTRL_SHIFT_H`，默认 `ctrl+shift+h`，空串禁用）。
    #[serde(with = "super::optional_key_combo")]
    pub switch_scheme: Option<KeyCombo>,

    /// 逆序切换上一个输入方案快捷键（可选，默认未绑定）。
    #[serde(default, with = "super::optional_key_combo")]
    pub switch_scheme_prev: Option<KeyCombo>,

    /// 返回上一套已生效输入方案快捷键（按历史切换，可选，默认未绑定）。
    #[serde(default, with = "super::optional_key_combo")]
    pub switch_scheme_back: Option<KeyCombo>,

    /// 悬浮状态条显隐切换快捷键（默认 `ctrl+shift+l`，空串禁用）。
    #[serde(with = "super::optional_key_combo")]
    pub toggle_status_bar: Option<KeyCombo>,

    /// 组句态左右 Shift 独立选第 2 / 第 3 候选（借鉴小小 `select=LSHIFT RSHIFT`，缺省关）。
    #[serde(default)]
    pub shift_quick_select: bool,

    /// 显式造词快捷键（缺省 `shift+space`，把暂存区前面选过的字与当前高亮候选合词入库）。
    #[serde(with = "super::optional_key_combo")]
    pub commit_make_word: Option<KeyCombo>,

    /// 顶功 42顶 ↔ 3定 热切换快捷键（缺省 `ctrl+shift+d`，仅激活形码方案时生效）。
    #[serde(
        default = "default_toggle_ding_mode",
        with = "super::optional_key_combo"
    )]
    pub toggle_ding_mode: Option<KeyCombo>,

    /// 精确删除当前高亮的个人形码词；空串关闭，缺省 Ctrl+Shift+S。
    #[serde(
        default = "default_delete_user_code_word",
        with = "super::optional_key_combo"
    )]
    pub delete_user_code_word: Option<KeyCombo>,
}

const fn default_delete_user_code_word() -> Option<KeyCombo> {
    Some(KeyCombo::DELETE_USER_CODE_WORD_DEFAULT)
}

const fn default_toggle_ding_mode() -> Option<KeyCombo> {
    Some(KeyCombo::TOGGLE_DING_MODE_DEFAULT)
}

impl Default for ShortcutConfig {
    fn default() -> Self {
        // Windows 上 Alt+数字被系统当菜单快捷键截走（TSF 收不到），译词键缺省用 Ctrl；macOS 用 Option。
        #[cfg(windows)]
        let (translation, translation_second) = (Modifiers::CONTROL, Modifiers::SHIFT_CONTROL);
        #[cfg(not(windows))]
        let (translation, translation_second) = (Modifiers::OPTION, Modifiers::SHIFT_OPTION);
        #[cfg(not(any(windows, target_os = "macos")))]
        let translate_selection = KeyCombo {
            modifiers: Modifiers {
                option: true,
                shift: true,
                ..Modifiers::default()
            },
            key: 't',
        };
        #[cfg(any(windows, target_os = "macos"))]
        let translate_selection = KeyCombo::TRANSLATE_DEFAULT;
        Self {
            mode: ModeKeys::default(),
            switch_mode: SwitchKeys::default(),
            highlight_keys: HighlightKeys::UpDown,
            extra_candidate_navigation: false,
            toggle_punctuation: None,
            extra_page_keys: PageKeys::default(),
            translation,
            translation_second,
            enter_translation: false,
            translate_selection,
            predict: KeyCombo::PREDICT_DEFAULT,
            translate_panel: KeyCombo::TRANSLATE_PANEL_DEFAULT,
            pronounce: None,
            clipboard: KeyCombo::CLIPBOARD_DEFAULT,
            toggle_traditional: None,
            single_chars: Some(KeyCombo::SINGLE_CHARS_DEFAULT),
            next_word: Some(KeyCombo::NEXT_WORD_DEFAULT),
            syllable_jump: true,
            pick_char: None,
            pick_char_keys: PickCharKeys::Off,
            commit_candidate: CommitKey::SPACE,
            commit_raw: CommitKey::ENTER,
            select_second: None,
            select_third: None,
            sequence_forward: Some(KeyCombo::SEQUENCE_FORWARD_DEFAULT),
            sequence_backward: Some(KeyCombo::SEQUENCE_BACKWARD_DEFAULT),
            sequence_reset: Some(KeyCombo::SEQUENCE_RESET_DEFAULT),
            sequence_pin: Some(KeyCombo::SEQUENCE_PIN_DEFAULT),
            charset_filter: Some(KeyCombo::CHARSET_FILTER_DEFAULT),
            switch_scheme: Some(KeyCombo::SWITCH_SCHEME_DEFAULT),
            switch_scheme_prev: None,
            switch_scheme_back: None,
            toggle_status_bar: Some(KeyCombo::TOGGLE_STATUS_BAR_DEFAULT),
            shift_quick_select: false,
            commit_make_word: Some(KeyCombo::COMMIT_MAKE_WORD_DEFAULT),
            toggle_ding_mode: Some(KeyCombo::TOGGLE_DING_MODE_DEFAULT),
            delete_user_code_word: default_delete_user_code_word(),
        }
    }
}

/// 以词定字内置键对（与 `PAGE_KEY_OPTIONS` 一致，支持 `Copy` 并以字符串落盘）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PickCharKeys {
    #[default]
    Off,
    Brackets,
    CommaPeriod,
    MinusEqual,
}

impl PickCharKeys {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "",
            Self::Brackets => "[]",
            Self::CommaPeriod => ",.",
            Self::MinusEqual => "-=",
        }
    }

    pub fn pair(self) -> Option<(char, char)> {
        match self {
            Self::Off => None,
            Self::Brackets => Some(('[', ']')),
            Self::CommaPeriod => Some((',', '.')),
            Self::MinusEqual => Some(('-', '=')),
        }
    }
}

impl Serialize for PickCharKeys {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for PickCharKeys {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        Ok(match s.trim() {
            "[]" => Self::Brackets,
            ",." => Self::CommaPeriod,
            "-=" => Self::MinusEqual,
            _ => Self::Off,
        })
    }
}

impl ShortcutConfig {
    /// 以词定字的内置键对（前键取首字、后键取尾字），仅接受 `PAGE_KEY_OPTIONS` 中的项。
    pub fn pick_char_pair(&self) -> Option<(char, char)> {
        self.pick_char_keys.pair()
    }
    /// 两个上屏键；配成同一个键时退回缺省，不做一半（读手改的配置用，设置程序录的时候就不让撞）。
    pub fn commit_keys(&self) -> CommitKeys {
        if self.commit_candidate == self.commit_raw {
            CommitKeys::default()
        } else {
            CommitKeys {
                candidate: self.commit_candidate,
                raw: self.commit_raw,
            }
        }
    }

    /// 组句时快速选第 2 / 第 3 个候选的符号键；两项配成同一个键时一并失效，避免歧义。
    pub fn quick_select_keys(&self) -> QuickSelectKeys {
        if self.select_second.is_some() && self.select_second == self.select_third {
            QuickSelectKeys::default()
        } else {
            QuickSelectKeys {
                second: self.select_second,
                third: self.select_third,
            }
        }
    }

    /// 两组译词修饰键；两组相同或有一组为空时整个退回缺省，不做一半。
    pub fn translation_keys(&self) -> (Modifiers, Modifiers) {
        if self.translation == self.translation_second
            || self.translation.is_empty()
            || self.translation_second.is_empty()
        {
            let default = Self::default();
            (default.translation, default.translation_second)
        } else {
            (self.translation, self.translation_second)
        }
    }
}

/// 快捷键/单键冲突所处的作用域桶。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeyScope {
    /// 全局组合键（无论是否组句都会拦截，也会遮蔽同键位的组句组合键）。
    GlobalCombo,
    /// 仅在组句态拦截的组合键（含以词定字组合键与译词数字修饰键）。
    ComposingCombo,
    /// 组句态单字符或符号键对。
    ComposingChar,
    /// 非组句（空状态）单字符引导键与前缀模式键。
    EmptyStateKey,
}

/// 参与键位冲突检查的每一个配置项标识。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeyBinding {
    TranslateSelection,
    TranslatePanel,
    Clipboard,
    ToggleTraditional,
    TogglePunctuation,
    SwitchScheme,
    SwitchSchemePrev,
    SwitchSchemeBack,
    ToggleStatusBar,
    SwitchModeCtrlAltSpace,
    Predict,
    Pronounce,
    SingleChars,
    NextWord,
    PickChar,
    SequenceForward,
    SequenceBackward,
    SequenceReset,
    SequencePin,
    CharsetFilter,
    CommitMakeWord,
    SuperTipsToggle,
    Translation,
    TranslationSecond,
    PageKeys,
    ExtraPageKeys,
    AuxCodeKey,
    AuxCodeGatherKey,
    SingleCharDelimiter,
    SelectSecond,
    SelectThird,
    PickCharKeys,
    SuperTipsCommitKey,
    ToggleDingMode,
    DeleteUserCodeWord,
    CommitCandidate,
    CommitRaw,
    SymbolGuideKey,
    WordMakingKey,
    QuestionMark,
    ModeExpression,
    ModeQuestion,
}

/// 一次键位冲突记录：`primary` 优先级高于 `secondary`（运行时冲突时保留 `primary`，抑制 `secondary`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyConflict {
    pub scope: KeyScope,
    pub primary: KeyBinding,
    pub secondary: KeyBinding,
    pub key_label: String,
    pub from_overlay: bool,
}

impl fmt::Display for KeyConflict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "[{:?}] {:?} <-> {:?} ({}{})",
            self.scope,
            self.primary,
            self.secondary,
            self.key_label,
            if self.from_overlay { ", overlay" } else { "" }
        )
    }
}

fn shifted_combo(mut combo: KeyCombo) -> KeyCombo {
    combo.modifiers.shift = true;
    combo
}

fn combos_collide(a_id: KeyBinding, a: KeyCombo, b_id: KeyBinding, b: KeyCombo) -> bool {
    let eq =
        |x: KeyCombo, y: KeyCombo| x.virtual_key() == y.virtual_key() && x.modifiers == y.modifiers;
    if eq(a, b) {
        return true;
    }
    if a_id == KeyBinding::PickChar && eq(shifted_combo(a), b) {
        return true;
    }
    if b_id == KeyBinding::PickChar && eq(a, shifted_combo(b)) {
        return true;
    }
    false
}

fn single_symbol_char(raw: &str) -> Option<char> {
    let mut chars = raw.trim().chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if c.is_ascii_graphic() && !c.is_ascii_alphanumeric() => Some(c),
        _ => None,
    }
}

/// 纯函数键位冲突校验引擎：按作用域分桶（全局组合键 / 组句组合键 / 组句单键与键对 / 空态引导键）
/// 检查 `Config` 与可选 `SchemeOverlay` 中的全部键位绑定冲突。
pub fn validate_key_bindings(config: &Config, overlay: Option<&SchemeOverlay>) -> Vec<KeyConflict> {
    let mut conflicts = Vec::new();
    let shortcut = &config.shortcut;

    // 1. 全局组合键（GlobalCombo）
    let mut global_combos: Vec<(KeyBinding, KeyCombo)> = vec![
        (KeyBinding::TranslateSelection, shortcut.translate_selection),
        (KeyBinding::TranslatePanel, shortcut.translate_panel),
        (KeyBinding::Clipboard, shortcut.clipboard),
    ];
    if let Some(combo) = shortcut.toggle_traditional {
        global_combos.push((KeyBinding::ToggleTraditional, combo));
    }
    if let Some(combo) = shortcut.toggle_punctuation {
        global_combos.push((KeyBinding::TogglePunctuation, combo));
    }
    if let Some(combo) = shortcut.switch_scheme {
        global_combos.push((KeyBinding::SwitchScheme, combo));
    }
    if let Some(combo) = shortcut.switch_scheme_prev {
        global_combos.push((KeyBinding::SwitchSchemePrev, combo));
    }
    if let Some(combo) = shortcut.switch_scheme_back {
        global_combos.push((KeyBinding::SwitchSchemeBack, combo));
    }
    if let Some(combo) = shortcut.toggle_status_bar {
        global_combos.push((KeyBinding::ToggleStatusBar, combo));
    }
    if let Some(combo) = shortcut.toggle_ding_mode {
        global_combos.push((KeyBinding::ToggleDingMode, combo));
    }
    if shortcut.switch_mode.ctrl_alt_space {
        global_combos.push((
            KeyBinding::SwitchModeCtrlAltSpace,
            KeyCombo {
                modifiers: Modifiers {
                    option: true,
                    shift: false,
                    control: true,
                    command: false,
                },
                key: ' ',
            },
        ));
    }

    for i in 0..global_combos.len() {
        for j in (i + 1)..global_combos.len() {
            let (a_id, a) = global_combos[i];
            let (b_id, b) = global_combos[j];
            if combos_collide(a_id, a, b_id, b) {
                conflicts.push(KeyConflict {
                    scope: KeyScope::GlobalCombo,
                    primary: a_id,
                    secondary: b_id,
                    key_label: a.key_string(),
                    from_overlay: false,
                });
            }
        }
    }

    // 2. 组句态组合键（ComposingCombo）
    let mut composing_combos: Vec<(KeyBinding, KeyCombo)> =
        vec![(KeyBinding::Predict, shortcut.predict)];
    for (id, maybe) in [
        (KeyBinding::Pronounce, shortcut.pronounce),
        (KeyBinding::SingleChars, shortcut.single_chars),
        (KeyBinding::NextWord, shortcut.next_word),
        (KeyBinding::PickChar, shortcut.pick_char),
        (KeyBinding::SequenceForward, shortcut.sequence_forward),
        (KeyBinding::SequenceBackward, shortcut.sequence_backward),
        (KeyBinding::SequenceReset, shortcut.sequence_reset),
        (KeyBinding::SequencePin, shortcut.sequence_pin),
        (KeyBinding::CharsetFilter, shortcut.charset_filter),
        (KeyBinding::CommitMakeWord, shortcut.commit_make_word),
        (
            KeyBinding::DeleteUserCodeWord,
            shortcut.delete_user_code_word,
        ),
        (
            KeyBinding::SuperTipsToggle,
            config.super_tips.toggle_shortcut,
        ),
    ] {
        if let Some(combo) = maybe {
            composing_combos.push((id, combo));
        }
    }

    for &(g_id, g_combo) in &global_combos {
        for &(c_id, c_combo) in &composing_combos {
            if combos_collide(g_id, g_combo, c_id, c_combo) {
                conflicts.push(KeyConflict {
                    scope: KeyScope::GlobalCombo,
                    primary: g_id,
                    secondary: c_id,
                    key_label: g_combo.key_string(),
                    from_overlay: false,
                });
            }
        }
    }

    for i in 0..composing_combos.len() {
        for j in (i + 1)..composing_combos.len() {
            let (a_id, a) = composing_combos[i];
            let (b_id, b) = composing_combos[j];
            if combos_collide(a_id, a, b_id, b) {
                conflicts.push(KeyConflict {
                    scope: KeyScope::ComposingCombo,
                    primary: a_id,
                    secondary: b_id,
                    key_label: a.key_string(),
                    from_overlay: false,
                });
            }
        }
    }

    // 没有 Ctrl/Alt/Win 的 Space 组合也可作为普通上屏键。用户显式设定了普通上屏时优先保留它。
    if let Some(combo) = shortcut.commit_make_word
        && combo.key == ' '
        && !combo.modifiers.control
        && !combo.modifiers.option
        && !combo.modifiers.command
    {
        let commit = CommitKey::Space {
            shift: combo.modifiers.shift,
        };
        let primary = if shortcut.commit_candidate == commit {
            Some(KeyBinding::CommitCandidate)
        } else if shortcut.commit_raw == commit {
            Some(KeyBinding::CommitRaw)
        } else {
            None
        };
        if let Some(primary) = primary {
            conflicts.push(KeyConflict {
                scope: KeyScope::ComposingCombo,
                primary,
                secondary: KeyBinding::CommitMakeWord,
                key_label: combo.key_string(),
                from_overlay: false,
            });
        }
    }

    // 译词修饰键 + 数字
    if !shortcut.translation.is_empty() && shortcut.translation == shortcut.translation_second {
        conflicts.push(KeyConflict {
            scope: KeyScope::ComposingCombo,
            primary: KeyBinding::Translation,
            secondary: KeyBinding::TranslationSecond,
            key_label: shortcut.translation.key(),
            from_overlay: false,
        });
    }
    let (first_trans, second_trans) = shortcut.translation_keys();
    for &(id, combo) in global_combos.iter().chain(composing_combos.iter()) {
        if combo.key.is_ascii_digit() {
            if combo.modifiers == first_trans {
                conflicts.push(KeyConflict {
                    scope: KeyScope::ComposingCombo,
                    primary: KeyBinding::Translation,
                    secondary: id,
                    key_label: combo.key_string(),
                    from_overlay: false,
                });
            } else if combo.modifiers == second_trans {
                conflicts.push(KeyConflict {
                    scope: KeyScope::ComposingCombo,
                    primary: KeyBinding::TranslationSecond,
                    secondary: id,
                    key_label: combo.key_string(),
                    from_overlay: false,
                });
            }
        }
    }

    // 3. 组句态单字符与键对（ComposingChar；WBR.4 / S04：先合并方案覆写后的翻页键与附加翻页键再统一校验冲突）
    let (page_keys, page_from_overlay) = overlay
        .and_then(|o| o.page_keys.as_deref())
        .and_then(|raw| {
            let mut chars = raw.trim().chars();
            match (chars.next(), chars.next(), chars.next()) {
                (Some(a), Some(b), None)
                    if a != b
                        && a.is_ascii_graphic()
                        && !a.is_ascii_alphanumeric()
                        && b.is_ascii_graphic()
                        && !b.is_ascii_alphanumeric() =>
                {
                    Some(((a, b), true))
                }
                _ => None,
            }
        })
        .unwrap_or_else(|| (config.general.page_keys(), false));
    let mut composing_chars: Vec<(KeyBinding, char, bool)> = vec![
        (KeyBinding::PageKeys, page_keys.0, page_from_overlay),
        (KeyBinding::PageKeys, page_keys.1, page_from_overlay),
    ];
    let (effective_extra_page, extra_from_overlay) =
        match overlay.and_then(|o| o.extra_page_keys.as_ref()) {
            Some(pairs) => {
                let mut merged = PageKeys::default();
                for pair in pairs {
                    merged = merged.with(pair.trim(), true);
                }
                (merged, true)
            }
            None => (shortcut.extra_page_keys, false),
        };
    for pair in PAGE_KEY_OPTIONS {
        if effective_extra_page.contains(pair) {
            for ch in pair.chars() {
                if ch != page_keys.0 && ch != page_keys.1 {
                    composing_chars.push((KeyBinding::ExtraPageKeys, ch, extra_from_overlay));
                }
            }
        }
    }

    if let Some(combo) = shortcut.pick_char {
        if combo.key == page_keys.0 || combo.key == page_keys.1 {
            conflicts.push(KeyConflict {
                scope: KeyScope::ComposingChar,
                primary: KeyBinding::PageKeys,
                secondary: KeyBinding::PickChar,
                key_label: combo.key.to_string(),
                from_overlay: page_from_overlay,
            });
        } else if effective_extra_page.step(combo.key).is_some() {
            conflicts.push(KeyConflict {
                scope: KeyScope::ComposingChar,
                primary: KeyBinding::ExtraPageKeys,
                secondary: KeyBinding::PickChar,
                key_label: combo.key.to_string(),
                from_overlay: extra_from_overlay,
            });
        }
    }

    // 辅码触发键与直接辅码聚拢键（支持 SchemeOverlay 覆盖 aux_enabled / aux_mode）
    let aux_enabled = overlay
        .and_then(|o| o.aux_enabled)
        .unwrap_or(config.aux_code.enabled);
    let aux_mode = match overlay
        .and_then(|o| o.aux_mode.as_deref())
        .map(|s| s.trim().to_ascii_lowercase())
    {
        Some(ref m) if m == "direct" => AuxCodeMode::Direct,
        Some(ref m) if m == "trigger" || m == "semicolon" => AuxCodeMode::Trigger,
        _ => config.general.aux_code_mode(),
    };
    match overlay.and_then(|o| o.aux_code_key.as_deref()) {
        Some(raw) if aux_enabled => {
            if let Some(ch) = single_symbol_char(raw) {
                composing_chars.push((KeyBinding::AuxCodeKey, ch, true));
            }
        }
        None if aux_enabled => {
            let ch = single_symbol_char(&config.general.aux_code_key)
                .unwrap_or_else(|| config.general.aux_code_key());
            composing_chars.push((KeyBinding::AuxCodeKey, ch, false));
        }
        _ => {}
    }
    if aux_enabled && aux_mode == AuxCodeMode::Direct {
        let configured = match overlay.and_then(|o| o.aux_code_gather_key.as_deref()) {
            Some(raw) if raw.trim().is_empty() => None,
            Some(raw) => single_symbol_char(raw),
            None => config.general.aux_code_gather_key(),
        };
        if let Some(ch) = configured {
            let from_overlay = overlay
                .and_then(|o| o.aux_code_gather_key.as_deref())
                .is_some();
            composing_chars.push((KeyBinding::AuxCodeGatherKey, ch, from_overlay));
        }
    }

    if shortcut.commit_candidate == shortcut.commit_raw {
        conflicts.push(KeyConflict {
            scope: KeyScope::ComposingChar,
            primary: KeyBinding::CommitCandidate,
            secondary: KeyBinding::CommitRaw,
            key_label: shortcut.commit_candidate.key_string(),
            from_overlay: false,
        });
    }
    if let CommitKey::Symbol(ch) = shortcut.commit_candidate {
        composing_chars.push((KeyBinding::CommitCandidate, ch, false));
    }
    if let CommitKey::Symbol(ch) = shortcut.commit_raw
        && shortcut.commit_raw != shortcut.commit_candidate
    {
        composing_chars.push((KeyBinding::CommitRaw, ch, false));
    }

    let (select_second, sec_from_overlay) = match overlay.and_then(|o| o.select_second.as_deref()) {
        Some(raw) => (single_symbol_char(raw), true),
        None => (shortcut.select_second, false),
    };
    if let Some(ch) = select_second {
        composing_chars.push((KeyBinding::SelectSecond, ch, sec_from_overlay));
    }
    let (select_third, thd_from_overlay) = match overlay.and_then(|o| o.select_third.as_deref()) {
        Some(raw) => (single_symbol_char(raw), true),
        None => (shortcut.select_third, false),
    };
    if let Some(ch) = select_third {
        composing_chars.push((KeyBinding::SelectThird, ch, thd_from_overlay));
    }

    let (pick_pair, pick_from_overlay) = match overlay.and_then(|o| o.pick_char_pair.as_deref()) {
        Some(raw) => {
            let mut cs = raw.trim().chars();
            let pair = match (cs.next(), cs.next(), cs.next()) {
                (Some(a), Some(b), None)
                    if a.is_ascii_punctuation() && b.is_ascii_punctuation() && a != b =>
                {
                    Some((a, b))
                }
                _ => None,
            };
            (pair, true)
        }
        None => (shortcut.pick_char_pair(), false),
    };
    if let Some((p0, p1)) = pick_pair {
        composing_chars.push((KeyBinding::PickCharKeys, p0, pick_from_overlay));
        composing_chars.push((KeyBinding::PickCharKeys, p1, pick_from_overlay));
    }

    if config.super_tips.enabled
        && let Some(ch) = config.super_tips.commit_key_char()
    {
        composing_chars.push((KeyBinding::SuperTipsCommitKey, ch, false));
    }

    if config.general.delimiter_single_char_first_mode() != DelimiterSingleCharMode::Off
        && let Some(ch) = single_symbol_char(&config.general.single_char_delimiter)
    {
        composing_chars.push((KeyBinding::SingleCharDelimiter, ch, false));
    }

    if let Some(ch) = config.general.word_making_key() {
        composing_chars.push((KeyBinding::WordMakingKey, ch, false));
    }

    for i in 0..composing_chars.len() {
        for j in (i + 1)..composing_chars.len() {
            let (a_id, a_ch, a_ov) = composing_chars[i];
            let (b_id, b_ch, b_ov) = composing_chars[j];
            if a_id == b_id || a_ch != b_ch {
                continue;
            }
            // `aux_code_key` 与 `single_char_delimiter` 默认共用 `;`，按设计共存（先触发辅码，其余情况前置单字）
            if matches!(
                (a_id, b_id),
                (KeyBinding::AuxCodeKey, KeyBinding::SingleCharDelimiter)
                    | (KeyBinding::SingleCharDelimiter, KeyBinding::AuxCodeKey)
            ) {
                continue;
            }
            conflicts.push(KeyConflict {
                scope: KeyScope::ComposingChar,
                primary: a_id,
                secondary: b_id,
                key_label: a_ch.to_string(),
                from_overlay: a_ov || b_ov,
            });
        }
    }

    // 4. 空状态引导键与前缀模式键（EmptyStateKey）
    let mut empty_keys: Vec<(KeyBinding, char)> = Vec::new();
    if let Some(ch) = config.general.symbol_guide_key() {
        empty_keys.push((KeyBinding::SymbolGuideKey, ch));
    }
    if let Some(ch) = config.general.word_making_key() {
        empty_keys.push((KeyBinding::WordMakingKey, ch));
    }
    if shortcut.mode.question_mark {
        empty_keys.push((KeyBinding::QuestionMark, '?'));
    }
    for i in 0..empty_keys.len() {
        for j in (i + 1)..empty_keys.len() {
            let (a_id, a_ch) = empty_keys[i];
            let (b_id, b_ch) = empty_keys[j];
            if a_ch == b_ch {
                conflicts.push(KeyConflict {
                    scope: KeyScope::EmptyStateKey,
                    primary: a_id,
                    secondary: b_id,
                    key_label: a_ch.to_string(),
                    from_overlay: false,
                });
            }
        }
    }
    if shortcut.mode.expression == shortcut.mode.question {
        conflicts.push(KeyConflict {
            scope: KeyScope::EmptyStateKey,
            primary: KeyBinding::ModeExpression,
            secondary: KeyBinding::ModeQuestion,
            key_label: shortcut.mode.expression.to_string(),
            from_overlay: false,
        });
    }

    conflicts
}

/// 当直辅「聚拢键」与「引导查符号」启用同一个按键（默认均为 `/`）时返回该键，供设置 UI 给出冲突提示。
pub fn gather_symbol_guide_conflict(config: &Config) -> Option<char> {
    if !config.aux_code.enabled || config.general.aux_code_mode() != AuxCodeMode::Direct {
        return None;
    }
    let gather = config.general.aux_code_gather_key()?;
    let symbol = config.general.symbol_guide_key()?;
    (gather == symbol).then_some(gather)
}

#[cfg(test)]
#[path = "shortcut_tests.rs"]
mod tests;
