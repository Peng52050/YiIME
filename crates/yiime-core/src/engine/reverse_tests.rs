use super::*;

#[test]
fn parses_ym_reverse_four_sections_and_runs_standalone_after_source_delete() {
    let sample = "\
# Rime dictionary
---
name: ym_reverse
version: \"LTS\"
sort: original
...
α\talpha
是\tyue'pi'0
是\tri'zou'0
𲛊\tnü'chong'~
𲛍\tnü'xiao'you'~
你\tren'er'9
她\tnu'ye'7
是\tSZHHHSHPN
的\tIIUUV
";
    let dir = std::env::temp_dir().join(format!("yima_rev_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("ym_reverse.dict.yaml");
    let bin = dir.join("reverse").join("ym_reverse.yirev");
    std::fs::write(&src, sample).unwrap();

    let count = compile_reverse_to_bin(&src, &bin).unwrap();
    assert_eq!(count, 9);

    // 删除源文件后，.ymrev 仍可独立加载使用
    std::fs::remove_file(&src).unwrap();
    let table = load_or_compile_reverse(Some(&src), &bin).unwrap();
    assert_eq!(table.lookup(ReverseCategory::Chaizi, "alpha", 5), ["α"]);
    assert_eq!(table.lookup(ReverseCategory::Chaizi, "ri'zou", 5), ["是"]);
    assert_eq!(table.lookup(ReverseCategory::Chaizi, "rizou", 5), ["是"]);
    assert_eq!(table.lookup(ReverseCategory::Chaizi, "nvchong", 5), ["𲛊"]);
    assert_eq!(table.lookup(ReverseCategory::Chaizi, "nuye", 5), ["她"]);
    assert_eq!(table.lookup(ReverseCategory::Stroke, "szhhh", 5), ["是"]);
    assert_eq!(table.lookup(ReverseCategory::ShapeCode, "iiuuv", 5), ["的"]);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn engine_routes_multi_reverse_lookup_and_echoes_code_and_pinyin() {
    use std::sync::Arc;
    use yiime_dictionary::Dictionary;

    let dict = Dictionary::parse("是\tshi\t100\n的\tde\t100\n").unwrap();
    let mut engine = crate::Engine::new(dict);
    let rev = ReverseTable::parse_text("是\tri'zou'0\n是\tSZHHHSHPN\n的\tIIUUV\n");
    engine.set_reverse_tables(vec![Arc::new(rev.clone())]);

    // 1. 默认统一 ` 总入口：五笔画直查（字母合并全拼+构字部件+五笔画，大小写不敏感）
    engine.set_input("`SZHHH");
    let q_stroke = engine.query().unwrap();
    assert_eq!(q_stroke.candidates.items[0].text, "是");
    assert_eq!(q_stroke.candidates.items[0].reading.as_deref(), Some("shì"));

    // 2. 显式配置 `#@category:` 小写笔画与四角号码（纯数字直走 FourCorner）
    let tagged = ReverseTable::parse_text(
        "#@category: stroke\n是\tszhhh\n#@category: four_corner\n的\t2762\n",
    );
    engine.set_reverse_tables(vec![Arc::new(rev.clone()), Arc::new(tagged)]);
    engine.set_input("`2762");
    let q_fc = engine.query().unwrap();
    assert_eq!(q_fc.candidates.items[0].text, "的");
    assert_eq!(q_fc.candidates.items[0].reading.as_deref(), Some("de"));

    // 3. 显式自定义 `b / `x 子前缀仍可按需 opt-in 生效
    engine.set_reverse_settings(ReverseSettings {
        stroke_prefix: "`b".to_owned(),
        shape_prefix: "`x".to_owned(),
        ..ReverseSettings::default()
    });
    engine.set_input("`bszhhh");
    assert_eq!(engine.query().unwrap().candidates.items[0].text, "是");
    engine.set_input("`xiiuuv");
    let q_shape = engine.query().unwrap();
    assert_eq!(q_shape.candidates.items[0].text, "的");
    assert_eq!(q_shape.candidates.items[0].reading.as_deref(), Some("de"));

    // 4. u 拆字合并外挂反查 + 带调拼音回显
    engine.set_input("urizou");
    let q_chaizi = engine.query().unwrap();
    assert!(q_chaizi.candidates.items.iter().any(|c| c.text == "是"));
    let shi = q_chaizi
        .candidates
        .items
        .iter()
        .find(|c| c.text == "是")
        .unwrap();
    assert_eq!(shi.reading.as_deref(), Some("shì"));
}

#[test]
fn real_ym_reverse_compiles_into_portable_pool_if_present() {
    let manifest_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .and_then(|p| p.parent())
        .unwrap_or(manifest_dir);
    let src = root.join("yima-portable/user/schemes/pinyin_simp/dicts/ym_reverse.dict.yaml");
    if !src.is_file() {
        return;
    }
    let dst = root.join("yima-portable/user/reverse/ym_reverse.yirev");
    let count = compile_reverse_to_bin(&src, &dst).unwrap();
    assert!(count > 350_000, "unexpected count: {count}");
    let bytes = std::fs::metadata(&dst).unwrap().len();
    assert!(bytes < 25 * 1024 * 1024, "unexpected size: {bytes}");
    let table = ReverseTable::load_bin(&dst).unwrap();
    assert!(
        table
            .lookup(ReverseCategory::Chaizi, "alpha", 5)
            .contains(&"α".to_owned())
    );
    assert!(
        table
            .lookup(ReverseCategory::Chaizi, "ri'zou", 5)
            .contains(&"是".to_owned())
    );
    assert!(
        table
            .lookup(ReverseCategory::Stroke, "szhhhshpn", 5)
            .contains(&"是".to_owned())
    );
    assert!(
        table
            .lookup(ReverseCategory::ShapeCode, "oooui", 15)
            .contains(&"玆".to_owned())
    );
}

#[test]
fn bundled_component_ymrev_and_six_route_reverse_work_across_modes() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .expect("yima root");
    let comp = root.join("data/reverse/component.yirev");
    // 部件反查库是生成的数据（`data/` 不进仓库），干净检出与 CI 里没有就跳过。
    if !comp.is_file() {
        return;
    }
    let table = ReverseTable::load_bin(&comp).expect("component.ymrev must load");
    assert!(table.len() > 200_000);
    let hits = table.lookup(ReverseCategory::Chaizi, "ri'zou", 10);
    assert!(hits.contains(&"是".to_owned()), "hits={hits:?}");
    for text in &hits {
        assert!(
            text.chars()
                .all(|c| !(('\u{E000}'..='\u{F8FF}').contains(&c)
                    || ('\u{F0000}'..='\u{10FFFF}').contains(&c))),
            "PUA leaked: {text:?}"
        );
    }

    let dict = yiime_dictionary::Dictionary::parse("好\thao\t500\n").unwrap();
    let mut engine = crate::Engine::new(dict);
    engine.set_reverse_tables(vec![Arc::new(table)]);
    engine.set_reverse_settings(ReverseSettings::default());
    assert!(engine.reverse_accepts_start('`'));

    engine.set_input("`rizou");
    assert!(
        engine
            .query()
            .unwrap()
            .candidates
            .items
            .iter()
            .any(|c| c.text == "是")
    );

    engine.set_input("`hao");
    let y_items: Vec<String> = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .map(|c| c.text)
        .collect();
    assert!(y_items.contains(&"好".to_owned()), "y_items={y_items:?}");

    engine.set_input("`ri'zou");
    let y_comp: Vec<String> = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .map(|c| c.text)
        .collect();
    assert!(y_comp.contains(&"是".to_owned()), "y_comp={y_comp:?}");

    assert_eq!(
        engine.custom_reverse_route("`bh"),
        Some((ReverseCategory::StandalonePinyin, "bh"))
    );
    assert_eq!(
        engine.custom_reverse_route("`1022"),
        Some((ReverseCategory::FourCorner, "1022"))
    );
}

#[test]
fn wubi_temp_pinyin_accepts_uppercase_letters_case_insensitively() {
    use crate::code_scheme::CodeScheme;
    use yiime_dictionary::{CodeTable, Dictionary};

    let dict = Dictionary::parse("好\thao\t500\n").unwrap();
    let mut engine = crate::Engine::new(dict);
    let mut scheme = CodeScheme::new("wubi86", CodeTable::parse("中\tkh\t100\n").unwrap());
    scheme.wubi_phrases = true;
    engine.set_code_scheme(Some(scheme));
    engine.set_phonetic(false);

    engine.set_input("zHAO");
    let q = engine.query().unwrap();
    assert!(
        q.candidates.items.iter().any(|c| c.text == "好"),
        "expected 好 for zHAO, got {:?}",
        q.candidates
            .items
            .iter()
            .map(|c| &c.text)
            .collect::<Vec<_>>()
    );
}
