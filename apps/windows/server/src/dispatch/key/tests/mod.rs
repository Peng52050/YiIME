//! Tab 与分页的三端约定；直接注入整句补全状态，不接云服务。
use crate::dispatch::{Router, RouterConfig};
use yiime_core::{CustomPhrase, Engine};
use yiime_dictionary::{Dictionary, WordList};
use yiime_platform::AppsConfig;
use yiime_platform::protocol::{
    ClientMessage, Frame, KeyEvent, KeyModifiers, KeyOutcome, PROTOCOL_VERSION, ServerMessage,
    SessionId,
};

pub(super) fn router(size: usize) -> Router {
    let mut engine = Engine::new(Dictionary::parse("你\tni\t100\n").unwrap()).with_english(
        WordList::parse("hello\thello\t100\nhelp\thelp\t90\nheld\theld\t80\n").unwrap(),
    );
    engine
        .set_custom_phrases(
            (1..=9)
                .map(|n| CustomPhrase::new("qq", &format!("第{n}项")))
                .collect(),
        )
        .unwrap();
    let mut router = Router::new(
        engine,
        RouterConfig {
            page_size: size,
            apps: AppsConfig::with_english_candidates_on(&["*"]),
            ..Default::default()
        },
    );
    router.handle(ClientMessage::OpenSession {
        session: SessionId(1),
        app: None,
        protocol: PROTOCOL_VERSION,
    });
    router
}

#[test]
fn vietnamese_mode_composes_with_conversion_and_raw_candidates() {
    let mut router = router(9);
    let session = SessionId(1);
    let modifiers = KeyModifiers {
        vietnamese_mode: true,
        ..KeyModifiers::default()
    };
    for c in "tieengs".chars() {
        let message = router.handle(ClientMessage::Key {
            session,
            event: KeyEvent::new(c.to_ascii_uppercase() as u32, Some(c), modifiers),
        });
        let Some(ServerMessage::KeyResult { frame, commit, .. }) = message else {
            panic!("expected key result");
        };
        assert!(commit.is_none());
        assert!(!frame.candidates.items.is_empty());
    }
    assert_eq!(
        router
            .current_frame()
            .preedit
            .iter()
            .map(|segment| segment.text.as_str())
            .collect::<String>(),
        "tiếng"
    );
    assert_eq!(
        router
            .current_frame()
            .candidates
            .items
            .iter()
            .map(|candidate| candidate.text.as_str())
            .collect::<Vec<_>>(),
        vec!["tiếng", "tieengs"]
    );
    let message = router.handle(ClientMessage::Key {
        session,
        event: KeyEvent::new(0x20, Some(' '), modifiers),
    });
    let Some(ServerMessage::KeyResult { commit, frame, .. }) = message else {
        panic!("expected key result");
    };
    assert!(commit.is_none());
    assert_eq!(
        frame
            .preedit
            .iter()
            .map(|segment| segment.text.as_str())
            .collect::<String>(),
        "tiếng "
    );
    assert!(frame.candidates.items.is_empty());

    let message = router.handle(ClientMessage::Key {
        session,
        event: KeyEvent::new(0x0D, Some('\r'), modifiers),
    });
    let Some(ServerMessage::KeyResult { commit, frame, .. }) = message else {
        panic!("expected key result");
    };
    assert_eq!(commit.as_deref(), Some("tiếng "));
    assert!(frame.is_empty());
}
pub(super) fn key(
    router: &mut Router,
    code: u32,
    character: Option<char>,
    modifiers: KeyModifiers,
) -> (KeyOutcome, Option<String>, Frame) {
    match router
        .handle(ClientMessage::Key {
            session: SessionId(1),
            event: KeyEvent::new(code, character, modifiers),
        })
        .unwrap()
    {
        ServerMessage::KeyResult {
            outcome,
            commit,
            frame,
            ..
        } => (outcome, commit, frame),
        _ => panic!("key result"),
    }
}
pub(super) fn compose(router: &mut Router, text: &str, modifiers: KeyModifiers) {
    for c in text.chars() {
        key(router, c as u32, Some(c), modifiers);
    }
}

