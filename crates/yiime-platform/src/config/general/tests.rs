//! 输入键冲突前的合法性和用户配置范围。
use super::GeneralConfig;

#[test]
fn guide_keys_accept_only_a_single_ascii_punctuation_character() {
    let mut config = GeneralConfig::default();
    assert_eq!(config.symbol_guide_key(), Some('/'));
    assert_eq!(config.word_making_prefix().as_deref(), Some("``"));
    for invalid in ["", "//", "a", "／", "！"] {
        config.symbol_guide_key = invalid.to_owned();
        assert_eq!(config.symbol_guide_key(), None, "{invalid:?}");
    }
    for invalid_wm in ["", "a", "```", "／", "``a"] {
        config.word_making_key = invalid_wm.to_owned();
        assert_eq!(config.word_making_prefix(), None, "{invalid_wm:?}");
    }
    config.word_making_key = "``".to_owned();
    assert_eq!(config.word_making_prefix().as_deref(), Some("``"));
    config.word_making_key = "`".to_owned();
    assert_eq!(config.word_making_prefix().as_deref(), Some("`"));
    config.symbol_guide_key = " ! ".to_owned();
    assert_eq!(config.symbol_guide_key(), Some('!'));
}

#[test]
fn opacity_is_clamped_to_safe_range() {
    let low = GeneralConfig {
        glass_opacity: 0,
        ..GeneralConfig::default()
    };
    let high = GeneralConfig {
        glass_opacity: 100,
        ..GeneralConfig::default()
    };
    assert_eq!(low.glass_opacity(), 20);
    assert_eq!(high.glass_opacity(), 95);
}

#[test]
fn wbx7_mixed_respects_mixed_enabled_flag() {
    let mut cfg = GeneralConfig {
        scheme: "pinyin".to_owned(),
        code: "wubi86".to_owned(),
        mixed_enabled: false,
        ..GeneralConfig::default()
    };
    assert!(cfg.has_dual_axes());
    assert!(!cfg.mixed());
    assert_eq!(
        cfg.active_code(),
        None,
        "FP01: mixed_enabled=false must deactivate code axis"
    );
    cfg.mixed_enabled = true;
    assert!(cfg.mixed());
    assert_eq!(cfg.active_code().as_deref(), Some("wubi86"));
    cfg.scheme = "off".to_owned();
    cfg.mixed_enabled = false;
    assert_eq!(
        cfg.active_code().as_deref(),
        Some("wubi86"),
        "pure shape keeps code axis active"
    );
    cfg.scheme = "pinyin".to_owned();
    cfg.mixed_enabled = true;
    cfg.code = "off".to_owned();
    assert!(!cfg.mixed());
    cfg.mixed_code = "yima".to_owned();
    assert!(cfg.mixed());
}

#[test]
fn wbz2_settings_window_opacity_and_backdrop_defaults() {
    let def = GeneralConfig::default();
    assert_eq!(def.settings_backdrop, crate::SettingsBackdrop::Acrylic);
    assert_eq!(def.settings_tint, crate::SettingsTint::JadeGlass);
    assert_eq!(def.settings_opacity(), 78);
    let themed = GeneralConfig {
        settings_opacity: 0,
        ..GeneralConfig::default()
    };
    assert_eq!(themed.settings_opacity_for(true), 76);
    assert_eq!(themed.settings_opacity_for(false), 84);
    let clamped_low = GeneralConfig {
        settings_opacity: 10,
        ..GeneralConfig::default()
    };
    let clamped_high = GeneralConfig {
        settings_opacity: 120,
        ..GeneralConfig::default()
    };
    assert_eq!(clamped_low.settings_opacity(), 35);
    assert_eq!(clamped_high.settings_opacity(), 100);
}
