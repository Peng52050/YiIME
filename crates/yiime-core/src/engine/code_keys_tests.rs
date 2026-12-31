//! `code_keys` 无 AB 分区顶功 DP、混输护栏、过渡键稳定性与五槽词库回归测试。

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
    let new_base = yiime_dictionary::Dictionary::parse("好\thao\t1000\n我\two\t1000\n").unwrap();
    eng.replace_base_dictionary(new_base);
    assert_eq!(eng.lexicon_slot_summary().base_chars_entries, 2);
}

#[test]
fn wbx4_arc_code_scheme_swap_is_o1_pointer_identity() {
    let table_a = CodeTable::parse("甲\taaaa\t500\n").unwrap();
    let table_b = CodeTable::parse("乙\tbbbb\t500\n").unwrap();
    let arc_a = std::sync::Arc::new(CodeScheme::new("scheme_a", table_a));
    let arc_b = std::sync::Arc::new(CodeScheme::new("scheme_b", table_b));

    let dict = yiime_dictionary::Dictionary::parse("你\tni\t1000\n").unwrap();
    let mut eng = Engine::new(dict);
    eng.set_code_scheme_arc(Some(std::sync::Arc::clone(&arc_a)));
    let snap_a = eng.code_scheme_arc().expect("arc_a present");
    assert!(std::sync::Arc::ptr_eq(&snap_a, &arc_a));

    let prev = eng.swap_code_scheme_arc(Some(std::sync::Arc::clone(&arc_b)));
    assert!(prev.is_some_and(|p| std::sync::Arc::ptr_eq(&p, &arc_a)));
    assert!(
        eng.code_scheme_arc()
            .is_some_and(|p| std::sync::Arc::ptr_eq(&p, &arc_b))
    );

    // Mutating through set_code_rules uses Arc::make_mut and does NOT affect saved snapshot arc_a.
    eng.set_code_rules(true, true);
    assert!(eng.code_scheme().unwrap().auto_commit);
    assert!(!arc_b.auto_commit);
    assert!(!snap_a.auto_commit);
}

#[test]
fn wbx7_shape_primary_wubi_and_coevolving_echo_shape_codes_on_pinyin_candidates() {
    let table = CodeTable::parse("你\twqiy\t500\n好\tvbg\t500\n甲\txwxw\t500\n").unwrap();
    let mut scheme = CodeScheme::new("wubi86_test", table);
    scheme.code_length = 4;
    scheme.show_code = false; // ShapePrimary must auto-echo even when show_code is false
    let dict = yiime_dictionary::Dictionary::parse("你\tni\t5000\n好\thao\t5000\n").unwrap();
    let mut eng = Engine::new(dict);
    eng.set_code_scheme(Some(scheme));
    eng.set_phonetic(true);

    // Legacy Off: pinyin-recalled 你 has no shape code echo
    for ch in "ni".chars() {
        eng.push(ch);
    }
    let q_off = eng.query().unwrap();
    let ni_off = q_off
        .candidates
        .items
        .iter()
        .find(|c| c.text == "你")
        .unwrap();
    assert_eq!(ni_off.aux_code, None);

    // Wubi direct mix: pinyin-recalled 你 carries shape-code echo metadata "wqiy"
    eng.set_shape_mix_tier(crate::ShapeMixTier::Wubi);
    let q_wubi = eng.query().unwrap();
    let ni_wubi = q_wubi
        .candidates
        .items
        .iter()
        .find(|c| c.text == "你")
        .unwrap();
    assert_eq!(ni_wubi.aux_code.as_deref(), Some("wqiy"));

    // CoEvolving direct mix: same symmetric shape-code echo and valid pinyin guard
    eng.set_shape_mix_tier(crate::ShapeMixTier::CoEvolving);
    let q_co = eng.query().unwrap();
    let ni_co = q_co
        .candidates
        .items
        .iter()
        .find(|c| c.text == "你")
        .unwrap();
    assert_eq!(ni_co.aux_code.as_deref(), Some("wqiy"));

    // Wubi direct mix enables auto-commit/top on non-pinyin 4-key code when scheme.auto_commit/top are on
    eng.set_shape_mix_tier(crate::ShapeMixTier::Wubi);
    eng.set_code_rules(true, true);
    eng.clear();
    for ch in "xwxw".chars() {
        eng.push(ch);
    }
    assert!(eng.code_tops('q'));
    assert_eq!(eng.commit_unique_code().as_deref(), Some("甲"));
}

