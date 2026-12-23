//! 词库文件变化在配置不变时仍应进入正在运行的引擎。

use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

use yiime_core::Engine;
use yiime_dictionary::{Dictionary, import};
use yiime_platform::protocol::{
    ClientMessage, KeyEvent, KeyModifiers, PROTOCOL_VERSION, ServerMessage, SessionId,
};
use yiime_platform::{Config, NumpadDigit, UserDirs};

use super::CONFIG_POLL_INTERVAL;
use crate::dispatch::{DataDirs, Router, RouterConfig};

fn poll(router: &mut Router) {
    router.reload.as_mut().unwrap().last_check = Instant::now() - CONFIG_POLL_INTERVAL;
    router.poll_config_reload();
}

fn reload_binaries(router: &mut Router) {
    router.handle(ClientMessage::ReloadBinaries {
        session: SessionId(1),
    });
}

fn modified_at(path: &Path, seconds: u64) {
    std::fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(seconds))
        .unwrap();
}

#[test]
fn manual_punctuation_file_reloads_via_ipc_without_polling() {
    use std::io;

    fn text(router: &mut Router, key: char) -> Option<String> {
        let (vkey, shift) = match key {
            '!' => (0x31, true),
            ',' => (0xbc, false),
            _ => unreachable!(),
        };
        let modifiers = KeyModifiers {
            shift,
            ..Default::default()
        };
        match router.handle(ClientMessage::Key {
            session: SessionId(1),
            event: KeyEvent::new(vkey, Some(key), modifiers),
        }) {
            Some(ServerMessage::KeyResult { commit, .. }) => commit,
            _ => None,
        }
    }

    let dir = std::env::temp_dir().join(format!("yima-punctuation-reload-{}", std::process::id()));
    let public = dir.join("schemes/public");
    std::fs::create_dir_all(&public).unwrap();
    let yaml = public.join("punctuation.yaml");
    let config_path = dir.join("config.toml");
    let config_source = "[general]\nfull_width_punctuation = false\nrime_punctuation = '''\nhalf_shape:\n  '!': '底'\n  ',': '，'\n'''\n";
    std::fs::write(&config_path, config_source).unwrap();
    let config = Config::load(&config_path).unwrap();
    let mut engine = Engine::new(Dictionary::default());
    engine.set_rime_punctuation(&config.general.rime_punctuation);
    let mut router = Router::new(engine, RouterConfig::from(&config));
    router.handle(ClientMessage::OpenSession {
        session: SessionId(1),
        app: None,
        protocol: PROTOCOL_VERSION,
    });
    router.watch_config(
        &config,
        config_path.clone(),
        dir.clone(),
        DataDirs {
            user: Some(UserDirs::at(dir.clone())),
            ..DataDirs::default()
        },
    );

    std::fs::write(&yaml, "half_shape:\n  '!': '甲'\n").unwrap();
    modified_at(&yaml, 100);
    // 运行期轮询不扫盘；需经 ReloadBinaries IPC 主动重载。
    poll(&mut router);
    reload_binaries(&mut router);
    assert_eq!(text(&mut router, '!').as_deref(), Some("甲"));
    assert_eq!(text(&mut router, ',').as_deref(), Some("，"));

    // 字节数和 mtime 一样仍需识别。
    std::fs::write(&yaml, "half_shape:\n  '!': '乙'\n").unwrap();
    modified_at(&yaml, 100);
    reload_binaries(&mut router);
    assert_eq!(text(&mut router, '!').as_deref(), Some("乙"));

    std::fs::write(&yaml, "half_shape:\n  '!': '丙'\n  '?': [").unwrap();
    reload_binaries(&mut router);
    assert_eq!(text(&mut router, '!').as_deref(), Some("乙"));

    std::fs::remove_file(&yaml).unwrap();
    reload_binaries(&mut router);
    assert_eq!(text(&mut router, '!').as_deref(), Some("底"));
    assert_eq!(
        std::fs::read_to_string(&config_path).unwrap(),
        config_source
    );

    drop(router);
    match std::fs::remove_dir_all(dir) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => panic!("{error}"),
    }
}

