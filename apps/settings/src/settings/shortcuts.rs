//! 快捷键页的「恢复默认」。

use yiime_platform::{GeneralConfig, KeyCombo, PAGE_KEY_OPTIONS, ShortcutConfig, SuperTipsConfig};

use super::Settings;
use crate::message::FieldId;
use crate::support::Feature;

impl Settings {
    /// 快捷键页的各项（含翻页键、模式键）单事务原子写回缺省（`WBR.4` / `S06`）；辅码触发键在「输入」页，不动。
    pub(super) fn reset_shortcuts(&mut self) {
        let defaults = ShortcutConfig::default();
        let super_tips_defaults = SuperTipsConfig::default();
        let general_defaults = GeneralConfig::default();
        let mut edits: Vec<(&'static str, &'static str, toml_edit::Value)> = vec![
            ("general", "page_keys", PAGE_KEY_OPTIONS[0].into()),
            (
                "shortcut",
                "expression",
                defaults.mode.expression.to_string().into(),
            ),
            (
                "shortcut",
                "question",
                defaults.mode.question.to_string().into(),
            ),
            (
                "shortcut",
                "question_mark",
                defaults.mode.question_mark.into(),
            ),
            ("shortcut", "translation", defaults.translation.key().into()),
            (
                "shortcut",
                "translation_second",
                defaults.translation_second.key().into(),
            ),
            (
                "shortcut",
                "translate_selection",
                defaults.translate_selection.key_string().into(),
            ),
            ("shortcut", "select_second", "".into()),
            ("shortcut", "select_third", "".into()),
            (
                "shortcut",
                "sequence_forward",
                defaults
                    .sequence_forward
                    .map_or_else(String::new, |combo| combo.key_string())
                    .into(),
            ),
            (
                "shortcut",
                "sequence_backward",
                defaults
                    .sequence_backward
                    .map_or_else(String::new, |combo| combo.key_string())
                    .into(),
            ),
            (
                "shortcut",
                "sequence_reset",
                defaults
                    .sequence_reset
                    .map_or_else(String::new, |combo| combo.key_string())
                    .into(),
            ),
            (
                "shortcut",
                "sequence_pin",
                defaults
                    .sequence_pin
                    .map_or_else(String::new, |combo| combo.key_string())
                    .into(),
            ),
            (
                "shortcut",
                "charset_filter",
                defaults
                    .charset_filter
                    .map_or_else(String::new, |combo| combo.key_string())
                    .into(),
            ),
            (
                "shortcut",
                "switch_scheme",
                defaults
                    .switch_scheme
                    .map_or_else(String::new, |combo| combo.key_string())
                    .into(),
            ),
            (
                "shortcut",
                "switch_scheme_prev",
                defaults
                    .switch_scheme_prev
                    .map_or_else(String::new, |combo| combo.key_string())
                    .into(),
            ),
            (
                "shortcut",
                "switch_scheme_back",
                defaults
                    .switch_scheme_back
                    .map_or_else(String::new, |combo| combo.key_string())
                    .into(),
            ),
            ("shortcut", "shift_quick_select", false.into()),
            (
                "shortcut",
                "commit_make_word",
                defaults
                    .commit_make_word
                    .map_or_else(String::new, |combo| combo.key_string())
                    .into(),
            ),
            (
                "shortcut",
                "toggle_ding_mode",
                defaults
                    .toggle_ding_mode
                    .map_or_else(String::new, |combo| combo.key_string())
                    .into(),
            ),
            (
                "super_tips",
                "toggle_shortcut",
                super_tips_defaults
                    .toggle_shortcut
                    .map_or_else(String::new, |combo| combo.key_string())
                    .into(),
            ),
            (
                "super_tips",
                "commit_key",
                super_tips_defaults.commit_key.into(),
            ),
            (
                "general",
                "symbol_guide_key",
                general_defaults.symbol_guide_key.into(),
            ),
            (
                "general",
                "word_making_key",
                general_defaults.word_making_key.into(),
            ),
        ];
        if Feature::EnterTranslation.here() {
            edits.push((
                "shortcut",
                "enter_translation",
                defaults.enter_translation.into(),
            ));
        }
        if Feature::CloudRequestControls.here() {
            edits.push(("shortcut", "predict", defaults.predict.key_string().into()));
        }
        if Feature::Pronounce.here() {
            edits.push((
                "shortcut",
                "pronounce",
                defaults
                    .pronounce
                    .map_or_else(String::new, |combo| combo.key_string())
                    .into(),
            ));
        }
        if Feature::TranslatePanel.here() {
            edits.push((
                "shortcut",
                "translate_panel",
                defaults.translate_panel.key_string().into(),
            ));
        }
        if Feature::HighlightKeys.here() {
            edits.push((
                "shortcut",
                "highlight_keys",
                defaults.highlight_keys.key().into(),
            ));
        }
        if Feature::ExtraCandidateNavigation.here() {
            edits.push((
                "shortcut",
                "extra_candidate_navigation",
                defaults.extra_candidate_navigation.into(),
            ));
        }
        if Feature::ExtraPageKeys.here() {
            edits.push((
                "shortcut",
                "extra_page_keys",
                toml_edit::Value::Array(toml_edit::Array::new()),
            ));
        }
        if Feature::TogglePunctuation.here() {
            edits.push(("shortcut", "toggle_punctuation", "".into()));
        }
        if Feature::ToggleTraditional.here() {
            edits.push(("shortcut", "toggle_traditional", "".into()));
        }
        if Feature::SingleChars.here() {
            edits.push((
                "shortcut",
                "single_chars",
                KeyCombo::SINGLE_CHARS_DEFAULT.key_string().into(),
            ));
        }
        if Feature::NextWord.here() {
            edits.push((
                "shortcut",
                "next_word",
                KeyCombo::NEXT_WORD_DEFAULT.key_string().into(),
            ));
        }
        if Feature::SyllableJump.here() {
            edits.push(("shortcut", "syllable_jump", defaults.syllable_jump.into()));
        }
        if Feature::PickChar.here() {
            edits.push(("shortcut", "pick_char", "".into()));
            edits.push(("shortcut", "pick_char_keys", "".into()));
        }
        if Feature::CommitKeys.here() {
            edits.push((
                "shortcut",
                "commit_candidate",
                defaults.commit_candidate.key_string().into(),
            ));
            edits.push((
                "shortcut",
                "commit_raw",
                defaults.commit_raw.key_string().into(),
            ));
        }
        if cfg!(windows) {
            edits.push((
                "shortcut",
                "clipboard",
                defaults.clipboard.key_string().into(),
            ));
            edits.push((
                "shortcut",
                "toggle_status_bar",
                defaults
                    .toggle_status_bar
                    .map_or_else(String::new, |combo| combo.key_string())
                    .into(),
            ));
            edits.push((
                "shortcut",
                "delete_user_code_word",
                defaults
                    .delete_user_code_word
                    .map_or_else(String::new, |combo| combo.key_string())
                    .into(),
            ));
        }
        if self.write_many(edits) {
            self.reset_field(FieldId::SuperTipsCommitKey);
        }
        self.recording = None;
    }
}
