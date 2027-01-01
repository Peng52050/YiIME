use super::*;
use crate::{CustomPhrase, ShortcodeTable};
use yiime_dictionary::Dictionary;

#[test]
fn query_orders_the_four_sources_and_retains_only_the_highest_duplicate() {
    let base = Dictionary::parse("基础\tni hao\t90000\n重复\tni hao\t200\n").unwrap();
    let scheme = Dictionary::parse("方案\tni hao\t1\n重复\tni hao\t1\n").unwrap();
    let mut engine = Engine::new(base);
    engine.set_extra_dictionaries_with_scheme_tail(vec![scheme], 1);
    engine
        .set_custom_phrases(vec![
            CustomPhrase::new("nihao", "自定义"),
            CustomPhrase::new("nihao", "重复"),
        ])
        .unwrap();
    engine.set_shortcodes(ShortcodeTable::parse_text("nihao\t简码\nnihao\t重复\n"));
    engine.set_input("nihao");

    let query = engine.query().unwrap();
    let items = query
        .candidates
        .items
        .iter()
        .map(|item| item.text.as_str())
        .collect::<Vec<_>>();
    // 2026-12-31 唯一权威顺序：CustomPhrase ≥ T1 全局简码 ≥ T2 方案单字简码 ≥ TtlPin；重复词仅留最高层。
    assert_eq!(&items[..5], ["自定义", "重复", "简码", "方案", "基础"]);
    assert_eq!(items.iter().filter(|&&text| text == "重复").count(), 1);

    engine.set_shortcode_priority(false);
    let query = engine.query().unwrap();
    assert_eq!(query.candidates.items[0].text, "自定义");

    // 三档校验：置前(Top) > 自定义，加权(Boost) 在个人词置前时排在自定义之后且高于普通词，默认(Normal) 仅末尾兜底
    engine.set_user_word_priority_top(true);
    engine.set_shortcode_priority_mode(crate::ShortcodePriority::Boost);
    let boost_items: Vec<_> = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .map(|c| c.text)
        .collect();
    let pos_custom = boost_items.iter().position(|t| t == "自定义").unwrap();
    let pos_short = boost_items.iter().position(|t| t == "简码").unwrap();
    let pos_scheme = boost_items.iter().position(|t| t == "方案").unwrap();
    assert!(
        pos_custom < pos_short && pos_short < pos_scheme,
        "{boost_items:?}"
    );

    engine.set_shortcode_priority_mode(crate::ShortcodePriority::Normal);
    let normal_items: Vec<_> = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .map(|c| c.text)
        .collect();
    let pos_short_n = normal_items.iter().position(|t| t == "简码").unwrap();
    let pos_base_n = normal_items.iter().position(|t| t == "基础").unwrap();
    assert!(pos_short_n > pos_base_n, "{normal_items:?}");
    engine.set_user_word_priority_top(false);
    engine.replace_base_extra_dictionaries(Vec::new());
    assert!(
        engine
            .query()
            .unwrap()
            .candidates
            .items
            .iter()
            .any(|c| c.text == "方案")
    );
    engine.set_extra_dictionaries(Vec::new());
    assert!(
        !engine
            .query()
            .unwrap()
            .candidates
            .items
            .iter()
            .any(|c| c.text == "方案")
    );
}

#[test]
fn low_frequency_exact_scheme_entry_is_not_trimmed_by_base_frequency() {
    let mut base = String::new();
    for n in 0..(MAX_CANDIDATES + 40) {
        let ch = char::from_u32(0x4e10 + n as u32).unwrap();
        base.push_str(&format!("基{ch}\tni hao\t900000\n"));
    }
    let mut engine = Engine::new(Dictionary::parse(&base).unwrap());
    let scheme = Dictionary::parse("方案\tni hao\t1\n").unwrap();
    engine.set_extra_dictionaries_with_scheme_tail(vec![scheme], 1);
    engine.set_input("nihao");
    let query = engine.query().unwrap();
    assert_eq!(query.candidates.items[0].text, "方案");
    engine.set_blocked_words(vec!["方案".into()]);
    assert!(
        engine
            .query()
            .unwrap()
            .candidates
            .items
            .iter()
            .all(|item| item.text != "方案")
    );
}

