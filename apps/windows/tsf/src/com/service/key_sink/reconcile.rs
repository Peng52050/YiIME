//! `YiIPC v2` reconciliation & fast-retry key dispatch helpers for TSF (`WBK.2` / `WBK.3`).

use crate::client::pipe::{FAST_RETRY_TIMEOUT_MS, PipeStream};
use crate::client::{EngineClient, KeyReply};
use crate::com::composition::{Shared, ledger};
use crate::com::log::log;
use crate::error::ClientError;
use yiime_ipc::protocol::{CodecError, KeyEvent};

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
            let flushed = shared.flushed_inline();
            let _ = client
                .reconcile_terminated_v2(
                    shared.session_key(),
                    shared.comp_gen(),
                    shared.current_edit_seq(),
                    shared.flushed_inline_utf16_len(),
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
                shared.clear_flushed_inline();
            }
        }
        let prev = client.stream().set_io_timeout_ms(FAST_RETRY_TIMEOUT_MS);
        let reply = match client.key(event) {
            Err(ClientError::Codec(CodecError::Io(ref e)))
                if e.kind() == std::io::ErrorKind::TimedOut =>
            {
                log("key pipe io timed out (80ms), retrying once");
                client.key(event)
            }
            other => other,
        };
        client.stream().set_io_timeout_ms(prev);
        reply
    });
    (res, stale_unflushed)
}