#[test]
fn word_guide_records_once_on_choice_and_can_be_cancelled() {
    let dir = std::env::temp_dir().join(format!("yima-guide-router-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let result = {
        let mut engine = Engine::new(
            Dictionary::parse("你\tni\t100\n好\thao\t100\n你好\tni hao\t120\n").unwrap(),
        );
        engine.with_user_words_yaml(&dir);
        let mut router = Router::new(engine, RouterConfig::default());
        let session = SessionId(1);
        router.handle(ClientMessage::OpenSession {
            session,
            app: None,
            protocol: PROTOCOL_VERSION,
        });
        router.handle(ClientMessage::Privacy {
            session,
            private: false,
        });
        let modifiers = KeyModifiers::default();
        key(&mut router, 0xC0, Some('`'), modifiers);
        key(&mut router, 0xC0, Some('`'), modifiers);
        assert!(router.engine.is_making_word());
        key(&mut router, 0xC0, Some('`'), modifiers);
        key(&mut router, 0xC0, Some('`'), modifiers);
        assert!(!router.engine.is_making_word());
        key(&mut router, 0xC0, Some('`'), modifiers);
        key(&mut router, 0xC0, Some('`'), modifiers);
        compose(&mut router, "nihao", modifiers);
        let (_, commit, _) = key(&mut router, 0x20, Some(' '), modifiers);
        assert_eq!(commit.as_deref(), Some("你好"));
        assert!(!router.engine.is_making_word());
        std::fs::read_to_string(dir.join("user_words.dict.yaml"))
    };
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        result
            .unwrap()
            .lines()
            .any(|line| line.starts_with("你好\t"))
    );
}

#[test]
fn tab_and_backtab_page_boundaries_and_current_page_selection() {
    for size in [1, 4, 5, 9] {
        let mut router = router(size);
        router.config.tab_grid = false; // 此用例验证传统 Tab 翻页行为（默认 tab_grid=true 已改为展开网格）
        let normal = KeyModifiers::default();
        let shift = KeyModifiers {
            shift: true,
            ..normal
        };
        assert_eq!(key(&mut router, 9, None, normal).0, KeyOutcome::Passthrough);
        assert_eq!(key(&mut router, 9, None, shift).0, KeyOutcome::Passthrough);
        compose(&mut router, "qq", normal);
        assert_eq!(key(&mut router, 9, None, shift).2.page, 0);
        let last = 9_usize.div_ceil(size) - 1;
        for page in 1..=last {
            let result = key(&mut router, 9, None, normal);
            assert_eq!(result.0, KeyOutcome::Consumed);
            assert_eq!((result.2.page, result.2.highlight), (page, 0));
        }
        let frame = key(&mut router, 9, None, normal).2;
        assert_eq!(frame.page, last);
        let expected = frame.candidates.items[0].text.clone();
        assert_eq!(
            key(&mut router, b'1' as u32, Some('1'), normal).1,
            Some(expected)
        );
        compose(&mut router, "qq", normal);
        key(&mut router, 0x22, None, normal);
        assert_eq!(key(&mut router, 9, None, shift).2.page, 0);
        assert_eq!(key(&mut router, 0x21, None, normal).2.page, 0);
    }
}
/// #250：候选窗上滚轮翻页、点翻页箭头，和翻页键一样到头就停。
#[test]
fn wheel_and_page_arrows_turn_pages_like_page_keys() {
    use crate::dispatch::CandidateMouse;

    let mut router = router(4);
    let normal = KeyModifiers::default();
    router.handle_candidate_mouse(CandidateMouse::Page(1));
    assert_eq!(router.self_drawn_frame().page, 0, "没在打字时滚轮不动");
    compose(&mut router, "qq", normal);
    router.handle_candidate_mouse(CandidateMouse::Page(1));
    assert_eq!(router.self_drawn_frame().page, 1);
    router.handle_candidate_mouse(CandidateMouse::Page(5));
    assert_eq!(router.self_drawn_frame().page, 2);
    router.handle_candidate_mouse(CandidateMouse::Click(yiime_render::HitTarget::Page(-1)));
    let frame = router.self_drawn_frame();
    assert_eq!((frame.page, frame.highlight), (1, 0));
    let expected = frame.candidates.items[0].text.clone();
    assert_eq!(
        key(&mut router, b'1' as u32, Some('1'), normal).1,
        Some(expected),
        "滚过去之后数字键选的是这一页"
    );
}

