//! 输入条件的缓存隔离和模型概率归一化。
use super::{compose_key, log_softmax};
use yiime_dictionary::SyllablePattern;

#[test]
fn cached_char_distributions_distinguish_context_and_complete_syllables() {
    let exact = [SyllablePattern::complete("ni")];
    let mut partial = exact;
    partial[0].complete = false;
    assert_ne!(compose_key("早上", &exact), compose_key("晚上", &exact));
    assert_ne!(compose_key("早上", &exact), compose_key("早上", &partial));
}

#[test]
fn large_logits_still_normalize() {
    let scores = log_softmax(&[10_000.0, 9_999.0, 9_998.0]);
    assert!(scores.windows(2).all(|pair| pair[0] > pair[1]));
    let mass: f64 = scores.iter().map(|score| score.exp()).sum();
    assert!((mass - 1.0).abs() < 1e-12);
}

struct PreferLast;

impl super::ChoiceModel for PreferLast {
    fn align(&self, _keys: &str, syllables: &[String]) -> Option<Vec<u32>> {
        (!syllables.is_empty()).then(|| vec![1])
    }

    fn letter_units(&self, _keys: &str) -> Vec<u32> {
        vec![1]
    }

    fn score(&self, _context: &str, _typed: &[u32], texts: &[&str]) -> Vec<f32> {
        (0..texts.len()).map(|i| 20.0 * i as f32).collect()
    }

    fn supports_next_marks(&self) -> bool {
        true
    }
}

fn test_engine() -> crate::Engine {
    let mut engine = crate::Engine::new(
        yiime_dictionary::Dictionary::parse("你\tni\t100\n泥\tni\t10\n").unwrap(),
    );
    engine.set_choice_model(Some(std::sync::Arc::new(PreferLast)));
    engine
}

struct PreferLearnedShape;

impl crate::Learner for PreferLearnedShape {
    fn record(&mut self, _: &crate::Candidate) {}
    fn weight(&self, text: &str) -> u32 {
        if text == "乙" { 1000 } else { 0 }
    }
    fn choice_weight(&self, _: &str, text: &str) -> u32 {
        self.weight(text)
    }
}

#[test]
fn shape_only_keeps_order_without_requesting_neural_models() {
    let mut engine = test_engine().with_learner(Box::new(PreferLearnedShape));
    let table =
        yiime_dictionary::CodeTable::parse("甲\tab\t50\n乙\tab\t10\n丙\tabc\t20\n").unwrap();
    engine.set_code_scheme(Some(crate::CodeScheme::new("test", table)));
    engine.set_phonetic(false);
    assert!(engine.uses_shape_only());
    for (key, expected) in [('a', None), ('b', Some("甲")), ('c', Some("丙"))] {
        engine.push(key);
        let query = engine.query();
        if let Some(expected) = expected {
            assert_eq!(query.unwrap().candidates.items[0].text, expected);
        }
        assert!(!engine.rescoring_pending());
        assert!(!engine.request_rescoring());
    }
    engine.set_private(true);
    assert!(!engine.request_rescoring());
}

#[test]
fn mixed_choice_only_moves_eligible_slots_and_respects_manual_selection() {
    use crate::{Candidate, CandidateKind};

    let mut engine = test_engine();
    for key in "ni".chars() {
        engine.push(key);
    }
    engine.recent_picks.note("ni", "拟");
    let candidate = |text: &str, kind| Candidate {
        text: text.to_string(),
        kind,
        syllables: vec!["ni".to_owned()],
        reading: None,
        translation: None,
        aux_code: None,
    };
    let mut candidates = [
        candidate("你", CandidateKind::Chinese),
        candidate("码", CandidateKind::Code),
        candidate("拟", CandidateKind::Chinese),
        candidate("泥", CandidateKind::Chinese),
    ];
    let request = engine.rerank_choices(&mut candidates).unwrap();
    assert_eq!(request.texts, ["你", "泥"]);
    let choice = engine.choice.as_ref().unwrap();
    *choice.scored.borrow_mut() = Some((request, vec![0.0, 100.0], 1));
    engine.rerank_choices(&mut candidates);
    assert_eq!(candidates.map(|c| c.text), ["泥", "码", "拟", "你"]);
}