#[test]
fn wbx7_shape_primary_yima_ding_preserves_ding42_no_pattern_and_30_key_extras() {
    // 1. ding_42 preserved in YimaDing mixed mode, while valid pinyin prefix is protected.
    let table =
        CodeTable::parse("甲\tbcf\t500\n乙\tbc\t500\n简码\tjian\t500\n丙\t;\t500\n").unwrap();
    let mut scheme = CodeScheme::new("yima_yi", table);
    scheme.ding_42 = true;
    scheme.toggle_ding_mode = true;
    scheme.supports_hybrid_toggle = true;
    scheme.top = true;
    scheme.input_mode = CodeInputMode::DingSet;
    scheme.ding_rule = crate::BUILTIN_DING_PRESETS
        .iter()
        .find(|p| p.id == "yima_yi")
        .unwrap()
        .to_rule();
    scheme.ding_rule.major_keys.push(';');
    let dict = yiime_dictionary::Dictionary::parse("简码\tjian ma\t1000\n").unwrap();
    let mut eng = Engine::new(dict);
    eng.set_code_scheme(Some(scheme));
    eng.set_phonetic(true);

    // Off: 30-key extra ';' and ding toggle are blocked in mixed mode
    assert!(!eng.code_accepts_extra_key(';'));
    assert!(!eng.supports_ding_toggle());

    // YimaDing: 30-key extra ';', ding toggle, and ding_42 are active in mixed mode!
    eng.set_shape_mix_tier(crate::ShapeMixTier::YimaDing);
    assert!(eng.code_accepts_extra_key(';'));
    assert!(eng.supports_ding_toggle());
    for ch in "bcq".chars() {
        eng.push(ch);
    }
    // 4th key on non-pinyin ding_42 sequence commits the unique 2-key prefix "乙" ("bc") and keeps "qw"
    assert_eq!(eng.commit_ding_42('w').as_deref(), Some("乙"));
    assert_eq!(eng.composition().scope(), "qw");

    // Toggle to Fixed3 in YimaDing mixed mode -> requires_exact_ding_top is active on non-empty buffer
    eng.clear();
    assert_eq!(
        eng.toggle_ding_42_fixed3().map(|(mode, _)| mode),
        Some("fixed_3")
    );
    eng.push('b');
    assert!(eng.requires_exact_ding_top());
    eng.clear();
    assert_eq!(
        eng.toggle_ding_42_fixed3().map(|(mode, _)| mode),
        Some("ding_set")
    );

    // Valid pinyin prefix stays protected from ding_42 truncation
    eng.clear();
    for ch in "jia".chars() {
        eng.push(ch);
    }
    assert!(eng.commit_ding_42('n').is_none());

    // 1b. WCH.1: 原生 Fixed3（yima_yi_fixed3 / yima_easy_fixed3）严禁在唯一二码上提前触发 no_conflict_top
    for id in ["yima_yi_fixed3", "yima_easy_fixed3"] {
        let preset = crate::BUILTIN_DING_PRESETS
            .iter()
            .find(|p| p.id == id)
            .unwrap_or_else(|| panic!("missing preset {id}"));
        assert!(!preset.no_conflict_top, "{id} must disable no_conflict_top");
        assert_eq!(preset.category, crate::DingCategory::ThreeKey);
        assert_eq!(preset.mode, "fixed_3");
        let t = CodeTable::parse("乙\tbc\t500\n丙\tbcd\t500\n").unwrap();
        let mut s = CodeScheme::new(id, t);
        s.input_mode = CodeInputMode::Fixed3;
        s.top = true;
        s.ding_rule = preset.to_rule();
        s.ding_rule.no_conflict_top = true; // 即使误配也不应在 2 码提前顶字
        let mut e = Engine::new(yiime_dictionary::Dictionary::parse("").unwrap());
        e.set_phonetic(false);
        e.set_code_scheme(Some(s));
        e.push('b');
        e.push('c');
        assert!(
            !e.code_tops('x'),
            "{id}: native Fixed3 must not top at 2 keys"
        );
        // 显式开启 fixed_closed_loop_top 时：仅在「2 码唯一且无 3 码延伸候选」时放行提前顶字
        let closed_table = CodeTable::parse("甲\tab\t500\n乙\tbc\t500\n丙\tbcd\t500\n").unwrap();
        let mut opt_in = CodeScheme::new(id, closed_table);
        opt_in.input_mode = CodeInputMode::Fixed3;
        opt_in.code_length = 3;
        opt_in.fixed_closed_loop_top = true;
        e.set_code_scheme(Some(opt_in));
        e.clear();
        e.push('a');
        e.push('b');
        assert!(
            e.code_tops('x'),
            "{id}: opt-in fixed_closed_loop_top should top unique closed-loop 2-key code"
        );
        e.clear();
        e.push('b');
        e.push('c');
        assert!(
            !e.code_tops('d'),
            "{id}: 2-key with 3-key extension must never top"
        );
    }

    // 2. no_pattern preserved in YimaDing mixed mode for non-pinyin sequences
    let np_table = CodeTable::parse("他\tbcd\t500\n的\tfghj\t500\n").unwrap();
    let mut np_scheme = CodeScheme::new("xiaofeng_mix", np_table);
    np_scheme.input_mode = CodeInputMode::DingNoPattern;
    np_scheme.ding_rule.category = DingCategory::NoPattern;
    np_scheme.ding_rule.major_keys = "abcdefghijklmnopqrstuvwxyz".into();
    np_scheme.ding_rule.minor_keys.clear();
    np_scheme.top = true;
    let dict2 = yiime_dictionary::Dictionary::parse("你\tni\t1000\n").unwrap();
    let mut eng2 = Engine::new(dict2);
    eng2.set_code_scheme(Some(np_scheme));
    eng2.set_phonetic(true);
    eng2.set_shape_mix_tier(crate::ShapeMixTier::YimaDing);
    for ch in ['b', 'c', 'd'] {
        assert!(eng2.try_no_pattern_top(ch).is_none());
        eng2.push(ch);
    }
    assert_eq!(eng2.try_no_pattern_top('f').as_deref(), Some("他"));
    eng2.push('f');
    assert_eq!(eng2.composition().scope(), "f");
}

