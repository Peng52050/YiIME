//! 组句 preedit：把 Server 回的拼音行经 TSF 组句（[`ITfComposition`]）显示在文档光标处（对应 macOS 的内联 marked text）。
//! 只放最朴素的一行拼音；富样式的拼音行在候选窗口里另画。所有写操作都在异步读写编辑会话里做（理由见 `edit_session`）。

mod caret;
mod control;
pub(crate) mod focus_state;
pub(crate) mod ledger;
mod recent_lefts;
pub(crate) mod shadow;
mod shared;
mod shared_candidates;
mod sink;

use std::mem::ManuallyDrop;
use std::rc::Rc;
use std::time::Duration;

use windows::Win32::UI::TextServices::{
    INSERT_TEXT_AT_SELECTION_FLAGS, ITfComposition, ITfCompositionSink, ITfContext,
    ITfContextComposition, ITfContextView, ITfInsertAtSelection, ITfRange, TF_AE_END,
    TF_ANCHOR_END, TF_IAS_QUERYONLY, TF_SELECTION, TF_SELECTIONSTYLE,
};
use windows::core::{Interface, Result};

use yiime_ipc::protocol::{CaretEdit, Frame, PreeditKind};

use self::caret::NextChar;
pub(crate) use self::shared::Shared;
use self::sink::CompositionSink;
use super::edit::{InputContext, caret_rect, input_context, measured_rect, mouse_screen_rect};
use super::key::inject::{
    caret_by_keys, press_arrow, press_backspace, press_backspace_and_delete, press_delete,
    transitory,
};
use super::service::SharedClient;

/// 宿主读不到光标后文时，补全成对符号后允许空对退格双删的最短窗口（与 macOS 壳对齐）。
const BLIND_BACKSPACE_TTL: Duration = Duration::from_secs(2);

/// 内联要显示的拼音行（跳过被纠错划掉的原字母）；空串表示没有组句内容。
pub(crate) fn preedit_string(frame: &Frame) -> String {
    frame
        .preedit
        .iter()
        .filter(|segment| segment.kind != PreeditKind::Corrected)
        .map(|segment| segment.text.as_str())
        .collect()
}

