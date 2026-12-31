use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

fn temp_root() -> PathBuf {
    static ID: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "yima-rime-tree-{}-{}",
        std::process::id(),
        ID.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn discovers_commented_import_tables_persists_toml_and_runs_four_way_compile() {
    let schemes = temp_root();
    let scheme = schemes.join("pinyin_test");
    fs::create_dir_all(scheme.join("cn_dicts/others")).unwrap();

    fs::write(
        scheme.join("pinyin_test.schema.yaml"),
        "schema:\n  schema_id: pinyin_test\ntranslator:\n  dictionary: pinyin_test\n",
    )
    .unwrap();
    fs::write(
        scheme.join("pinyin_test.dict.yaml"),
        "---\nname: pinyin_test\nimport_tables:\n  - cn_dicts/zi # 单字表\n  #- cn_dicts/others/abbrev # 简码库\n  - cn_dicts/others/mixed # 中英混合\n...\n",
    )
    .unwrap();
    fs::write(
        scheme.join("cn_dicts/zi.dict.yaml"),
        "---\nname: zi\n...\n啊\ta;ui\t241941\n",
    )
    .unwrap();
    fs::write(
        scheme.join("cn_dicts/others/abbrev.dict.yaml"),
        "---\nname: abbrev\n...\n按照\tav\n",
    )
    .unwrap();
    fs::write(
        scheme.join("cn_dicts/others/mixed.dict.yaml"),
        "---\nname: mixed\nsort: original\n...\n3D\t3D\n；\t;;\n",
    )
    .unwrap();

    // 1. 解析依赖树，连同被 `#-` 注释的 abbrev 一起列出
    let plan = discover_scheme_dict_plan(&scheme);
    assert_eq!(plan.items.len(), 3);
    assert!(plan.items[0].enabled);
    assert!(!plan.items[1].enabled);
    assert!(plan.items[2].enabled);

    // 2. 勾选 abbrev + 开启 independent_dict，保存到 scheme.toml（不动 .dict.yaml）
    save_scheme_dict_selection(
        &scheme,
        &[
            "cn_dicts/zi.dict.yaml".to_owned(),
            "cn_dicts/others/abbrev.dict.yaml".to_owned(),
            "cn_dicts/others/mixed.dict.yaml".to_owned(),
        ],
        true,
    )
    .unwrap();
    let reloaded = discover_scheme_dict_plan(&scheme);
    assert!(reloaded.independent_dict);
    assert!(reloaded.items[1].enabled);
    assert!(scheme_bundle_needs_deploy(&scheme));

    // 3. 单遍四路归并编译到 build/
    let stats = compile_scheme_rime_bundle(&schemes, &scheme, "pinyin_test").unwrap();
    assert_eq!(stats.lexicon_entries, 1);
    assert_eq!(stats.aux_entries, 1);
    assert!(stats.shortcodes_entries >= 2);
    assert_eq!(stats.semicolon_entries, 1);
    assert!(scheme.join("build").join(COMPILED_LEXICON_FILE).is_file());
    // WAX.8: 验证代际版本化 lexicon-<hash16>.yi 与 active.manifest.json 原子指针。
    assert!(scheme.join("build").join(ACTIVE_MANIFEST_FILE).is_file());
    let active_lex = resolve_active_lexicon(&scheme.join("build")).unwrap();
    let active_name = active_lex.file_name().unwrap().to_string_lossy();
    assert!(
        active_name.starts_with("lexicon-") && active_name.ends_with(".yi"),
        "expected generational lexicon name, got {active_name}"
    );
    assert!(scheme.join("build").join(COMPILED_AUX_TSV).is_file());
    assert!(scheme.join("build").join("pinyin_test_auto.yisc").is_file());
    assert!(!scheme.join("build").join("pinyin_test_simp.yisc").exists());
    assert!(scheme.join("build").join(COMPILED_GUIDE_BIN).is_file());
    assert!(!scheme_bundle_needs_deploy(&scheme));

    // 4. 恢复默认 .dict.yaml 选择
    reset_scheme_dict_selection(&scheme).unwrap();
    let after_reset = discover_scheme_dict_plan(&scheme);
    assert!(!after_reset.items[1].enabled);

    let _ = fs::remove_dir_all(&schemes);
}

#[test]
fn wax8_recompile_while_previous_generation_mmap_open_switches_atomically() {
    let schemes = std::env::temp_dir().join(format!(
        "yiime-wax8-mmap-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let scheme = schemes.join("rime_gen");
    fs::create_dir_all(scheme.join("cn_dicts")).unwrap();
    fs::write(
        scheme.join("rime_gen.schema.yaml"),
        "schema:\n  schema_id: rime_gen\ntranslator:\n  dictionary: rime_gen\n",
    )
    .unwrap();
    fs::write(
        scheme.join("rime_gen.dict.yaml"),
        "---\nname: rime_gen\nimport_tables:\n  - cn_dicts/words\n...\n",
    )
    .unwrap();
    fs::write(
        scheme.join("cn_dicts/words.dict.yaml"),
        "---\nname: words\nsort: by_weight\n...\n甲乙\tjia yi\t100\n",
    )
    .unwrap();

    compile_scheme_rime_bundle(&schemes, &scheme, "rime_gen").unwrap();
    let build_dir = scheme.join("build");
    let gen1 = resolve_active_lexicon(&build_dir).expect("gen1 lexicon missing");
    // Keep gen1 Dictionary alive so Windows mmap handle remains open during recompile!
    let _gen1_dict = Dictionary::open_qj(&gen1).expect("open gen1 dict failed");

    fs::write(
        scheme.join("cn_dicts/words.dict.yaml"),
        "---\nname: words\nsort: by_weight\n...\n甲乙\tjia yi\t100\n丙丁\tbing ding\t200\n",
    )
    .unwrap();
    let stats = compile_scheme_rime_bundle(&schemes, &scheme, "rime_gen").unwrap();
    assert_eq!(stats.lexicon_entries, 2);
    let gen2 = resolve_active_lexicon(&build_dir).expect("gen2 lexicon missing");
    assert_ne!(
        gen1, gen2,
        "generation hash filename must change on content update"
    );
    let gen2_dict = Dictionary::open_qj(&gen2).expect("open gen2 dict failed while gen1 open");
    assert!(gen2_dict.len() >= 2);

    drop(gen2_dict);
    drop(_gen1_dict);
    let _ = fs::remove_dir_all(&schemes);
}
