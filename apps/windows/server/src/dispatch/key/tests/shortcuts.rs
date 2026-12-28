//! 自动空格、自定义上屏键与发音快捷键测试。

use super::{compose, key, router};
use yiime_platform::protocol::{KeyModifiers, KeyOutcome};
use yiime_platform::{CommitKey, CommitKeys};

/// 自动空格：上屏汉字后接着打数字补空格；退格删掉那个字后不知道上文，不补。
#[test]
fn auto_space_follows_commits_and_backspace() {
    let mut router = router(5);
    router.handle(yiime_platform::protocol::ClientMessage::Privacy {
        session: yiime_platform::protocol::SessionId(1),
        private: false,
    });
    router.engine.set_auto_space(true);
    let normal = KeyModifiers::default();
    compose(&mut router, "ni", normal);
    assert_eq!(
        key(&mut router, 0x20, Some(' '), normal).1.as_deref(),
        Some("你")
    );
    let (outcome, commit, _) = key(&mut router, 0x33, Some('3'), normal);
    assert_eq!(
        (outcome, commit.as_deref()),
        (KeyOutcome::Consumed, Some(" 3"))
    );
    // 数字后面再打数字不补
    assert_eq!(
        key(&mut router, 0x34, Some('4'), normal).0,
        KeyOutcome::Passthrough
    );

    let mut router = super::router(5);
    router.handle(yiime_platform::protocol::ClientMessage::Privacy {
        session: yiime_platform::protocol::SessionId(1),
        private: false,
    });
    router.engine.set_auto_space(true);
    compose(&mut router, "ni", normal);
    key(&mut router, 0x20, Some(' '), normal);
    assert_eq!(
        key(&mut router, 0x08, None, normal).0,
        KeyOutcome::Passthrough
    );
    assert_eq!(
        key(&mut router, 0x33, Some('3'), normal).0,
        KeyOutcome::Passthrough
    );
}

/// 上屏键换过（`[shortcut] commit_candidate = "enter"`、`commit_raw = "shift+enter"`）：回车上屏高亮候选、
/// Shift + 回车原样上屏字母，让出去的空格组句中吃掉不做事；一个符号键也能当上屏键。
#[test]
fn rebound_commit_keys_commit_and_free_space_does_nothing() {
    let normal = KeyModifiers::default();
    let shift = KeyModifiers {
        shift: true,
        ..normal
    };
    let mut r = router(4);
    r.config.commit_keys = CommitKeys {
        candidate: CommitKey::ENTER,
        raw: CommitKey::Enter { shift: true },
    };
    compose(&mut r, "qq", normal);
    assert_eq!(key(&mut r, 0x0D, None, normal).1.as_deref(), Some("第1项"));
    compose(&mut r, "qq", normal);
    assert_eq!(key(&mut r, 0x0D, None, shift).1.as_deref(), Some("qq"));
    compose(&mut r, "qq", normal);
    let (outcome, commit, _) = key(&mut r, 0x20, Some(' '), normal);
    assert_eq!((outcome, commit), (KeyOutcome::Consumed, None));
    assert_eq!(r.engine.composition().text(), "qq");
    r.config.commit_keys.candidate = CommitKey::Symbol(';');
    assert_eq!(
        key(&mut r, 0xBA, Some(';'), normal).1.as_deref(),
        Some("第1项")
    );
}