/// 在编辑会话回调（持写锁 `ec`）里调：先落定 `commit`，再按 `preedit` 起 / 改 / 收组句，最后把光标位置报给 Server。
/// 新起一段组句时顺手判输入框私密不私密（变了就告诉 Server）、把光标前的文字送给 Server（本地整句模型的前文）。
/// `caret` 是成对符号要做的光标编辑（见 [`CaretEdit`]），在上屏这一步里一起做。
pub(crate) fn apply(
    shared: &Rc<Shared>,
    engine: &SharedClient,
    context: &ITfContext,
    (ec, epoch): (u32, u64),
    commit: Option<&str>,
    preedit: &str,
    caret: Option<CaretEdit>,
) -> Result<()> {
    let mut atomic_handoff_done = false;
    match (commit, caret) {
        // 最后一个字是补上过的右半边：前面的照常上屏，光标后面正是它就跳过、不是就照常插入
        (Some(text), Some(CaretEdit::Skip(closer))) if text.ends_with(closer) => {
            shared.clear_pair_insert();
            let head = &text[..text.len() - closer.len_utf8()];
            if !head.is_empty() || shared.has_composition() {
                commit_text(shared, context, ec, head)?;
            }
            let recent_left = caret_by_keys(context) && shared.take_recent_injected_left();
            if recent_left
                || caret::next_is(context, ec, closer)
                || (transitory(context) && control::next_char() == Some(closer))
            {
                move_caret(shared, context, ec, 1)?;
            } else {
                commit_text(shared, context, ec, closer.encode_utf8(&mut [0; 4]))?;
            }
        }
        // WBU.3: 顶功/连续词边界（同一 DoEditSession 同时带 commit 与新 preedit 且无光标回退）
        // 在原 ITfComposition 范围原地 SetText(commit + preedit) 并 ShiftStart 缩容，
        // 彻底消除 EndComposition + StartComposition 留出的 Terminated 抢占窗口。
        (Some(text), None)
            if !text.is_empty() && !preedit.is_empty() && shared.has_composition() =>
        {
            match try_atomic_commit_and_preedit(shared, context, ec, text, preedit) {
                Ok(()) => {
                    atomic_handoff_done = true;
                    super::log::log(&format!(
                        "handoff=atomic_ok commit_u16={} preedit_u16={}",
                        text.encode_utf16().count(),
                        preedit.encode_utf16().count()
                    ));
                }
                Err(error) => {
                    super::log::log(&format!(
                        "handoff=split_fallback reason={error} commit_u16={} preedit_u16={}",
                        text.encode_utf16().count(),
                        preedit.encode_utf16().count()
                    ));
                    commit_text(shared, context, ec, text)?;
                }
            }
        }
        (Some(text), caret) => {
            commit_text(shared, context, ec, text)?;
            if let Some(CaretEdit::Back(back)) = caret {
                shared.note_pair_insert();
                move_caret(shared, context, ec, -(back as i32))?;
            }
        }
        // 组句外按单次退格且刚补完一对空括号：本次退格本身已放行给应用删左半边，这里核对/短窗口删掉补上的右半边。
        (None, Some(CaretEdit::DeletePair { closer, .. })) if preedit.is_empty() => {
            delete_pair_closer(shared, context, ec, closer)?;
            return Ok(());
        }
        (None, _) => {}
    }
    // 一段组句里只问一次输入框状态。行内模式看组句刚起；`preedit = window` 模式应用里根本没有组句，
    // 得另用一个标记，否则每敲一键都要重读一遍光标前文、重报一次私密状态。
    let report_input = shared.privacy_context_current(context, epoch)
        && !shared.has_composition()
        && !shared.context_reported();
    if report_input {
        shared.set_context_reported(true);
    }
    let skip_surrounding = shared.last_frame_is_shortcut_only();
    let input = report_input.then(|| {
        if skip_surrounding {
            let mut ctx = input_context(context, ec);
            ctx.before = None;
            ctx
        } else {
            input_context(context, ec)
        }
    });
    // 行内拼音写不进去（个别系统界面宿主拒绝组句范围）不能连累候选窗口：记一笔照常往下走，
    // 候选照旧按帧画，只是应用里看不到行内拼音。
    let inline = if atomic_handoff_done {
        Ok(())
    } else if preedit.is_empty() {
        end_composition(shared, context, ec)
    } else {
        update_preedit(shared, context, ec, preedit)
    };
    if let Err(error) = inline {
        super::log::log(&format!("inline preedit failed, candidates go on: {error}"));
        shared.clear_flushed_inline();
    } else {
        shared.set_flushed_inline(preedit);
    }
    shared.set_preedit(preedit);
    if let Some(InputContext { privacy, before }) = input
        && shared.privacy_context_current(context, epoch)
    {
        shared.set_privacy(privacy);
        report_privacy(engine, privacy);
        if let Some(before) = before {
            report_surrounding(engine, before);
        }
    }
    report_caret(shared, engine, context, ec);
    Ok(())
}

/// 插入点挪 `delta` 个字（负数往回）。Chromium 系应用与系统代管的老控件不认输入法经 TSF 改的选区，改发方向键（见 [`caret_by_keys`]）；
/// 方向键排在输入队列里，等这次会话结束、应用落下上屏文字之后才处理。
fn move_caret(shared: &Shared, context: &ITfContext, ec: u32, delta: i32) -> Result<()> {
    if !caret_by_keys(context)
        && let Ok(true) = caret::move_caret(context, ec, delta)
    {
        return Ok(());
    }
    if delta < 0 {
        shared.note_injected_left(delta.unsigned_abs());
    }
    shared.ignore_shift_events(press_arrow(delta > 0, delta.unsigned_abs()));
    Ok(())
}

/// 告诉 Server 输入框三级隐私级别（客户端只在变了时真发）；引擎正被别处借着就算了，下段组句再报。
fn report_privacy(engine: &SharedClient, privacy: yiime_ipc::protocol::InputPrivacy) {
    if let Ok(mut guard) = engine.try_borrow_mut()
        && let Some(client) = guard.as_mut()
        && let Err(error) = client.set_privacy(privacy)
    {
        super::log::log(&format!("报隐私状态失败: {error}"));
    }
}

