//! `YiIPC v2/v3` reconciliation & single-send key dispatch helpers for TSF (`WBP.3` / `WBP.7`).
//!
//! 严禁在管道读超时后对有副作用的 `Key` 盲目重发（`P0-1`：`70/70` 重复字母、`18/18` 丢空格提交）。

use std::time::Instant;

use crate::client::pipe::PipeStream;
use crate::client::{EngineClient, KeyReply};
use crate::com::composition::{Shared, ledger};
use crate::com::log::log;
use crate::error::ClientError;
use yiime_ipc::VisibleStateExtV2;
use yiime_ipc::protocol::KeyEvent;

/// 单次键入等待预算：避免 80ms 过早超时断管，同时绝不进行非幂等二次发送。
const KEY_WAIT_TIMEOUT_MS: u32 = 240;

/// WBX.6: 断连或超时逃生舱熔断阈值（ms）：超过 250ms 强制直通，绝不制造死键盘。
pub(super) const DISCONNECT_ESCAPE_MS: u64 = 250;

/// WBX.6: 判定是否已达到 250ms 断连直通熔断阈值。
pub(super) fn disconnect_circuit_open(last_failure: Option<Instant>) -> bool {
    last_failure
        .is_some_and(|at| at.elapsed() >= std::time::Duration::from_millis(DISCONNECT_ESCAPE_MS))
}

/// 重连对账 `EditAck` / `CommitAck` 校验结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ReconcileAckAction {
    /// 服务端已接受对账且存在在途缓冲，保持缓冲续拼。
    KeepBuffer,
    /// 服务端已接受对账且无在途缓冲（或未接受/重连新实例），按常规收口清理本地序号。
    ResetAndFlush,
}

/// 校验重连后的 `ReconcileTerminatedV2` 回执是否与当前 `edit_seq` 兼容。
pub(super) fn evaluate_reconcile_ack(
    accepted: bool,
    server_buffered_chars: u32,
    is_continue: bool,
) -> ReconcileAckAction {
    if accepted && (server_buffered_chars > 0 || is_continue) {
        ReconcileAckAction::KeepBuffer
    } else {
        ReconcileAckAction::ResetAndFlush
    }
}

/// P0-1 / WBS.2: 非组句态断连退避期直接在 OnTestKeyDown 放行，避免吞 WM_CHAR。
pub(super) fn should_passthrough_disconnected(
    composing: bool,
    connected: bool,
    last_failure: Option<Instant>,
) -> bool {
    !composing
        && !connected
        && last_failure.is_some_and(|at| at.elapsed() < super::super::RECONNECT_INTERVAL)
}

/// WBT.4: 判定是否为 30 键组句续码字符（优先查 `VisibleStateExtV2.composing_code_bitmap`）。
pub(super) fn is_composing_code_key(event: &KeyEvent, ext: Option<VisibleStateExtV2>) -> bool {
    if event.modifiers.has_command_key() {
        return false;
    }
    let Some(c) = event.character else {
        return false;
    };
    match ext {
        Some(v2) => v2.composing_allows(c),
        None => c.is_ascii_alphabetic(),
    }
}

/// WBP.2 / WBS.2 / WBU.2 / WBX.6: 断连兜底严禁写裸英文字母或 30 键起手符号（读取 `eat_bitmap`），
/// 但若断连/超时已满 250ms（`DISCONNECT_ESCAPE_MS`），必须触发熔断逃生舱返回 `false` 直通，绝不死键盘！
pub(super) fn fallback_eat(
    shared: &Shared,
    english_mode: bool,
    event: &KeyEvent,
    snap: Option<yiime_ipc::VisibleStateSnapshot>,
    last_failure: Option<Instant>,
) -> bool {
    if disconnect_circuit_open(last_failure) {
        log("server disconnected >= 250ms: circuit breaker open, passing key through");
        return false;
    }
    if shared.composing() || !shared.preedit().is_empty() {
        log("server unavailable while composing: holding buffer (degraded hold, no raw dump)");
        return true;
    }
    if !english_mode
        && !event.modifiers.has_command_key()
        && event.character.is_some_and(|c| {
            c.is_ascii_alphabetic()
                || snap.is_some_and(|s| !s.has_flag(yiime_ipc::FLAG_ENGLISH) && s.eats_ascii(c))
        })
    {
        log("server unavailable on chinese/30-key first key: refusing raw dump");
        return true;
    }
    false
}

/// P0-5 / WBS.3: 判定是否为组句交互键（字母/数字/空格/标点/退格/Esc/回车/Tab/方向/翻页）。
pub(super) fn is_composing_interaction_key(event: &KeyEvent) -> bool {
    if event.modifiers.has_command_key() {
        return false;
    }
    if event.character.is_some_and(|c| !c.is_control()) {
        return true;
    }
    matches!(
        event.virtual_key,
        0x08 | 0x09 | 0x0D | 0x1B | 0x20 | 0x21..=0x28
    )
}

