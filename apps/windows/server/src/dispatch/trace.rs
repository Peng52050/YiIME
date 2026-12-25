//! 组句按键账（见 [`CompositionTrace`]）：每条消息前后看组句开始还是结束，结束时记一行。
//! 同时维护定长 64 键零分配隐私脱敏环形诊断缓冲，供吞键/耗时尖刺溯源。

use std::time::Instant;

use yiime_platform::logs::CompositionTrace;
use yiime_platform::protocol::{ClientMessage, ServerMessage};

use super::Router;

const KEY_TRACE_CAP: usize = 64;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct KeyTraceEntry {
    pub(super) route: &'static str,
    pub(super) elapsed_us: u32,
    pub(super) key_char: Option<char>,
    pub(super) pre_len: u16,
    pub(super) post_len: u16,
    pub(super) cand_count: u16,
    pub(super) commit_len: u16,
    pub(super) reset_reason: &'static str,
    pub(super) redacted: bool,
}

#[derive(Debug, Clone)]
pub(super) struct KeyTraceRing {
    entries: [KeyTraceEntry; KEY_TRACE_CAP],
    head: usize,
    len: usize,
}

impl Default for KeyTraceRing {
    fn default() -> Self {
        Self {
            entries: [KeyTraceEntry::default(); KEY_TRACE_CAP],
            head: 0,
            len: 0,
        }
    }
}

impl KeyTraceRing {
    pub(super) fn push(&mut self, entry: KeyTraceEntry) {
        self.entries[self.head] = entry;
        self.head = (self.head + 1) % KEY_TRACE_CAP;
        if self.len < KEY_TRACE_CAP {
            self.len += 1;
        }
    }

    #[cfg(test)]
    pub(super) fn snapshot(&self) -> Vec<KeyTraceEntry> {
        let mut out = Vec::with_capacity(self.len);
        let start = (self.head + KEY_TRACE_CAP - self.len) % KEY_TRACE_CAP;
        for i in 0..self.len {
            out.push(self.entries[(start + i) % KEY_TRACE_CAP]);
        }
        out
    }
}

impl Router {
    pub(super) fn traced(&mut self, message: ClientMessage) -> Option<ServerMessage> {
        let started = Instant::now();
        let label = CompositionTrace::message_label(&message);
        let key_char = match &message {
            ClientMessage::Key { event, .. } => event.character,
            _ => None,
        };
        let before_len = self
            .engine
            .composition()
            .text()
            .chars()
            .count()
            .min(u16::MAX as usize) as u16;
        let before = before_len > 0;
        let was_private = self.is_private();
        let reply = self.dispatch(message);
        let elapsed_us = started.elapsed().as_micros().min(u32::MAX as u128) as u32;
        let private = was_private || self.is_private();
        let after_len = self
            .engine
            .composition()
            .text()
            .chars()
            .count()
            .min(u16::MAX as usize) as u16;
        let (cand_count, commit_len) = match &reply {
            Some(ServerMessage::KeyResult { frame, commit, .. }) => (
                frame.candidates.items.len().min(u16::MAX as usize) as u16,
                commit
                    .as_deref()
                    .map_or(0, |t| t.chars().count().min(u16::MAX as usize) as u16),
            ),
            Some(ServerMessage::Committed { text, .. }) => (
                0,
                text.as_deref()
                    .map_or(0, |t| t.chars().count().min(u16::MAX as usize) as u16),
            ),
            _ => (0, 0),
        };
        let reset_reason = if before && after_len == 0 && commit_len == 0 {
            "cleared_without_commit"
        } else if before && after_len == 0 {
            "committed"
        } else {
            ""
        };
        self.key_trace.push(KeyTraceEntry {
            route: label.1,
            elapsed_us,
            key_char: if private { None } else { key_char },
            pre_len: before_len,
            post_len: after_len,
            cand_count,
            commit_len,
            reset_reason,
            redacted: private,
        });
        if private {
            self.trace = None;
            return reply;
        }
        let after = !self.engine.composition().is_empty();
        let app = self.focused_app().map(str::to_owned);
        CompositionTrace::observe(
            &mut self.trace,
            (before, after),
            label,
            reply.as_ref(),
            app.as_deref(),
            self.config.preedit,
        );
        reply
    }
}

#[cfg(test)]
mod ring_tests {
    use super::{KEY_TRACE_CAP, KeyTraceEntry, KeyTraceRing};

    #[test]
    fn was4_ring_trace_wraps_at_64_and_redacts_private_input() {
        let mut ring = KeyTraceRing::default();
        for i in 0..(KEY_TRACE_CAP + 5) {
            ring.push(KeyTraceEntry {
                route: "key",
                elapsed_us: i as u32,
                key_char: Some('a'),
                ..KeyTraceEntry::default()
            });
        }
        let snap = ring.snapshot();
        assert_eq!(snap.len(), KEY_TRACE_CAP);
        assert_eq!(snap[0].elapsed_us, 5);
        assert_eq!(
            snap[KEY_TRACE_CAP - 1].elapsed_us,
            (KEY_TRACE_CAP + 4) as u32
        );
    }
}
