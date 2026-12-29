//! 配置单键更新保留用户注释和无关字段，损坏输入不覆盖。
use super::Config;
use std::fs;

use crate::test_support::Scratch;

#[test]
fn single_setting_edit_keeps_the_rest_of_the_configuration() {
    let dirs = Scratch::new("config-edit");
    let path = dirs.0.join("config.toml");
    fs::write(
        &path,
        "# keep this header\n[general]\nlearning = true # edited value\nunknown = \"retained\" # retain comment\n",
    )
    .unwrap();
    Config::set_bool(&path, "general", "learning", false).unwrap();
    let source = fs::read_to_string(&path).unwrap();
    assert!(source.contains("# keep this header"));
    assert!(source.contains("learning = false # edited value"));
    assert!(source.contains("unknown = \"retained\" # retain comment"));
}

#[test]
fn refuses_to_rewrite_an_invalid_document() {
    let dirs = Scratch::new("config-invalid");
    let path = dirs.0.join("config.toml");
    let original = "[general\nlearning = !";
    fs::write(&path, original).unwrap();
    assert!(Config::set_bool(&path, "general", "learning", false).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
}

#[test]
fn arrays_and_scheme_switches_keep_inline_notes() {
    let dirs = Scratch::new("config-inline");
    let path = dirs.0.join("config.toml");
    fs::write(
        &path,
        "[general]\nscheme = \"pinyin\" # phonetic\ncode = \"off\" # shape\n[dictionaries]\ndisabled = [\"old\"] # dictionary list\n",
    )
    .unwrap();
    Config::set_array(&path, "dictionaries", "disabled", &["new"]).unwrap();
    Config::set_scheme_pair(&path, "none", "wubi86").unwrap();
    let source = fs::read_to_string(&path).unwrap();
    assert!(source.contains("disabled = [\"new\"] # dictionary list"));
    assert!(source.contains("scheme = \"none\" # phonetic"));
    assert!(source.contains("code = \"wubi86\" # shape"));
}

#[test]
fn settings_transaction_retains_comments_and_rejects_bad_edit_as_a_unit() {
    let dirs = Scratch::new("config-batch");
    let path = dirs.0.join("config.toml");
    fs::write(
        &path,
        "# header\n[general]\nlearning = true # keep comment\n[predict]\nenabled = true\nmodel = \"old\"\n[custom]\nextra = 42\n",
    )
    .unwrap();
    let edits = || {
        [
            ("general", "learning", false.into()),
            ("predict", "enabled", false.into()),
            ("predict", "model", "new".into()),
        ]
    };
    let config = Config::edit_and_load(&path, edits()).unwrap();
    assert!(!config.general.learning);
    assert!(!config.predict.enabled);
    assert_eq!(config.predict.model, "new");

    let saved = fs::read_to_string(&path).unwrap();
    assert!(saved.contains("# header"));
    assert!(saved.contains("learning = false # keep comment"));
    assert!(saved.contains("[custom]\nextra = 42"));

    let timestamp = fs::metadata(&path).unwrap().modified().unwrap();
    #[cfg(unix)]
    let inode = std::os::unix::fs::MetadataExt::ino(&fs::metadata(&path).unwrap());
    Config::edit_and_load(&path, edits()).unwrap();
    assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), timestamp);
    #[cfg(unix)]
    assert_eq!(
        std::os::unix::fs::MetadataExt::ino(&fs::metadata(&path).unwrap()),
        inode
    );

    assert!(
        Config::edit_and_load(
            &path,
            [
                ("predict", "model", "should-not-save".into()),
                ("predict", "enabled", "invalid-bool".into())
            ],
        )
        .is_err()
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), saved);
}

#[test]
#[ignore = "调试设置保存的本机耗时，不作 CI 性能门禁"]
fn benchmark_config_transaction_on_ding_preset() {
    use std::time::Instant;

    let dirs = Scratch::new("config-batch-bench");
    let old = dirs.0.join("old.toml");
    let new = dirs.0.join("new.toml");
    Config::write_template_if_missing(&old).unwrap();
    fs::copy(&old, &new).unwrap();

    const RUNS: usize = 24;
    let make_edits = |value: bool| {
        [
            ("mode", "ding_set".into()),
            ("ding_category", "two_key".into()),
            ("ding_major_keys", "aeu".into()),
            ("ding_minor_keys", "bcd".into()),
            ("ding_pattern", "AUBB".into()),
            ("unique_auto_commit_len", 3_i64.into()),
            ("no_conflict_top", value.into()),
            ("forbid_minor_start", (!value).into()),
        ]
    };
    let started = Instant::now();
    for round in 0..RUNS {
        for (key, value) in make_edits(round % 2 == 0) {
            Config::set_value(&old, "code.yima", key, value).unwrap();
            Config::load(&old).unwrap();
        }
    }
    let old_time = started.elapsed();
    let started = Instant::now();
    for round in 0..RUNS {
        Config::edit_and_load(
            &new,
            make_edits(round % 2 == 0)
                .into_iter()
                .map(|(key, value)| ("code.yima", key, value)),
        )
        .unwrap();
    }
    let new_time = started.elapsed();
    assert_eq!(
        fs::read_to_string(old).unwrap(),
        fs::read_to_string(new).unwrap()
    );
    eprintln!("Ding preset, {RUNS} runs: previous={old_time:?}, atomic batch={new_time:?}");
}

