use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use yiime_dictionary::Dictionary;

use super::{AutoWordMode, Candidate, CandidateKind, Engine, USER_WORDS_YAML_FILE};

struct LearningDir(PathBuf);

impl LearningDir {
    fn new() -> Self {
        static ID: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "yima-guided-{}-{}",
            std::process::id(),
            ID.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn yaml(&self) -> PathBuf {
        self.0.join(USER_WORDS_YAML_FILE)
    }
}

impl Drop for LearningDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn word(text: &str, syllables: &[&str]) -> Candidate {
    Candidate {
        text: text.to_owned(),
        kind: CandidateKind::Chinese,
        syllables: syllables.iter().map(|s| (*s).to_owned()).collect(),
        reading: None,
        translation: None,
        aux_code: None,
    }
}

fn fixture() -> (Engine, LearningDir) {
    let dir = LearningDir::new();
    let mut engine =
        Engine::new(Dictionary::parse("你\tni\t100\n好\thao\t100\n我\two\t100\n").unwrap());
    engine.with_user_words_yaml(&dir.0);
    (engine, dir)
}

fn type_keys(engine: &mut Engine, keys: &str) {
    for c in keys.chars() {
        engine.push(c);
    }
}

#[test]
fn guided_word_saves_the_complete_selection_once_after_multiple_choices() {
    let (mut engine, dir) = fixture();
    engine.set_hold_selections(false);
    type_keys(&mut engine, "wo");
    assert_eq!(engine.commit(&word("我", &["wo"])), "我");
    assert!(engine.start_making_word());
    type_keys(&mut engine, "nihao");
    let (partial, made) = engine.commit_make_word(&word("你", &["ni"]));
    assert_eq!(partial, "");
    assert!(made.is_none());
    assert!(!dir.yaml().exists());
    assert!(engine.is_making_word());
    assert_eq!(engine.composition().text(), "hao");
    let (commit, made) = engine.commit_make_word(&word("好", &["hao"]));
    assert_eq!(commit, "你好");
    assert_eq!(made.unwrap().text, "你好");
    assert!(!engine.is_making_word());
    let file = std::fs::read_to_string(dir.yaml()).unwrap();
    assert_eq!(
        file.lines()
            .filter(|line| line.starts_with("你好\t"))
            .count(),
        1
    );
    assert!(!file.contains("我你"));
}

#[test]
fn guided_word_can_be_cancelled_and_never_persists_private_input() {
    let (mut engine, dir) = fixture();
    assert!(engine.start_making_word());
    type_keys(&mut engine, "ni");
    assert_eq!(engine.take_raw(), "ni");
    assert!(!engine.is_making_word());
    assert!(!dir.yaml().exists());

    assert!(engine.start_making_word());
    engine.set_private(true);
    assert!(!engine.is_making_word());
    assert!(!engine.start_making_word());
    type_keys(&mut engine, "nihao");
    let (commit, made) = engine.commit_make_word(&word("你好", &["ni", "hao"]));
    assert_eq!(commit, "你好");
    assert!(made.is_none());
    assert!(!dir.yaml().exists());

    engine.set_private(false);
    engine.set_auto_word_mode(AutoWordMode::Off);
    assert!(!engine.start_making_word());
}

#[test]
fn shortcut_preserves_partial_choice_then_commits_the_complete_word() {
    use super::ExplicitWordError;

    let (mut engine, dir) = fixture();
    engine.set_hold_selections(true);
    engine.set_auto_word_mode(AutoWordMode::ExplicitOnly);
    type_keys(&mut engine, "nihao");
    let first = word("你", &["ni"]);
    assert_eq!(
        engine.try_commit_explicit_word(Some(&first)),
        Err(ExplicitWordError::Incomplete)
    );
    assert_eq!(engine.composition().text(), "nihao");
    assert!(!dir.yaml().exists());

    assert_eq!(engine.commit(&first), "");
    assert_eq!(engine.composition().text(), "hao");
    let (text, receipt) = engine
        .try_commit_explicit_word(Some(&word("好", &["hao"])))
        .unwrap();
    assert_eq!(text, "你好");
    assert_eq!(receipt.text, "你好");
    assert_eq!(receipt.code, "ni hao");
    assert!(engine.composition().is_empty());
    assert!(
        std::fs::read_to_string(dir.yaml())
            .unwrap()
            .contains("你好\tni hao\t100\n")
    );
}

#[test]
fn shortcut_refuses_invalid_private_disabled_and_unwritable_words_without_updating_composition() {
    use super::ExplicitWordError;

    let (mut engine, dir) = fixture();
    type_keys(&mut engine, "nihao");
    let candidate = word("你好", &["ni", "hao"]);
    assert_eq!(
        engine.try_commit_explicit_word(None),
        Err(ExplicitWordError::NoCandidate)
    );
    assert_eq!(
        engine.try_commit_explicit_word(Some(&word("好", &["hao"]))),
        Err(ExplicitWordError::Incomplete)
    );
    engine.set_private(true);
    assert_eq!(
        engine.try_start_making_word(),
        Err(ExplicitWordError::Private)
    );
    assert_eq!(
        engine.try_commit_explicit_word(Some(&candidate)),
        Err(ExplicitWordError::Private)
    );
    assert_eq!(engine.composition().text(), "nihao");
    assert!(!dir.yaml().exists());

    engine.set_private(false);
    engine.set_auto_word_mode(AutoWordMode::Off);
    assert_eq!(
        engine.try_commit_explicit_word(Some(&candidate)),
        Err(ExplicitWordError::Disabled)
    );
    engine.set_auto_word_mode(AutoWordMode::ExplicitOnly);
    engine.set_learning(false);
    assert_eq!(
        engine.try_commit_explicit_word(Some(&candidate)),
        Err(ExplicitWordError::Disabled)
    );
    engine.set_learning(true);
    std::fs::write(dir.yaml(), [0xff]).unwrap();
    assert_eq!(
        engine.try_commit_explicit_word(Some(&candidate)),
        Err(ExplicitWordError::Storage)
    );
    assert_eq!(engine.composition().text(), "nihao");
    assert_eq!(std::fs::read(dir.yaml()).unwrap(), [0xff]);
}

#[test]
fn shortcut_does_not_persist_contact_names_within_a_held_phrase() {
    use super::ExplicitWordError;

    let (mut engine, dir) = fixture();
    assert_eq!(
        engine.set_contacts(&[crate::Contact {
            name: "你好".to_owned(),
            details: Vec::new(),
        }]),
        1
    );
    engine.set_hold_selections(true);
    type_keys(&mut engine, "nihaowo");
    assert_eq!(engine.commit(&word("你好", &["ni", "hao"])), "");
    assert_eq!(engine.held_text(), "你好");
    assert_eq!(
        engine.try_commit_explicit_word(Some(&word("我", &["wo"]))),
        Err(ExplicitWordError::ProtectedWord)
    );
    assert_eq!(engine.composition().text(), "wo");
    assert_eq!(engine.held_text(), "你好");
    assert!(!dir.yaml().exists());
}

#[test]
fn shape_scheme_explicit_word_creates_and_persists_per_scheme_yaml() {
    use crate::CodeScheme;
    use crate::engine::learning::Learner;
    use std::any::Any;
    use std::collections::HashMap;
    use yiime_dictionary::CodeTable;

    #[derive(Default)]
    struct ShapeLearner {
        tables: HashMap<String, CodeTable>,
    }

    impl Learner for ShapeLearner {
        fn record(&mut self, _candidate: &Candidate) {}

        fn weight(&self, _text: &str) -> u32 {
            0
        }

        fn learn_code_word(&mut self, scheme: &str, text: &str, code: &str) {
            self.tables
                .entry(scheme.to_owned())
                .or_default()
                .insert_phrase(text, code, 100);
        }

        fn user_code_words(&self, scheme: &str) -> Option<&CodeTable> {
            self.tables.get(scheme)
        }

        fn remove_user_code_word_exact(
            &mut self,
            scheme: &str,
            text: &str,
            code: &str,
        ) -> std::io::Result<Option<Box<dyn Any + Send>>> {
            Ok(Some(Box::new((
                scheme.to_owned(),
                text.to_owned(),
                code.to_owned(),
            ))))
        }

        fn restore_user_code_word_exact(
            &mut self,
            receipt: &(dyn Any + Send),
        ) -> std::io::Result<bool> {
            if let Some((scheme, text, code)) = receipt.downcast_ref::<(String, String, String)>() {
                self.learn_code_word(scheme, text, code);
                return Ok(true);
            }
            Ok(false)
        }
    }

    let dir = LearningDir::new();
    let mut engine = Engine::new(Dictionary::parse("你\tni\t100\n").unwrap())
        .with_learner(Box::new(ShapeLearner::default()));
    engine.with_user_words_yaml(&dir.0);
    let table = CodeTable::parse("的\tdk\t1\n一\tje\t1\n国\tgu\t1\n").unwrap();
    let mut scheme = CodeScheme::new("yima", table);
    scheme.auto_commit = false;
    scheme.top = true;
    engine.set_code_scheme(Some(scheme));
    engine.set_phonetic(false);

    // 1. Shift+Space via held segment on Yima V20 2-letter table -> user_words.yima.dict.yaml
    engine.set_hold_selections(true);
    type_keys(&mut engine, "dkje");
    let first = Candidate {
        text: "的".to_owned(),
        kind: CandidateKind::Code,
        syllables: Vec::new(),
        reading: None,
        translation: None,
        aux_code: Some("dk".to_owned()),
    };
    assert_eq!(engine.commit(&first), "");
    let last = Candidate {
        text: "一".to_owned(),
        kind: CandidateKind::Code,
        syllables: Vec::new(),
        reading: None,
        translation: None,
        aux_code: Some("je".to_owned()),
    };
    let (committed, made) = engine
        .try_commit_explicit_word(Some(&last))
        .expect("shape explicit word should succeed");
    assert_eq!(committed, "的一");
    assert_eq!(made.text, "的一");
    assert_eq!(made.code, "dkje");
    assert!(
        !dir.yaml().exists(),
        "shape explicit words must not write pinyin YAML"
    );
    let yima_yaml = dir.0.join("user_words.yima.dict.yaml");
    assert!(
        std::fs::read_to_string(&yima_yaml)
            .unwrap()
            .contains("的一\tdkje\t100\n")
    );
    assert!(
        engine
            .learner()
            .user_code_words("yima")
            .unwrap()
            .lookup("dkje", 10)
            .iter()
            .any(|h| h.text == "的一")
    );

    // 2. Restart / rebind loads user_words.yima.dict.yaml into learner
    let mut restarted = Engine::new(Dictionary::parse("你\tni\t100\n").unwrap())
        .with_learner(Box::new(ShapeLearner::default()));
    let scheme2 = CodeScheme::new(
        "yima",
        CodeTable::parse("的\tdk\t1\n一\tje\t1\n国\tgu\t1\n").unwrap(),
    );
    restarted.set_code_scheme(Some(scheme2));
    restarted.set_phonetic(false);
    restarted.with_user_words_yaml(&dir.0);
    assert!(
        restarted
            .learner()
            .user_code_words("yima")
            .unwrap()
            .lookup("dkje", 10)
            .iter()
            .any(|h| h.text == "的一")
    );

    // 3. Guided `word making` (`commit_make_word`) on shape scheme
    assert!(restarted.try_start_making_word().is_ok());
    type_keys(&mut restarted, "jedkgu");
    assert_eq!(restarted.commit_make_word(&last).1, None);
    let mid = Candidate {
        text: "的".to_owned(),
        kind: CandidateKind::Code,
        syllables: Vec::new(),
        reading: None,
        translation: None,
        aux_code: Some("dk".to_owned()),
    };
    assert_eq!(restarted.commit_make_word(&mid).1, None);
    let gu = Candidate {
        text: "国".to_owned(),
        kind: CandidateKind::Code,
        syllables: Vec::new(),
        reading: None,
        translation: None,
        aux_code: Some("gu".to_owned()),
    };
    let (g_text, g_made) = restarted.commit_make_word(&gu);
    assert_eq!(g_text, "一的国");
    let g_made = g_made.expect("guided shape word should persist");
    assert_eq!(g_made.code, "jdgu");
    assert!(
        std::fs::read_to_string(&yima_yaml)
            .unwrap()
            .contains("一的国\tjdgu\t100\n")
    );

    // 4. Ctrl+Shift+S exact deletion syncs YAML removal & undo re-appends
    restarted.set_hold_selections(false);
    type_keys(&mut restarted, "dkje");
    let target = Candidate {
        text: "的一".to_owned(),
        kind: CandidateKind::Code,
        syllables: Vec::new(),
        reading: None,
        translation: None,
        aux_code: Some("dkje".to_owned()),
    };
    let undo = restarted
        .remove_exact_user_code_word(&target)
        .unwrap()
        .expect("deletion should succeed");
    assert!(
        !std::fs::read_to_string(&yima_yaml)
            .unwrap()
            .contains("的一\t")
    );
    assert!(restarted.restore_exact_user_code_word(&undo).unwrap());
    assert!(
        std::fs::read_to_string(&yima_yaml)
            .unwrap()
            .contains("的一\tdkje\t100\n")
    );
}

#[test]
fn incognito_allows_explicit_word_while_muting_passive_and_supports_prefix_mixed_and_quick_add() {
    use super::ExplicitWordError;

    let dir = LearningDir::new();
    let mut engine = Engine::new(
        Dictionary::parse("你\tni\t100\n好\thao\t100\n超\tchao\t100\n世\tshi\t100\n界\tjie\t100\n")
            .unwrap(),
    );
    engine.with_user_words_yaml(&dir.0);

    // 1. 无痕 / Hook（Incognito）禁后台被动记录，但放行显式 Shift+Space 造词；密码（Password）严禁。
    engine.set_privacy(crate::InputPrivacy::Incognito);
    engine.set_hold_selections(false);
    type_keys(&mut engine, "nihaoshijie");
    let prefix = word("你好", &["ni", "hao"]);
    let (committed, made) = engine.try_commit_explicit_word(Some(&prefix)).unwrap();
    assert_eq!(committed, "你好");
    assert_eq!(made.text, "你好");
    assert_eq!(made.code, "ni hao");
    assert_eq!(engine.composition().text(), "shijie");
    assert!(
        std::fs::read_to_string(dir.yaml())
            .unwrap()
            .contains("你好\tni hao\t100\n")
    );
    engine.clear();

    engine.set_privacy(crate::InputPrivacy::Password);
    type_keys(&mut engine, "nihao");
    assert_eq!(
        engine.try_commit_explicit_word(Some(&prefix)),
        Err(ExplicitWordError::Private)
    );
    assert_eq!(
        engine.try_add_explicit_word("世界", None),
        Err(ExplicitWordError::Private)
    );
    engine.clear();

    // 2. 中英数混词 + 快捷加词入口
    engine.set_privacy(crate::InputPrivacy::Standard);
    type_keys(&mut engine, "bchao");
    let mixed = word("B超", &["b", "chao"]);
    let (mixed_commit, mixed_made) = engine.try_commit_explicit_word(Some(&mixed)).unwrap();
    assert_eq!(mixed_commit, "B超");
    assert_eq!(mixed_made.code, "b chao");

    let quick = engine.try_add_explicit_word("世界", None).unwrap();
    assert_eq!(quick.text, "世界");
    assert_eq!(quick.code, "shi jie");
    let yaml = std::fs::read_to_string(dir.yaml()).unwrap();
    assert!(yaml.contains("B超\tb chao\t100\n"));
    assert!(yaml.contains("世界\tshi jie\t100\n"));
}

#[test]
fn capability_flags_replace_hardcoded_scheme_ids() {
    use crate::{CodeInputMode, CodeScheme, DingCategory};
    use yiime_dictionary::CodeTable;

    let table = CodeTable::default();
    let mut custom_two = CodeScheme::new("custom_two_key_fork", table.clone());
    assert!(!custom_two.standard_yima());
    custom_two.input_mode = CodeInputMode::DingSet;
    custom_two.ding_rule.category = DingCategory::TwoKey;
    custom_two.ding_rule.pattern = "AUB*".to_owned();
    assert!(!custom_two.standard_yima());
    custom_two.standard_two_key_ding = true;
    assert!(custom_two.standard_yima());

    let mut custom_42 = CodeScheme::new("custom_42_fork", table);
    custom_42.ding_42 = true;
    custom_42.input_mode = CodeInputMode::DingSet;
    custom_42.ding_rule.category = DingCategory::Hybrid;
    custom_42.ding_rule.pattern = "AUBB".to_owned();
    assert!(!custom_42.ding_42_active());
    custom_42.protected_ding_42 = true;
    assert!(custom_42.ding_42_active());
}

#[test]
fn grammar_spec_set_diff_and_ding_rule_round_trip() {
    use crate::{DingRule, GrammarSpec};

    assert_eq!(GrammarSpec::set_diff("abcde", "bd"), "ace");
    let rule = DingRule::default().normalized();
    let spec = GrammarSpec::from_ding_rule(&rule, 4, 0);
    assert_eq!(spec.to_ding_rule(), rule);
    let derived = GrammarSpec {
        minor_keys: String::new(),
        ..spec
    };
    assert_eq!(derived.to_ding_rule().minor_keys, "aeiou");
}

#[test]
fn ding_minor_auto_complement_supports_weruio_semicolon_30_keys() {
    use crate::{DingCategory, DingRule};

    let base = DingRule {
        category: DingCategory::TwoKey,
        major_keys: "bcdfghjklmnpqrstvwxyz".to_owned(),
        minor_keys: "aeiou".to_owned(),
        pattern: "AUB*".to_owned(),
        ..DingRule::default()
    };
    let next = base.with_minor_auto_complement("weruio;");
    assert_eq!(next.minor_keys, "weruio;");
    assert!(!next.major_keys.contains('w'));
    assert!(!next.major_keys.contains('r'));
    assert!(next.major_keys.contains('a'));
    assert!(next.validate().is_ok());

    let extended = base.with_minor_auto_complement(";',./-=\\`");
    assert!(extended.validate().is_ok());
    for ch in [';', '\'', ',', '.', '/', '-', '=', '\\', '`'] {
        assert!(extended.minor_keys.contains(ch));
        assert!(!extended.major_keys.contains(ch));
    }
}

#[test]
fn wax4_shuangpin_mixed_disables_prefix_top_and_direct_aux() {
    use crate::CodeScheme;
    use yiime_dictionary::CodeTable;

    let table = CodeTable::parse("简\tjm\t500\n码\tma\t500\n").unwrap();
    let mut scheme = CodeScheme::new("mixed_sp_test", table);
    scheme.code_length = 4;
    scheme.mixed_top = true;
    scheme.mixed_auto_commit = true;
    let dict = yiime_dictionary::Dictionary::parse("简码\tjian ma\t1000\n").unwrap();
    let mut eng = Engine::new(dict);
    eng.set_code_scheme(Some(scheme));
    eng.set_phonetic(true);
    eng.set_shuangpin(Some(crate::shuangpin::Scheme::Xiaohe));
    eng.set_aux_enabled(true);
    eng.set_aux_mode(crate::AuxCodeMode::Direct);
    // 双拼 + 形码混输禁用无前缀直辅，避免第 3/4 键抢键
    assert!(!eng.direct_aux_active());

    for ch in "jmma".chars() {
        assert!(!eng.code_tops(ch));
        eng.push(ch);
        assert!(eng.commit_unique_code().is_none());
    }
    assert_eq!(eng.composition().scope(), "jmma");
}