#[test]
fn uncoded_han_phrase_uses_full_pinyin_without_changing_exact_custom_behavior() {
    let base = Dictionary::parse("你\tni\t10\n好\thao\t10\n").unwrap();
    let mut engine = Engine::new(base);
    engine
        .set_custom_phrases(vec![CustomPhrase::new("", "你好")])
        .unwrap();
    engine.set_input("nihao");
    let query = engine.query().unwrap();
    assert_eq!(query.candidates.items[0].text, "你好");
    assert_eq!(query.candidates.items[0].kind, CandidateKind::Custom(1));
    engine.set_blocked_words(vec!["你好".into()]);
    assert_eq!(engine.query().unwrap().candidates.items[0].text, "你好");
}

#[test]
fn indexed_phrases_preserve_ui_identity_and_ignore_disabled_entries() {
    let mut engine = Engine::new(Dictionary::parse("你好\tni hao\t10\n").unwrap());
    let mut disabled = CustomPhrase::new("nihao", "不开启");
    disabled.enabled = false;
    disabled.weight = 999;
    let mut priority = CustomPhrase::new("nihao", "年度 {year}");
    priority.weight = 998;
    engine
        .set_custom_phrases(vec![
            CustomPhrase::new("zz", "另一个编码"),
            CustomPhrase::new("nihao", "同权先到"),
            disabled,
            priority,
            CustomPhrase::new("nihao", "同权后到"),
            CustomPhrase::new("nihao", "年度 {year:04}"),
            CustomPhrase::new("nihaoz", "不应按前缀命中"),
        ])
        .unwrap();
    engine.set_input("nihao");
    let query = engine.query().unwrap();
    let items = &query.candidates.items;
    assert!(items[0].text.starts_with("年度 ") && !items[0].text.contains("{year}"));
    assert_eq!(engine.pin_target(&items[0]).unwrap().1, "年度 {year}");
    assert_eq!(
        (&items[1].text[..], &items[2].text[..]),
        ("同权先到", "同权后到")
    );
    assert_eq!(items[2].kind, CandidateKind::Custom(3));
    assert_eq!(
        items
            .iter()
            .filter(|c| matches!(c.kind, CandidateKind::Custom(_)))
            .count(),
        3
    );
    engine.set_custom_phrases(Vec::new()).unwrap();
    assert!(
        !engine
            .query()
            .unwrap()
            .candidates
            .items
            .iter()
            .any(|c| matches!(c.kind, CandidateKind::Custom(_)))
    );
}

#[test]
fn custom_scheme_dictionary_beats_default_dictionary_on_abbreviated_pinyin() {
    let base = Dictionary::parse("你好\tni hao\t90000\n").unwrap();
    let scheme = Dictionary::parse("拟好\tni hao\t1\n").unwrap();
    let mut engine = Engine::new(base);
    engine.set_extra_dictionaries_with_scheme_tail(vec![scheme], 1);
    engine.set_input("nh");

    let query = engine.query().unwrap();
    assert_eq!(query.candidates.items[0].text, "拟好");
}

#[test]
fn five_tier_ranking_orders_global_scheme_phrase_scheme_freq_and_base_with_dedup() {
    let base = Dictionary::parse("系统高\tni hao\t900000\n方案高\tni hao\t999999\n").unwrap();
    let scheme = Dictionary::parse("方案低\tni hao\t10\n方案高\tni hao\t50000\n").unwrap();
    let mut engine = Engine::new(base);
    engine.set_extra_dictionaries_with_scheme_tail(vec![scheme], 1);
    engine
        .set_custom_phrases(vec![
            CustomPhrase::new("nihao", "自定义"),
            CustomPhrase::new("nihao", "全局简"),
        ])
        .unwrap();
    engine.set_global_shortcodes(ShortcodeTable::parse_text("nihao\t全局简\n"));
    engine.set_shortcodes(ShortcodeTable::parse_text("nihao\t方案简\nnihao\t自定义\n"));
    engine.set_input("nihao");

    let query = engine.query().unwrap();
    let texts: Vec<&str> = query
        .candidates
        .items
        .iter()
        .map(|c| c.text.as_str())
        .collect();
    assert_eq!(
        &texts[..6],
        ["全局简", "自定义", "方案简", "方案高", "方案低", "系统高"]
    );
    assert_eq!(texts.iter().filter(|&&t| t == "全局简").count(), 1);
    assert_eq!(texts.iter().filter(|&&t| t == "方案高").count(), 1);
}

