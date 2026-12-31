use super::*;

#[test]
fn enter_translation_defaults_off_and_round_trips() {
    let old: ShortcutConfig = toml::from_str("expression = 'i'").unwrap();
    assert!(!old.enter_translation);
    for enabled in [false, true] {
        let config: ShortcutConfig =
            toml::from_str(&format!("enter_translation = {enabled}")).unwrap();
        let restored: ShortcutConfig = toml::from_str(&toml::to_string(&config).unwrap()).unwrap();
        assert_eq!(restored.enter_translation, enabled);
        assert_eq!(restored.commit_raw, old.commit_raw);
        assert_eq!(restored.commit_candidate, old.commit_candidate);
    }
    assert!(toml::from_str::<ShortcutConfig>("enter_translation = 'yes'").is_err());
}

#[test]
fn optional_punctuation_and_extra_page_keys_round_trip() {
    let default: ShortcutConfig = toml::from_str("").unwrap();
    assert_eq!(default.toggle_punctuation, None);
    assert_eq!(default.extra_page_keys.step('.'), None);
    let config: ShortcutConfig =
        toml::from_str("toggle_punctuation = 'ctrl+.'\nextra_page_keys = ['[]', ',.', '-=']")
            .unwrap();
    assert_eq!(config.toggle_punctuation.unwrap().key, '.');
    for key in ['[', ',', '-'] {
        assert_eq!(config.extra_page_keys.step(key), Some(-1));
    }
    for key in [']', '.', '='] {
        assert_eq!(config.extra_page_keys.step(key), Some(1));
    }
    let round_trip: ShortcutConfig = toml::from_str(&toml::to_string(&config).unwrap()).unwrap();
    assert_eq!(round_trip, config);
    assert_eq!(
        toml::from_str::<ShortcutConfig>("toggle_punctuation = ''")
            .unwrap()
            .toggle_punctuation,
        None
    );
    assert!(toml::from_str::<ShortcutConfig>("extra_page_keys = ['ab']").is_err());
    assert!(toml::from_str::<ShortcutConfig>("toggle_punctuation = 'ctrl+unknown'").is_err());
}

#[test]
fn traditional_shortcut_roundtrips_and_can_be_disabled() {
    let default: ShortcutConfig = toml::from_str("").unwrap();
    assert_eq!(default.toggle_traditional, None);
    for text in ["", "ctrl+shift+f", "ctrl+alt+g"] {
        let source = format!("toggle_traditional = {text:?}");
        let config: ShortcutConfig = toml::from_str(&source).unwrap();
        let restored: ShortcutConfig = toml::from_str(&toml::to_string(&config).unwrap()).unwrap();
        assert_eq!(restored.toggle_traditional, config.toggle_traditional);
        assert_eq!(config.toggle_traditional.is_none(), text.is_empty());
    }
    assert!(toml::from_str::<ShortcutConfig>("toggle_traditional = \"f\"").is_err());
}

#[test]
fn single_chars_shortcut_defaults_on_and_can_be_disabled() {
    let default: ShortcutConfig = toml::from_str("").unwrap();
    assert_eq!(default.single_chars, Some(KeyCombo::SINGLE_CHARS_DEFAULT));
    for text in ["", "ctrl+d", "ctrl+shift+d"] {
        let config: ShortcutConfig = toml::from_str(&format!("single_chars = {text:?}")).unwrap();
        let restored: ShortcutConfig = toml::from_str(&toml::to_string(&config).unwrap()).unwrap();
        assert_eq!(restored.single_chars, config.single_chars);
        assert_eq!(config.single_chars.is_none(), text.is_empty());
    }
}

#[test]
fn next_word_shortcut_defaults_to_ctrl_v_and_can_be_disabled() {
    let default: ShortcutConfig = toml::from_str("").unwrap();
    assert_eq!(default.next_word, Some(KeyCombo::NEXT_WORD_DEFAULT));
    assert!(default.syllable_jump);
    for text in ["", "ctrl+v", "ctrl+shift+j"] {
        let config: ShortcutConfig = toml::from_str(&format!("next_word = {text:?}")).unwrap();
        let restored: ShortcutConfig = toml::from_str(&toml::to_string(&config).unwrap()).unwrap();
        assert_eq!(restored.next_word, config.next_word);
        assert_eq!(config.next_word.is_none(), text.is_empty());
    }
    let off: ShortcutConfig = toml::from_str("syllable_jump = false").unwrap();
    assert!(!off.syllable_jump);
    let restored: ShortcutConfig = toml::from_str(&toml::to_string(&off).unwrap()).unwrap();
    assert!(!restored.syllable_jump);
}