#[test]
fn delayed_self_drawn_click_cannot_select_a_reused_slot() {
    use crate::dispatch::CandidateMouse;
    use yiime_platform::protocol::ScreenRect;
    use yiime_render::HitTarget;

    let mut router = router(4);
    let first_session = SessionId(1);
    let next_session = SessionId(2);
    let rect = ScreenRect {
        left: 0,
        top: 0,
        right: 10,
        bottom: 10,
    };
    let normal = KeyModifiers::default();
    let click = |generation| CandidateMouse::DisplayedClick {
        generation,
        target: HitTarget::Candidate(0),
    };

    compose(&mut router, "qq", normal);
    router.handle(ClientMessage::PositionCandidates {
        session: first_session,
        rect,
    });
    let first_generation = router.candidate_display_generation;
    key(&mut router, 0x22, None, normal);
    let second_generation = router.candidate_display_generation;
    assert_ne!(first_generation, second_generation);
    router.handle_candidate_mouse(click(first_generation));
    assert!(router.take_clicked(first_session).is_none());
    assert_eq!(router.self_drawn_frame().page, 1);

    router.handle(ClientMessage::OpenSession {
        session: next_session,
        app: None,
        protocol: PROTOCOL_VERSION,
    });
    for letter in "qq".chars() {
        router.handle(ClientMessage::Key {
            session: next_session,
            event: KeyEvent::new(letter as u32, Some(letter), normal),
        });
    }
    router.handle(ClientMessage::PositionCandidates {
        session: next_session,
        rect,
    });
    let active = router.candidate_display_generation;
    assert_ne!(active, second_generation);
    let expected = router.self_drawn_frame().candidates.items[0].text.clone();

    router.handle_candidate_mouse(click(second_generation));
    assert!(router.take_clicked(first_session).is_none());
    assert!(router.take_clicked(next_session).is_none());
    router.handle_candidate_mouse(click(active));
    assert_eq!(
        router.take_clicked(next_session).as_deref(),
        Some(expected.as_str())
    );
    router.handle_candidate_mouse(click(active));
    assert!(
        router.take_clicked(next_session).is_none(),
        "同一帧不得重复上屏"
    );
}

#[test]
fn shift_tab_precedes_prediction_and_english_commit() {
    let mut router = router(1);
    let normal = KeyModifiers::default();
    compose(&mut router, "qq", normal);
    router.sentence = Some("可控补全".into());
    let result = key(
        &mut router,
        9,
        None,
        KeyModifiers {
            shift: true,
            ..normal
        },
    );
    assert_eq!(result.1, None);
    assert_eq!(router.sentence.as_deref(), Some("可控补全"));
    assert_eq!(
        key(&mut router, 9, None, normal).1.as_deref(),
        Some("可控补全")
    );
    let english = KeyModifiers {
        english_mode: true,
        ..normal
    };
    compose(&mut router, "hel", english);
    key(&mut router, 0x22, None, english);
    let previous = key(
        &mut router,
        9,
        None,
        KeyModifiers {
            shift: true,
            ..english
        },
    );
    assert_eq!(previous.1, None);
    assert_eq!(previous.2.page, 0);
    let expected = previous.2.candidates.items[previous.2.highlight]
        .text
        .clone();
    assert_eq!(key(&mut router, 9, None, english).1, Some(expected));
}
#[test]
fn tab_with_raw_input_and_no_candidates_is_consumed_without_commit() {
    let mut router = router(5);
    compose(&mut router, "zzzz", KeyModifiers::default());
    let result = key(&mut router, 9, None, KeyModifiers::default());
    assert_eq!(result.0, KeyOutcome::Consumed);
    assert_eq!(result.1, None);
    assert_eq!(result.2.page, 0);
}