#[test]
fn configured_pronounce_shortcut_reads_the_highlighted_candidate_without_touching_the_composition()
{
    let english = KeyModifiers {
        english_mode: true,
        ..KeyModifiers::default()
    };
    let more = KeyModifiers {
        ctrl: true,
        alt: true,
        win: true,
        ..KeyModifiers::default()
    };
    let ctrl_alt = KeyModifiers {
        ctrl: true,
        alt: true,
        ..KeyModifiers::default()
    };
    let mut r = router(4);
    r.handle(yiime_platform::protocol::ClientMessage::Privacy {
        session: yiime_platform::protocol::SessionId(1),
        private: false,
    });
    // 缺省不绑定，测试里显式绑上 Ctrl + Alt + P
    r.config.pronounce = Some("ctrl+alt+p".parse().unwrap());
    compose(&mut r, "hello", english);
    let candidate = r.current_frame().candidates.items[0].text.clone();
    assert_eq!(candidate, "hello");
    let (outcome, commit, frame) = key(&mut r, 0x50, Some('p'), ctrl_alt);
    assert_eq!((outcome, commit), (KeyOutcome::Consumed, None));
    assert_eq!(r.engine.composition().text(), "hello");
    // 候选窗口不受影响，高亮仍在第一个
    assert_eq!(r.highlight, 0);
    assert_eq!(frame.candidates.items[0].text, "hello");
    // 多按了 Win 不算这个快捷键，仍归应用
    assert_eq!(
        key(&mut r, 0x50, Some('p'), more).0,
        KeyOutcome::Passthrough
    );
}

#[test]
fn pronounce_shortcut_passes_through_without_a_composition_or_candidates() {
    let ctrl_alt = KeyModifiers {
        ctrl: true,
        alt: true,
        ..KeyModifiers::default()
    };
    let mut r = router(4);
    r.config.pronounce = Some("ctrl+alt+p".parse().unwrap());
    // 没在组句：不接管，按键照常归应用
    assert_eq!(
        key(&mut r, 0x50, Some('p'), ctrl_alt).0,
        KeyOutcome::Passthrough
    );
    // 组句里还没有候选：也不接管
    compose(&mut r, "z", KeyModifiers::default());
    assert_eq!(r.engine.composition().text(), "z");
    assert!(r.current_frame().candidates.items.is_empty());
    assert_eq!(
        key(&mut r, 0x50, Some('p'), ctrl_alt).0,
        KeyOutcome::Passthrough
    );
}

/// 二三候选直选键只在普通拼音组句里生效：辅码态里按它不选第 2 个候选。
#[test]
fn quick_select_keys_skip_aux_state() {
    let mut router = router(5);
    router.config.quick_select = yiime_platform::QuickSelectKeys {
        second: Some(','),
        third: Some('\''),
    };
    let normal = KeyModifiers::default();
    compose(&mut router, "qq", normal);
    assert_eq!(
        key(&mut router, 0xBC, Some(','), normal).1.as_deref(),
        Some("第2项")
    );
    compose(&mut router, "qq", normal);
    router.engine.enter_aux();
    assert_ne!(
        key(&mut router, 0xBC, Some(','), normal).1.as_deref(),
        Some("第2项")
    );
}