#[test]
fn numpad_setting_reloads_and_invalid_value_preserves_previous_config() {
    let dir = std::env::temp_dir().join(format!("yima-numpad-reload-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("config.toml");
    std::fs::write(&path, "").unwrap();
    modified_at(&path, 100);
    let config = Config::load(&path).unwrap();
    let mut router = Router::new(
        Engine::new(Dictionary::default()),
        RouterConfig::from(&config),
    );
    router.watch_config(&config, path.clone(), dir.clone(), DataDirs::default());
    Config::set_value(&path, "general", "numpad_digit", "direct").unwrap();
    modified_at(&path, 200);
    poll(&mut router);
    assert_eq!(router.config.numpad_digit, NumpadDigit::Direct);
    Config::set_value(&path, "general", "numpad_digit", "invalid").unwrap();
    modified_at(&path, 300);
    poll(&mut router);
    assert_eq!(router.config.numpad_digit, NumpadDigit::Direct);
    Config::set_value(&path, "general", "numpad_digit", "select").unwrap();
    modified_at(&path, 400);
    poll(&mut router);
    assert_eq!(router.config.numpad_digit, NumpadDigit::Select);
    drop(router);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn import_replace_and_remove_without_config_changes() {
    let dir = std::env::temp_dir().join(format!("yima-reload-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let config_path = dir.join("config.toml");
    std::fs::write(&config_path, "").unwrap();
    let config = Config::load(&config_path).unwrap();
    let original_config = std::fs::read(&config_path).unwrap();
    let mut router = Router::new(Engine::new(Dictionary::default()), RouterConfig::default());
    router.watch_config(
        &config,
        config_path.clone(),
        dir.clone(),
        DataDirs {
            user: Some(UserDirs::at(dir.clone())),
            ..DataDirs::default()
        },
    );

    let source = dir.join("law.dict.yaml");
    std::fs::write(&source, "---\nname: law\n...\n合同法\the tong fa\t120\n").unwrap();
    let imported = import::import(&source, &dir.join("dicts")).unwrap();
    modified_at(&imported.path, 100);
    // WG.8: poll() 不再主动扫 dicts/ 目录，由 ReloadBinaries IPC 主动触发加载。
    poll(&mut router);
    assert_eq!(router.engine.extra_dictionaries().len(), 0);
    reload_binaries(&mut router);
    let dictionaries = router.engine.extra_dictionaries();
    assert_eq!(dictionaries.len(), 1);
    assert_eq!(
        dictionaries[0].lookup(&["he", "tong", "fa"], false)[0].text,
        "合同法"
    );

    // 只改词频，输出长度保持不变，必须靠 mtime 发现更新。
    let original_len = std::fs::metadata(&imported.path).unwrap().len();
    std::fs::write(&source, "---\nname: law\n...\n合同法\the tong fa\t121\n").unwrap();
    import::import(&source, &dir.join("dicts")).unwrap();
    modified_at(&imported.path, 200);
    assert_eq!(
        std::fs::metadata(&imported.path).unwrap().len(),
        original_len
    );
    poll(&mut router);
    reload_binaries(&mut router);
    assert_eq!(
        router.engine.extra_dictionaries()[0].lookup(&["he", "tong", "fa"], false)[0].frequency,
        121
    );

    // 保持旧词库映射打开，模拟运行中的 Server 收到同名替换。
    std::fs::write(
        &source,
        "---\nname: law\n...\n民法典\tmin fa dian\t100\n法律\tfa lv\t30\n",
    )
    .unwrap();
    import::import(&source, &dir.join("dicts")).unwrap();
    reload_binaries(&mut router);
    let dictionary = &router.engine.extra_dictionaries()[0];
    assert!(dictionary.lookup(&["he", "tong", "fa"], false).is_empty());
    assert_eq!(
        dictionary.lookup(&["min", "fa", "dian"], false)[0].text,
        "民法典"
    );

    // YAML 头中只有引用、没有本文件词条时，失败不能覆盖已有词库。
    std::fs::write(&source, "---\nname: law\nimport_tables:\n  - other\n...\n").unwrap();
    assert!(import::import(&source, &dir.join("dicts")).is_err());
    assert_eq!(Dictionary::from_path(&imported.path).unwrap().len(), 2);

    let removed = dir.join("dicts/removed");
    std::fs::create_dir_all(&removed).unwrap();
    std::fs::rename(&imported.path, removed.join("law.qj")).unwrap();
    reload_binaries(&mut router);
    assert!(router.engine.extra_dictionaries().is_empty());
    assert_eq!(std::fs::read(&config_path).unwrap(), original_config);
    drop(router);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn dictionary_changes_do_not_retry_broken_config() {
    let dir = std::env::temp_dir().join(format!("yima-reload-broken-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let config_path = dir.join("config.toml");
    std::fs::write(&config_path, "[general]\npage_size = 5\n").unwrap();
    modified_at(&config_path, 100);
    let config = Config::load(&config_path).unwrap();
    let mut router = Router::new(
        Engine::new(Dictionary::default()),
        RouterConfig::from(&config),
    );
    router.watch_config(
        &config,
        config_path.clone(),
        dir.clone(),
        DataDirs {
            user: Some(UserDirs::at(dir.clone())),
            ..DataDirs::default()
        },
    );

    std::fs::write(&config_path, "[broken").unwrap();
    modified_at(&config_path, 200);
    poll(&mut router);
    let source = dir.join("law.dict.yaml");
    std::fs::write(&source, "---\nname: law\n...\n合同法\the tong fa\t120\n").unwrap();
    let imported = import::import(&source, &dir.join("dicts")).unwrap();
    reload_binaries(&mut router);
    assert_eq!(router.config.page_size, 5);
    assert_eq!(router.engine.extra_dictionaries().len(), 1);

    // 保持坏配置的 mtime，以可观察的配置值确认后续轮询不会重新读它。
    std::fs::write(&config_path, "[general]\npage_size = 9\n").unwrap();
    modified_at(&config_path, 200);
    poll(&mut router);
    assert_eq!(router.config.page_size, 5);
    let removed = dir.join("dicts/removed");
    std::fs::create_dir_all(&removed).unwrap();
    std::fs::rename(&imported.path, removed.join("law.qj")).unwrap();
    reload_binaries(&mut router);
    assert_eq!(router.config.page_size, 5);
    assert!(router.engine.extra_dictionaries().is_empty());

    modified_at(&config_path, 300);
    poll(&mut router);
    assert_eq!(router.config.page_size, 9);
    drop(router);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn learning_language_off_reloads_and_disables_all_translation_directions() {
    use yiime_core::{CandidateKind, Language};
    use yiime_dictionary::WordList;
    use yiime_translate::{Glossary, LayeredTranslator, PersonalGlossary};

    let dir = std::env::temp_dir().join(format!("yima-translation-reload-{}", std::process::id()));
    let generated = dir.join("data/generated");
    std::fs::create_dir_all(&generated).unwrap();
    let en_path = generated.join("glossary-en.tsv");
    let zh_path = generated.join("glossary-zh.tsv");
    let vi_path = generated.join("vietnamese-chinese.tsv");
    std::fs::write(&en_path, "你好\thello\n").unwrap();
    std::fs::write(&zh_path, "hello\t你好\n").unwrap();
    std::fs::write(&vi_path, "xin\t请\n").unwrap();

    let config_path = dir.join("config.toml");
    std::fs::write(
        &config_path,
        "[general]\nlearning_language = \"en\"\ntranslation_pos = true\nshow_english_pronunciation = false\n",
    )
    .unwrap();
    modified_at(&config_path, 100);
    let config = Config::load(&config_path).unwrap();

    let dict = Dictionary::parse("你好\tni hao\t900\n").unwrap();
    let english = WordList::parse("hello\thello\t500\n").unwrap();
    let mut engine = Engine::new(dict)
        .with_english(english)
        .with_translator(Box::new(
            Glossary::from_path(Language::English, &en_path).unwrap(),
        ))
        .with_english_translator(Box::new(
            Glossary::from_path(Language::Chinese, &zh_path).unwrap(),
        ));
    engine.set_english_in_chinese(true);
    let mut router = Router::new(engine, RouterConfig::from(&config));
    router.set_vietnamese_words(Some(WordList::parse("xin\txin\t500\n").unwrap()));
    router.set_vietnamese_glossary(Some(LayeredTranslator::new(
        Glossary::from_path(Language::Chinese, &vi_path).unwrap(),
        PersonalGlossary::in_memory(Language::Chinese),
    )));
    router.watch_config(
        &config,
        config_path.clone(),
        dir.clone(),
        DataDirs::default(),
    );

    let assert_state = |router: &mut Router, expect_gloss: bool, pos: bool, ipa: bool| {
        router.engine.set_input("nihao");
        router.recompose();
        let zh_frame = router.self_drawn_frame();
        assert_eq!(zh_frame.translation_pos, pos);
        assert_eq!(zh_frame.english_reading_ipa, ipa);
        let nihao = zh_frame
            .candidates
            .items
            .iter()
            .find(|c| c.text == "你好")
            .unwrap();
        assert_eq!(nihao.translation.is_some(), expect_gloss);

        router.engine.set_input("hello");
        router.recompose();
        let en_frame = router.self_drawn_frame();
        let hello = en_frame
            .candidates
            .items
            .iter()
            .find(|c| c.kind == CandidateKind::English && c.text == "hello")
            .unwrap();
        assert_eq!(hello.translation.is_some(), expect_gloss);

        router.vietnamese.clear();
        for ch in "xin".chars() {
            router.vietnamese.push(ch);
        }
        router.sync_vietnamese_preedit();
        let vi_frame = router.self_drawn_frame();
        let xin = vi_frame
            .candidates
            .items
            .iter()
            .find(|c| c.text == "xin")
            .unwrap();
        assert_eq!(xin.translation.is_some(), expect_gloss);
        router.vietnamese.clear();
        router.engine.clear();
    };

    assert_state(&mut router, true, true, false);

    Config::set_value(&config_path, "general", "learning_language", "off").unwrap();
    modified_at(&config_path, 200);
    poll(&mut router);
    assert_state(&mut router, false, true, false);

    Config::set_value(&config_path, "general", "learning_language", "en").unwrap();
    Config::set_value(&config_path, "general", "translation_pos", false).unwrap();
    Config::set_value(&config_path, "general", "show_english_pronunciation", true).unwrap();
    modified_at(&config_path, 300);
    poll(&mut router);
    assert_state(&mut router, true, false, true);

    drop(router);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn was2_changing_code_ding_rules_triggers_zero_dict_reloads_and_accepts_jianma() {
    let dir = std::env::temp_dir().join(format!(
        "yima-was2-ding-reload-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let config_path = dir.join("config.toml");
    let config_source = "[general]\nscheme = \"pinyin\"\n";
    std::fs::write(&config_path, config_source).unwrap();
    let config = Config::load(&config_path).unwrap();
    let dict = Dictionary::parse("简码\tjian ma\t1000\n").unwrap();
    let mut router = Router::new(Engine::new(dict), RouterConfig::from(&config));
    router.handle(ClientMessage::OpenSession {
        session: SessionId(1),
        app: None,
        protocol: PROTOCOL_VERSION,
    });
    router.watch_config(
        &config,
        config_path.clone(),
        dir.clone(),
        DataDirs {
            user: Some(UserDirs::at(dir.clone())),
            ..DataDirs::default()
        },
    );
    // 模拟之前挂载过方案级附加词库（旧实现会在 else if 分支无条件同步重读全部大词库）。
    router.reload.as_mut().unwrap().scheme_dicts_active = true;

    // 仅修改 [code.wubi] 顶功参数，词库域/方案域/反查域均未变化。
    std::fs::write(
        &config_path,
        "[general]\nscheme = \"pinyin\"\n\n[code.wubi]\ninput_mode = \"fixed_3\"\ntop = true\n",
    )
    .unwrap();
    modified_at(&config_path, 400);
    poll(&mut router);
    assert_eq!(
        router.reload.as_ref().unwrap().dict_reload_count,
        0,
        "changing only [code.<id>] ding settings must NOT trigger dictionary reload"
    );

    // 随后连续敲入 jianma（6 键），必须完整保留零丢键。
    for (vkey, ch) in [
        (0x4a, 'j'),
        (0x49, 'i'),
        (0x41, 'a'),
        (0x4e, 'n'),
        (0x4d, 'm'),
        (0x41, 'a'),
    ] {
        router.handle(ClientMessage::Key {
            session: SessionId(1),
            event: KeyEvent::new(vkey, Some(ch), KeyModifiers::default()),
        });
    }
    assert_eq!(router.engine.composition().scope(), "jianma");

    drop(router);
    std::fs::remove_dir_all(&dir).unwrap();
}
