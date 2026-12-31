//! 会话：DLL 每个应用线程一条，Server 记宿主应用；焦点在哪个会话，组句就属于谁。

mod commit_ledger;
mod info;

use yiime_core::InputPrivacy;
use yiime_platform::protocol::{SessionId, SessionKey};

pub(super) use self::info::SessionInfo;
use super::Router;

pub(in crate::dispatch) const MAX_PARKED_SESSIONS: usize = 8;

/// 断管后按文档归属隔离暂存的挂起组句快照（`WBD.1` / `WBK.1`）。
pub(in crate::dispatch) struct ParkedComposition {
    pub(in crate::dispatch) app: Option<String>,
    pub(in crate::dispatch) resume_token: u64,
    pub(in crate::dispatch) session_key: Option<SessionKey>,
    pub(in crate::dispatch) privacy: InputPrivacy,
    pub(in crate::dispatch) scheme_id: String,
    pub(in crate::dispatch) raw_keys: String,
    pub(in crate::dispatch) is_vietnamese: bool,
    pub(in crate::dispatch) clicked: Option<String>,
    pub(in crate::dispatch) clicked_caret: Option<yiime_platform::protocol::CaretEdit>,
    pub(in crate::dispatch) deadline: std::time::Instant,
}

impl Router {
    /// `YiIPC v2`: 绑定完整 `SessionKey { client_pid, context_id, focus_epoch }` 并按严格三元组匹配续接。
    pub(in crate::dispatch) fn apply_session_key(
        &mut self,
        session: SessionId,
        key: SessionKey,
        token: u64,
    ) {
        if let Some(info) = self.sessions.get_mut(&session) {
            info.session_key = key.is_valid().then_some(key);
        }
        self.apply_resume_token_inner(session, token, key.is_valid().then_some(key));
    }

    pub(in crate::dispatch) fn apply_resume_token(&mut self, session: SessionId, token: u64) {
        // WBK.1 / M-03: 禁止仅凭裸 token 跨上下文复活已绑定 SessionKey 的挂起组句。
        let key = self.sessions.get(&session).and_then(|i| i.session_key);
        self.apply_resume_token_inner(session, token, key);
    }

    fn apply_resume_token_inner(
        &mut self,
        session: SessionId,
        token: u64,
        key: Option<SessionKey>,
    ) {
        let now = std::time::Instant::now();
        self.expire_parked_focus(now);
        let Some((app, privacy)) = self.sessions.get_mut(&session).map(|info| {
            info.resume_token = token;
            (info.app.clone(), info.privacy)
        }) else {
            return;
        };
        if token == 0 {
            return;
        }
        let current_scheme = self.active_primary_scheme().canonical_key();
        let Some(idx) = self.parked_sessions.iter().position(|entry| {
            let key_ok = match (entry.session_key, key) {
                (Some(expected), Some(actual)) => expected.matches_same_context(actual),
                (Some(_), None) => false,
                (None, _) => true,
            };
            key_ok
                && now < entry.deadline
                && entry.resume_token == token
                && entry.scheme_id == current_scheme
                && entry.app.is_some()
                && entry
                    .app
                    .as_deref()
                    .zip(app.as_deref())
                    .is_some_and(|(a, b)| a.eq_ignore_ascii_case(b))
                // WBP.7: 新建连接 OpenSession 初始隐私态为 Password；验明同一 resume_token + session_key + app 后，
                // 允许无缝续接正在输入的 Standard / Incognito 内存组句（隐私分级仍严格约束落盘学习与云请求）。
                && (privacy == entry.privacy
                    || matches!(
                        entry.privacy,
                        InputPrivacy::Standard | InputPrivacy::Incognito
                    ))
        }) else {
            return;
        };
        let entry = self.parked_sessions.remove(idx);
        if self.focused != Some(session) {
            self.reset_composition();
            self.focused = Some(session);
        }
        if let Some(info) = self.sessions.get_mut(&session) {
            info.privacy = entry.privacy;
        }
        self.engine.set_privacy(entry.privacy);
        if entry.is_vietnamese {
            for c in entry.raw_keys.chars() {
                let _ = self.vietnamese.push(c);
            }
        } else {
            for c in entry.raw_keys.chars() {
                self.engine.push(c);
            }
        }
        if let Some(text) = entry.clicked {
            self.clicked = Some((session, text));
        }
        if let Some(caret) = entry.clicked_caret {
            self.clicked_caret = Some((session, caret));
        }
        self.recompose();
        self.comp_gen = self.comp_gen.wrapping_add(1).max(1);
        tracing::debug!(?session, token, "验明文档恢复令牌，无缝续接挂起组句");
    }
    pub fn session_count(&self) -> usize {
        self.sessions.len()
    }