/// 把光标前文送给 Server；引擎正被别处借着（罕见）就算了，Server 退回会话历史。
fn report_surrounding(engine: &SharedClient, before: String) {
    let chars = before.chars().count();
    if let Ok(mut guard) = engine.try_borrow_mut()
        && let Some(client) = guard.as_mut()
    {
        match client.surrounding(before) {
            Ok(()) => super::log::log(&format!("送光标前文 {chars} 字")),
            Err(error) => super::log::log(&format!("送光标前文失败: {error}")),
        }
    }
}

/// 组句进行中才报位置；组句已收 Server 会按空帧 / `Commit` 自行收窗口。
/// 量不到光标（Firefox 等应用的 GetTextExt 时灵时不灵）时沿用这一段先前的锚点，一段里第一次就量不到才用鼠标位置，
/// 也记下来：否则候选窗逐键跟着鼠标跑（#167）。
/// 应用（全屏游戏）自己画候选时也不报：Server 没收到位置就不画候选窗。
///
/// 宿主是系统界面（开始屏幕 / 任务栏搜索 / 商店应用）时改由**本进程**画候选窗：那些宿主的 z-band
/// 比普通顶层窗高，Server 自绘窗会被盖住，而 DLL 进程里 owner 设成宿主窗口的分层窗跟宿主同带。
fn report_caret(shared: &Shared, engine: &SharedClient, context: &ITfContext, ec: u32) {
    if shared.candidate_list().app_draws() {
        shared.hide_remote_candidates();
        return;
    }
    let measured = match shared.composition() {
        Some(composition) => {
            let Ok(range) = (unsafe { composition.GetRange() }) else {
                return;
            };
            measured_rect(context, ec, &range)
        }
        // 「只在候选窗口」模式应用里不放行内拼音：没有组句范围可量，量插入点。
        None if shared.composing() => caret_rect(context, ec),
        None => return,
    };
    let rect = match measured {
        Some(rect) => {
            let locked = shared.combine_anchor(rect);
            shared.set_session_anchor(Some(locked));
            locked
        }
        None => match shared.anchor().or_else(|| shared.session_anchor()) {
            Some(rect) => {
                super::log::log("候选锚点 来源=沿用本段或会话");
                rect
            }
            None => {
                super::log::log("候选锚点 来源=鼠标回退");
                mouse_screen_rect()
            }
        },
    };
    shared.set_anchor(Some(rect));
    // WBS.4: 零管道原子发布光标矩形与隐私级别至 YiBus v4 ContextSlot（失败不影响管道兜底）。
    thread_local! {
        static SHM_CTX: std::cell::RefCell<crate::client::shm_bus::ShmBusClient> =
            std::cell::RefCell::new(crate::client::shm_bus::ShmBusClient::default());
    }
    SHM_CTX.with(|c| {
        c.borrow_mut().publish_context(
            rect.left,
            rect.top,
            rect.right,
            rect.bottom,
            shared.privacy() as u32,
        );
    });
    // 系统界面宿主：候选窗在本进程画，不报位置（报了 Server 那扇也是被盖住，白白多一扇窗）。
    // 窗建不出来时仍退回 Server 那条路：宁可被盖住，也好过完全没有候选。
    let host = context_window(context);
    if host != 0 && super::candidates::immersive_host(host) {
        shared.show_remote_candidates(rect, host);
    }
    if shared.remote_active() {
        return;
    }
    // 普通宿主：收起进程内候选窗，仍由 Server 摆它自绘的那扇。
    shared.hide_remote_candidates();
    // 引擎正被别处借着（罕见）就跳过这拍，Server 保持上次位置。
    if let Ok(mut guard) = engine.try_borrow_mut()
        && let Some(client) = guard.as_mut()
        && let Err(error) = client.position_candidates(rect)
    {
        super::log::log(&format!("上报候选窗口位置失败: {error}"));
    }
}