#[test]
fn shape_mode_with_symbol_guide_never_recurses_in_code_accepts_extra_key() {
    let table = CodeTable::parse("的\tdk\t1\n一\tje\t1\n工\taaaa\t1\n").unwrap();
    let dict = yiime_dictionary::Dictionary::parse("你\tni\t1000\n").unwrap();
    let mut eng = Engine::new(dict);
    eng.apply_prepared_symbol_guide(crate::PreparedSymbolGuide::builtin());
    eng.set_symbol_guide_key(Some('/'));
    eng.set_phonetic(false);
    eng.set_code_scheme(Some(crate::CodeScheme::new("yima", table)));

    // 此前在加载了符号表（symbol_guide.is_available() == true）的纯形码/ShapePrimary 模式下，
    // code_accepts_extra_key -> in_symbol_guide -> has_symbol_guide -> code_accepts_extra_key 无限递归导致 0xC00000FD。
    assert!(!eng.code_accepts_extra_key('d'));
    assert!(!eng.code_accepts_extra_key(';'));
    assert!(eng.has_symbol_guide());
    assert!(!eng.in_symbol_guide());
    eng.push('d');
    assert!(!eng.code_accepts_extra_key('k'));
    assert!(!eng.in_symbol_guide());

    // ShapePrimary 混输模式下同样无环（且若方案自身声明了 `;` 扩展键，符号引导正确让渡给编码键）
    let mut extra_scheme =
        crate::CodeScheme::new("extra", CodeTable::parse("甲\td;\t1\n").unwrap());
    extra_scheme.ding_rule.major_keys.push(';');
    eng.set_code_scheme(Some(extra_scheme));
    eng.set_phonetic(true);
    eng.set_shape_mix_tier(crate::ShapeMixTier::YimaDing);
    eng.set_symbol_guide_key(Some(';'));
    assert!(!eng.has_symbol_guide());
    assert!(!eng.has_semicolon_phrases());
    assert!(eng.code_accepts_extra_key(';'));
}