#[test]
fn idle_semicolon_symbol_lookup_uses_router_and_protects_existing_routes() {
    let root = std::env::temp_dir().join(
        format!(
            "yima-router-symbols-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        )
        .replace("(", "_")
        .replace(")", "_"),
    );
    std::fs::create_dir_all(&root).unwrap();
    let source = root.join("guide.yaml");
    std::fs::write(&source, "symbols:\n  ';jt': [ '→' ]\n").unwrap();
    yiime_core::import_shared_symbols(&source, &root).unwrap();
    let mut r = router(5);
    r.engine.set_symbol_guide_key(Some(';'));
    r.engine
        .apply_prepared_symbol_guide(yiime_core::PreparedSymbolGuide::load(&root));
    let mods = yiime_platform::protocol::KeyModifiers::default();
    key(&mut r, 0xba, Some(';'), mods);
    assert!(r.engine.in_symbol_guide());
    compose(&mut r, "jt", mods);
    assert_eq!(key(&mut r, 0x20, Some(' '), mods).1.as_deref(), Some("→"));
    // 主键盘 ; 在注音是音节键，不应被全局符号表抢占。
    r.engine.set_zhuyin_mode(true);
    key(&mut r, 0xba, Some(';'), mods);
    assert!(!r.engine.in_symbol_guide());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn symbol_guide_stays_intact_under_ding_shape_scheme() {
    let table = yiime_dictionary::CodeTable::parse("啊\ta\n吧\tb\n").unwrap();
    let mut scheme = yiime_core::CodeScheme::new("ding_test", table);
    scheme.ding_rule = yiime_core::DingRule {
        unique_auto_commit_len: 1,
        no_conflict_top: true,
        ..yiime_core::DingRule::default()
    };
    let mut r = router(5);
    r.engine
        .apply_prepared_symbol_guide(yiime_core::PreparedSymbolGuide::builtin());
    r.engine.set_code_scheme(Some(scheme));
    r.engine.set_symbol_guide_key(Some('/'));
    let mods = yiime_platform::protocol::KeyModifiers::default();
    key(&mut r, 0xbf, Some('/'), mods);
    assert!(r.engine.in_symbol_guide());
    let (_, committed, _) = key(&mut r, 0x42, Some('b'), mods);
    assert_eq!(committed, None);
    assert!(r.engine.in_symbol_guide());
}

#[test]
fn slash_digit_key_enters_guide_instead_of_committing_zero() {
    let root = std::env::temp_dir().join(format!("yima-slash-digit-server-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let source = root.join("guide.yaml");
    std::fs::write(
        &source,
        "'/0': ['零', '〇']\n'/1': ['①', '②']\n'/10': ['⑩']\n",
    )
    .unwrap();
    yiime_core::import_shared_symbols(&source, &root).unwrap();

    let mut r = router(5);
    r.engine
        .apply_prepared_symbol_guide(yiime_core::PreparedSymbolGuide::load(&root));
    r.engine.set_symbol_guide_key(Some('/'));
    let mods = yiime_platform::protocol::KeyModifiers::default();

    key(&mut r, 0xbf, Some('/'), mods);
    assert!(r.engine.in_symbol_guide());
    let (_, committed, frame) = key(&mut r, 0x31, Some('1'), mods);
    assert_eq!(committed, None, "按 /1 不能误上屏 /0 的首选“零”");
    assert_eq!(r.engine.composition().scope(), "/1");
    assert_eq!(
        frame
            .preedit
            .iter()
            .map(|s| s.text.as_str())
            .collect::<String>(),
        "/1"
    );
    assert_eq!(r.layout_candidate(0).unwrap().text, "①");
    assert_eq!(r.layout_candidate(1).unwrap().text, "②");

    // 按 Space 上屏 ①；若不切导航态下按没有 /12 的 2 则上屏 ②
    let (_, second_commit, _) = key(&mut r, 0x32, Some('2'), mods);
    assert_eq!(second_commit.as_deref(), Some("②"));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn symbols_yaml_half_shape_slash_never_hijacks_slash_digit_guide() {
    let root = std::env::temp_dir().join(format!("yima-test-symbols-yaml-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let yaml_path = root.join("symbols.yaml");
    let yaml = r#"
punctuator:
  half_shape:
    '/': ['/', '、', '÷']
  symbols:
    '/1': ['①', '②']
"#;
    std::fs::write(&yaml_path, yaml).unwrap();
    assert!(yiime_core::import_shared_symbols(&yaml_path, &root).unwrap() > 0);
    let mut r = router(5);
    r.engine
        .apply_prepared_symbol_guide(yiime_core::PreparedSymbolGuide::load(&root));
    r.engine.set_symbol_guide_key(Some('/'));
    r.engine.set_rime_punctuation(yaml);
    let mods = KeyModifiers::default();
    let (_, committed_slash, _) = key(&mut r, 0xbf, Some('/'), mods);
    assert_eq!(committed_slash, None);
    assert!(r.engine.in_symbol_guide());
    let (_, committed_one, _) = key(&mut r, 0x31, Some('1'), mods);
    assert_eq!(committed_one, None);
    assert_eq!(r.layout_candidate(0).unwrap().text, "①");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn backtick_six_route_reverse_and_double_backtick_word_making_work() {
    let dir = std::env::temp_dir().join(format!("yima-wh2-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut r = router(5);
    r.engine.with_user_words_yaml(&dir);
    r.handle(yiime_platform::protocol::ClientMessage::Privacy {
        session: yiime_platform::protocol::SessionId(1),
        private: false,
    });
    let mods = KeyModifiers::default();

    // 1. 单敲 ` 进反查预检；清空后单敲 ` + Space 还原标点
    let (o1, c1, _) = key(&mut r, 0xc0, Some('`'), mods);
    assert_eq!((o1, c1), (KeyOutcome::Consumed, None));
    assert!(r.engine.in_custom_reverse());
    let (_, c_sp, _) = key(&mut r, 0x20, Some(' '), mods);
    assert_eq!(c_sp.as_deref(), Some("·"));
    assert!(!r.composing());

    // 2. 输入 `` 两下切换引导造词，再敲 `` 取消
    key(&mut r, 0xc0, Some('`'), mods);
    key(&mut r, 0xc0, Some('`'), mods);
    assert!(r.engine.is_making_word());
    key(&mut r, 0xc0, Some('`'), mods);
    key(&mut r, 0xc0, Some('`'), mods);
    assert!(!r.engine.is_making_word());

    // 3. `y 独立拼音反查同时支持全拼词条与组字部件
    key(&mut r, 0xc0, Some('`'), mods);
    key(&mut r, 0x59, Some('y'), mods);
    key(&mut r, 0x51, Some('q'), mods);
    key(&mut r, 0x51, Some('q'), mods);
    assert_eq!(r.engine.composition().text(), "`yqq");
    assert!(!r.engine.composition().is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn compiled_keymap_routes_l4_and_protects_code_input() {
    let mut r = router(5);
    let mut cfg = yiime_platform::Config::default();
    cfg.general.page_keys = ",.".to_owned();
    cfg.general.single_char_delimiter = String::new();
    cfg.shortcut.select_second = Some(';');
    cfg.shortcut.select_third = Some('\'');
    cfg.shortcut.pick_char_keys = yiime_platform::PickCharKeys::Brackets;
    r.config = crate::dispatch::RouterConfig::from(&cfg);
    r.compiled_keymap = std::sync::Arc::new(yiime_core::CompiledKeymap::compile(
        &yiime_core::KeymapSpec {
            scheme_label: "test-l4".to_owned(),
            family: yiime_core::ActiveInputFamily::CodeOnly,
            code_keys: vec![','],
            page_keys: Some(r.config.page_keys),
            select_second: r.config.quick_select.second,
            select_third: r.config.quick_select.third,
            pick_char_pair: r.config.pick_char_pair,
            ..yiime_core::KeymapSpec::default()
        },
    ));
    let mods = KeyModifiers::default();
    compose(&mut r, "qq", mods);
    // `,` is promoted to L2 CodeInput, so it must NOT trigger PagePrev.
    assert_eq!(
        r.compiled_keymap.action_for(','),
        yiime_core::KeyAction::CodeInput
    );
    assert_eq!(
        r.compiled_keymap.action_for(';'),
        yiime_core::KeyAction::SelectSecond
    );
    assert_eq!(
        r.compiled_keymap.action_for('['),
        yiime_core::KeyAction::PickCharFirst
    );
    assert_eq!(
        key(&mut r, 0xBA, Some(';'), mods).1.as_deref(),
        Some("第2项")
    );
    r.engine.replace_base_dictionary(
        yiime_dictionary::Dictionary::parse("你好\tni hao\t9000\n").unwrap(),
    );
    compose(&mut r, "nihao", mods);
    assert_eq!(key(&mut r, 0xDB, Some('['), mods).1.as_deref(), Some("你"));
    compose(&mut r, "nihao", mods);
    assert_eq!(key(&mut r, 0xDD, Some(']'), mods).1.as_deref(), Some("好"));
}

#[test]
fn clipboard_shortcut_passes_through_while_composing() {
    let mut r = router(5);
    let mods = KeyModifiers::default();
    compose(&mut r, "qq", mods);
    let combo = r.config.clipboard.expect("default clipboard shortcut");
    let cb_mods = KeyModifiers::from(combo.modifiers);
    assert_eq!(
        key(&mut r, combo.virtual_key(), None, cb_mods).0,
        KeyOutcome::Passthrough
    );
}