/// 编辑上下文所属的宿主窗口句柄；取不到返回 0。
///
/// 系统界面宿主的判定（[`super::candidates::immersive_host`]）与进程内候选窗的 owner 都要它：
/// owner 是宿主窗口，候选窗才能继承宿主那条 z-band。
fn context_window(context: &ITfContext) -> u64 {
    unsafe {
        context
            .GetActiveView()
            .ok()
            .and_then(|view: ITfContextView| view.GetWnd().ok())
            .map_or(0, |hwnd| hwnd.0 as u64)
    }
}

/// 仅落盘必达 `commit` 文本（`WBI.3`：异步会话跨 `focus_epoch` 抖动时不触碰新焦点的 preedit/隐私）。
pub(crate) fn apply_commit_only(
    shared: &Rc<Shared>,
    context: &ITfContext,
    ec: u32,
    text: &str,
) -> Result<()> {
    commit_text(shared, context, ec, text)
}

/// 尝试非破坏性双锚点回收宿主固化的行内孤儿前缀（`P0-5` / `WBU.2`）：
/// 先 `peek` 校验内容（优先复用 `orphan_range_backup`，失配再回退 `ShiftStart(-want)`），
/// 确认 UTF-16 精确匹配后才 `take` 消费账本，防止选区微调造成孤儿永久残留。
fn try_absorb_baked_orphan(shared: &Shared, context: &ITfContext, ec: u32) -> Option<ITfRange> {
    let orphan = shared.baked_orphan_text()?;
    let expected: Vec<u16> = orphan.encode_utf16().collect();
    if expected.is_empty() || expected.len() > i32::MAX as usize {
        return None;
    }
    let matches_exact = |range: &ITfRange| -> bool {
        let mut buf = vec![0u16; expected.len()];
        let mut fetched = 0u32;
        unsafe { range.GetText(ec, 0, &mut buf, &mut fetched) }.is_ok()
            && fetched as usize == expected.len()
            && buf == expected
    };
    if let Some(backup) = shared.peek_orphan_range_backup()
        && matches_exact(&backup)
    {
        let _ = shared.take_baked_orphan_text();
        let _ = shared.take_orphan_range_backup();
        super::log::log("absorbed baked inline orphan prefix via backup range");
        return Some(backup);
    }
    let insert: ITfInsertAtSelection = context.cast().ok()?;
    let probe = unsafe { insert.InsertTextAtSelection(ec, TF_IAS_QUERYONLY, &[]) }.ok()?;
    let mut shifted = 0i32;
    let want = expected.len() as i32;
    unsafe { probe.ShiftStart(ec, -want, &mut shifted, std::ptr::null()) }.ok()?;
    if shifted == -want && matches_exact(&probe) {
        let _ = shared.take_baked_orphan_text();
        let _ = shared.take_orphan_range_backup();
        super::log::log("absorbed baked inline orphan prefix via ShiftStart");
        Some(probe)
    } else {
        None
    }
}

/// 有组句就把组句范围替换成 `text` 再结束组句，否则优先吸纳孤儿前缀替换或直接在选区插入。
fn commit_text(shared: &Shared, context: &ITfContext, ec: u32, text: &str) -> Result<()> {
    let utf16: Vec<u16> = text.encode_utf16().collect();
    match shared.composition() {
        Some(composition) => {
            let range = unsafe { composition.GetRange()? };
            unsafe { range.SetText(ec, 0, &utf16)? };
            move_selection_to_end(shared, context, ec, &range, utf16.len(), false)?;
            unsafe { composition.EndComposition(ec)? };
            shared.set_composition(None);
            shared.clear_flushed_inline();
            shared.set_last_selection_utf16(None);
            shared.clear_anchor_tracker();
        }
        None => {
            let range = if let Some(absorbed) = try_absorb_baked_orphan(shared, context, ec) {
                unsafe { absorbed.SetText(ec, 0, &utf16)? };
                absorbed
            } else {
                let insert: ITfInsertAtSelection = context.cast()?;
                // 标志不能用 NOQUERY：它不回传 range，windows-rs 会把 NULL 当失败。
                unsafe {
                    insert.InsertTextAtSelection(ec, INSERT_TEXT_AT_SELECTION_FLAGS(0), &utf16)?
                }
            };
            // 不移光标的话下一次插入又落在原处，字会从右往左堆。
            move_selection_to_end(shared, context, ec, &range, utf16.len(), false)?;
        }
    }
    Ok(())
}