#[test]
fn old_files_without_modifier_keys_still_parse_and_get_defaults() {
    // 缺省值分平台（Windows 用 Ctrl 系、其余用 Option 系），断言跟着平台的 Default 走
    let default = ShortcutConfig::default();
    let parsed: ShortcutConfig = toml::from_str("expression = \"i\"\n").unwrap();
    assert_eq!(parsed.mode.expression, 'i');
    assert_eq!(parsed.switch_mode, SwitchKeys::default());
    assert_eq!(
        parsed.translation_keys(),
        (default.translation, default.translation_second)
    );
    let same: ShortcutConfig =
        toml::from_str("translation = \"option\"\ntranslation_second = \"option\"\n").unwrap();
    assert_eq!(
        same.translation_keys(),
        (default.translation, default.translation_second)
    );
    let swapped: ShortcutConfig =
        toml::from_str("translation = \"control+option\"\ntranslation_second = \"option\"\n")
            .unwrap();
    assert_eq!(swapped.translation_keys().1, Modifiers::OPTION);
}

#[test]
fn switch_mode_parses_and_falls_back_to_the_platform_default() {
    let parsed: ShortcutConfig = toml::from_str("switch_mode = [\"ctrl\"]\n").unwrap();
    assert!(parsed.switch_mode.control && !parsed.switch_mode.shift);
    let off: ShortcutConfig = toml::from_str("switch_mode = \"none\"\n").unwrap();
    assert_eq!(off.switch_mode, crate::SwitchKeys::NONE);
    let missing: ShortcutConfig = toml::from_str("").unwrap();
    assert_eq!(missing.switch_mode, SwitchKeys::default());
}

#[test]
fn extra_candidate_navigation_defaults_and_round_trips() {
    let old: ShortcutConfig = toml::from_str("expression = 'i'").unwrap();
    assert!(!old.extra_candidate_navigation);
    for enabled in [false, true] {
        let config: ShortcutConfig =
            toml::from_str(&format!("extra_candidate_navigation = {enabled}")).unwrap();
        assert_eq!(config.extra_candidate_navigation, enabled);
        let restored: ShortcutConfig = toml::from_str(&toml::to_string(&config).unwrap()).unwrap();
        assert_eq!(restored.extra_candidate_navigation, enabled);
    }
    assert!(toml::from_str::<ShortcutConfig>("extra_candidate_navigation = 'yes'").is_err());
}

#[test]
fn highlight_keys_parses_and_defaults_to_updown() {
    let parsed: ShortcutConfig = toml::from_str("highlight_keys = \"leftright\"\n").unwrap();
    assert_eq!(parsed.highlight_keys, HighlightKeys::LeftRight);
    // 老配置没有这一项，行为保持以前：↑ / ↓ 移高亮
    let missing: ShortcutConfig = toml::from_str("").unwrap();
    assert_eq!(missing.highlight_keys, HighlightKeys::UpDown);
}

#[test]
fn quick_select_keys_default_off_round_trip_and_reject_conflicts() {
    let default: ShortcutConfig = toml::from_str("").unwrap();
    assert_eq!(default.select_second, None);
    assert_eq!(default.select_third, None);
    assert_eq!(default.quick_select_keys(), QuickSelectKeys::default());

    let config: ShortcutConfig =
        toml::from_str("select_second = \";\"\nselect_third = \"'\"\n").unwrap();
    let keys = config.quick_select_keys();
    assert_eq!(keys.slot(';'), Some(2));
    assert_eq!(keys.slot('\''), Some(3));
    assert_eq!(keys.offset(';'), Some(1));
    assert_eq!(keys.offset('\''), Some(2));
    assert_eq!(keys.slot(','), None);
    let restored: ShortcutConfig = toml::from_str(&toml::to_string(&config).unwrap()).unwrap();
    assert_eq!(restored.select_second, Some(';'));
    assert_eq!(restored.select_third, Some('\''));

    let clash: ShortcutConfig =
        toml::from_str("select_second = \";\"\nselect_third = \";\"\n").unwrap();
    assert_eq!(clash.quick_select_keys(), QuickSelectKeys::default());

    for bad in [
        "select_second = \"a\"",
        "select_second = \"2\"",
        "select_third = \";'\"",
    ] {
        assert!(toml::from_str::<ShortcutConfig>(bad).is_err(), "{bad}");
    }
}