    /// 聚焦会话所在应用的 exe 名；DLL 没报时为 `None`。
    pub(super) fn focused_app(&self) -> Option<&str> {
        self.focused
            .and_then(|session| self.sessions.get(&session))
            .and_then(|info| info.app.as_deref())
    }

    pub(super) fn ensure_focus(&mut self, session: SessionId) {
        if self.focused != Some(session) {
            self.reset_composition();
            self.focused = Some(session);
            let app = self.focused_app().map(str::to_owned);
            self.engine.set_application(app);
            let privacy = self.focused_privacy();
            self.engine.set_privacy(privacy);
        }
    }

    /// 当前聚焦的会话处于无痕或密码私密隔离态（Engine 不写后台日志/云端/自动记录）。
    pub fn is_private(&self) -> bool {
        self.engine.is_private()
    }

    fn focused_privacy(&self) -> InputPrivacy {
        self.focused
            .and_then(|session| self.sessions.get(&session))
            .map_or(InputPrivacy::Password, |info| info.privacy)
    }

    /// DLL / Hook 报来该会话的三级隐私级别：记下并在聚焦时同步给 Engine。
    pub(super) fn set_privacy_level(&mut self, session: SessionId, level: InputPrivacy) {
        if let Some(info) = self.sessions.get_mut(&session) {
            info.privacy = level;
        }
        if self.focused == Some(session) {
            if level.mutes_background() && !self.engine.is_private() {
                self.pending_selection = None;
                self.user_code_undo = None;
                self.word_notice = None;
                self.end_translation();
                let _ = self.take_clicked(session);
                let _ = self.take_clicked_caret(session);
            }
            self.engine.set_privacy(level);
        }
    }

    /// 旧协议兼容：`true -> Password`，`false -> Standard`。
    pub(super) fn set_privacy(&mut self, session: SessionId, private: bool) {
        let level = if private {
            InputPrivacy::Password
        } else {
            InputPrivacy::Standard
        };
        self.set_privacy_level(session, level);
    }

    /// 焦点离开：把缓冲区原样交出并清组句。组句不属于 `session` 时立即返回 `None`，
    /// 严禁清空其他活跃会话（`P0-3` / `WBS.1`）。
    pub(super) fn commit_raw_for(&mut self, session: SessionId) -> Option<String> {
        if self.focused != Some(session) {
            return None;
        }
        let text = if !self.vietnamese.is_empty() {
            Some(self.vietnamese.commit())
        } else if !self.engine.composition().is_empty() {
            Some(self.engine.take_raw())
        } else {
            None
        };
        self.reset_composition();
        text
    }

    /// 清掉组句、展示状态、在飞的云联想与翻译评审，收起候选窗口。
    pub(super) fn reset_composition(&mut self) {
        self.engine.break_chain();
        self.engine.clear();
        self.vietnamese.clear();
        self.cancel_prediction();
        self.stop_rescoring();
        self.composed = None;
        self.grid = None;
        self.translation = None;
        self.pending_selection = None;
        self.sentence = None;
        self.notice = None;
        self.word_notice = None;
        self.user_code_undo = None;
        self.highlight = 0;
        self.navigated = false;
        self.panel = None;
        self.hide_candidate_window();
    }
}

