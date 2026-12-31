use super::*;
use crate::dispatch::{DataDirs, RouterConfig};
use yiime_core::Engine;
use yiime_dictionary::Dictionary;
use yiime_platform::UserDirs;

fn temp_test_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "yima-schemes-{name}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn cycle_scheme_restores_baseline_and_routes_code_scheme() {
    let dir = temp_test_dir("cycle");
    let user = UserDirs::at(dir.clone());
    user.prepare();

    // 1) 准备常规 `[aux_code]` 码表与基础附加词库
    let stroke_src = dir.join("stroke.tsv");
    std::fs::write(&stroke_src, "木\thspn\n").unwrap();
    yiime_dictionary::import_aux_code_table(&stroke_src, &user.code_tables()).unwrap();

    let base_dict_src = dir.join("base.dict.yaml");
    std::fs::write(
        &base_dict_src,
        "---\nname: base\n...\n基础词\tji chu ci\t100\n",
    )
    .unwrap();
    yiime_dictionary::import::import(&base_dict_src, &user.custom_dicts()).unwrap();

    // 2) 准备通过 `path` 映射到 `pinyin_simp` 的辅码方案，以及形码方案 `tiger`
    let schemes_dir = user.custom().join("schemes");
    let simp_dir = schemes_dir.join("pinyin_simp");
    let simp_dicts = simp_dir.join("dicts");
    std::fs::create_dir_all(&simp_dicts).unwrap();
    std::fs::write(
        simp_dir.join("pinyin_simp.dict.yaml"),
        "---\nname: pinyin_simp\n...\n爱\tai;iv\t100\n",
    )
    .unwrap();
    std::fs::write(
        simp_dicts.join("extra.dict.yaml"),
        "---\nname: extra\n...\n方案词\tfang an ci\t100\n",
    )
    .unwrap();

    let tiger_dir = schemes_dir.join("tiger");
    std::fs::create_dir_all(&tiger_dir).unwrap();
    std::fs::write(
        tiger_dir.join("scheme.toml"),
        "name = \"虎码\"\nauto_commit = true\ntop = true\n",
    )
    .unwrap();
    std::fs::write(tiger_dir.join("table.tsv"), "虎\thuma\t100\n").unwrap();

    std::fs::write(
        schemes_dir.join("schemes.toml"),
        r#"
[[scheme]]
id = "missing_table"
name = "不应轮切"
type = "code"
order = -99

[[scheme]]
id = "my_aux"
path = "pinyin_simp"
name = "简体辅码"
kind = "aux"
dicts = ["dicts/extra.dict.yaml"]

[scheme.overlay]
page_size = 5
aux_code_key = ":"
select_second = ""
select_third = "/"

[[scheme]]
id = "tiger"
name = "虎码"
kind = "code"

[scheme.overlay]
page_size = 6
auto_commit = false
top = false
"#,
    )
    .unwrap();

    let cfg_path = dir.join("config.toml");
    std::fs::write(
        &cfg_path,
        r#"[general]
page_size = 9
aux_code_key = ";"
scheme = "pinyin"

[reverse_lookup]
enabled = false

[shortcut]
select_second = ","
select_third = "."

[aux_code]
enabled = true
scheme = "stroke"
"#,
    )
    .unwrap();

    let cfg = Config::load(&cfg_path).unwrap();
    let data_dirs = DataDirs {
        user: Some(user.clone()),
        ..DataDirs::default()
    };
    let mut engine = Engine::new(Dictionary::default());
    engine.set_extra_dictionaries(yiime_platform::extra_dictionaries::load(
        None,
        &[user.custom_dicts().as_path()],
        &cfg.dictionaries,
    ));
    engine.set_aux_codes(data_dirs.aux_sources().load(&cfg.aux_code));
    engine.set_aux_enabled(true);
    engine.set_aux_code_key(';', cfg.general.page_keys());

    let mut router = Router::new(engine, RouterConfig::from(&cfg));
    router.watch_config(&cfg, cfg_path.clone(), dir.clone(), data_dirs);
    router.configure_schemes(&cfg, None);

    // 切到 my_aux：resolve_path 挂载 pinyin_simp 辅码 + dicts + overlay
    let label = router.cycle_scheme().unwrap();
    assert_eq!(label, "简体辅码");
    let after_aux = Config::load(&cfg_path).unwrap();
    assert_eq!(after_aux.general.scheme, "my_aux");
    assert_eq!(after_aux.general.code(), None);
    assert_eq!(router.config.page_size, 5);
    assert_eq!(router.config.quick_select.second, None);
    assert_eq!(router.config.quick_select.third, Some('/'));
    assert_eq!(router.config.aux_code_key, ':');
    assert_eq!(router.engine.aux_code_key(), ':');
    assert_eq!(router.engine.extra_dictionaries().len(), 2);
    assert!(
        router.engine.aux_codes()[0]
            .code_with_prefix("爱", "iv")
            .is_some()
    );

    // WBD.6 (S1) 回归：只改无关设置（animations），不得冲掉当前方案的页长/二三选/辅码键！
    let mut flipped = after_aux.clone();
    flipped.general.animations = !flipped.general.animations;
    let _ = router.apply_config_checked(&flipped);
    assert_eq!(router.config.page_size, 5);
    assert_eq!(router.config.quick_select.second, None);
    assert_eq!(router.config.quick_select.third, Some('/'));
    assert_eq!(router.config.aux_code_key, ':');
    assert_eq!(router.engine.aux_code_key(), ':');

    // 切到 tiger（kind = "code"）：写 general.code 而非 general.scheme，还原基线并应用 auto_commit/top overlay
    let label = router.cycle_scheme().unwrap();
    assert_eq!(label, "虎码");
    let after_code = Config::load(&cfg_path).unwrap();
    assert_eq!(after_code.general.code().as_deref(), Some("tiger"));
    assert_eq!(after_code.general.scheme, "none");
    assert_eq!(router.config.page_size, 6);
    assert_eq!(router.config.quick_select.second, Some(','));
    assert_eq!(router.config.quick_select.third, Some('.'));
    assert_eq!(router.config.aux_code_key, ';');
    assert_eq!(router.engine.aux_code_key(), ';');
    assert_eq!(router.engine.extra_dictionaries().len(), 1);
    assert!(
        router.engine.aux_codes()[0]
            .code_with_prefix("木", "h")
            .is_some()
    );
    let code_scheme = router.engine.code_scheme().expect("应加载形码方案");
    assert!(!code_scheme.auto_commit);
    assert!(!code_scheme.top);

    // 切回 pinyin：全面还原基线 RouterConfig、常规 aux_code、基础 extra_dictionaries 并卸载形码
    let label = router.cycle_scheme().unwrap();
    assert_eq!(label, "全拼");
    let after_pinyin = Config::load(&cfg_path).unwrap();
    assert_eq!(after_pinyin.general.scheme, "pinyin");
    assert_eq!(after_pinyin.general.code(), None);
    assert_eq!(router.config.page_size, 9);
    assert_eq!(router.config.quick_select.second, Some(','));
    assert_eq!(router.config.quick_select.third, Some('.'));
    assert_eq!(router.config.aux_code_key, ';');
    assert_eq!(router.engine.aux_code_key(), ';');
    assert!(router.engine.code_scheme().is_none());
    assert_eq!(router.engine.extra_dictionaries().len(), 1);
    assert!(
        router.engine.aux_codes()[0]
            .code_with_prefix("木", "h")
            .is_some()
    );

    drop(router);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn apply_custom_rime_aux_resolves_manifest_path_and_code_overlay() {
    let dir = temp_test_dir("manifest-overlay");
    let user = UserDirs::at(dir.clone());
    user.prepare();

    let schemes_dir = user.custom().join("schemes");
    let real_dir = schemes_dir.join("real_aux_dir");
    std::fs::create_dir_all(&real_dir).unwrap();
    std::fs::write(
        real_dir.join("real_aux_dir.dict.yaml"),
        "---\nname: real_aux\n...\n好\thao;nz\t100\n",
    )
    .unwrap();

    let wubi_dir = schemes_dir.join("custom_code");
    std::fs::create_dir_all(&wubi_dir).unwrap();
    std::fs::write(
        wubi_dir.join("scheme.toml"),
        "name = \"自定义形码\"\nauto_commit = false\ntop = false\n",
    )
    .unwrap();
    std::fs::write(wubi_dir.join("table.tsv"), "工\taaaa\t100\n").unwrap();

    std::fs::write(
        schemes_dir.join("schemes.toml"),
        r#"
[[scheme]]
id = "aliased_aux"
path = "real_aux_dir"
kind = "aux"

[[scheme]]
id = "custom_code"
kind = "code"

[scheme.overlay]
auto_commit = true
top = true
"#,
    )
    .unwrap();

    let cfg_path = dir.join("config.toml");
    std::fs::write(
        &cfg_path,
        "[general]\nscheme = \"aliased_aux\"\ncode = \"custom_code\"\nmixed_enabled = true\n\n[reverse_lookup]\nenabled = false\n",
    )
    .unwrap();
    let cfg = Config::load(&cfg_path).unwrap();

    let mut router = Router::new(Engine::new(Dictionary::default()), RouterConfig::from(&cfg));
    router.configure_schemes_in(&cfg, None, Some(&user));

    assert!(!router.engine.aux_codes().is_empty());
    assert!(
        router.engine.aux_codes()[0]
            .code_with_prefix("好", "nz")
            .is_some()
    );
    let code_scheme = router.engine.code_scheme().expect("应挂载形码方案");
    assert!(code_scheme.auto_commit);
    assert!(code_scheme.top);

    drop(router);
    let _ = std::fs::remove_dir_all(&dir);
}
#[test]
fn cycle_includes_discovered_shape_schemes_when_manifest_is_absent() {
    let dir = temp_test_dir("cycle-discovered");
    let user = UserDirs::at(dir.clone());
    user.prepare();
    let scheme = user.custom().join("schemes/sample-shape");
    std::fs::create_dir_all(&scheme).unwrap();
    std::fs::write(
        scheme.join("scheme.toml"),
        "type = \"code\"\nname = \"测试形码\"",
    )
    .unwrap();
    std::fs::write(scheme.join("table.tsv"), "字\tabc\t1\n").unwrap();
    let cfg_path = dir.join("config.toml");
    std::fs::write(&cfg_path, "[general]\nscheme = \"pinyin\"").unwrap();
    let cfg = Config::load(&cfg_path).unwrap();
    let mut router = Router::new(Engine::new(Dictionary::default()), RouterConfig::from(&cfg));
    assert_eq!(
        router.cycle_scheme_in(&user, &cfg_path).as_deref(),
        Some("测试形码")
    );
    let selected = Config::load(&cfg_path).unwrap();
    assert_eq!(selected.general.code().as_deref(), Some("sample-shape"));
    assert_eq!(router.scheme_name(), "测试形码");
    assert_eq!(
        router.cycle_scheme_in(&user, &cfg_path).as_deref(),
        Some("全拼")
    );
    drop(router);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn failed_cycle_keeps_active_scheme_configuration_and_composition() {
    let dir = temp_test_dir("cycle-rollback");
    let user = UserDirs::at(dir.clone());
    user.prepare();
    let scheme = user.custom().join("schemes/bad-shape");
    std::fs::create_dir_all(&scheme).unwrap();
    std::fs::write(
        scheme.join("scheme.toml"),
        "type = \"code\"\nname = \"不可用\"",
    )
    .unwrap();
    let config_path = dir.join("config.toml");
    let original = "# keep this comment\n[general]\nscheme = \"pinyin\"\ncode = \"off\"\n";
    std::fs::write(&config_path, original).unwrap();
    std::fs::write(scheme.join("table.tsv"), "只写词条\n").unwrap();
    let config = Config::load(&config_path).unwrap();
    let dictionary = Dictionary::parse("你\tni\t100\n").unwrap();
    let mut router = Router::new(Engine::new(dictionary), RouterConfig::from(&config));
    router.configure_schemes_in(&config, None, Some(&user));
    router.engine.push('n');
    router.engine.push('i');
    assert!(router.cycle_scheme_in(&user, &config_path).is_none());
    assert_eq!(std::fs::read_to_string(&config_path).unwrap(), original);
    assert_eq!(router.config.scheme, yiime_platform::Scheme::Pinyin);
    assert!(router.engine.code_scheme().is_none());
    assert_eq!(
        router.engine.query().unwrap().candidates.items[0].text,
        "你"
    );

    std::fs::write(scheme.join("table.tsv"), "字\tabc\t1\n").unwrap();
    assert!(router.cycle_scheme_in(&user, &config_path).is_some());
    assert_eq!(
        Config::load(&config_path)
            .unwrap()
            .general
            .code()
            .as_deref(),
        Some("bad-shape")
    );
    assert!(router.engine.code_scheme().is_some());
    assert!(router.engine.composition().is_empty());
    drop(router);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn wax5_cycle_from_30key_ding_to_shuangpin_zero_drop_jianma_and_no_double_reload() {
    let dir = temp_test_dir("wax5-ding-to-sp");
    let user = UserDirs::at(dir.clone());
    user.prepare();
    let scheme = user.custom().join("schemes/ding30");
    std::fs::create_dir_all(&scheme).unwrap();
    std::fs::write(
        scheme.join("scheme.toml"),
        r#"
type = "code"
name = "三十键顶功"
code_length = 4
input_mode = "ding_set"
top = true
auto_commit = false
"#,
    )
    .unwrap();
    std::fs::write(scheme.join("table.tsv"), "字\t;a\t1\n").unwrap();

    let cfg_path = dir.join("config.toml");
    std::fs::write(
        &cfg_path,
        r#"
[general]
scheme = "none"
code = "ding30"
favorite_schemes = ["xiaohe"]
"#,
    )
    .unwrap();
    let cfg = Config::load(&cfg_path).unwrap();
    let data_dirs = DataDirs {
        user: Some(user.clone()),
        ..DataDirs::default()
    };
    let dict = Dictionary::parse("简码\tjian ma\t500\n").unwrap();
    let mut router = Router::new(Engine::new(dict), RouterConfig::from(&cfg));
    router.watch_config(&cfg, cfg_path.clone(), dir.clone(), data_dirs);
    router.configure_schemes(&cfg, None);
    router.rebuild_compiled_keymap(&cfg);
    assert_eq!(
        router.compiled_keymap.action_for(';'),
        yiime_core::KeyAction::CodeInput
    );

    let label = router.cycle_scheme().expect("should cycle to xiaohe");
    assert_eq!(label, "小鹤双拼");
    assert!(router.pending_input_sync);
    // 同步 mtime 与域指纹，杜绝 3s 后二次重载
    let expected_mtime = std::fs::metadata(&cfg_path).unwrap().modified().unwrap();
    assert_eq!(
        router.reload.as_ref().unwrap().last_mtime,
        Some(expected_mtime)
    );
    assert_eq!(router.reload.as_ref().unwrap().applied_scheme_id, "xiaohe");
    // 切到双拼后 `;` 不再是 L2 编码键
    assert_ne!(
        router.compiled_keymap.action_for(';'),
        yiime_core::KeyAction::CodeInput
    );
    // 立即连敲 j-i-a-n-m-a，零丢键
    for ch in ['j', 'i', 'a', 'n', 'm', 'a'] {
        let ev = yiime_platform::protocol::KeyEvent {
            character: Some(ch),
            virtual_key: ch.to_ascii_uppercase() as u32,
            modifiers: yiime_platform::protocol::KeyModifiers::default(),
            repeat: false,
        };
        let _ = router.apply_key(&ev);
    }
    assert_eq!(router.engine.composition().text(), "jianma");

    drop(router);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn waz12_lru2_caches_multi_dict_scheme_bundle_and_evicts_oldest() {
    let mut router = Router::new(
        yiime_core::Engine::new(yiime_dictionary::Dictionary::parse("你\tni\t1000\n").unwrap()),
        crate::dispatch::RouterConfig::default(),
    );
    let make_dict = |text: &str, syl: &str| {
        yiime_dictionary::Dictionary::parse(&format!("{text}\t{syl}\t500\n")).unwrap()
    };

    let p_a = vec![PathBuf::from("a1.yi"), PathBuf::from("a2.yi")];
    router.active_scheme_lexicon_paths = p_a.clone();
    router.engine.replace_scheme_dictionaries(vec![
        make_dict("甲一", "jia yi"),
        make_dict("甲二", "jia er"),
    ]);
    router.stash_active_scheme_lexicon_lru();
    assert_eq!(router.scheme_dict_lru.len(), 1);
    assert_eq!(router.scheme_dict_lru[0].0, p_a);
    assert_eq!(router.scheme_dict_lru[0].1.len(), 2);

    let p_b = vec![PathBuf::from("b1.yi"), PathBuf::from("b2.yi")];
    router.active_scheme_lexicon_paths = p_b.clone();
    router
        .engine
        .replace_scheme_dictionaries(vec![make_dict("乙一", "yi yi"), make_dict("乙二", "yi er")]);
    router.stash_active_scheme_lexicon_lru();
    assert_eq!(router.scheme_dict_lru.len(), 2);

    let p_c = vec![PathBuf::from("c1.yi")];
    router.active_scheme_lexicon_paths = p_c.clone();
    router
        .engine
        .replace_scheme_dictionaries(vec![make_dict("丙一", "bing yi")]);
    router.stash_active_scheme_lexicon_lru();
    assert_eq!(router.scheme_dict_lru.len(), 2);
    assert_eq!(router.scheme_dict_lru[0].0, p_b);
    assert_eq!(router.scheme_dict_lru[1].0, p_c);
}

#[test]
fn wbd13_lru_evicts_by_byte_budget_and_skips_oversized_bundle() {
    let mut router = Router::new(
        yiime_core::Engine::new(yiime_dictionary::Dictionary::parse("你\tni\t1000\n").unwrap()),
        crate::dispatch::RouterConfig::default(),
    );
    let make_dict = |text: &str, syl: &str| {
        yiime_dictionary::Dictionary::parse(&format!("{text}\t{syl}\t500\n")).unwrap()
    };
    let size_fn = |paths: &[PathBuf]| -> u64 {
        paths
            .iter()
            .map(|p| match p.to_str().unwrap_or("") {
                "small_a.yi" => 40,
                "small_b.yi" => 70,
                "huge.yi" => 120,
                _ => 0,
            })
            .sum()
    };

    let p_a = vec![PathBuf::from("small_a.yi")];
    router.active_scheme_lexicon_paths = p_a.clone();
    router
        .engine
        .replace_scheme_dictionaries(vec![make_dict("甲", "jia")]);
    router.stash_active_scheme_lexicon_lru_with_budget(100, size_fn);
    assert_eq!(router.scheme_dict_lru.len(), 1);

    // 40 + 70 = 110 > 100，应淘汰 small_a.yi 仅保留 small_b.yi。
    let p_b = vec![PathBuf::from("small_b.yi")];
    router.active_scheme_lexicon_paths = p_b.clone();
    router
        .engine
        .replace_scheme_dictionaries(vec![make_dict("乙", "yi")]);
    router.stash_active_scheme_lexicon_lru_with_budget(100, size_fn);
    assert_eq!(router.scheme_dict_lru.len(), 1);
    assert_eq!(router.scheme_dict_lru[0].0, p_b);

    // 单包 120 > 100，跳过热缓存且不误清现有合法缓存。
    let p_huge = vec![PathBuf::from("huge.yi")];
    router.active_scheme_lexicon_paths = p_huge;
    router
        .engine
        .replace_scheme_dictionaries(vec![make_dict("丙", "bing")]);
    router.stash_active_scheme_lexicon_lru_with_budget(100, size_fn);
    assert_eq!(router.scheme_dict_lru.len(), 1);
    assert_eq!(router.scheme_dict_lru[0].0, p_b);
}

#[test]
fn wbd14_scheme_overlay_splits_sort_learn_and_auto_word() {
    let mut router = Router::new(
        yiime_core::Engine::new(yiime_dictionary::Dictionary::parse("你\tni\t1000\n").unwrap()),
        crate::dispatch::RouterConfig::default(),
    );
    let config = Config::default();
    let overlay = yiime_platform::scheme_manifest::SchemeOverlay {
        auto_frequency: Some(false),
        learn_records: Some(false),
        auto_word: Some(false),
        ..Default::default()
    };
    router.apply_scheme_overlay(&config, &overlay);
    assert!(!router.engine.auto_frequency());
    assert!(!router.engine.learning_enabled());
    assert_eq!(
        router.engine.auto_word_mode(),
        yiime_core::AutoWordMode::ExplicitOnly
    );

    let reenable = yiime_platform::scheme_manifest::SchemeOverlay {
        auto_frequency: Some(true),
        learn_records: Some(true),
        auto_word: Some(true),
        ..Default::default()
    };
    router.apply_scheme_overlay(&config, &reenable);
    assert!(router.engine.auto_frequency());
    assert!(router.engine.learning_enabled());
    assert_eq!(
        router.engine.auto_word_mode(),
        yiime_core::AutoWordMode::Auto
    );
}

#[test]
fn wbr5_d01_lru_invalidates_same_length_replaced_dict() {
    let dir = std::env::temp_dir().join(format!(
        "yiime-wbr5-d01-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("same.bin");
    std::fs::write(&p, b"AAAAAAAA").unwrap();
    let s1 = cycle::scheme_bundle_content_stamps(std::slice::from_ref(&p));
    std::fs::write(&p, b"BBBBBBBB").unwrap();
    let s2 = cycle::scheme_bundle_content_stamps(std::slice::from_ref(&p));
    assert_ne!(s1, s2, "same-length content replacement must change stamp");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn wbx1_pure_shape_identity_never_collides_or_looks_up_off() {
    let wubi = yiime_platform::PrimarySchemeId::from_axes("off", "wubi86");
    let yima = yiime_platform::PrimarySchemeId::from_axes("none", "yima");
    let yima_yi = yiime_platform::PrimarySchemeId::from_axes("", "yima_yi");
    assert_ne!(wubi.canonical_key(), yima.canonical_key());
    assert_ne!(yima.canonical_key(), yima_yi.canonical_key());
    assert_eq!(wubi.canonical_key(), "code:wubi86");
    assert_eq!(yima.canonical_key(), "code:yima");
    assert_eq!(yima_yi.canonical_key(), "code:yima_yi");
    assert_eq!(
        yiime_platform::PrimarySchemeId::from_axes("off", "off").badge_lookup_key(),
        None
    );
    assert_eq!(
        yiime_platform::PrimarySchemeId::from_axes("none", "off").badge_lookup_key(),
        None
    );
}

#[test]
fn wbx2_wbx3_transactional_switch_admission_gate_and_skip_broken_ring() {
    let dir = temp_test_dir("wbx2-wbx3");
    let user = UserDirs::at(dir.clone());
    user.prepare();

    // 1 个损坏方案 + 1 个「待确认」方案 + 1 个正常方案
    let bad = user.custom().join("schemes/aa_broken");
    std::fs::create_dir_all(&bad).unwrap();
    std::fs::write(bad.join("scheme.toml"), "type = \"code\"\nname = \"坏表\"").unwrap();
    std::fs::write(bad.join("table.tsv"), "bad_row_without_tabs\n").unwrap();

    let unverified = user.custom().join("schemes/ab_unverified");
    std::fs::create_dir_all(&unverified).unwrap();
    std::fs::write(
        unverified.join("scheme.toml"),
        "type = \"code\"\nname = \"待确认表\"",
    )
    .unwrap();
    std::fs::write(unverified.join("table.tsv"), "字\tabc\t1\n").unwrap();

    let good = user.custom().join("schemes/ac_good");
    std::fs::create_dir_all(&good).unwrap();
    std::fs::write(
        good.join("scheme.toml"),
        "type = \"code\"\nname = \"好形码\"",
    )
    .unwrap();
    std::fs::write(good.join("table.tsv"), "好\thao\t10\n").unwrap();

    let cfg_path = dir.join("config.toml");
    std::fs::write(
        &cfg_path,
        r#"
[general]
scheme = "pinyin"
code = "off"
enabled_schemes = []

[scheme_meta."code:ab_unverified"]
needs_confirm = true
"#,
    )
    .unwrap();
    let cfg = Config::load(&cfg_path).unwrap();
    let mut router = Router::new(Engine::new(Dictionary::default()), RouterConfig::from(&cfg));
    router.configure_schemes_in(&cfg, None, Some(&user));
    let initial_epoch = router.scheme_epoch;

    // 1) enabled_schemes 为空表示启用全部已校验方案；轮切自动绕过坏表与待确认表，命中「好形码」
    assert_eq!(
        router.cycle_scheme_in(&user, &cfg_path).as_deref(),
        Some("好形码")
    );
    assert!(router.scheme_epoch > initial_epoch);

    // 2) 事务化切换：阻断待确认方案并返回诚实错误，保留当前「好形码」与世代号
    let epoch_before_blocked = router.scheme_epoch;
    let blocked_req = yiime_platform::SwitchRequest::new(
        yiime_platform::PrimarySchemeId::Shape("ab_unverified".to_owned()),
        "settings",
    );
    let blocked_res = router.switch_scheme_tx_in(&user, &cfg_path, blocked_req);
    assert!(!blocked_res.ok);
    assert_eq!(
        blocked_res.active_scheme,
        yiime_platform::PrimarySchemeId::Shape("ac_good".to_owned())
    );
    assert_eq!(blocked_res.epoch, epoch_before_blocked);
    assert!(
        blocked_res
            .error_reason
            .as_deref()
            .is_some_and(|s| s.contains("待确认"))
    );

    // 3) 事务化切换：拒绝过期 expected_epoch
    let mut stale_req = yiime_platform::SwitchRequest::new(
        yiime_platform::PrimarySchemeId::Phonetic("pinyin".to_owned()),
        "settings",
    );
    stale_req.expected_epoch = Some(0);
    let stale_res = router.switch_scheme_tx_in(&user, &cfg_path, stale_req);
    assert!(!stale_res.ok);
    assert!(stale_res.error_reason.is_some());

    // 4) 最近双方案闪切：good <-> pinyin
    assert_eq!(router.recent_other_scheme().as_deref(), Some("pinyin"));
    let back_req = yiime_platform::SwitchRequest::new(
        yiime_platform::PrimarySchemeId::Phonetic("pinyin".to_owned()),
        "hotkey_recent",
    );
    let back_res = router.switch_scheme_tx_in(&user, &cfg_path, back_req);
    assert!(back_res.ok);
    assert_eq!(
        back_res.active_scheme,
        yiime_platform::PrimarySchemeId::Phonetic("pinyin".to_owned())
    );
    assert_eq!(
        router.recent_other_scheme().as_deref(),
        Some("code:ac_good")
    );

    drop(router);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn wby4_wby5_independent_popup_ignores_status_bar_and_preview_is_side_effect_free() {
    use std::sync::{Arc, Mutex};

    struct CaptureSink(Arc<Mutex<Vec<crate::dispatch::TransientPopupView>>>);
    impl crate::dispatch::StatusSink for CaptureSink {
        fn show_status(&self, _view: crate::dispatch::StatusView) {}
        fn hide_status(&self) {}
        fn show_transient_popup(&self, view: crate::dispatch::TransientPopupView) {
            self.0.lock().unwrap().push(view);
        }
    }

    let captured = Arc::new(Mutex::new(Vec::new()));
    let mut cfg = Config::default();
    cfg.status_bar.enabled = false;
    cfg.transient_popup.show_mode_icon = true;
    cfg.transient_popup.icon_duration_ms = 800;
    cfg.transient_popup.scheme_duration_ms = 1800;

    let mut router = Router::new(Engine::new(Dictionary::default()), RouterConfig::from(&cfg));
    router.set_status_sink(Box::new(CaptureSink(Arc::clone(&captured))));
    router.ime_active = false;
    router.english = false;

    // 1) 无副作用预览图标：不改变 english / ime_active / status_enabled
    router.handle_status_event(crate::dispatch::StatusEvent::PreviewModeIcon { english: true });
    assert!(!router.english);
    assert!(!router.ime_active);
    assert!(!router.config.status_enabled);
    {
        let popups = captured.lock().unwrap();
        assert_eq!(popups.len(), 1);
        assert_eq!(popups[0].duration_ms, 800);
        assert!(matches!(
            popups[0].kind,
            crate::dispatch::TransientPopupKind::ModeIcon { english: true, .. }
        ));
    }

    // 2) 无副作用预览方案胶囊：不改变当前方案
    router.handle_status_event(crate::dispatch::StatusEvent::PreviewSchemeToast);
    {
        let popups = captured.lock().unwrap();
        assert_eq!(popups.len(), 2);
        assert_eq!(popups[1].duration_ms, 1800);
        assert!(!popups[1].is_failure());
    }

    // 3) 首次真实切换（即使 status_enabled=false 且 ime_active=false，也不吞首次弹窗！）
    router.handle_status_event(crate::dispatch::StatusEvent::ToggleMode);
    assert!(router.english);
    {
        let popups = captured.lock().unwrap();
        assert_eq!(popups.len(), 3);
        assert!(matches!(
            popups[2].kind,
            crate::dispatch::TransientPopupKind::ModeIcon { english: true, .. }
        ));
    }
}

#[test]
fn wcb1_inline_preedit_user_mode_switch_emits_even_when_state_already_synced() {
    use std::sync::{Arc, Mutex};

    struct CaptureSink(Arc<Mutex<Vec<crate::dispatch::TransientPopupView>>>);
    impl crate::dispatch::StatusSink for CaptureSink {
        fn show_status(&self, _view: crate::dispatch::StatusView) {}
        fn hide_status(&self) {}
        fn show_transient_popup(&self, view: crate::dispatch::TransientPopupView) {
            self.0.lock().unwrap().push(view);
        }
    }

    let captured = Arc::new(Mutex::new(Vec::new()));
    let mut cfg = Config::default();
    cfg.general.preedit = yiime_platform::PreeditMode::Inline;
    cfg.status_bar.enabled = false;
    cfg.transient_popup.show_mode_icon = true;

    let sid = yiime_platform::protocol::SessionId(1);
    let mut router = Router::new(Engine::new(Dictionary::default()), RouterConfig::from(&cfg));
    router.set_status_sink(Box::new(CaptureSink(Arc::clone(&captured))));
    router.english = true; // 模拟 FLAG_ENGLISH / SyncMode 提前同步

    // 用户主动切到英文（尽管 prev_english == english），仍必须弹图标！
    router.handle_mode_changed(sid, true, false, true, 42);
    // 相同 switch_seq 重发：幂等去重，不再双弹
    router.handle_mode_changed(sid, true, false, true, 42);
    // 被动同步（user_initiated = false）且状态未变：静默不弹
    router.handle_mode_changed(sid, true, false, false, 43);
    // 用户主动切回中文（新 seq）：必弹
    router.handle_mode_changed(sid, false, false, true, 44);

    let popups = captured.lock().unwrap();
    assert_eq!(popups.len(), 2);
    assert!(matches!(
        popups[0].kind,
        crate::dispatch::TransientPopupKind::ModeIcon { english: true, .. }
    ));
    assert!(matches!(
        popups[1].kind,
        crate::dispatch::TransientPopupKind::ModeIcon { english: false, .. }
    ));
}