#[test]
fn personal_code_word_deletion_defaults_resets_and_conflicts_are_distinct() {
    let mut config = crate::Config::default();
    assert_eq!(
        config.shortcut.delete_user_code_word,
        Some(KeyCombo::DELETE_USER_CODE_WORD_DEFAULT)
    );
    assert_ne!(
        config.shortcut.delete_user_code_word,
        config.shortcut.toggle_ding_mode
    );
    let parsed: crate::Config =
        toml::from_str("[shortcut]\ndelete_user_code_word = \"\"\n").unwrap();
    assert!(parsed.shortcut.delete_user_code_word.is_none());
    assert!(
        !"shift+s"
            .parse::<KeyCombo>()
            .unwrap()
            .valid_user_code_deletion()
    );

    config.shortcut.delete_user_code_word = config.shortcut.toggle_ding_mode;
    let conflicts = validate_key_bindings(&config, None);
    assert!(conflicts.iter().any(|conflict| {
        matches!(
            (conflict.primary, conflict.secondary),
            (KeyBinding::ToggleDingMode, KeyBinding::DeleteUserCodeWord)
                | (KeyBinding::DeleteUserCodeWord, KeyBinding::ToggleDingMode)
        )
    }));
}

#[test]
fn validate_key_bindings_accepts_defaults_even_with_aux_enabled() {
    let mut config = Config::default();
    assert!(validate_key_bindings(&config, None).is_empty());
    assert_eq!(config.shortcut.switch_scheme_prev, None);
    assert_eq!(config.shortcut.switch_scheme_back, None);
    config.aux_code.enabled = true;
    assert!(validate_key_bindings(&config, None).is_empty());
}

#[test]
fn validate_key_bindings_detects_scheme_prev_and_back_conflicts() {
    let mut config = Config::default();
    let clash: KeyCombo = "ctrl+shift+j".parse().unwrap();
    config.shortcut.switch_scheme_prev = Some(clash);
    config.shortcut.switch_scheme_back = Some(clash);
    let conflicts = validate_key_bindings(&config, None);
    assert!(conflicts.iter().any(|c| {
        c.scope == KeyScope::GlobalCombo
            && c.primary == KeyBinding::SwitchSchemePrev
            && c.secondary == KeyBinding::SwitchSchemeBack
    }));
}

#[test]
fn validate_key_bindings_detects_global_and_composing_combo_conflicts() {
    let mut config = Config::default();
    let clash: KeyCombo = "ctrl+shift+h".parse().unwrap();
    config.shortcut.switch_scheme = Some(clash);
    config.shortcut.toggle_traditional = Some(clash);
    config.shortcut.commit_make_word = Some(clash);
    config.super_tips.toggle_shortcut = Some(config.shortcut.single_chars.unwrap());
    config.shortcut.charset_filter = Some(config.shortcut.sequence_pin.unwrap());
    // PickChar with Shift collides with Shift+PickChar combo
    config.shortcut.pick_char = Some("ctrl+g".parse().unwrap());
    config.shortcut.sequence_forward = Some("ctrl+shift+g".parse().unwrap());
    // Digit combo colliding with translation modifier
    let (trans_mod, _) = config.shortcut.translation_keys();
    config.shortcut.sequence_backward = Some(KeyCombo {
        modifiers: trans_mod,
        key: '2',
    });

    let conflicts = validate_key_bindings(&config, None);
    assert!(conflicts.iter().any(|c| {
        c.scope == KeyScope::GlobalCombo
            && c.primary == KeyBinding::ToggleTraditional
            && c.secondary == KeyBinding::SwitchScheme
    }));
    assert!(conflicts.iter().any(|c| {
        c.scope == KeyScope::GlobalCombo
            && c.primary == KeyBinding::SwitchScheme
            && c.secondary == KeyBinding::CommitMakeWord
    }));
    assert!(conflicts.iter().any(|c| {
        c.scope == KeyScope::ComposingCombo
            && c.primary == KeyBinding::SingleChars
            && c.secondary == KeyBinding::SuperTipsToggle
    }));
    assert!(conflicts.iter().any(|c| {
        c.scope == KeyScope::ComposingCombo
            && c.primary == KeyBinding::SequencePin
            && c.secondary == KeyBinding::CharsetFilter
    }));
    assert!(conflicts.iter().any(|c| {
        c.scope == KeyScope::ComposingCombo
            && c.primary == KeyBinding::PickChar
            && c.secondary == KeyBinding::SequenceForward
    }));
    assert!(conflicts.iter().any(|c| {
        c.scope == KeyScope::ComposingCombo
            && c.primary == KeyBinding::Translation
            && c.secondary == KeyBinding::SequenceBackward
    }));
}