#[test]
fn single_letter_weighted_and_punct_shortcodes_rank_above_system_dict() {
    let base = Dictionary::parse("阿\ta\t900000\n安\tan\t800000\n").unwrap();
    let mut engine = Engine::new(base);
    engine.toggle_charset_filter();
    let raw = "哎\ta\t0\n啊\ta\t2\n啊！\ta\t1\n啊？\ta\t1\n标点简码\ta'\t5\n";
    let preview = ShortcodeTable::preview_import(raw, crate::ShortcodeColumns::WordFirst);
    engine.set_shortcodes(preview.table);

    // 1) 严格五梯队默认顺序：全局简码 ＞ 方案简码〔单字＋单字带符号〕 ＞ 同编码 GB2312 单字 ＞ 方案简码〔词组〕 ＞ 其余
    engine.set_input("a");
    let texts: Vec<String> = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .map(|c| c.text)
        .collect();
    assert_eq!(&texts[..6], ["啊", "啊！", "啊？", "哎", "阿", "安"]);

    // 2) 带标点编码简码（全局或方案）在非拼音编码下同样直出
    engine.set_input("a'");
    let punct_texts: Vec<String> = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .map(|c| c.text)
        .collect();
    assert_eq!(punct_texts.first().map(String::as_str), Some("标点简码"));

    // 3) 关闭默认基础词库且未设全局简码时，方案简码单字与单字带符号仍居 GB2312 单字与词组之前
    engine.set_base_words(false);
    engine.set_global_shortcodes(ShortcodeTable::default());
    engine.set_input("a");
    let no_base_texts: Vec<String> = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .map(|c| c.text)
        .collect();
    assert_eq!(
        &no_base_texts[..6],
        ["啊", "啊！", "啊？", "哎", "阿", "安"]
    );
}

