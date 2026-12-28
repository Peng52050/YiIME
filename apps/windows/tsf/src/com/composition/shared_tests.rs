use super::Shared;
use std::cell::RefCell;
use std::rc::Rc;

#[test]
fn wbk4_terminated_if_current_clears_buffers_and_fences_edit_seq() {
    let shared = Shared::new(Rc::new(RefCell::new(None)));
    let comp_gen = shared.next_comp_gen();
    let epoch_before = shared.focus_epoch();
    shared.set_preedit("ji");
    shared.set_flushed_inline("ji");
    shared.set_last_selection_utf16(Some(2));
    shared.set_composing(true);
    let stale_seq = shared.next_edit_seq();
    assert!(shared.is_edit_seq_fresh(stale_seq));

    // 旧 comp_gen 迟到回调不得影响当前活跃组句
    shared.terminated_if_current(comp_gen.wrapping_add(99));
    assert_eq!(shared.preedit(), "ji");
    assert_eq!(shared.flushed_inline(), "ji");
    assert_eq!(shared.focus_epoch(), epoch_before);
    assert!(shared.is_edit_seq_fresh(stale_seq));

    // 当前 comp_gen 终止必须冻结 flushed_inline 为 baked_orphan、保持 focus_epoch 与逻辑组句态（P0-5），并推进 edit_seq_floor
    shared.terminated_if_current(comp_gen);
    assert_eq!(shared.preedit(), "");
    assert_eq!(shared.flushed_inline(), "");
    assert_eq!(shared.baked_orphan_text().as_deref(), Some("ji"));
    assert!(shared.composing());
    assert_eq!(shared.last_selection_utf16(), None);
    assert_eq!(shared.focus_epoch(), epoch_before);
    assert!(!shared.is_edit_seq_fresh(stale_seq));
    let fresh_seq = shared.next_edit_seq();
    assert!(shared.is_edit_seq_fresh(fresh_seq));
}

#[test]
fn wbs2_terminated_without_orphan_ends_composing() {
    let shared = Shared::new(Rc::new(RefCell::new(None)));
    let comp_gen = shared.next_comp_gen();
    shared.set_composing(true);
    shared.terminated_if_current(comp_gen);
    assert!(!shared.composing());
    assert!(shared.baked_orphan_text().is_none());
}

#[test]
fn wbu2_terminated_during_unflushed_preedit_keeps_composing() {
    let shared = Shared::new(Rc::new(RefCell::new(None)));
    let comp_gen = shared.next_comp_gen();
    shared.set_composing(true);
    // 模拟首键 "x" 尚未被异步 DoEditSession 落盘（flushed_inline 为空），宿主提前回调 Terminated。
    shared.set_preedit("x");
    shared.terminated_if_current(comp_gen);
    assert!(
        shared.composing(),
        "must keep logical composing while preedit was intended"
    );
    assert!(shared.baked_orphan_text().is_none());
}