#[test]
fn keystrokes_and_privacy_drop_work_from_the_previous_query() {
    let mut engine = test_engine();
    for key in "ni".chars() {
        engine.push(key);
    }
    let _ = engine.query();
    assert!(engine.rescoring_pending());
    assert!(engine.request_rescoring());
    engine.push('h');
    assert!(!engine.rescoring_pending());
    engine.clear();
    engine.set_private(true);
    for key in "ni".chars() {
        engine.push(key);
    }
    let _ = engine.query();
    assert!(!engine.rescoring_pending());
    assert!(!engine.request_rescoring());
    assert!(!engine.poll_rescoring());
}

#[test]
fn same_length_bucket_blocks_short_word_from_replacing_sentence_lead() {
    use crate::{Candidate, CandidateKind};
    let mut engine = test_engine();
    for key in "nihao".chars() {
        engine.push(key);
    }
    let make = |text: &str, kind, syls: &[&str]| Candidate {
        text: text.to_string(),
        kind,
        syllables: syls.iter().map(|s| (*s).to_owned()).collect(),
        reading: None,
        translation: None,
        aux_code: None,
    };
    let mut candidates = [
        make("你好", CandidateKind::Sentence, &["ni", "hao"]),
        make("你", CandidateKind::Chinese, &["ni"]),
        make("拟好", CandidateKind::Chinese, &["ni", "hao"]),
    ];
    let request = engine.rerank_choices(&mut candidates).unwrap();
    let choice = engine.choice.as_ref().unwrap();
    let mut logits = vec![0.0; request.texts.len()];
    for (i, t) in request.texts.iter().enumerate() {
        if t == "你" {
            logits[i] = 200.0;
        } else if t == "拟好" {
            logits[i] = 100.0;
        }
    }
    *choice.scored.borrow_mut() = Some((request, logits, 1));
    engine.rerank_choices(&mut candidates);
    assert_eq!(
        candidates[0].text, "拟好",
        "同字长候选可参与竞争，但单字不得顶替 2 字整句首位"
    );
}

#[test]
fn ttl_pin_promotes_within_ttl_expires_after_and_respects_privacy() {
    use crate::{Candidate, CandidateKind};
    let mut engine = test_engine();
    engine.set_input("ni");
    let now = 1_700_000_000i64;
    engine.record_ttl_pin_at("ni", "泥", now);
    let make = |text: &str, kind| Candidate {
        text: text.to_string(),
        kind,
        syllables: vec!["ni".to_owned()],
        reading: None,
        translation: None,
        aux_code: None,
    };
    let mut items = [
        make("短语", CandidateKind::Custom(1)),
        make("你", CandidateKind::Chinese),
        make("泥", CandidateKind::Chinese),
    ];
    engine.apply_ttl_pin_at(&mut items, now + 60);
    assert_eq!(items.map(|c| c.text), ["短语", "泥", "你"]);

    let mut expired = [
        make("短语", CandidateKind::Custom(1)),
        make("你", CandidateKind::Chinese),
        make("泥", CandidateKind::Chinese),
    ];
    engine.apply_ttl_pin_at(&mut expired, now + crate::sentence::PIN_TTL_SECS + 1);
    assert_eq!(expired.map(|c| c.text), ["短语", "你", "泥"]);

    engine.set_private(true);
    engine.record_ttl_pin_at("ni", "拟", now + 10);
    assert_eq!(
        engine.ttl_pins.get("ni").map(|p| p.text.as_str()),
        Some("泥")
    );
}