#[test]
fn all_extra_pairs_page_chinese_candidates_without_committing() {
    let mut baseline = router(1);
    let mut router = router(1);
    router.config.extra_page_keys = vec!["[]".into(), ",.".into(), "-=".into()]
        .try_into()
        .unwrap();
    let normal = KeyModifiers::default();
    compose(&mut router, "qq", normal);
    for pair in [('[', ']'), (',', '.'), ('-', '=')] {
        let next = key(&mut router, pair.1 as u32, Some(pair.1), normal);
        assert_eq!(
            (next.0, next.1, next.2.page),
            (KeyOutcome::Consumed, None, 1)
        );
        let previous = key(&mut router, pair.0 as u32, Some(pair.0), normal);
        assert_eq!(
            (previous.0, previous.1, previous.2.page),
            (KeyOutcome::Consumed, None, 0)
        );
    }
    // 清掉额外键后，逗号恢复为原有输入行为。
    router.config.extra_page_keys = Default::default();
    compose(&mut baseline, "qq", normal);
    let expected = key(&mut baseline, 0xBC, Some(','), normal);
    let actual = key(&mut router, 0xBC, Some(','), normal);
    assert_eq!((actual.0, actual.1), (expected.0, expected.1));
    assert_eq!(router.engine.composition(), baseline.engine.composition());
}

/// 组句中会转全角的标点：先把高亮候选上屏再补标点（`ni,` 出「你，」）；
/// 半角标点模式下候选照样上屏、标点按半角补。`,` `.` 配成翻页键时翻页优先，不上屏。
#[test]
fn punctuation_commits_highlighted_candidate() {
    let mut router = router(5);
    router.config.punct_commits = true;
    let normal = KeyModifiers::default();
    compose(&mut router, "ni", normal);
    let result = key(&mut router, 0xBC, Some(','), normal);
    assert_eq!(result.0, KeyOutcome::Consumed);
    assert_eq!(result.1.as_deref(), Some("你，"));
    router.config.full_width = false;
    compose(&mut router, "ni", normal);
    let result = key(&mut router, 0xBC, Some(','), normal);
    assert_eq!(result.1.as_deref(), Some("你,"));
    router.config.page_keys = (',', '.');
    compose(&mut router, "ni", normal);
    let result = key(&mut router, 0xBC, Some(','), normal);
    assert_eq!(result.0, KeyOutcome::Consumed);
    assert_eq!(result.1, None);
    assert_eq!(result.2.page, 0);
}
/// `RawFallback` 下 `-` 进英文直输段；`SmartCommit` 下 `-` 原子顶出「你-」；`'` 始终作隔音符进缓冲区。
#[test]
fn unconvertible_symbols_do_not_commit_candidates() {
    let mut router = router(5);
    let normal = KeyModifiers::default();
    router.config.punct_commits = false;
    compose(&mut router, "ni", normal);
    let result = key(&mut router, 0xBD, Some('-'), normal);
    assert_eq!(result.1, None);
    let result = key(&mut router, 0x20, Some(' '), normal);
    assert_eq!(result.1.as_deref(), Some("ni- "));
    router.config.punct_commits = true;
    compose(&mut router, "ni", normal);
    let result = key(&mut router, 0xBD, Some('-'), normal);
    assert_eq!(result.1.as_deref(), Some("你-"));
    compose(&mut router, "ni", normal);
    let result = key(&mut router, 0xDE, Some('\''), normal);
    assert_eq!(result.1, None);
    let result = key(&mut router, 0xBC, Some(','), normal);
    assert_eq!(result.1.as_deref(), Some("你，"));
}
/// 直通了数字再组句，`Punctuation` 的「数字后的点保持半角」状态要跟着刷新：`3` + `ni` + `.` 出「你。」不出「你.」。
#[test]
fn digit_then_composition_resets_decimal_point_state() {
    let mut router = router(5);
    router.config.punct_commits = true;
    let normal = KeyModifiers::default();
    key(&mut router, 0x33, Some('3'), normal);
    compose(&mut router, "ni", normal);
    let result = key(&mut router, 0xBE, Some('.'), normal);
    assert_eq!(result.1.as_deref(), Some("你。"));
}
/// `[general] punct_commits` 关着（缺省）：组句中的标点进英文直输段，不上屏候选；打开后上屏候选再补标点。
#[test]
fn punct_commits_off_keeps_punctuation_in_raw_segment() {
    let mut router = router(5);
    let normal = KeyModifiers::default();
    router.config.punct_commits = false;
    compose(&mut router, "ni", normal);
    assert_eq!(key(&mut router, 0xBC, Some(','), normal).1, None);
    assert_eq!(
        key(&mut router, 0x20, Some(' '), normal).1.as_deref(),
        Some("ni, ")
    );
    router.config.punct_commits = true;
    compose(&mut router, "ni", normal);
    assert_eq!(
        key(&mut router, 0xBC, Some(','), normal).1.as_deref(),
        Some("你，")
    );
}

