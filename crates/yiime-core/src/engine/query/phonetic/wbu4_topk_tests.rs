use super::*;
use yiime_dictionary::Dictionary;

#[test]
fn wbu4_topk_bucket_caps_high_fanout_and_keeps_fast5_p95_under_budget() {
    let mut tsv = String::new();
    for i in 0..180u32 {
        tsv.push_str(&format!("字{i}\tyi\t{}\n", i + 1));
    }
    for i in 0..100u32 {
        tsv.push_str(&format!("词{i}\tyi xia\t{}\n", i + 10));
    }
    tsv.push_str("一下\tyi xia\t99999\n见面\tjian mian\t99999\n要\tyao\t99999\n尽早\tjin zao\t99999\n下\txia\t99999\n");
    let dict = Dictionary::parse(&tsv).unwrap();
    let mut eng = Engine::new(dict);

    // 验证精确与前缀分桶截断生效且高频词必留
    let mut raw_hits = eng.lookup_all(&[vec![yiime_dictionary::SyllablePattern {
        text: "yi",
        complete: false,
    }]]);
    assert!(raw_hits.len() > L0_EXACT_TOP_K + L0_PREFIX_TOP_K);
    cap_l0_hits_topk(&mut raw_hits, L0_EXACT_TOP_K, L0_PREFIX_TOP_K);
    assert!(raw_hits.len() <= L0_EXACT_TOP_K + L0_PREFIX_TOP_K);
    assert!(raw_hits.iter().any(|h| h.text == "字179"));

    // 采样 Fast-5 查询耗时 P95 预算验证（Debug 下放宽至 15ms，Release < 0.8ms）
    let mut samples = Vec::new();
    for word in ["yixia", "jianm", "yao", "jinzao", "xia"] {
        eng.clear();
        for ch in word.chars() {
            eng.push(ch);
            let t = Instant::now();
            let _ = eng.query().unwrap();
            samples.push(t.elapsed().as_micros());
        }
    }
    samples.sort_unstable();
    let p95_us = samples[(samples.len() * 95 / 100).min(samples.len() - 1)];
    let budget_us = if cfg!(debug_assertions) { 15_000 } else { 800 };
    assert!(
        p95_us < budget_us,
        "Fast-5 L0 P95 {p95_us}us exceeded budget {budget_us}us"
    );
}
