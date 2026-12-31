use yiime_dictionary::Dictionary;

use crate::Engine;

#[test]
fn engine_query_hits_versioned_page_cache_and_invalidates_on_mutation() {
    let dict = "你\tni\t5000\n尼\tni\t4000\n𠼞\tni\t3000\n";
    let mut engine = Engine::new(Dictionary::parse(dict).unwrap());
    engine.push('n');
    engine.push('i');
    let first = engine.query().unwrap();
    assert!(!engine.last_trace().cache_hit);
    assert_eq!(engine.page_cache_stats(), (0, 1));

    let second = engine.query().unwrap();
    assert!(engine.last_trace().cache_hit);
    assert!(engine.last_trace().fast_path);
    assert_eq!(engine.page_cache_stats(), (1, 1));
    assert_eq!(first.candidates.items.len(), second.candidates.items.len());

    // Switching charset filter must miss and produce a fresh query.
    assert!(engine.toggle_charset_filter());
    let filtered = engine.query().unwrap();
    assert!(!engine.last_trace().cache_hit);
    assert_eq!(engine.page_cache_stats(), (1, 2));
    assert_eq!(filtered.candidates.items.len(), 2);

    // Blocking a word bumps page_cache_epoch and must invalidate.
    engine.set_blocked_words(vec!["尼".to_owned()]);
    let blocked = engine.query().unwrap();
    assert!(!engine.last_trace().cache_hit);
    assert_eq!(engine.page_cache_stats(), (1, 3));
    assert_eq!(blocked.candidates.items.len(), 1);
}

#[test]
fn wr2_paging_window_and_wt3_mixed_letter_word_and_wr3_topn() {
    let dict = "吧\tba\t5000\nB站\tb\t9000\nB站\tbzhan\t9000\n";
    let mut engine = Engine::new(Dictionary::parse(dict).unwrap());

    // WT.3: 1-key 'b' suppresses mixed letter-word "B站" (non-mode key)
    engine.push('b');
    let one_key = engine.query().unwrap();
    assert!(!one_key.candidates.items.iter().any(|c| c.text == "B站"));
    assert!(one_key.candidates.items.iter().any(|c| c.text == "吧"));

    // WR.2: paging_window slices lazily with exact quota
    let pool = engine.paging_window(5).unwrap();
    assert!(pool.is_exhausted());
    assert_eq!(pool.slice(0, 5).len(), one_key.candidates.items.len());

    // WT.3: full typed "bzhan" keeps "B站"
    for ch in ['z', 'h', 'a', 'n'] {
        engine.push(ch);
    }
    let full = engine.query().unwrap();
    assert!(full.candidates.items.iter().any(|c| c.text == "B站"));

    // WR.3: topn_short_prefix reads embedded TOPN postings when present (or None cleanly)
    let _ = engine.topn_short_prefix("b");
}

#[test]
fn wbu4_l1_debounce_defers_burst_and_fires_after_25ms_pause() {
    let mut d = super::L1Debounce::default();
    let t0 = std::time::Instant::now();
    d.record_key(t0);
    assert!(!d.is_ready(t0 + std::time::Duration::from_millis(10)));
    assert!(!d.is_ready(t0 + std::time::Duration::from_millis(24)));
    assert!(d.is_ready(t0 + std::time::Duration::from_millis(25)));
    // 连续击键重置防抖窗口
    d.record_key(t0 + std::time::Duration::from_millis(20));
    assert!(!d.is_ready(t0 + std::time::Duration::from_millis(35)));
    assert!(d.is_ready(t0 + std::time::Duration::from_millis(45)));
}