/// 英文候选里 `-` `=` 作翻页键：`-` 翻得回上一页；第一页没得翻时 `-` 仍是单词里的连字符。
#[test]
fn english_minus_pages_back_and_stays_a_hyphen_on_the_first_page() {
    let mut router = router(1);
    router.config.page_keys = ('-', '=');
    let english = KeyModifiers {
        english_mode: true,
        ..Default::default()
    };
    compose(&mut router, "hel", english);
    assert_eq!(key(&mut router, 0xBB, Some('='), english).2.page, 1);
    let back = key(&mut router, 0xBD, Some('-'), english);
    assert_eq!(
        (back.0, back.1, back.2.page),
        (KeyOutcome::Consumed, None, 0)
    );
    assert_eq!(router.engine.composition().text(), "hel");
    key(&mut router, 0xBD, Some('-'), english);
    assert_eq!(router.engine.composition().text(), "hel-");
}

/// 中文组句里 `-` `=` 在 `punct_commits = false`（RawFallback）下翻不动时落回原字符进直输段；`[` `]` 翻不动照旧吃键。
#[test]
fn chinese_minus_equals_fall_back_to_characters_at_page_edges() {
    let normal = KeyModifiers::default();
    let mut r = router(4);
    r.config.punct_commits = false;
    r.config.page_keys = ('-', '=');
    compose(&mut r, "qq", normal);
    key(&mut r, 0xBD, Some('-'), normal);
    assert_eq!(r.engine.composition().text(), "qq-");

    let mut r = router(4);
    r.config.punct_commits = false;
    r.config.page_keys = ('-', '=');
    compose(&mut r, "qq", normal);
    for page in 1..=2 {
        assert_eq!(key(&mut r, 0xBB, Some('='), normal).2.page, page);
    }
    assert_eq!(key(&mut r, 0xBD, Some('-'), normal).2.page, 1);
    key(&mut r, 0xBB, Some('='), normal);
    key(&mut r, 0xBB, Some('='), normal);
    assert_eq!(r.engine.composition().text(), "qq=");

    let mut r = router(4);
    compose(&mut r, "qq", normal);
    let result = key(&mut r, 0xDB, Some('['), normal);
    assert_eq!(
        (result.0, result.1, result.2.page),
        (KeyOutcome::Consumed, None, 0)
    );
    assert_eq!(r.engine.composition().text(), "qq");
}

/// WT.2 回归：`a+b` 技术连接符退格可无损恢复候选；空闲 `Shift+A` 不弹空候选窗；数字后 `.` 保持半角。
#[test]
fn wt2_join_code_decimal_and_idle_shift_letter() {
    let normal = KeyModifiers::default();
    let shifted = KeyModifiers {
        shift: true,
        ..Default::default()
    };
    let mut r = router(5);
    // 1. 空闲 Shift+A 直接放行（Passthrough），不弹空候选窗
    let (outcome, committed, frame) = key(&mut r, 0x41, Some('A'), shifted);
    assert_eq!(outcome, KeyOutcome::Passthrough);
    assert_eq!(committed, None);
    assert!(frame.candidates.items.is_empty());

    // 2. a+b 可逆进入直输态，退格删 b/+ 后无损恢复候选态（RawFallback 显式直输回归）
    r.config.punct_commits = false;
    compose(&mut r, "a", normal);
    key(&mut r, 0xBB, Some('+'), shifted);
    assert!(r.engine.raw_mode());
    compose(&mut r, "b", normal);
    assert_eq!(r.engine.composition().text(), "a+b");
    key(&mut r, 0x08, None, normal); // delete 'b'
    key(&mut r, 0x08, None, normal); // delete '+'
    assert_eq!(r.engine.composition().text(), "a");
    assert!(!r.engine.raw_mode());

    // 3. 长按退格删空编码后不再越界吞键
    key(&mut r, 0x08, None, normal); // delete 'a', empties composition
    assert!(r.engine.composition().is_empty());
}