pub(super) fn reconcile_and_send_key(
    shared: &Shared,
    client: &mut EngineClient<PipeStream>,
    event: KeyEvent,
    ext: Option<VisibleStateExtV2>,
) -> (Result<KeyReply, ClientError>, Option<String>) {
    thread_local! {
        static SHADOW: std::cell::RefCell<crate::com::composition::shadow::ShadowComposer> =
            std::cell::RefCell::new(crate::com::composition::shadow::ShadowComposer::default());
    }
    let ticket = SHADOW.with(|s| {
        s.borrow_mut()
            .mint_ticket(shared.session_key(), event, shared.is_private())
    });
    let mut stale_unflushed: Option<String> = None;
    let is_continue = is_composing_code_key(&event, ext);
    let is_interact = is_composing_interaction_key(&event);
    let res = client.set_privacy(shared.privacy()).and_then(|_| {
        if shared.is_server_stale() {
            let baked = shared.baked_orphan_text();
            let flushed = baked.clone().unwrap_or_else(|| shared.flushed_inline());
            let flushed_utf16 = flushed.encode_utf16().count() as u32;
            let mut ack_keep_buffer = false;
            let reconcile_ok = client
                .reconcile_terminated_v2(
                    shared.session_key(),
                    shared.comp_gen(),
                    shared.current_edit_seq(),
                    flushed_utf16,
                    0,
                )
                .map(|(commit_id, accepted, server_buffered_chars)| {
                    if accepted && commit_id != 0 {
                        let _ = shared.mark_commit_id_seen(commit_id);
                    }
                    ack_keep_buffer = matches!(
                        evaluate_reconcile_ack(accepted, server_buffered_chars, is_continue),
                        ReconcileAckAction::KeepBuffer
                    );
                    if !accepted {
                        shared.reset_preedit_seq();
                    }
                })
                .is_ok();
            // P0-5: 存在 baked_orphan 且用户按了空格/数字/退格/Esc 等组句交互键时，
            // 严禁先调 client.commit() 清空服务端缓冲并丢弃 baked_orphan，确保空格原地替换为中文！
            let keep_buffer = ledger::should_keep_server_buffer(&flushed, is_continue)
                || ack_keep_buffer
                || (baked.is_some() && is_interact);
            if !keep_buffer {
                let server_left = client.commit()?;
                stale_unflushed = server_left
                    .as_deref()
                    .and_then(|left| ledger::unflushed_suffix(left, &flushed));
                let _ = shared.take_baked_orphan_text();
                shared.clear_flushed_inline();
                shared.clear_server_stale();
            } else if reconcile_ok {
                shared.clear_server_stale();
            }
        }
        let prev = client.stream().set_io_timeout_ms(KEY_WAIT_TIMEOUT_MS);
        let reply = client.key(event);
        if reply.is_ok() {
            SHADOW.with(|s| s.borrow_mut().ack_up_to(ticket.key_seq));
        }
        if matches!(reply, Err(ClientError::Codec(yiime_ipc::protocol::CodecError::Io(ref e))) if e.kind() == std::io::ErrorKind::TimedOut) {
            log("key pipe io timed out (240ms); refusing non-idempotent resend");
        }
        client.stream().set_io_timeout_ms(prev);
        reply
    });
    (res, stale_unflushed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use yiime_ipc::protocol::KeyModifiers;

    #[test]
    fn wbt4_reconcile_recognizes_30_key_composing_bitmap() {
        let mut lo = 0u64;
        for &b in b";,./" {
            lo |= 1u64 << (b as u32);
        }
        let mut hi = 0u64;
        for b in b'a'..=b'z' {
            hi |= 1u64 << ((b as u32) - 64);
        }
        let ext = VisibleStateExtV2 {
            composing_bitmap_lo: lo,
            composing_bitmap_hi: hi,
            active_family: 3,
            punct_policy: 0,
        };
        let key = |c: char| KeyEvent {
            virtual_key: 0,
            character: Some(c),
            modifiers: KeyModifiers::default(),
            repeat: false,
        };
        assert!(is_composing_code_key(&key(';'), Some(ext)));
        assert!(is_composing_code_key(&key('/'), Some(ext)));
        assert!(is_composing_code_key(&key('a'), Some(ext)));
        assert!(!is_composing_code_key(&key('?'), Some(ext)));
        assert!(!is_composing_code_key(&key(';'), None));
        assert!(is_composing_code_key(&key('a'), None));
    }

    #[test]
    fn wbx6_disconnect_circuit_breaker_opens_after_250ms() {
        let now = Instant::now();
        let expired = now - std::time::Duration::from_millis(DISCONNECT_ESCAPE_MS + 10);
        assert!(!disconnect_circuit_open(None));
        assert!(!disconnect_circuit_open(Some(now)));
        assert!(disconnect_circuit_open(Some(expired)));

        let engine: crate::com::service::SharedClient =
            std::rc::Rc::new(std::cell::RefCell::new(None));
        let shared = Shared::new(engine);
        let key = KeyEvent {
            virtual_key: 0x41,
            character: Some('a'),
            modifiers: KeyModifiers::default(),
            repeat: false,
        };
        // 刚断连（< 250ms）：拒绝吐裸字母
        assert!(fallback_eat(&shared, false, &key, None, Some(now)));
        // 断连超过 250ms：熔断器打开，放行直通，绝不死键盘
        assert!(!fallback_eat(&shared, false, &key, None, Some(expired)));
    }

    #[test]
    fn wbx6_reconcile_ack_handles_reconnect_cleanly() {
        assert_eq!(
            evaluate_reconcile_ack(true, 3, false),
            ReconcileAckAction::KeepBuffer
        );
        assert_eq!(
            evaluate_reconcile_ack(true, 0, true),
            ReconcileAckAction::KeepBuffer
        );
        assert_eq!(
            evaluate_reconcile_ack(true, 0, false),
            ReconcileAckAction::ResetAndFlush
        );
        // 服务端重启 / 拒收对账：复位并清理本地状态
        assert_eq!(
            evaluate_reconcile_ack(false, 4, true),
            ReconcileAckAction::ResetAndFlush
        );
    }
}