#[test]
fn validate_key_bindings_detects_composing_char_and_page_conflicts() {
    let mut config = Config::default();
    config.general.page_keys = ",.".to_owned();
    config.shortcut.extra_page_keys = PageKeys::default().with("-=", true);
    config.aux_code.enabled = true;
    config.general.aux_code_mode = "direct".to_owned();
    config.general.aux_code_gather_key = "-".to_owned();
    config.general.single_char_delimiter = "=".to_owned();
    config.shortcut.select_second = Some(',');
    config.shortcut.select_third = Some(',');
    config.shortcut.pick_char_keys = PickCharKeys::MinusEqual;
    config.shortcut.pick_char = Some("ctrl+.".parse().unwrap());
    config.shortcut.commit_candidate = CommitKey::Symbol('[');
    config.shortcut.commit_raw = CommitKey::Symbol('[');

    let conflicts = validate_key_bindings(&config, None);
    // SuperTipsCommitKey defaults to '.' which clashes with page_keys ",."
    assert!(conflicts.iter().any(|c| {
        c.scope == KeyScope::ComposingChar
            && c.primary == KeyBinding::PageKeys
            && c.secondary == KeyBinding::SuperTipsCommitKey
    }));
    assert!(conflicts.iter().any(|c| {
        c.scope == KeyScope::ComposingChar
            && c.primary == KeyBinding::PageKeys
            && c.secondary == KeyBinding::SelectSecond
    }));
    assert!(conflicts.iter().any(|c| {
        c.scope == KeyScope::ComposingChar
            && c.primary == KeyBinding::ExtraPageKeys
            && c.secondary == KeyBinding::AuxCodeGatherKey
    }));
    assert!(conflicts.iter().any(|c| {
        c.scope == KeyScope::ComposingChar
            && c.primary == KeyBinding::ExtraPageKeys
            && c.secondary == KeyBinding::SingleCharDelimiter
    }));
    assert!(conflicts.iter().any(|c| {
        c.scope == KeyScope::ComposingChar
            && c.primary == KeyBinding::ExtraPageKeys
            && c.secondary == KeyBinding::PickCharKeys
    }));
    assert!(conflicts.iter().any(|c| {
        c.scope == KeyScope::ComposingChar
            && c.primary == KeyBinding::PageKeys
            && c.secondary == KeyBinding::PickChar
    }));
    assert!(conflicts.iter().any(|c| {
        c.scope == KeyScope::ComposingChar
            && c.primary == KeyBinding::CommitCandidate
            && c.secondary == KeyBinding::CommitRaw
    }));
    assert!(conflicts.iter().any(|c| {
        c.scope == KeyScope::ComposingChar
            && c.primary == KeyBinding::SelectSecond
            && c.secondary == KeyBinding::SelectThird
    }));
}