/// WT.1 回归：按 `[general] language_queue` 有序轮换语言并同步繁简（含港版字形）/ 越语 / 英文状态。
#[test]
fn wt1_language_queue_cycles_in_order_with_hant_variant() {
    use yiime_platform::language_queue::{HantVariant, InputLanguage, LanguageQueue};
    let mut r = router(5);
    r.config.language_queue = LanguageQueue {
        enabled: vec![
            InputLanguage::ZhHans,
            InputLanguage::ZhHant,
            InputLanguage::Vi,
            InputLanguage::En,
        ],
        last_scheme: Default::default(),
        hant_variant: HantVariant::HongKong,
    };
    assert_eq!(r.current_input_language(), InputLanguage::ZhHans);
    assert_eq!(r.cycle_language_queue(), InputLanguage::ZhHant);
    assert_eq!(
        r.engine.traditional(),
        yiime_core::traditional::TraditionalVariant::Hongkong
    );
    assert_eq!(r.cycle_language_queue(), InputLanguage::Vi);
    assert!(r.vietnamese_mode);
    assert_eq!(r.cycle_language_queue(), InputLanguage::En);
    assert!(r.english);
    assert!(!r.vietnamese_mode);
    assert_eq!(r.cycle_language_queue(), InputLanguage::ZhHans);
    assert!(!r.english);
    assert_eq!(
        r.engine.traditional(),
        yiime_core::traditional::TraditionalVariant::Off
    );
}

/// WBT 回归矩阵：全拼标点全集顶字、显式英文保护、`;` 解耦与 30 键热切隔离。
#[test]
fn wbt_full_pinyin_commits_all_symbols_and_protects_ascii_tokens() {
    let normal = KeyModifiers::default();
    let shifted = KeyModifiers {
        shift: true,
        ..Default::default()
    };
    let mut r = router(5);
    let cfg = yiime_platform::Config::default();
    r.rebuild_compiled_keymap(&cfg);

    // 1. 常用中文标点顶字并转全角，包含曾经被 single_char_delimiter 劫持的 `;`。
    for (vk, ch, expected) in [
        (0xBC, ',', "你，"),
        (0xBE, '.', "你。"),
        (0xBA, ';', "你；"),
        (0x31, '!', "你！"),
        (0xBF, '?', "你？"),
        (0xBA, ':', "你："),
    ] {
        compose(&mut r, "ni", normal);
        let (_, committed, _) = key(&mut r, vk, Some(ch), normal);
        assert_eq!(committed.as_deref(), Some(expected), "failed for {ch}");
    }

    // 2. 半角运算符 / 符号在全拼 SmartCommit 下也原子顶字上屏（不再参与编码）。
    for (vk, ch, expected) in [
        (0xBF, '/', "你/"),
        (0xBD, '-', "你-"),
        (0xBB, '+', "你+"),
        (0x38, '*', "你*"),
        (0x32, '@', "你@"),
    ] {
        compose(&mut r, "ni", normal);
        let (outcome, committed, _) = key(&mut r, vk, Some(ch), normal);
        assert_eq!(
            committed.as_deref(),
            Some(expected),
            "symbol {ch} did not commit {expected}"
        );
        assert_eq!(
            outcome,
            KeyOutcome::Consumed,
            "symbol {ch} should be committed atomically"
        );
        assert!(r.engine.composition().is_empty());
    }

    // 3. SmartCommit 保护显式英文令牌：C++、GitHub-CLI、https://、www. 不被标点误顶。
    r.engine.push('C');
    let (_, c_plus, _) = key(&mut r, 0xBB, Some('+'), shifted);
    assert_eq!(c_plus, None);
    let (_, c_plus2, _) = key(&mut r, 0xBB, Some('+'), shifted);
    assert_eq!(c_plus2, None);
    assert_eq!(r.engine.composition().text(), "C++");
    r.engine.clear();

    compose(&mut r, "https", normal);
    let (_, colon, _) = key(&mut r, 0xBA, Some(':'), shifted);
    assert_eq!(colon, None);
    let (_, slash1, _) = key(&mut r, 0xBF, Some('/'), normal);
    assert_eq!(slash1, None);
    assert_eq!(r.engine.composition().text(), "https:/");
    r.engine.clear();

    compose(&mut r, "www", normal);
    let (_, dot, _) = key(&mut r, 0xBE, Some('.'), normal);
    assert_eq!(dot, None);
    assert_eq!(r.engine.composition().text(), "www.");
    r.engine.clear();

    // 4. 全拼下即使挂载了带扩展符号的形码方案，仍保持纯 26 键隔离。
    assert_eq!(
        r.engine.active_input_family(),
        yiime_core::ActiveInputFamily::FullPinyin
    );
    assert!(!r.compiled_keymap.composing_allows(';'));
    assert!(r.compiled_keymap.composing_allows('a'));
}