/// WBU.3 / WCA.1: 同会话原子交接 `commit + 新首码 preedit`。
/// 必须同时移动局部 `ITfRange` 与调用 `ITfComposition::ShiftStart(ec, &range)` 真正收缩宿主组句，
/// 并读回组句文本验证 `actual == preedit`；任一步失败或宿主未真实收缩时返回 `Err` 触发双段安全回退，
/// 彻底消除下一拍 `commit_text` 覆盖吞掉前一段已提交文字的问题（如 `youhuajianyi` 吞掉「优化」）。
fn atomic_handoff_core(
    commit: &str,
    preedit: &str,
    mut set_text: impl FnMut(&[u16]) -> Result<()>,
    mut shift_range_start: impl FnMut(i32) -> Result<i32>,
    mut shift_composition_start: impl FnMut() -> Result<()>,
    mut read_composition_text: impl FnMut() -> Result<String>,
) -> Result<()> {
    let commit_utf16: Vec<u16> = commit.encode_utf16().collect();
    let preedit_utf16: Vec<u16> = preedit.encode_utf16().collect();
    let commit_len = i32::try_from(commit_utf16.len())
        .map_err(|_| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?;
    let mut combined = Vec::with_capacity(commit_utf16.len() + preedit_utf16.len());
    combined.extend_from_slice(&commit_utf16);
    combined.extend_from_slice(&preedit_utf16);
    set_text(&combined)?;
    let shifted = shift_range_start(commit_len)?;
    if shifted != commit_len {
        return Err(windows::core::Error::from(
            windows::Win32::Foundation::E_FAIL,
        ));
    }
    shift_composition_start()?;
    let actual = read_composition_text()?;
    if actual != preedit {
        super::log::log(&format!(
            "handoff=readback_mismatch expected_u16={} actual_u16={}",
            preedit.encode_utf16().count(),
            actual.encode_utf16().count()
        ));
        return Err(windows::core::Error::from(
            windows::Win32::Foundation::E_FAIL,
        ));
    }
    Ok(())
}

fn read_range_utf16_string(range: &ITfRange, ec: u32, expected_len: usize) -> Result<String> {
    let cap = expected_len.saturating_add(16).max(64);
    let mut buf = vec![0u16; cap];
    let mut fetched = 0u32;
    unsafe { range.GetText(ec, 0, &mut buf, &mut fetched)? };
    let count = (fetched as usize).min(buf.len());
    Ok(String::from_utf16_lossy(&buf[..count]))
}

fn try_atomic_commit_and_preedit(
    shared: &Shared,
    context: &ITfContext,
    ec: u32,
    commit: &str,
    preedit: &str,
) -> Result<()> {
    let composition = shared
        .composition()
        .ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?;
    let range = unsafe { composition.GetRange()? };
    let preedit_utf16_len = preedit.encode_utf16().count();
    let expected_readback = preedit_utf16_len.saturating_add(commit.encode_utf16().count());
    atomic_handoff_core(
        commit,
        preedit,
        |combined| unsafe { range.SetText(ec, 0, combined) },
        |commit_len| {
            let mut shifted = 0i32;
            unsafe { range.ShiftStart(ec, commit_len, &mut shifted, std::ptr::null())? };
            Ok(shifted)
        },
        || unsafe { composition.ShiftStart(ec, &range) },
        || {
            let verified = unsafe { composition.GetRange()? };
            read_range_utf16_string(&verified, ec, expected_readback)
        },
    )?;
    let shrunk = unsafe { composition.GetRange()? };
    super::display_attribute::mark(context, ec, &shrunk);
    shared.set_orphan_range_backup(unsafe { composition.GetRange() }.ok());
    move_selection_to_end(shared, context, ec, &shrunk, preedit_utf16_len, false)?;
    Ok(())
}

fn update_preedit(shared: &Rc<Shared>, context: &ITfContext, ec: u32, preedit: &str) -> Result<()> {
    let existed = shared.composition().is_some();
    let composition = match shared.composition() {
        Some(composition) => composition,
        None => start_composition(shared, context, ec)?,
    };
    let utf16: Vec<u16> = preedit.encode_utf16().collect();
    let range = unsafe { composition.GetRange()? };
    unsafe { range.SetText(ec, 0, &utf16)? };
    super::display_attribute::mark(context, ec, &range);
    move_selection_to_end(shared, context, ec, &range, utf16.len(), existed)
}

/// 在当前选区处起组句（优先吸纳被宿主固化的行内孤儿前缀）；组句 sink 交给框架持有。
fn start_composition(shared: &Rc<Shared>, context: &ITfContext, ec: u32) -> Result<ITfComposition> {
    let absorbed_orphan = try_absorb_baked_orphan(shared, context, ec);
    let reused_gen = absorbed_orphan.is_some();
    let range = match absorbed_orphan {
        Some(absorbed) => absorbed,
        None => {
            let insert: ITfInsertAtSelection = context.cast()?;
            unsafe { insert.InsertTextAtSelection(ec, TF_IAS_QUERYONLY, &[])? }
        }
    };
    // 首字符写入前先采样起点 X，避免 Chromium / Electron / Firefox 写入后返回 TS_E_NOLAYOUT 或漂移。
    let initial = measured_rect(context, ec, &range);
    shared.begin_anchor_tracker(initial, transitory(context));
    let context_composition: ITfContextComposition = context.cast()?;
    // P0-5: 吸纳孤儿属于同一逻辑组句续接，复用当前 comp_gen，避免二次终止时与服务端失配。
    let comp_gen = if reused_gen && shared.comp_gen() > 0 {
        shared.comp_gen()
    } else {
        shared.next_comp_gen()
    };
    let sink: ITfCompositionSink = CompositionSink::new(shared.clone(), comp_gen).into();
    let composition = unsafe { context_composition.StartComposition(ec, &range, &sink)? };
    // WBU.2: 留存范围克隆供宿主终止后非破坏性孤儿回收。
    shared.set_orphan_range_backup(unsafe { composition.GetRange() }.ok());
    shared.set_composition(Some(composition.clone()));
    Ok(composition)
}

/// 清空组句文本再结束，避免残留拼音；若物理组句已被宿主终止但冻结了孤儿前缀，一并回扩擦除（Esc/删空）。
fn end_composition(shared: &Shared, context: &ITfContext, ec: u32) -> Result<()> {
    if let Some(composition) = shared.take_composition() {
        let range = unsafe { composition.GetRange()? };
        unsafe { range.SetText(ec, 0, &[])? };
        unsafe { composition.EndComposition(ec)? };
    } else if let Some(absorbed) = try_absorb_baked_orphan(shared, context, ec) {
        unsafe { absorbed.SetText(ec, 0, &[])? };
        let _ = move_selection_to_end(shared, context, ec, &absorbed, 0, false);
    }
    shared.clear_flushed_inline();
    shared.set_last_selection_utf16(None);
    shared.clear_anchor_tracker();
    Ok(())
}

/// 仅在选区 UTF-16 偏移真实变化时调用 `SetSelection`（`WBK.6` / `M-07`：减少每键无谓触发 `OnCompositionTerminated`）。
fn move_selection_to_end(
    shared: &Shared,
    context: &ITfContext,
    ec: u32,
    range: &ITfRange,
    end_offset: usize,
    can_skip_if_unchanged: bool,
) -> Result<()> {
    if can_skip_if_unchanged && shared.last_selection_utf16() == Some(end_offset) {
        return Ok(());
    }
    let end = unsafe { range.Clone()? };
    unsafe { end.Collapse(ec, TF_ANCHOR_END)? };
    let selection = TF_SELECTION {
        range: ManuallyDrop::new(Some(end)),
        style: TF_SELECTIONSTYLE {
            ase: TF_AE_END,
            fInterimChar: false.into(),
        },
    };
    // SetSelection 不接管 range 的所有权，之后手动释放。
    let result = unsafe { context.SetSelection(ec, std::slice::from_ref(&selection)) };
    drop(ManuallyDrop::into_inner(selection.range));
    if result.is_ok() {
        shared.set_last_selection_utf16(Some(end_offset));
    }
    result
}

/// 由 `OnPreservedKey(GUID_PAIR_BACKSPACE)` 吃下退格后的异步删除入口：
/// - 原生 TSF 宿主（如系统自带的记事本）：核对空选区且前后正是 `(opener, closer)` 时直接在编辑会话里原子双删，
///   核对不上（或选区非空、或 TSF 读不到）则回发原生 `VK_BACK` 交给宿主处理（保留 emoji / `\r\n` / 选区原生语义）；
/// - `caret_by_keys` 宿主（Chromium 系应用与系统代管的老输入框）：核对光标后正是 `closer`（或无后文且在 2s 短窗口内）
///   就原子连发 `VK_BACK + VK_DELETE`，否则只回灌一次 `VK_BACK`。
pub(crate) fn apply_pair_backspace(
    shared: &Shared,
    context: &ITfContext,
    ec: u32,
    (opener, closer): (char, char),
) -> Result<()> {
    if !caret_by_keys(context) {
        shared.clear_pair_insert();
        match caret::try_delete_pair(context, ec, opener, closer) {
            Ok(true) => return Ok(()),
            Ok(false) => {}
            Err(error) => super::log::log(&format!(
                "try_delete_pair failed, falling back to native backspace: {error}"
            )),
        }
        shared.note_injected_backspace();
        shared.ignore_shift_events(press_backspace());
        return Ok(());
    }
    let within_blind_window = shared.take_recent_pair_insert_within(BLIND_BACKSPACE_TTL);
    let next = if transitory(context) {
        control::next_char_probe()
    } else {
        caret::next_char_probe(context, ec)
    };
    let delete_both = should_delete_pair_closer(false, next, closer, within_blind_window);
    shared.note_injected_backspace();
    if delete_both {
        shared.ignore_shift_events(press_backspace_and_delete());
    } else {
        shared.ignore_shift_events(press_backspace());
    }
    Ok(())
}

/// 空对退格双删：核对光标后正是 `closer`（或宿主读不到后文且仍在 2s 短窗口内）时删掉右半边。
/// 原生 TSF 且能读到字符时直接经编辑会话删 1 字；Chromium 系 / 老控件 / 读不到后文时补发 `VK_DELETE`。
fn delete_pair_closer(shared: &Shared, context: &ITfContext, ec: u32, closer: char) -> Result<()> {
    let within_blind_window = shared.take_recent_pair_insert_within(BLIND_BACKSPACE_TTL);
    let next = if transitory(context) {
        control::next_char_probe()
    } else {
        caret::next_char_probe(context, ec)
    };
    if !should_delete_pair_closer(false, next, closer, within_blind_window) {
        return Ok(());
    }
    if !caret_by_keys(context) && matches!(next, NextChar::Char(_)) {
        caret::delete_next(context, ec)
    } else {
        shared.ignore_shift_events(press_delete());
        Ok(())
    }
}

/// 空对退格双删判定：刚发左移仍在防竞态窗口直接删；读到字符则严格核对 `closer`；
/// 确认在文档末尾不删；宿主不提供文本读取时仅在短窗口内删。
fn should_delete_pair_closer(
    recent_left: bool,
    next: NextChar,
    closer: char,
    within_blind_window: bool,
) -> bool {
    if recent_left {
        return true;
    }
    match next {
        NextChar::Char(c) => c == closer,
        NextChar::AtEnd => false,
        NextChar::Unavailable => within_blind_window,
    }
}

#[cfg(test)]
mod tests {
    use super::{NextChar, should_delete_pair_closer};

    #[test]
    fn deletes_pair_closer_only_when_in_flight_matched_or_short_blind_window() {
        assert!(should_delete_pair_closer(
            true,
            NextChar::AtEnd,
            '）',
            false
        ));
        assert!(should_delete_pair_closer(
            false,
            NextChar::Char('）'),
            '）',
            false
        ));
        assert!(!should_delete_pair_closer(
            false,
            NextChar::Char('字'),
            '）',
            true
        ));
        assert!(!should_delete_pair_closer(
            false,
            NextChar::AtEnd,
            '）',
            true
        ));
        assert!(should_delete_pair_closer(
            false,
            NextChar::Unavailable,
            '）',
            true
        ));
        assert!(!should_delete_pair_closer(
            false,
            NextChar::Unavailable,
            '）',
            false
        ));
    }
}