#[cfg(test)]
mod wbs7_chaos_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dispatch::RouterConfig;
    use yiime_core::Engine;
    use yiime_dictionary::Dictionary;
    use yiime_platform::protocol::{ClientMessage, PROTOCOL_VERSION};

    #[test]
    fn unclassified_session_is_private_and_commits_never_enter_repeat_history() {
        let engine = Engine::new(Dictionary::parse("你\tni\t100\n").unwrap());
        let mut router = Router::new(engine, RouterConfig::default());
        let session = SessionId(901);
        router.handle(ClientMessage::OpenSession {
            session,
            app: None,
            protocol: PROTOCOL_VERSION,
        });
        router.ensure_focus(session);
        assert!(router.is_private());
        assert_eq!(
            router.finalize_commit("测试".into()).as_deref(),
            Some("测试")
        );
        assert!(router.last_committed.is_none());
        assert!(router.finalize_commit("{repeat}".into()).is_none());

        router.handle(ClientMessage::Privacy {
            session,
            private: false,
        });
        assert!(!router.is_private());
        assert_eq!(
            router.finalize_commit("公开".into()).as_deref(),
            Some("公开")
        );
        assert_eq!(router.last_committed.as_deref(), Some("公开"));
        router.handle(ClientMessage::Privacy {
            session,
            private: true,
        });
        assert!(router.finalize_commit("{repeat}".into()).is_none());
        router.finalize_commit("私密".into());
        assert_eq!(router.last_committed.as_deref(), Some("公开"));
    }

    #[test]
    fn wbc2_parked_session_resumes_composition_within_500ms_grace() {
        let engine = Engine::new(Dictionary::parse("你\tni\t100\n").unwrap());
        let mut router = Router::new(engine, RouterConfig::default());
        let s1 = SessionId(101);
        let s2 = SessionId(102);
        let other = SessionId(303);
        let same_exe_other_tab = SessionId(404);
        router.handle(ClientMessage::OpenSession {
            session: s1,
            app: Some("notepad.exe".into()),
            protocol: PROTOCOL_VERSION,
        });
        router.handle(ClientMessage::SetResumeToken {
            session: s1,
            token: 0xABCD_1234,
        });
        router.handle(ClientMessage::PrivacyLevel {
            session: s1,
            level: InputPrivacy::Standard,
        });
        router.ensure_focus(s1);
        router.engine.push('y');
        router.engine.push('i');
        router.park_session(s1);
        assert!(router.engine.composition().is_empty());

        // 其他应用抢先 OpenSession，不得破坏已挂起快照
        router.handle(ClientMessage::OpenSession {
            session: other,
            app: Some("other.exe".into()),
            protocol: PROTOCOL_VERSION,
        });
        assert_eq!(router.parked_sessions.len(), 1);

        // 同 exe 但不同文档（不同 resume_token），严禁劫持旧组句
        router.handle(ClientMessage::OpenSession {
            session: same_exe_other_tab,
            app: Some("notepad.exe".into()),
            protocol: PROTOCOL_VERSION,
        });
        router.handle(ClientMessage::SetResumeToken {
            session: same_exe_other_tab,
            token: 0x9999_8888,
        });
        assert!(router.engine.composition().is_empty());
        assert_eq!(router.parked_sessions.len(), 1);

        // 原文档 500ms 内带匹配 resume_token 重连，无缝续接
        router.handle(ClientMessage::OpenSession {
            session: s2,
            app: Some("NOTEPAD.EXE".into()),
            protocol: PROTOCOL_VERSION,
        });
        router.handle(ClientMessage::SetResumeToken {
            session: s2,
            token: 0xABCD_1234,
        });
        assert_eq!(router.focused, Some(s2));
        assert_eq!(router.engine.composition().text(), "yi");

        // 再次挂起后过期，快照被清理且无法再续接
        router.park_session(s2);
        router.expire_parked_focus(std::time::Instant::now() + std::time::Duration::from_secs(1));
        assert!(router.parked_sessions.is_empty());
        router.handle(ClientMessage::OpenSession {
            session: SessionId(505),
            app: Some("notepad.exe".into()),
            protocol: PROTOCOL_VERSION,
        });
        router.handle(ClientMessage::SetResumeToken {
            session: SessionId(505),
            token: 0xABCD_1234,
        });
        assert!(router.engine.composition().is_empty());
    }

    #[test]
    fn wbd1_rejects_missing_token_and_preserves_commit_journal_ack() {
        let engine = Engine::new(Dictionary::parse("一\tyi\t100\n").unwrap());
        let mut router = Router::new(engine, RouterConfig::default());
        let s1 = SessionId(1);
        router.handle(ClientMessage::OpenSession {
            session: s1,
            app: Some("demo.exe".into()),
            protocol: PROTOCOL_VERSION,
        });
        router.handle(ClientMessage::SetResumeToken {
            session: s1,
            token: 42,
        });
        router.handle(ClientMessage::PrivacyLevel {
            session: s1,
            level: InputPrivacy::Standard,
        });
        router.ensure_focus(s1);
        router.engine.push('y');
        router.park_session(s1);

        // 无令牌旧式重连不能按应用名劫持挂起快照
        let s2 = SessionId(2);
        router.handle(ClientMessage::OpenSession {
            session: s2,
            app: Some("demo.exe".into()),
            protocol: PROTOCOL_VERSION,
        });
        assert!(router.engine.composition().is_empty());
        assert_eq!(router.parked_sessions.len(), 1);

        // 提交账本按 CommitAck 精确回收
        let seq1 = router.record_commit_journal("一");
        let seq2 = router.record_commit_journal("键入");
        assert_eq!(router.commit_journal.len(), 2);
        router.handle(ClientMessage::CommitAck {
            session: s2,
            acked_commit_seq: seq1,
        });
        assert_eq!(router.commit_journal.len(), 1);
        assert_eq!(router.commit_journal[0].0, seq2);
    }

    #[test]
    fn wbk1_wbk2_fault_injection_session_key_and_jian_ying_1000_iters() {
        use yiime_platform::protocol::{KeyEvent, KeyModifiers, ServerMessage};

        let engine = Engine::new(Dictionary::parse("简\tjian\t100\n应\tying\t100\n").unwrap());
        let mut router = Router::new(engine, RouterConfig::default());
        let key_ctx1 = SessionKey::new(4242, 0x1001, 1);
        let key_ctx2 = SessionKey::new(4242, 0x1002, 1);
        let key_epoch2 = SessionKey::new(4242, 0x1001, 2);

        // 1. Cross-context naked resume_token MUST NOT resurrect parked composition
        let s1 = SessionId(11);
        router.handle(ClientMessage::OpenSession {
            session: s1,
            app: Some("code.exe".into()),
            protocol: PROTOCOL_VERSION,
        });
        router.handle(ClientMessage::SetSessionKey {
            session: s1,
            key: key_ctx1,
            token: 0xDEAD_1234,
        });
        router.handle(ClientMessage::PrivacyLevel {
            session: s1,
            level: InputPrivacy::Standard,
        });
        router.ensure_focus(s1);
        router.engine.push('j');
        router.engine.push('i');
        router.park_session(s1);

        let s_naked = SessionId(12);
        router.handle(ClientMessage::OpenSession {
            session: s_naked,
            app: Some("code.exe".into()),
            protocol: PROTOCOL_VERSION,
        });
        router.handle(ClientMessage::SetResumeToken {
            session: s_naked,
            token: 0xDEAD_1234,
        });
        assert!(router.engine.composition().is_empty());

        // Different context_id or focus_epoch also rejected
        router.handle(ClientMessage::SetSessionKey {
            session: s_naked,
            key: key_ctx2,
            token: 0xDEAD_1234,
        });
        assert!(router.engine.composition().is_empty());
        router.handle(ClientMessage::SetSessionKey {
            session: s_naked,
            key: key_epoch2,
            token: 0xDEAD_1234,
        });
        assert!(router.engine.composition().is_empty());

        // Exact SessionKey resumes seamlessly
        router.handle(ClientMessage::SetSessionKey {
            session: s_naked,
            key: key_ctx1,
            token: 0xDEAD_1234,
        });
        assert_eq!(router.engine.composition().text(), "ji");

        // 2. 1000 iterations of fast typing `jian` / `ying` with injected ReconcileTerminatedV2
        //    asserting zero premature commit and zero duplicate CommitAck.
        let s = SessionId(77);
        router.handle(ClientMessage::OpenSession {
            session: s,
            app: Some("msedge.exe".into()),
            protocol: PROTOCOL_VERSION,
        });
        router.handle(ClientMessage::SetSessionKey {
            session: s,
            key: key_ctx1,
            token: 0x7777,
        });
        router.handle(ClientMessage::PrivacyLevel {
            session: s,
            level: InputPrivacy::Standard,
        });
        for iter in 0..500u64 {
            for word in ["jian", "ying"] {
                let mut premature = false;
                for (pos, ch) in word.chars().enumerate() {
                    if pos == 2 {
                        let ack = router.handle(ClientMessage::ReconcileTerminatedV2 {
                            session: s,
                            key: key_ctx1,
                            comp_gen: router.comp_gen,
                            edit_seq: iter * 10 + pos as u64,
                            host_flushed_utf16: pos as u32,
                            flushed_op_seq: 0,
                        });
                        assert!(matches!(
                            ack,
                            Some(ServerMessage::CommitAck {
                                accepted: true,
                                server_buffered_chars: 2,
                                ..
                            })
                        ));
                    }
                    let resp = router.handle(ClientMessage::Key {
                        session: s,
                        event: KeyEvent::new(
                            ch.to_ascii_uppercase() as u32,
                            Some(ch),
                            KeyModifiers::default(),
                        ),
                    });
                    if let Some(ServerMessage::KeyResult {
                        commit: Some(c), ..
                    }) = resp
                        && !c.is_empty()
                    {
                        premature = true;
                    }
                }
                assert!(!premature, "premature commit during {word} iter={iter}");
                assert_eq!(router.engine.composition().text(), word);
                router.reset_composition();
            }
        }
        // Idempotent CommitAckV2 dedup (including duplicate ID with higher seq must not drop other entries)
        let j1 = router.record_commit_journal("甲");
        let j2 = router.record_commit_journal("乙");
        let cid = router.record_commit_id(s, 789);
        assert!(router.ack_commit_id(cid, j1));
        assert_eq!(router.commit_journal.len(), 1);
        assert_eq!(router.commit_journal[0].0, j2);
        assert!(!router.ack_commit_id(cid, j2));
        assert_eq!(router.commit_journal.len(), 1);
        assert_eq!(router.commit_journal[0].0, j2);
    }

    #[test]
    fn wbp8_adversarial_fast_typing_and_incognito_resume() {
        use yiime_platform::protocol::{KeyEvent, KeyModifiers, PROTOCOL_VERSION, SessionKey};
        let engine = Engine::new(
            Dictionary::parse(
                "进入\tjingru\t100\n应\tying\t100\n智能\tzhineng\t100\n吃\tchi\t100\n",
            )
            .unwrap(),
        );
        let mut router = Router::new(engine, RouterConfig::default());
        let s_inc = SessionId(88);
        let key_ctx = SessionKey::new(std::process::id(), 0x8888, 1);
        router.handle(ClientMessage::OpenSession {
            session: s_inc,
            app: Some("notepad.exe".into()),
            protocol: PROTOCOL_VERSION,
        });
        router.handle(ClientMessage::SetSessionKey {
            session: s_inc,
            key: key_ctx,
            token: 0xBEEF_8888,
        });
        router.handle(ClientMessage::PrivacyLevel {
            session: s_inc,
            level: InputPrivacy::Incognito,
        });
        for ch in ['j', 'i'] {
            router.handle(ClientMessage::Key {
                session: s_inc,
                event: KeyEvent::new(
                    ch.to_ascii_uppercase() as u32,
                    Some(ch),
                    KeyModifiers::default(),
                ),
            });
        }
        assert_eq!(router.engine.composition().text(), "ji");
        router.park_session(s_inc);
        assert!(router.engine.composition().is_empty());

        let s_new = SessionId(89);
        router.handle(ClientMessage::OpenSession {
            session: s_new,
            app: Some("notepad.exe".into()),
            protocol: PROTOCOL_VERSION,
        });
        router.handle(ClientMessage::SetSessionKey {
            session: s_new,
            key: key_ctx,
            token: 0xBEEF_8888,
        });
        assert_eq!(router.engine.composition().text(), "ji");

        // WBP.8: 独立校验单键 'c'、连打 'chi'、'zhineng'、'jingru'、'ying' 与刻意双字母 'zz'/'cc'。
        for word in ["c", "chi", "zhineng", "jingru", "ying", "zz", "cc"] {
            router.reset_composition();
            for ch in word.chars() {
                router.handle(ClientMessage::Key {
                    session: s_new,
                    event: KeyEvent::new(
                        ch.to_ascii_uppercase() as u32,
                        Some(ch),
                        KeyModifiers::default(),
                    ),
                });
            }
            assert_eq!(router.engine.composition().text(), word);
        }
    }

    #[test]
    fn wbs1_stale_session_commit_does_not_clear_active_session() {
        use yiime_platform::protocol::{KeyEvent, KeyModifiers, PROTOCOL_VERSION};
        let engine = Engine::new(Dictionary::parse("下\txia\t100\n西\txi\t100\n").unwrap());
        let mut router = Router::new(engine, RouterConfig::default());
        let session_a = SessionId(101);
        let session_b = SessionId(102);
        for s in [session_a, session_b] {
            router.handle(ClientMessage::OpenSession {
                session: s,
                app: Some("notepad.exe".into()),
                protocol: PROTOCOL_VERSION,
            });
        }
        for ch in ['x', 'i'] {
            router.handle(ClientMessage::Key {
                session: session_b,
                event: KeyEvent::new(
                    ch.to_ascii_uppercase() as u32,
                    Some(ch),
                    KeyModifiers::default(),
                ),
            });
        }
        assert_eq!(router.engine.composition().text(), "xi");
        let stale = router.handle(ClientMessage::Commit { session: session_a });
        assert!(matches!(
            stale,
            Some(yiime_platform::protocol::ServerMessage::Committed {
                session,
                text: None
            }) if session == session_a
        ));
        assert_eq!(router.engine.composition().text(), "xi");
        router.handle(ClientMessage::Key {
            session: session_b,
            event: KeyEvent::new('A' as u32, Some('a'), KeyModifiers::default()),
        });
        assert_eq!(router.engine.composition().text(), "xia");
    }

    #[test]
    fn wbs3_recompose_bumps_comp_gen_for_reconcile_v2() {
        use yiime_platform::protocol::{KeyEvent, KeyModifiers, PROTOCOL_VERSION, SessionKey};
        let engine = Engine::new(Dictionary::parse("西\txi\t100\n").unwrap());
        let mut router = Router::new(engine, RouterConfig::default());
        let s = SessionId(103);
        let key_ctx = SessionKey::new(std::process::id(), 0x1030, 1);
        router.handle(ClientMessage::OpenSession {
            session: s,
            app: Some("notepad.exe".into()),
            protocol: PROTOCOL_VERSION,
        });
        router.handle(ClientMessage::SetSessionKey {
            session: s,
            key: key_ctx,
            token: 0xABCD_1030,
        });
        router.handle(ClientMessage::Key {
            session: s,
            event: KeyEvent::new('X' as u32, Some('x'), KeyModifiers::default()),
        });
        assert_eq!(router.comp_gen, 1);
        let reply = router.handle(ClientMessage::ReconcileTerminatedV2 {
            session: s,
            key: key_ctx,
            comp_gen: 1,
            edit_seq: 1,
            host_flushed_utf16: 1,
            flushed_op_seq: 0,
        });
        assert!(matches!(
            reply,
            Some(yiime_platform::protocol::ServerMessage::CommitAck {
                accepted: true,
                server_buffered_chars: 1,
                ..
            })
        ));
    }
}
