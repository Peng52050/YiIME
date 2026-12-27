//! `YiIPC v2/v3` reconciliation & single-send key dispatch helpers for TSF (`WBP.3` / `WBP.7`).
//!
//! 严禁在管道读超时后对有副作用的 `Key` 盲目重发（`P0-1`：`70/70` 重复字母、`18/18` 丢空格提交）。

use crate::client::pipe::PipeStream;
use crate::client::{EngineClient, KeyReply};
use crate::com::composition::{Shared, ledger};
use crate::com::log::log;
use crate::error::ClientError;
use yiime_ipc::protocol::KeyEvent;

/// 单次键入等待预算：避免 80ms 过早超时断管，同时绝不进行非幂等二次发送。
const KEY_WAIT_TIMEOUT_MS: u32 = 240;

pub(super) fn reconcile_and_send_key(
    shared: &Shared,
    client: &mut EngineClient<PipeStream>,
    event: KeyEvent,
) -> (Result<KeyReply, ClientError>, Option<String>) {
    let mut stale_unflushed: Option<String> = None;
    let is_continue = event.character.is_some_and(|c| c.is_ascii_alphabetic())
        && !event.modifiers.has_command_key();
    let res = client.set_privacy(shared.privacy()).and_then(|_| {
        if shared.take_server_stale() {
            let baked = shared.baked_orphan_text();
            let flushed = baked.unwrap_or_else(|| shared.flushed_inline());
            let flushed_utf16 = flushed.encode_utf16().count() as u32;
            let _ = client
                .reconcile_terminated_v2(
                    shared.session_key(),
                    shared.comp_gen(),
                    shared.current_edit_seq(),
                    flushed_utf16,
                    0,
                )
                .map(|(commit_id, accepted, _)| {
                    if accepted && commit_id != 0 {
                        let _ = shared.mark_commit_id_seen(commit_id);
                    }
                });
            if !ledger::should_keep_server_buffer(&flushed, is_continue) {
                let server_left = client.commit()?;
                stale_unflushed = server_left
                    .as_deref()
                    .and_then(|left| ledger::unflushed_suffix(left, &flushed));
                let _ = shared.take_baked_orphan_text();
                shared.clear_flushed_inline();
            }
        }
        let prev = client.stream().set_io_timeout_ms(KEY_WAIT_TIMEOUT_MS);
        let reply = client.key(event);
        if matches!(reply, Err(ClientError::Codec(yiime_ipc::protocol::CodecError::Io(ref e))) if e.kind() == std::io::ErrorKind::TimedOut) {
            log("key pipe io timed out (240ms); refusing non-idempotent resend");
        }
        client.stream().set_io_timeout_ms(prev);
        reply
    });
    (res, stale_unflushed)
}