#[test]
fn rerank_quality_gate_records_baseline_vs_head_hits() {
    use super::ChoiceScore;
    let engine = test_engine();
    engine.last_choice_scores.borrow_mut().extend([
        ChoiceScore {
            text: "你".into(),
            rank: 0,
            model: 0.0,
            language_model: 0.0,
            prior: 0.0,
        },
        ChoiceScore {
            text: "泥".into(),
            rank: 1,
            model: 5.0,
            language_model: 0.0,
            prior: 0.0,
        },
    ]);
    engine.observe_rerank_gate("泥");
    let gate = engine.rerank_quality_gate();
    assert_eq!(gate.samples, 1);
    assert_eq!(gate.baseline_top1, 0);
    assert_eq!(gate.head_top1, 1);
    assert_eq!(gate.gain(), 1);
}

#[test]
fn predict_next_words_respects_privacy_filters_and_falls_back_to_marks() {
    use crate::NextWordCandidate;
    use std::sync::Arc;

    struct WithNextWords;
    impl super::ChoiceModel for WithNextWords {
        fn align(&self, _keys: &str, _syllables: &[String]) -> Option<Vec<u32>> {
            None
        }
        fn letter_units(&self, _keys: &str) -> Vec<u32> {
            Vec::new()
        }
        fn score(&self, _context: &str, _typed: &[u32], _texts: &[&str]) -> Vec<f32> {
            Vec::new()
        }
        fn next_words(
            &self,
            _context: &str,
            _english: bool,
            _limit: usize,
        ) -> Vec<NextWordCandidate> {
            vec![
                NextWordCandidate {
                    text: "，".into(),
                    prob: 0.30,
                    is_punctuation: true,
                },
                NextWordCandidate {
                    text: "。".into(),
                    prob: 0.20,
                    is_punctuation: true,
                },
                NextWordCandidate {
                    text: "好".into(),
                    prob: 0.02,
                    is_punctuation: false,
                },
                NextWordCandidate {
                    text: "吗".into(),
                    prob: 0.0015,
                    is_punctuation: false,
                },
                NextWordCandidate {
                    text: "噪声".into(),
                    prob: 0.0001,
                    is_punctuation: false,
                },
            ]
        }
    }

    struct MarksOnly;
    impl super::ChoiceModel for MarksOnly {
        fn align(&self, _keys: &str, _syllables: &[String]) -> Option<Vec<u32>> {
            None
        }
        fn letter_units(&self, _keys: &str) -> Vec<u32> {
            Vec::new()
        }
        fn score(&self, _context: &str, _typed: &[u32], _texts: &[&str]) -> Vec<f32> {
            Vec::new()
        }
        fn supports_next_marks(&self) -> bool {
            true
        }
        fn next_marks(&self, _context: &str, _english: bool, _limit: usize) -> Vec<String> {
            vec!["，".into()]
        }
    }

    let mut engine = test_engine();
    engine.set_choice_model(Some(Arc::new(WithNextWords)));
    engine.set_next_marks_per_page(1);
    engine.rescoring_before = Some("今天天气真".into());

    let predicted = engine.predict_next_words(5);
    let texts: Vec<&str> = predicted.iter().map(|c| c.text.as_str()).collect();
    assert_eq!(texts, vec!["，", "好", "吗"]);

    engine.set_private(true);
    assert!(engine.predict_next_words(5).is_empty());

    engine.set_private(false);
    engine.rescoring_before = Some("今天天气真".into());
    engine.set_choice_model(Some(Arc::new(MarksOnly)));
    let fallback = engine.predict_next_words(4);
    assert_eq!(fallback.len(), 1);
    assert_eq!(fallback[0].text, "，");
    assert!(fallback[0].is_punctuation);
}