#[test]
fn wbt_shuangpin_semicolon_and_hot_switch_isolation() {
    let mut r = router(5);
    let cfg = yiime_platform::Config::default();
    r.engine
        .set_shuangpin(Some(yiime_core::ShuangpinScheme::Microsoft));
    r.rebuild_compiled_keymap(&cfg);
    assert_eq!(
        r.engine.active_input_family(),
        yiime_core::ActiveInputFamily::Shuangpin {
            semicolon_final: true
        }
    );
    let normal = KeyModifiers::default();
    // 落单声母 `p` 后按 `;`（微软双拼 `ing`）应归 L2 编码进缓冲区。
    compose(&mut r, "p", normal);
    let intent = r
        .engine
        .classify_key(&r.compiled_keymap, ';', false, false, true, false);
    assert_eq!(intent, yiime_core::KeyIntent::EncodeChar(';'));
    r.engine.clear();

    // 切回全拼后立即恢复纯 26 键且 `;` 归 L5 顶字。
    r.engine.set_shuangpin(None);
    r.rebuild_compiled_keymap(&cfg);
    assert_eq!(
        r.engine.active_input_family(),
        yiime_core::ActiveInputFamily::FullPinyin
    );
    compose(&mut r, "ni", normal);
    let intent_full = r
        .engine
        .classify_key(&r.compiled_keymap, ';', false, false, true, false);
    assert_eq!(
        intent_full,
        yiime_core::KeyIntent::CommitAndPunct {
            convert_fullwidth: true
        }
    );
}

#[test]
fn wbt_minus_equals_commit_at_page_edges_when_punct_commits_on() {
    let normal = KeyModifiers::default();
    let mut r = router(4);
    r.config.page_keys = ('-', '=');
    let cfg = yiime_platform::Config {
        general: yiime_platform::GeneralConfig {
            page_keys: "-=".to_owned(),
            ..Default::default()
        },
        ..Default::default()
    };
    r.rebuild_compiled_keymap(&cfg);
    compose(&mut r, "ni", normal);
    // 第一页不能向前翻，`-` 应降级为 L5 原子顶字上屏。
    let (_, committed, _) = key(&mut r, 0xBD, Some('-'), normal);
    assert_eq!(committed.as_deref(), Some("你-"));
    assert!(r.engine.composition().is_empty());
}

#[test]
fn wbq5_insert_commits_held_and_clears_unselected() {
    let normal = KeyModifiers::default();
    let mut r = router(5);
    r.engine.set_sentence_input(false);
    r.engine.replace_base_dictionary(
        yiime_dictionary::Dictionary::parse("你\tni\t900\n好\thao\t800\n").unwrap(),
    );
    compose(&mut r, "nihao", normal);
    // 选第 1 个字（"你" 留在 held，剩余 "hao" 未选）
    let (_, first, _) = key(&mut r, 0x31, Some('1'), normal);
    assert_eq!(first, None);
    // Insert 仅上屏已选 "你"，丢弃未选 "hao"。
    let (outcome, committed, _) = key(&mut r, crate::dispatch::key::codes::INSERT, None, normal);
    assert_eq!(outcome, KeyOutcome::Consumed);
    assert_eq!(committed.as_deref(), Some("你"));
    assert!(r.engine.composition().is_empty());
}

mod grid;
mod shortcuts;

mod make_word;