#[test]
fn validate_key_bindings_buckets_empty_state_separately_and_applies_overlay() {
    let mut config = Config::default();
    config.general.symbol_guide_key = "`".to_owned();
    config.general.word_making_key = "`".to_owned();
    config.shortcut.mode.question_mark = true;

    let conflicts = validate_key_bindings(&config, None);
    assert!(conflicts.iter().any(|c| {
        c.scope == KeyScope::EmptyStateKey
            && c.primary == KeyBinding::SymbolGuideKey
            && c.secondary == KeyBinding::WordMakingKey
    }));

    // SymbolGuideKey = "/" (empty-state) does not clash with composing AuxCodeGatherKey = "/"
    config.general.symbol_guide_key = "/".to_owned();
    config.aux_code.enabled = true;
    config.general.aux_code_mode = "direct".to_owned();
    assert!(validate_key_bindings(&config, None).is_empty());

    // Clear aux_code_gather_key ("") disables gather lock and releases `/` without conflict
    let mut disabled_gather = config.clone();
    disabled_gather.aux_code.enabled = true;
    disabled_gather.general.aux_code_mode = "direct".to_owned();
    disabled_gather.general.aux_code_gather_key = String::new();
    assert_eq!(disabled_gather.general.aux_code_gather_key(), None);
    assert_eq!(gather_symbol_guide_conflict(&disabled_gather), None);

    // When both AuxCodeGatherKey and SymbolGuideKey are `/`, advisory conflict reports `/`
    let mut slash_clash = disabled_gather;
    slash_clash.general.aux_code_gather_key = "/".to_owned();
    slash_clash.general.symbol_guide_key = "/".to_owned();
    assert_eq!(gather_symbol_guide_conflict(&slash_clash), Some('/'));

    // SchemeOverlay introduces conflict when overriding select_second to '['
    let overlay = SchemeOverlay {
        select_second: Some("[".to_owned()),
        aux_code_key: Some("'".to_owned()),
        ..SchemeOverlay::default()
    };
    config.shortcut.select_third = Some('\'');
    let overlay_conflicts = validate_key_bindings(&config, Some(&overlay));
    assert!(overlay_conflicts.iter().any(|c| {
        c.from_overlay
            && c.primary == KeyBinding::PageKeys
            && c.secondary == KeyBinding::SelectSecond
    }));
    assert!(overlay_conflicts.iter().any(|c| {
        c.from_overlay
            && c.primary == KeyBinding::AuxCodeKey
            && c.secondary == KeyBinding::SelectThird
    }));

    // SchemeOverlay clearing global select_second resolves conflict
    config.shortcut.select_second = Some('[');
    config.shortcut.select_third = None;
    let clear_overlay = SchemeOverlay {
        select_second: Some(String::new()),
        ..SchemeOverlay::default()
    };
    assert!(validate_key_bindings(&config, Some(&clear_overlay)).is_empty());
}

#[test]
fn validate_key_bindings_detects_special_key_conflicts() {
    let mut config = Config::default();
    config.shortcut.single_chars = Some("ctrl+f5".parse().unwrap());
    config.shortcut.next_word = Some("control+f5".parse().unwrap());
    let conflicts = validate_key_bindings(&config, None);
    assert!(conflicts.iter().any(|c| {
        c.primary == KeyBinding::SingleChars
            && c.secondary == KeyBinding::NextWord
            && c.key_label == "control+f5"
    }));

    config.shortcut.next_word = Some("alt+home".parse().unwrap());
    assert!(
        validate_key_bindings(&config, None)
            .iter()
            .all(|c| c.secondary != KeyBinding::NextWord)
    );
}

#[test]
fn wbr4_s04_merged_overlay_page_keys_validates_aux_key() {
    let mut config = Config::default();
    config.general.page_keys = "[]".to_owned();
    config.aux_code.enabled = true;
    config.general.aux_code_key = ",".to_owned();

    // 全局翻页 `[]`、方案覆写翻页 `,.` 时，辅码设为 `,` 必须报冲突。
    let overlay_conflict = SchemeOverlay {
        page_keys: Some(",.".to_owned()),
        aux_code_key: Some(",".to_owned()),
        ..SchemeOverlay::default()
    };
    let conflicts = validate_key_bindings(&config, Some(&overlay_conflict));
    assert!(
        conflicts.iter().any(|c| c.from_overlay
            && (c.primary == KeyBinding::AuxCodeKey || c.secondary == KeyBinding::AuxCodeKey)),
        "expected aux_code_key conflict with merged overlay page_keys: {conflicts:?}"
    );

    // 设为已被覆写释放的 `[` 时应无冲突。
    let overlay_released = SchemeOverlay {
        page_keys: Some(",.".to_owned()),
        aux_code_key: Some("[".to_owned()),
        ..SchemeOverlay::default()
    };
    let ok = validate_key_bindings(&config, Some(&overlay_released));
    assert!(
        ok.iter()
            .all(|c| c.primary != KeyBinding::AuxCodeKey && c.secondary != KeyBinding::AuxCodeKey),
        "released `[` should not conflict: {ok:?}"
    );
}
