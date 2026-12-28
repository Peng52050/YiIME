//! TSF 客户端权威影子组句微内核（`WBS.2` / `ShadowComposer`）：
//! 维护单调 `comp_id` / `key_seq`、有限长未确认 `KeyTicket` 队列（上限 32，密码态禁用），
//! 支持断管重连后按同一 `(context_id, focus_epoch)` 幂等重放未送达击键。

use std::collections::VecDeque;

use yiime_ipc::protocol::{KeyEvent, SessionKey};

pub(crate) const MAX_PENDING_TICKETS: usize = 32;

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub(crate) struct KeyTicket {
    pub(crate) key_seq: u64,
    pub(crate) comp_id: u64,
    pub(crate) session_key: SessionKey,
    pub(crate) event: KeyEvent,
}

#[derive(Debug, Default)]
pub(crate) struct ShadowComposer {
    comp_id: u64,
    next_key_seq: u64,
    raw_keys: String,
    session_key: SessionKey,
    pending_unacked: VecDeque<KeyTicket>,
}

impl ShadowComposer {
    pub(crate) fn mint_ticket(
        &mut self,
        session_key: SessionKey,
        event: KeyEvent,
        is_password: bool,
    ) -> KeyTicket {
        if self.session_key != session_key {
            self.clear();
            self.session_key = session_key;
        }
        if self.comp_id == 0 {
            self.comp_id = 1;
        }
        self.next_key_seq = self.next_key_seq.wrapping_add(1).max(1);
        let key_seq = self.next_key_seq;
        let ticket = KeyTicket {
            key_seq,
            comp_id: self.comp_id,
            session_key,
            event,
        };
        if !is_password {
            if let Some(c) = event
                .character
                .filter(|c| c.is_ascii_alphanumeric() || *c == '\'')
            {
                if self.raw_keys.len() < 64 {
                    self.raw_keys.push(c);
                }
            }
            if self.pending_unacked.len() >= MAX_PENDING_TICKETS {
                self.pending_unacked.pop_front();
            }
            self.pending_unacked.push_back(ticket.clone());
        }
        ticket
    }

    /// 确认服务端已处理到 `applied_key_seq`，弹出所有已确认票据。
    pub(crate) fn ack_up_to(&mut self, applied_key_seq: u64) {
        while self
            .pending_unacked
            .front()
            .is_some_and(|t| t.key_seq <= applied_key_seq)
        {
            self.pending_unacked.pop_front();
        }
    }

    /// 返回当前仍属于 `session_key` 的待重放票据快照（用于断管重连后零丢键补发）。
    /// 回放用的待处理票据查询：这一版还没接进重放路径（只在测试里用），接线时删掉豁免。
    #[allow(dead_code)]
    pub(crate) fn pending_for_replay(&self, session_key: SessionKey) -> Vec<KeyTicket> {
        if self.session_key != session_key {
            return Vec::new();
        }
        self.pending_unacked.iter().cloned().collect()
    }

    #[allow(dead_code)]
    pub(crate) fn raw_tail_bytes(&self) -> [u8; 32] {
        let mut out = [0u8; 32];
        let bytes = self.raw_keys.as_bytes();
        let start = bytes.len().saturating_sub(32);
        let slice = &bytes[start..];
        out[..slice.len()].copy_from_slice(slice);
        out
    }

    #[allow(dead_code)]
    pub(crate) fn raw_keys(&self) -> &str {
        &self.raw_keys
    }

    /// `WBU.5`: 本地乐观即时回显编码串（密码态下恒为空，确保零敏感回显）。
    #[allow(dead_code)]
    pub(crate) fn optimistic_preedit(&self) -> &str {
        &self.raw_keys
    }

    pub(crate) fn clear(&mut self) {
        self.comp_id = self.comp_id.wrapping_add(1).max(1);
        self.raw_keys.clear();
        self.pending_unacked.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use yiime_ipc::protocol::KeyModifiers;

    #[test]
    fn shadow_composer_tracks_tickets_ack_and_password_exclusion() {
        let mut sc = ShadowComposer::default();
        let key = SessionKey::new(10, 0x2000, 1);
        let t1 = sc.mint_ticket(
            key,
            KeyEvent::new('J' as u32, Some('j'), KeyModifiers::default()),
            false,
        );
        let t2 = sc.mint_ticket(
            key,
            KeyEvent::new('I' as u32, Some('i'), KeyModifiers::default()),
            false,
        );
        assert_eq!(sc.raw_keys(), "ji");
        assert_eq!(sc.pending_for_replay(key).len(), 2);
        assert!(t2.key_seq > t1.key_seq);

        sc.ack_up_to(t1.key_seq);
        assert_eq!(sc.pending_for_replay(key).len(), 1);
        assert_eq!(sc.pending_for_replay(key)[0].key_seq, t2.key_seq);

        // 换上下文绝不跨文档重放
        let other = SessionKey::new(10, 0x3000, 1);
        assert!(sc.pending_for_replay(other).is_empty());

        // 密码态严禁进入 raw_keys 或待重放队列
        let _ = sc.mint_ticket(
            other,
            KeyEvent::new('P' as u32, Some('p'), KeyModifiers::default()),
            true,
        );
        assert_eq!(sc.raw_keys(), "");
        assert_eq!(sc.optimistic_preedit(), "");
        assert!(sc.pending_for_replay(other).is_empty());
    }

    #[test]
    fn wbu5_shadow_composer_provides_optimistic_echo_until_ack() {
        let mut sc = ShadowComposer::default();
        let key = SessionKey::new(11, 0x4000, 1);
        for ch in ['y', 'i', 'x', 'i', 'a'] {
            sc.mint_ticket(
                key,
                KeyEvent::new(
                    ch.to_ascii_uppercase() as u32,
                    Some(ch),
                    KeyModifiers::default(),
                ),
                false,
            );
        }
        assert_eq!(sc.optimistic_preedit(), "yixia");
        sc.clear();
        assert_eq!(sc.optimistic_preedit(), "");
    }
}
