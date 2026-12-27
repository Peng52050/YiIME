use super::*;

#[test]
fn semicolon_dual_scope_smart_split_and_restore_round_trip() {
    let dir = std::env::temp_dir().join(format!("yima-semi-dual-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let mixed = "---\nname: pinyin_phrase\n...\n；\t;;\t100\n@\t;a\t100\n按道理\tadl\t100\n";
    let split = split_semicolon_and_shortcodes(mixed);
    assert_eq!(split.semicolon_count, 2);
    assert_eq!(split.shortcode_count, 1);

    let (g_count, sc_count) = import_semicolon_phrases(mixed, &dir, None, false).unwrap();
    assert_eq!((g_count, sc_count), (2, 1));
    assert_eq!(
        import_semicolon_phrases("→\t;a\t100\n", &dir, Some("pinyin_simp"), false).unwrap(),
        (1, 0)
    );

    let merged = SemicolonPhrases::load_for_scheme(&dir, Some("pinyin_simp"));
    assert_eq!(merged.exact_unique(";;"), Some("；"));
    // 同键合并：方案专用在前，全局词条保留在后不丢失
    let texts = |t: &SemicolonPhrases| -> Vec<String> {
        t.lookup_hits(";a").into_iter().map(|c| c.text).collect()
    };
    assert_eq!(texts(&merged), vec!["→".to_owned(), "@".to_owned()]);

    assert_eq!(
        clear_semicolon_phrases(&dir, Some("pinyin_simp")).unwrap(),
        1
    );
    assert_eq!(
        SemicolonPhrases::load_for_scheme(&dir, Some("pinyin_simp")).exact_unique(";a"),
        Some("@")
    );
    assert_eq!(
        restore_semicolon_phrases(&dir, Some("pinyin_simp")).unwrap(),
        1
    );
    assert_eq!(
        texts(&SemicolonPhrases::load_for_scheme(
            &dir,
            Some("pinyin_simp")
        )),
        vec!["→".to_owned(), "@".to_owned()]
    );
    // 验证方案专用产物全部落在 <id>/build/ 下（二进制 use_symbols.ymsym），方案根目录 0 污染
    assert!(
        dir.join("pinyin_simp")
            .join("build")
            .join(USE_SYMBOLS_BIN_FILE)
            .is_file()
    );
    assert!(!dir.join("pinyin_simp").join(USE_SYMBOLS_BIN_FILE).exists());
    assert!(!dir.join("pinyin_simp").join(SEMICOLON_PHRASE_FILE).exists());

    // 验证旧版 pinyin_phrase.txt 只读回退兼容
    let legacy_dir = dir.join("legacy_semi");
    std::fs::create_dir_all(legacy_dir.join("build")).unwrap();
    std::fs::write(
        legacy_dir.join("build").join(SEMICOLON_PHRASE_FILE),
        "★\t;x\t0\n",
    )
    .unwrap();
    assert_eq!(
        SemicolonPhrases::load_for_scheme(&dir, Some("legacy_semi")).exact_unique(";x"),
        Some("★")
    );

    // 模拟散落根目录与方案根目录文件，一键归口到 public/ 与 <id>/build/；
    // 同时验证 scheme.toml / schemes.toml 与 Rime .schema.yaml/.dict.yaml 原生文件不被误移。
    std::fs::write(dir.join("scheme.toml"), "id = \"sample\"\n").unwrap();
    std::fs::write(dir.join("schemes.toml"), "[[scheme]]\nid = \"sample\"\n").unwrap();
    std::fs::write(dir.join("symbols.yaml"), "'/zz': ['⚡']\n").unwrap();
    std::fs::write(dir.join("tips.tsv"), "a\t提示\n").unwrap();
    std::fs::create_dir_all(dir.join("custom_test")).unwrap();
    std::fs::write(
        dir.join("custom_test").join("scheme.toml"),
        "id = \"custom_test\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("custom_test").join("custom_test.schema.yaml"),
        "schema:\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("custom_test").join("custom_test.dict.yaml"),
        "---\nname: t\n",
    )
    .unwrap();
    std::fs::write(dir.join("custom_test").join("shortcodes.source"), "a\t阿\n").unwrap();
    std::fs::write(
        dir.join("custom_test").join("custom_test_simp.source"),
        "a\t啊\n",
    )
    .unwrap();
    let moved = migrate_legacy_scheme_files(&dir).unwrap();
    assert!(moved >= 4);
    assert!(dir.join("scheme.toml").is_file());
    assert!(dir.join("schemes.toml").is_file());
    assert!(dir.join(SYMBOLS_SHARED_DIR).join("symbols.yaml").is_file());
    assert!(dir.join(SYMBOLS_SHARED_DIR).join("tips.tsv").is_file());
    assert!(dir.join("custom_test").join("scheme.toml").is_file());
    assert!(
        dir.join("custom_test")
            .join("custom_test.schema.yaml")
            .is_file()
    );
    assert!(
        dir.join("custom_test")
            .join("custom_test.dict.yaml")
            .is_file()
    );
    assert!(
        dir.join("custom_test")
            .join("build")
            .join("shortcodes.source")
            .is_file()
    );
    assert!(
        dir.join("custom_test")
            .join("build")
            .join("custom_test_simp.source")
            .is_file()
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn importing_rime_symbols_yaml_and_use_symbols_txt_coexist_without_conflict() {
    let dir = std::env::temp_dir().join(format!(
        "yima-sym-coexist-{}-{:x}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let rime_yaml = dir.join("source_symbols.yaml");
    let rime_content = "\
config_version: '1.3'
patch:
punctuator:
  full_shape:
'''' : { pair: [ '‘', '’' ] }
'\\' : 、 #[ 、, ＼ ]
  half_shape:
'/' : [ 、, ､, '/', ／, ÷ ]
  symbols:
'/tab' : '\t'
'/zxh' : [ '*', ＊, · ] #星号
'/hxtc': [Tc, 锝, 43, '[97]', 4d⁵5s², Technetium]
'/hx': [
        H, 氢, He, 氦,
        Li, 锂,
       ]
'/szd': [ ㊀, ㊁ ]
'/szd': [ ⒈, ⒉ ]
";
    std::fs::write(&rime_yaml, rime_content).unwrap();

    let custom_txt = dir.join("use_symbols.txt");
    let txt_content = "\
；\t;;
@\t;a
@126.com\t;ae
·\t;o
〇\t;o
→ ;j
;k=【
";
    std::fs::write(&custom_txt, txt_content).unwrap();

    // 顺序 1：先导入 Rime symbols.yaml，再通过同一入口导入 use_symbols.txt，两者均保留且互不覆盖
    assert!(import_shared_symbols(&rime_yaml, &dir).unwrap() >= 5);
    assert_eq!(import_shared_symbols(&custom_txt, &dir).unwrap(), 7);
    assert!(dir.join(SYMBOLS_SHARED_DIR).join(YAML_FILE).is_file());
    assert!(
        dir.join(SYMBOLS_SHARED_DIR)
            .join(SYMBOLS_BIN_FILE)
            .is_file()
    );
    assert!(
        dir.join(SYMBOLS_SHARED_DIR)
            .join(USE_SYMBOLS_BIN_FILE)
            .is_file()
    );

    // 顺序 2：再次导入 Rime symbols.yaml 也不会覆盖 use_symbols.ymsym
    assert!(import_shared_symbols(&rime_yaml, &dir).unwrap() >= 5);
    assert!(
        dir.join(SYMBOLS_SHARED_DIR)
            .join(USE_SYMBOLS_BIN_FILE)
            .is_file()
    );

    // 热监视校验器也能正确编译带多行数组和 '[97]' 的 Rime symbols.yaml
    let mut recompiler = SharedSymbolRecompiler::default();
    std::fs::write(
        dir.join(SYMBOLS_SHARED_DIR).join(YAML_FILE),
        format!("{rime_content}    '/extra': [ ★ ]\n"),
    )
    .unwrap();
    assert!(recompiler.refresh(&dir).unwrap());

    let dict = yiime_dictionary::Dictionary::parse("你\tni\t100\n").unwrap();
    let mut engine = crate::Engine::new(dict)
        .with_symbols_dir(&dir)
        .with_semicolon_phrases_dir(&dir, "pinyin");
    engine.set_symbol_guide_key(Some('/'));

    // `/` 引导命中 symbols.yaml（含多行 /hx、带 '[97]' 的 /hxtc、/tab、合并的 /szd）
    engine.set_input("/hxtc");
    let hxtc: Vec<String> = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .map(|c| c.text)
        .collect();
    assert!(hxtc.contains(&"[97]".to_owned()));
    assert!(hxtc.contains(&"锝".to_owned()));

    engine.set_input("/hx");
    let hx: Vec<String> = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .map(|c| c.text)
        .collect();
    assert!(hx.contains(&"氢".to_owned()));
    assert!(hx.contains(&"锂".to_owned()));

    // `;` 引导命中 use_symbols.txt（含 TSV、空格分隔与 = 分隔）
    engine.set_input(";;");
    assert_eq!(engine.semicolon_exact_unique().as_deref(), Some("；"));
    engine.set_input(";o");
    let semi_o: Vec<String> = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .map(|c| c.text)
        .collect();
    assert_eq!(&semi_o[..2], ["·", "〇"]);
    engine.set_input(";k");
    assert_eq!(engine.semicolon_exact_unique().as_deref(), Some("【"));

    // 直接将 symbols.yaml 与 use_symbols.txt 放入 public/ 目录也能自动双表加载
    let direct_dir = dir.join("direct");
    std::fs::create_dir_all(direct_dir.join(SYMBOLS_SHARED_DIR)).unwrap();
    std::fs::write(
        direct_dir.join(SYMBOLS_SHARED_DIR).join(YAML_FILE),
        rime_content,
    )
    .unwrap();
    std::fs::write(
        direct_dir
            .join(SYMBOLS_SHARED_DIR)
            .join(USE_SYMBOLS_TXT_FILE),
        txt_content,
    )
    .unwrap();
    let mut direct_engine =
        crate::Engine::new(yiime_dictionary::Dictionary::parse("你\tni\t100\n").unwrap())
            .with_symbols_dir(&direct_dir)
            .with_semicolon_phrases_dir(&direct_dir, "pinyin");
    direct_engine.set_symbol_guide_key(Some('/'));
    direct_engine.set_input("/zxh");
    assert_eq!(direct_engine.query().unwrap().candidates.items[0].text, "*");
    direct_engine.set_input(";;");
    assert_eq!(
        direct_engine.semicolon_exact_unique().as_deref(),
        Some("；")
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn wbd12_corrupt_symbol_file_keeps_previous_and_reports_digest() {
    let dir = std::env::temp_dir().join(format!("yima-wbd12-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let pub_dir = dir.join(SYMBOLS_SHARED_DIR);
    std::fs::create_dir_all(&pub_dir).unwrap();
    let src = pub_dir.join(SYMBOLS_BIN_FILE);
    let bad = b"NOT-A-VALID-YISYM";
    std::fs::write(&src, bad).unwrap();
    assert!(load_file(&src, true).is_err());
    let digest = symbol_file_digest_short(&src).expect("digest");
    assert_eq!(digest.len(), 12);

    let punct = pub_dir.join(PUNCTUATION_YAML);
    std::fs::write(&punct, "punctuator:\n  full_shape:\n    '!' : '！'\n").unwrap();
    let (found, count) = direct_punctuation_status(&dir, "pinyin");
    assert_eq!(found.as_deref(), Some(punct.as_path()));
    assert!(count >= 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn semicolon_corrupt_yisym_falls_back_to_previous_backup() {
    let dir = std::env::temp_dir().join(format!("yima-semi-fallback-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let primary = dir.join(USE_SYMBOLS_BIN_FILE);
    let backup = dir.join(USE_SYMBOLS_BACKUP_FILE);
    let valid = SemicolonPhrases::parse("★\t;k\t100\n")
        .encode_bin()
        .unwrap();
    std::fs::write(&backup, &valid).unwrap();
    // 写入合法 magic 但截断损坏的二进制体
    let mut corrupt = b"YISYM\x01".to_vec();
    corrupt.extend_from_slice(&[0xFF, 0xFF, 0xFF]);
    std::fs::write(&primary, &corrupt).unwrap();

    let loaded = SemicolonPhrases::load(&primary);
    assert_eq!(loaded.exact_unique(";k"), Some("★"));
    let _ = std::fs::remove_dir_all(&dir);
}