#[test]
fn wbb_single_stage_uses_l1_page_cache_and_enforces_full_coverage_for_shuru() {
    use crate::{Candidate, CandidateKind};
    use std::sync::Arc;

    struct SingleStagePermissive;
    impl super::ChoiceModel for SingleStagePermissive {
        fn align(&self, _keys: &str, syllables: &[String]) -> Option<Vec<u32>> {
            (!syllables.is_empty()).then(|| vec![0])
        }
        fn letter_units(&self, _keys: &str) -> Vec<u32> {
            Vec::new()
        }
        fn score(&self, _context: &str, _typed: &[u32], texts: &[&str]) -> Vec<f32> {
            texts
                .iter()
                .map(|t| match *t {
                    "书" => 100.0,
                    "数入" => 10.0,
                    "输入" => 2.0,
                    _ => 0.0,
                })
                .collect()
        }
        fn is_single_stage(&self) -> bool {
            true
        }
    }

    let dict = yiime_dictionary::Dictionary::parse(
        "输入\tshu ru\t500\n数入\tshu ru\t300\n书\tshu\t900\n如\tru\t200\n",
    )
    .unwrap();
    let mut engine = crate::Engine::new(dict);
    engine.set_choice_model(Some(Arc::new(SingleStagePermissive)));
    assert!(engine.choice_model_is_single_stage());

    engine.set_input("shuru");
    let first = engine.query().unwrap();
    assert!(!engine.last_trace().cache_hit);
    assert_eq!(first.marked_text(), "shu'ru");

    let second = engine.query().unwrap();
    assert!(
        engine.last_trace().cache_hit,
        "单阶段模型必须复用 L1 64 槽确定性页缓存"
    );
    assert_eq!(second.marked_text(), "shu'ru");

    // 即使模型自身 align 过宽，Core 层仍必须拦截只覆盖首音节的前缀单字“书”。
    let mut items = vec![
        Candidate {
            text: "输入".into(),
            kind: CandidateKind::Chinese,
            syllables: vec!["shu".into(), "ru".into()],
            reading: None,
            translation: None,
            aux_code: None,
        },
        Candidate {
            text: "书".into(),
            kind: CandidateKind::Chinese,
            syllables: vec!["shu".into()],
            reading: None,
            translation: None,
            aux_code: None,
        },
        Candidate {
            text: "数入".into(),
            kind: CandidateKind::Chinese,
            syllables: vec!["shu".into(), "ru".into()],
            reading: None,
            translation: None,
            aux_code: None,
        },
    ];
    let req = engine.rerank_choices(&mut items).unwrap();
    assert!(!req.texts.iter().any(|t| t == "书"));
    assert_eq!(req.texts, vec!["输入", "数入"]);
}

#[test]
fn wbb_char_table_prewarm_does_not_trigger_false_correction_or_pollute_compose_queue() {
    use std::collections::HashMap;
    use std::sync::Arc;

    let dict = yiime_dictionary::Dictionary::parse(
        "你\tni\t500\n好\thao\t500\n吗\tma\t400\n你好\tni hao\t800\n明\tming\t400\n天\ttian\t400\n",
    )
    .unwrap();
    let mut engine = crate::Engine::new(dict);
    engine.set_choice_model(Some(Arc::new(PreferLast)));
    let mut index = HashMap::new();
    for (i, ch) in ['你', '好', '吗', '明', '天'].into_iter().enumerate() {
        index.insert(ch, i as u32);
    }
    let table = super::CharTable::new(
        Arc::new(index),
        vec![vec![0.0, -10.0, -10.0, -10.0, -10.0]; 4],
    );
    let key = compose_key(
        "",
        &[
            SyllablePattern::complete("ni"),
            SyllablePattern::complete("hao"),
            SyllablePattern {
                text: "m",
                complete: false,
            },
        ],
    );
    engine
        .choice
        .as_ref()
        .unwrap()
        .insert_table(key, Some(Arc::new(table)));
    engine.set_input("nihaom");
    let query = engine.query().unwrap();
    assert!(
        query.correction.is_none(),
        "预热的负向 CharTable 不得在跨尺度纠错中误改合法输入 nihaom"
    );
    assert!(
        engine
            .choice
            .as_ref()
            .unwrap()
            .compose_wanted
            .borrow()
            .len()
            <= 2,
        "拼写纠错变体不得灌入 compose_wanted 队列"
    );
}

#[test]
fn wbb_special_and_symbol_modes_bypass_neural_reranking() {
    let mut engine = test_engine();
    engine.set_input("ni");
    assert!(engine.allows_neural_reranking());

    engine.clear();
    assert!(!engine.allows_neural_reranking());

    engine.set_input("v1+2");
    assert!(!engine.allows_neural_reranking());

    engine.set_input("no-way");
    assert!(!engine.allows_neural_reranking());
}