#[test]
fn shortcode_gb2312_five_tier_supports_manual_sequence_override() {
    use crate::SequenceAction;
    let base = Dictionary::parse("阿\ta\t900000\n𠼞\ta\t800000\n安全\ta\t700000\n").unwrap();
    let dir = std::env::temp_dir().join(format!("yiime-wz1-seq-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut engine = Engine::new(base).with_sequence_file(dir.join("sequence.tsv"));
    engine.set_global_shortcodes(ShortcodeTable::parse_text("a\t全局词\n"));
    engine.set_shortcodes(ShortcodeTable::parse_text("a\t啊\na\t啊？\na\t方案词组\n"));
    engine.set_input("a");

    let texts = |e: &Engine| -> Vec<String> {
        e.query()
            .unwrap()
            .candidates
            .items
            .into_iter()
            .map(|c| c.text)
            .collect()
    };
    let initial = texts(&engine);
    assert_eq!(
        &initial[..7],
        ["全局词", "啊", "啊？", "阿", "方案词组", "𠼞", "安全"]
    );

    // Ctrl+J 将 T4 方案简码词组「方案词组」前移到 T3 GB2312 单字「阿」之前
    let target = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .find(|c| c.text == "方案词组")
        .unwrap();
    assert!(engine.adjust_sequence(&target, SequenceAction::MoveForward));
    let moved = texts(&engine);
    assert_eq!(
        &moved[..7],
        ["全局词", "啊", "啊？", "方案词组", "阿", "𠼞", "安全"]
    );

    // Ctrl+L 重置后恢复默认五梯队顺序
    assert!(engine.adjust_sequence(&target, SequenceAction::Reset));
    assert_eq!(
        &texts(&engine)[..7],
        ["全局词", "啊", "啊？", "阿", "方案词组", "𠼞", "安全"]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn boost_mode_keeps_gb2312_single_above_scheme_shortcode_phrase() {
    let base = Dictionary::parse("的\tde\t90000\n").unwrap();
    let scheme = Dictionary::parse("德\tde\t50\n").unwrap();
    let mut engine = Engine::new(base);
    engine.set_extra_dictionaries_with_scheme_tail(vec![scheme], 1);
    engine.set_shortcode_priority_mode(crate::ShortcodePriority::Boost);
    engine.set_global_shortcodes(ShortcodeTable::parse_text("de\t全局项\n"));
    engine.set_shortcodes(ShortcodeTable::parse_text("de\t得\nde\t第二\n"));
    engine.set_input("de");

    let texts: Vec<String> = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .map(|c| c.text)
        .collect();
    let pos = |w: &str| texts.iter().position(|t| t == w).unwrap();
    assert!(pos("全局项") < pos("得"));
    assert!(pos("得") < pos("的"));
    assert!(pos("的") < pos("第二"));
    assert!(pos("德") < pos("第二"));
}

#[test]
fn boost_mode_with_user_word_priority_top_without_scheme_dict_keeps_gb2312_single_above_shortcode_phrase()
 {
    let base = Dictionary::parse("的\tde\t90000\n").unwrap();
    let mut engine = Engine::new(base);
    engine.set_user_word_priority_top(true);
    engine.set_shortcode_priority_mode(crate::ShortcodePriority::Boost);
    engine.set_global_shortcodes(ShortcodeTable::parse_text("de\t全局项\n"));
    engine.set_shortcodes(ShortcodeTable::parse_text("de\t得\nde\t第二\n"));
    engine.set_input("de");

    let texts: Vec<String> = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .map(|c| c.text)
        .collect();
    let pos = |w: &str| texts.iter().position(|t| t == w).unwrap();
    assert!(pos("全局项") < pos("得"));
    assert!(pos("得") < pos("的"));
    assert!(pos("的") < pos("第二"));
}

#[test]
fn multi_scheme_dict_max_freq_reserve_order_independent() {
    let mut a_tsv = String::from("目标词\tni hao\t1\n");
    for i in 0..520 {
        a_tsv.push_str(&format!("填充{i}\tni hao\t2\n"));
    }
    let b_tsv = "目标词\tni hao\t10000\n";
    for swapped in [false, true] {
        let base = Dictionary::parse("占位\tni hao\t999999\n").unwrap();
        let dict_a = Dictionary::parse(&a_tsv).unwrap();
        let dict_b = Dictionary::parse(b_tsv).unwrap();
        let mut engine = Engine::new(base);
        let extras = if swapped {
            vec![dict_b, dict_a]
        } else {
            vec![dict_a, dict_b]
        };
        engine.set_extra_dictionaries_with_scheme_tail(extras, 2);
        engine.set_input("nihao");
        let query = engine.query().unwrap();
        assert_eq!(
            query.candidates.items.first().map(|c| c.text.as_str()),
            Some("目标词"),
            "swapped={swapped}"
        );
    }
}

#[test]
fn custom_scheme_ranks_scheme_above_general_above_domain_without_user_marker() {
    let base = Dictionary::parse("基础\tce shi\t10\n").unwrap();
    let mut domain = Dictionary::parse("领域词\tce shi\t90000\n").unwrap();
    domain.set_tier(yiime_dictionary::DictTier::Domain);
    let mut general = Dictionary::parse("通用词\tce shi\t50\n").unwrap();
    general.set_tier(yiime_dictionary::DictTier::General);
    let scheme = Dictionary::parse("方案词\tce shi\t1\n").unwrap();

    let mut engine = Engine::new(base);
    engine.set_extra_dictionaries_with_scheme_tail(vec![domain, general, scheme], 1);
    engine.set_input("ceshi");
    let query = engine.query().unwrap();
    let texts: Vec<&str> = query
        .candidates
        .items
        .iter()
        .map(|c| c.text.as_str())
        .collect();
    let pos = |w: &str| texts.iter().position(|t| *t == w).unwrap();
    assert!(pos("方案词") < pos("通用词"), "texts={texts:?}");
    assert!(pos("通用词") < pos("领域词"), "texts={texts:?}");
    assert!(
        !engine.is_user_extra_dict_word("领域词", &["ce".into(), "shi".into()]),
        "domain dictionary must never be classified as user dictionary"
    );
}

#[test]
fn general_beats_domain_even_without_scheme_hit_and_ttl_pin_wins() {
    let base = Dictionary::parse("基础\tce shi\t10\n").unwrap();
    let mut domain = Dictionary::parse("领域词\tmu biao\t90000\n").unwrap();
    domain.set_tier(yiime_dictionary::DictTier::Domain);
    let mut general = Dictionary::parse("通用词\tmu biao\t5\n").unwrap();
    general.set_tier(yiime_dictionary::DictTier::General);
    let scheme = Dictionary::parse("无关方案\tce shi\t1\n").unwrap();

    let mut engine = Engine::new(base);
    engine.set_extra_dictionaries_with_scheme_tail(vec![domain, general, scheme], 1);
    engine.set_input("mubiao");
    let texts: Vec<String> = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .map(|c| c.text)
        .collect();
    let pos = |w: &str| texts.iter().position(|t| t == w).unwrap();
    assert!(pos("通用词") < pos("领域词"), "texts={texts:?}");

    // 对低层级的领域词触发 TTL 短期锁定后，再查同拼音时仍须位于方案词库之前
    let base2 = Dictionary::parse("基础\tce shi\t10\n").unwrap();
    let mut domain2 = Dictionary::parse("锁定词\tce shi\t5\n").unwrap();
    domain2.set_tier(yiime_dictionary::DictTier::Domain);
    let scheme2 = Dictionary::parse("方案词\tce shi\t9000\n").unwrap();
    let mut engine2 = Engine::new(base2);
    engine2.set_extra_dictionaries_with_scheme_tail(vec![domain2, scheme2], 1);
    engine2.record_ttl_pin("ceshi", "锁定词");
    engine2.set_input("ceshi");
    let pinned_texts: Vec<String> = engine2
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .map(|c| c.text)
        .collect();
    assert_eq!(
        pinned_texts.first().map(String::as_str),
        Some("锁定词"),
        "{pinned_texts:?}"
    );
}

#[test]
fn scheme_phrases_outrank_general_and_domain_gb2312_single_chars() {
    // 主词库无该单字，GB2312 单字「中」「国」仅来自通用扩展 / 分类词库；
    // 自定义方案定义词组与单字均须严格高于 General，General 高于 Domain。
    let base = Dictionary::parse("占位\tzhan wei\t10\n").unwrap();
    let mut domain = Dictionary::parse("国\tz\t99000\n").unwrap();
    domain.set_tier(yiime_dictionary::DictTier::Domain);
    let mut general = Dictionary::parse("中\tz\t99000\n").unwrap();
    general.set_tier(yiime_dictionary::DictTier::General);
    let scheme = Dictionary::parse("自定义词组\tz\t1\n").unwrap();

    let mut engine = Engine::new(base);
    engine.set_extra_dictionaries_with_scheme_tail(vec![domain, general, scheme], 1);
    engine.set_input("z");
    let texts: Vec<String> = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .map(|c| c.text)
        .collect();
    let pos = |w: &str| texts.iter().position(|t| t == w).unwrap();
    assert!(pos("自定义词组") < pos("中"), "texts={texts:?}");
    assert!(pos("中") < pos("国"), "texts={texts:?}");
}

#[test]
fn wbd10_seven_source_ranking_and_explain_trace() {
    let base = Dictionary::parse("底座词\tni hao\t50000\n").unwrap();
    let mut personal = Dictionary::parse("个人库词\tni hao\t10\n").unwrap();
    personal.set_tier(yiime_dictionary::DictTier::Personal);
    let mut general = Dictionary::parse("通用扩展\tni hao\t90000\n").unwrap();
    general.set_tier(yiime_dictionary::DictTier::General);
    let mut domain = Dictionary::parse("领域词库\tni hao\t95000\n").unwrap();
    domain.set_tier(yiime_dictionary::DictTier::Domain);
    let scheme = Dictionary::parse("方案词条\tni hao\t5\n").unwrap();

    let mut engine = Engine::new(base);
    engine.set_extra_dictionaries_with_scheme_tail(vec![domain, general, personal, scheme], 1);
    engine
        .set_custom_phrases(vec![CustomPhrase::new("nihao", "自定义短语")])
        .unwrap();
    engine.set_shortcodes(ShortcodeTable::parse_text("nihao\t方案简码\n"));
    engine.set_input("nihao");

    let items = engine.query().unwrap().candidates.items;
    let texts: Vec<&str> = items.iter().map(|c| c.text.as_str()).collect();
    let pos = |w: &str| texts.iter().position(|t| *t == w).expect(w);

    assert!(pos("自定义短语") < pos("方案简码"), "{texts:?}");
    assert!(pos("方案简码") < pos("方案词条"), "{texts:?}");
    assert!(pos("方案词条") < pos("个人库词"), "{texts:?}");
    assert!(pos("个人库词") < pos("底座词"), "{texts:?}");
    assert!(pos("底座词") < pos("通用扩展"), "{texts:?}");
    assert!(pos("通用扩展") < pos("领域词库"), "{texts:?}");

    let sc_trace = engine.explain_candidate_rank(&items[pos("方案简码")]);
    assert_eq!(sc_trace.tier, "shortcode");
    let cp_trace = engine.explain_candidate_rank(&items[pos("自定义短语")]);
    assert_eq!(cp_trace.tier, "custom_phrase");
    let sch_trace = engine.explain_candidate_rank(&items[pos("方案词条")]);
    assert_eq!(sch_trace.tier, "scheme");
    let base_trace = engine.explain_candidate_rank(&items[pos("底座词")]);
    assert_eq!(base_trace.tier, "base");
}

#[test]
fn authority_order_custom_phrase_gt_t1_gt_t2_gt_ttl_pin_and_scheme_isolated() {
    let base = Dictionary::parse("电子\tdz\t50000\n打折\tdz\t40000\n").unwrap();
    let mut engine = Engine::new(base);
    engine.set_global_shortcodes(ShortcodeTable::parse_text("dz\t打造\n"));
    engine.set_shortcodes(ShortcodeTable::parse_text("dz\t打\ndz\t电子\n"));
    let mut p1 = CustomPhrase::new("dz", "地址一");
    p1.weight = 100;
    let mut p2 = CustomPhrase::new("dz", "地址二");
    p2.weight = 10;
    engine.set_custom_phrases(vec![p2, p1]).unwrap();
    engine.record_ttl_pin_at("dz", "打折", Engine::current_unix_secs());
    engine.set_input("dz");
    let items = engine.query().unwrap().candidates.items;
    let texts: Vec<&str> = items.iter().map(|c| c.text.as_str()).collect();
    assert_eq!(
        &texts[..5],
        ["打造", "打", "地址一", "地址二", "打折"],
        "{texts:?}"
    );
    // 自定义 4 槽拖拽顺序：[CustomPhrase, TtlPin, T1, T2]
    engine.set_top_rank_order([
        crate::TopRankLayer::CustomPhrase,
        crate::TopRankLayer::TtlPin,
        crate::TopRankLayer::T1Global,
        crate::TopRankLayer::T2SchemeSingle,
    ]);
    let reordered: Vec<String> = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .map(|c| c.text)
        .collect();
    assert_eq!(
        &reordered[..5],
        ["地址一", "地址二", "打折", "打造", "打"],
        "{reordered:?}"
    );
    // 切换双拼必须清空 ttl_pins，防跨方案串味
    engine.set_shuangpin(Some(crate::ShuangpinScheme::Xiaohe));
    assert!(engine.ttl_pins.is_empty());
}

#[test]
fn custom_phrase_n_ascending_survives_user_word_priority_top_and_preserves_meta() {
    let base = Dictionary::parse("甲词\tni hao\t50000\n乙词\tni hao\t40000\n").unwrap();
    let mut engine = Engine::new(base);
    engine.set_user_word_priority_top(true);
    engine.set_shortcodes(ShortcodeTable::parse_text("nihao\t甲词\n"));
    let mut p1 = CustomPhrase::new("nihao", "高权短语");
    p1.weight = 100;
    let mut p2 = CustomPhrase::new("nihao", "低权短语");
    p2.weight = 10;
    engine.set_custom_phrases(vec![p2, p1]).unwrap();
    engine.set_input("nihao");

    let items = engine.query().unwrap().candidates.items;
    let pos = |w: &str| items.iter().position(|c| c.text == w).expect(w);
    // Custom(1) 高权短语必须稳居 Custom(2) 低权短语之前
    assert!(pos("高权短语") < pos("低权短语"), "items={items:?}");
    // 同词命中简码时必须保留原候选音节元数据（不被空壳擦除）
    assert!(
        !items[pos("甲词")].syllables.is_empty(),
        "shortcode must keep syllables"
    );
}