#[test]
fn legacy_endpoint_editor_revokes_only_when_the_service_changes() {
    let path = std::env::temp_dir().join(format!("yima-model-consent-{}.toml", std::process::id()));
    std::fs::write(
        &path,
        r#"[predict]
enabled = true
translation_enabled = true
local_service_enabled = true
base_url = "http://localhost:11434/v1"
model = "sample"
"#,
    )
    .unwrap();
    Config::set_value(&path, "predict", "base_url", "http://localhost:11434/v1").unwrap();
    let old = Config::load(&path).unwrap();
    assert!(old.predict.prediction_allowed());
    assert!(old.predict.translation_allowed());

    Config::set_value(&path, "predict", "model", "replacement").unwrap();
    let new = Config::load(&path).unwrap();
    assert_eq!(new.predict.model, "replacement");
    assert!(
        !new.predict.enabled
            && !new.predict.translation_enabled
            && !new.predict.local_service_enabled
    );
    let _ = std::fs::remove_file(path);
}

#[test]
fn effective_aux_code_key_and_deterministic_shape_preset() {
    let mut cfg = Config::default();
    assert_eq!(cfg.effective_aux_code_key(), ';');
    cfg.general.aux_code_key = "'".to_owned();
    assert_eq!(cfg.effective_aux_code_key(), ';');
    cfg.general.aux_code_key = ":".to_owned();
    assert_eq!(cfg.effective_aux_code_key(), ':');
    cfg.aux_code.separator = "/".to_owned();
    assert_eq!(cfg.effective_aux_code_key(), '/');

    cfg.general.learning = true;
    cfg.general.auto_frequency = true;
    cfg.auto_phrase.enabled = true;
    cfg.general.sentence_input = true;
    cfg.apply_deterministic_shape_preset();
    assert!(!cfg.general.learning);
    assert!(!cfg.general.auto_frequency);
    assert!(!cfg.auto_phrase.enabled);
    assert!(!cfg.general.sentence_input);
}

#[test]
fn wbx_wby_wbz_new_config_sections_and_primary_scheme_id_roundtrip() {
    let raw = r#"
[general]
scheme = "off"
code = "yima_yi"
mixed_enabled = false
shape_mix_tier = "yima_ding"
settings_backdrop = "translucent"
settings_opacity = 68
settings_tint = "system_accent"

[scheme_meta.yima_yi]
type_override = "shape"
display_label = "形·42顶"
personal_tags = ["主力", "顶功"]
show_type_on_switch = true
needs_confirm = true

[transient_popup]
show_mode_icon = true
show_scheme_toast = true
icon_duration_ms = 800
scheme_duration_ms = 1800
toast_position = "caret"
icon_style = "theme_text"
reduce_motion = true
"#;
    let cfg = Config::from_text(raw).unwrap();
    assert_eq!(
        cfg.primary_scheme_id(),
        yiime_ipc::protocol::PrimarySchemeId::Shape("yima_yi".into())
    );
    assert_eq!(cfg.general.shape_mix_tier, crate::ShapeMixTier::YimaDing);
    assert_eq!(
        cfg.general.settings_backdrop,
        crate::SettingsBackdrop::Translucent
    );
    assert_eq!(cfg.general.settings_opacity(), 68);
    assert_eq!(cfg.general.settings_tint, crate::SettingsTint::SystemAccent);
    assert!(cfg.is_scheme_needs_confirm("yima_yi"));
    assert_eq!(
        cfg.effective_scheme_display_label("yima_yi", "奕码"),
        "形·42顶"
    );
    assert_eq!(cfg.effective_scheme_display_label("wubi86", "五笔"), "五笔");
    assert_eq!(cfg.transient_popup.icon_duration_ms, 800);
    assert_eq!(cfg.transient_popup.scheme_duration_ms, 1800);
    assert_eq!(
        cfg.transient_popup.toast_position,
        crate::ToastPosition::Caret
    );
    assert_eq!(
        cfg.transient_popup.icon_style,
        crate::PopupIconStyle::ThemeText
    );
    assert!(cfg.transient_popup.reduce_motion);

    // 旧配置完全缺失新增节与字段时应平滑回退默认值
    let legacy = Config::from_text("[general]\nscheme = \"xiaohe\"\n").unwrap();
    assert_eq!(
        legacy.primary_scheme_id(),
        yiime_ipc::protocol::PrimarySchemeId::Phonetic("xiaohe".into())
    );
    assert_eq!(
        legacy.general.settings_backdrop,
        crate::SettingsBackdrop::Acrylic
    );
    assert_eq!(legacy.general.settings_opacity(), 78);
    assert_eq!(legacy.transient_popup.icon_duration_ms, 800);
    assert!(!legacy.is_scheme_needs_confirm("xiaohe"));
}