/// WBQ.2 硬契约：模型异常/空分数/NaN/长度不匹配时零感回退 L0 词典频序，绝不生成词典外怪词。
#[test]
fn wbq2_choice_model_contract_rerank_only_and_graceful_fallback() {
    use crate::{Candidate, CandidateKind};

    let mut engine = test_engine();
    engine.set_input("ni");
    let candidate = |text: &str| Candidate {
        text: text.to_string(),
        kind: CandidateKind::Chinese,
        syllables: vec!["ni".to_owned()],
        reading: None,
        translation: None,
        aux_code: None,
    };

    // 1. 长度不匹配 / NaN 分数不得污染 L0 词频顺序或 panic。
    let mut cands = [candidate("你"), candidate("泥")];
    let req = engine.rerank_choices(&mut cands).unwrap();
    let pool: std::collections::BTreeSet<_> = cands.iter().map(|c| c.text.clone()).collect();
    *engine.choice.as_ref().unwrap().scored.borrow_mut() = Some((req.clone(), vec![f32::NAN], 1));
    engine.rerank_choices(&mut cands);
    assert_eq!(
        cands.iter().map(|c| c.text.as_str()).collect::<Vec<_>>(),
        vec!["你", "泥"]
    );

    // 2. 即使注入额外高分项，结果集合也严格受限于确定性词典池（只重排、不生成怪词）。
    *engine.choice.as_ref().unwrap().scored.borrow_mut() = Some((req, vec![1.0, 99.0, 999.0], 1));
    engine.rerank_choices(&mut cands);
    let after: std::collections::BTreeSet<_> = cands.iter().map(|c| c.text.clone()).collect();
    assert_eq!(after, pool);

    // 3. 模型缺失时零感回退词典频序。
    engine.set_choice_model(None);
    engine.set_input("ni");
    let q = engine.query().unwrap();
    assert_eq!(q.candidates.items[0].text, "你");
}

/// WBQ.1 固定盲测集核心回归：验证 Top-1 首选率与每键 P99 耗时均在门禁预算内。
#[test]
fn wbq1_fixed_blind_corpus_top1_and_latency_budget() {
    let dict = yiime_dictionary::Dictionary::parse(
        "你好\tni hao\t9000\n泥好\tni hao\t100\n谢谢\txie xie\t8500\n今天\tjin tian\t8200\n明天\tming tian\t8100\n中国\tzhong guo\t9500\n输入\tshu ru\t7800\n方案\tfang an\t7600\n逸码\tyi ma\t7500\n电脑\tdian nao\t7400\n",
    )
    .unwrap();
    let mut engine = crate::Engine::new(dict);
    let cases = [
        ("nihao", "你好"),
        ("xiexie", "谢谢"),
        ("jintian", "今天"),
        ("mingtian", "明天"),
        ("zhongguo", "中国"),
        ("shuru", "输入"),
        ("fangan", "方案"),
        ("yima", "逸码"),
        ("diannao", "电脑"),
    ];
    let mut hits = 0usize;
    let mut samples = Vec::with_capacity(cases.len());
    for (input, expected) in cases {
        let start = std::time::Instant::now();
        engine.clear();
        for ch in input.chars() {
            engine.push(ch);
        }
        let top1 = engine
            .query()
            .ok()
            .and_then(|q| q.candidates.items.into_iter().next())
            .map(|c| c.text);
        samples.push(start.elapsed().as_secs_f64() * 1000.0);
        if top1.as_deref() == Some(expected) {
            hits += 1;
        }
    }
    samples.sort_by(f64::total_cmp);
    let p99 = samples[(samples.len() * 99 / 100).min(samples.len() - 1)];
    assert_eq!(hits, cases.len(), "blind Top-1 accuracy regressed");
    assert!(
        p99 < 25.0,
        "blind per-word P99 latency too high: {p99:.3}ms"
    );
}
