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

#[derive(Default)]
struct FakeHost {
    doc: Vec<u16>,
    comp_start: usize,
    comp_end: usize,
    range_start: usize,
    range_end: usize,
    mode: FakeShiftMode,
}

#[derive(Clone, Copy, Default)]
enum FakeShiftMode {
    #[default]
    NormalShrink,
    ReturnError,
    SilentNoOp,
}

impl FakeHost {
    fn from_preedit(text: &str, mode: FakeShiftMode) -> Self {
        let doc: Vec<u16> = text.encode_utf16().collect();
        let len = doc.len();
        Self {
            doc,
            comp_start: 0,
            comp_end: len,
            range_start: 0,
            range_end: len,
            mode,
        }
    }

    fn apply_two_step_commit(&mut self, first_commit: &str, rest_preedit: &str, second: &str) {
        let cell = RefCell::new(self);
        let ok = crate::com::composition::atomic_handoff_core(
            first_commit,
            rest_preedit,
            |combined| {
                let mut h = cell.borrow_mut();
                let (s, e) = (h.comp_start, h.comp_end);
                h.doc.splice(s..e, combined.iter().copied());
                h.comp_end = h.comp_start + combined.len();
                h.range_start = h.comp_start;
                h.range_end = h.comp_end;
                Ok(())
            },
            |delta| {
                let mut h = cell.borrow_mut();
                let next = (h.range_start as i32 + delta).clamp(0, h.doc.len() as i32) as usize;
                let moved = next as i32 - h.range_start as i32;
                h.range_start = next;
                Ok(moved)
            },
            || {
                let mut h = cell.borrow_mut();
                match h.mode {
                    FakeShiftMode::NormalShrink => {
                        h.comp_start = h.range_start;
                        Ok(())
                    }
                    FakeShiftMode::ReturnError => Err(windows::core::Error::from(
                        windows::Win32::Foundation::E_FAIL,
                    )),
                    FakeShiftMode::SilentNoOp => Ok(()),
                }
            },
            || {
                let h = cell.borrow();
                Ok(String::from_utf16_lossy(&h.doc[h.comp_start..h.comp_end]))
            },
        )
        .is_ok();
        let h = cell.into_inner();
        if !ok {
            // 双段安全回退：commit_text(first_commit) + EndComposition + StartComposition(rest_preedit)
            let c1: Vec<u16> = first_commit.encode_utf16().collect();
            h.doc.splice(h.comp_start..h.comp_end, c1.iter().copied());
            let new_start = h.comp_start + c1.len();
            let rest: Vec<u16> = rest_preedit.encode_utf16().collect();
            h.doc.splice(new_start..new_start, rest.iter().copied());
            h.comp_start = new_start;
            h.comp_end = new_start + rest.len();
        }
        // 第 2 次空格：commit_text(second) 替换当前 comp_start..comp_end
        let c2: Vec<u16> = second.encode_utf16().collect();
        h.doc.splice(h.comp_start..h.comp_end, c2.iter().copied());
        h.comp_end = h.comp_start + c2.len();
    }

    fn text(&self) -> String {
        String::from_utf16_lossy(&self.doc)
    }
}

#[test]
fn wca1_atomic_handoff_preserves_youhua_across_all_three_shift_start_host_modes() {
    for mode in [
        FakeShiftMode::NormalShrink,
        FakeShiftMode::ReturnError,
        FakeShiftMode::SilentNoOp,
    ] {
        let mut host = FakeHost::from_preedit("youhuajianyi", mode);
        host.apply_two_step_commit("优化", "jianyi", "建议");
        assert_eq!(host.text(), "优化建议");
    }
}
