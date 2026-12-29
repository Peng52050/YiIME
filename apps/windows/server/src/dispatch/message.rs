//! 按消息类型分派：会话开关、按键、轮询、失焦上屏、选区 / 光标矩形 / 中英模式的通知。

use yiime_platform::protocol::{
    CandidateHit, ClientMessage, Frame, KeyEvent, KeyOutcome, PROTOCOL_VERSION,
    SESSION_OPENED_SINCE, ServerMessage, SessionId,
};

use std::time::Instant;

use super::Router;
use super::key::Effect;
use super::session::SessionInfo;

impl Router {
    pub(super) fn dispatch(&mut self, message: ClientMessage) -> Option<ServerMessage> {
        // 仅真实击键重置 120s 空闲裁剪计时器，防止后台空会话 OpenSession 握手打断工作集回收。
        if matches!(message, ClientMessage::Key { .. }) {
            self.last_activity = Instant::now();
            self.idle_trimmed = false;
        }
        match message {
            ClientMessage::OpenSession {
                session,
                app,
                protocol,
            } => {
                tracing::debug!(?session, app, protocol, "会话打开");
                if protocol != PROTOCOL_VERSION {
                    tracing::warn!(
                        ?session,
                        app,
                        dll = protocol,
                        server = PROTOCOL_VERSION,
                        "DLL 与 Server 的协议版本不同（应用还没重启、用着旧 DLL？），照常服务"
                    );
                }
                // WBD.1: 仅清空已过期快照；绝不因无关连接 OpenSession 而取出或销毁其他挂起组句。
                let now = Instant::now();
                self.expire_parked_focus(now);
                if self.focused == Some(session) {
                    self.reset_composition();
                    self.focused = None;
                }
                self.sessions.insert(
                    session,
                    SessionInfo {
                        app,
                        privacy: yiime_core::InputPrivacy::Password,
                        english: None,
                        vietnamese: None,
                        protocol,
                        resume_token: 0,
                        session_key: None,
                        settings_seq: self.settings_seq,
                    },
                );
                // 按键行为设置回一次，让 DLL 不必自己读配置文件。**只回给会读这条回包的 DLL**：
                // 更老的 DLL 的 `open` 是只写不读，多回一条会被它当成下一次 `Poll` 的应答而报错，
                // 那条连接就废了（老 DLL 在没重启的应用里还会活很久）。它们从 `ModeSync` 那一拍
                // 也能拿到同一份（新字段它直接忽略），只是慢一拍。
                (protocol >= SESSION_OPENED_SINCE).then(|| ServerMessage::SessionOpened {
                    session,
                    input: self.input_settings(session),
                })
            }
            ClientMessage::Key { session, event } => {
                self.note_ime_activity();
                // WAM.3：若大模型因空闲自动休眠卸载，恢复击键时在后台异步热唤醒，当前首键零阻塞直走词库/静态章句模型。
                let allow_shape_msime = self.config.sentence_input
                    && self.applied_model.zhiyi_model.starts_with("msime-");
                if self.applied_model.enabled
                    && self.applied_model.idle_unload_minutes > 0
                    && (!self.engine.uses_shape_only() || allow_shape_msime)
                    && !self.engine.has_choice_model()
                    && !self.engine.has_sentence_scorer()
                    && self.model_loader.is_none()
                {
                    self.load_local_model();
                }
                Some(self.handle_key(session, event))
            }
            ClientMessage::Poll { session } => {
                self.note_ime_activity();
                Some(self.handle_poll(session))
            }
            ClientMessage::Commit { session } => {
                let text = self.commit_raw_for(session);
                tracing::debug!(?session, "Composition ended on focus change");
                Some(ServerMessage::Committed { session, text })
            }
            ClientMessage::Surrounding { session, text } => {
                if self
                    .sessions
                    .get(&session)
                    .is_some_and(|info| !info.privacy.mutes_background())
                {
                    self.set_surrounding(session, text);
                }
                None
            }
            ClientMessage::Privacy { session, private } => {
                tracing::debug!(?session, private, "输入框私密状态");
                self.set_privacy(session, private);
                None
            }
            ClientMessage::PrivacyLevel { session, level } => {
                tracing::debug!(?session, ?level, "输入框三级隐私级别");
                self.set_privacy_level(session, level);
                None
            }
            ClientMessage::Selection {
                session,
                request,
                text,
                rect,
            } => {
                self.note_ime_activity();
                Some(self.handle_selection(session, request, text, rect))
            }
            ClientMessage::PositionCandidates { session, rect } => {
                self.position_candidates(session, rect);
                None
            }
            ClientMessage::CandidateHit { session, hit } => {
                // 系统界面宿主里那扇窗在 DLL 进程里，点它 Server 的候选窗口看不到：
                // 换成与自绘窗点击同一个目标，走同一条选词 / 翻页链路。
                tracing::debug!(?session, ?hit, "进程内候选窗点击");
                if self.focused == Some(session) {
                    self.handle_candidate_mouse(super::CandidateMouse::Click(hit_target(hit)));
                }
                None
            }
            ClientMessage::HideCandidates { session } => {
                // 组句在 DLL 侧结束（应用终止组句 / 翻译评审失焦）：只收窗口；缓冲留给下一键的 Commit 清。
                if self.focused == Some(session) {
                    self.end_translation();
                    self.cancel_prediction();
                    self.hide_candidate_window();
                }
                None
            }
            ClientMessage::ModeChanged {
                session,
                english,
                vietnamese,
                user_initiated,
                switch_seq,
            } => {
                tracing::debug!(
                    ?session,
                    english,
                    vietnamese,
                    user_initiated,
                    switch_seq,
                    "输入模式"
                );
                self.handle_mode_changed(session, english, vietnamese, user_initiated, switch_seq);
                None
            }
            ClientMessage::SyncMode { session } => {
                self.activate_mode(session);
                self.handle_ime_active();
                Some(ServerMessage::ModeSync {
                    session,
                    english: Some(self.english),
                    vietnamese: Some(self.vietnamese_mode),
                    input: self.input_settings(session),
                    indicator: self.indicator_state(),
                })
            }
            ClientMessage::ImeSwitched { session } => {
                tracing::debug!(?session, "切成了别的输入法");
                self.handle_ime_switched();
                None
            }
            ClientMessage::Indicator { session, command } => {
                tracing::debug!(?session, ?command, "任务栏图标菜单");
                self.activate_mode(session);
                self.handle_indicator(command);
                None
            }
            ClientMessage::ReloadBinaries { .. } => {
                let _ = self.reload_all_binaries(false);
                None
            }
            ClientMessage::ReloadBinariesV2 { session } => {
                use yiime_platform::protocol::ReloadState;
                let (ok, error, state) = match self.reload_all_binaries_status(true) {
                    Ok(ReloadState::Applied) => (true, None, ReloadState::Applied),
                    Ok(ReloadState::Deferred) => (
                        false,
                        Some("deferred: composition active".to_owned()),
                        ReloadState::Deferred,
                    ),
                    Ok(other) => (false, None, other),
                    Err(err) => (false, Some(err), ReloadState::Rejected),
                };
                Some(ServerMessage::ReloadAck {
                    session,
                    ok,
                    error,
                    state: Some(state),
                })
            }
            ClientMessage::PauseLearning { timeout_secs, .. } => {
                self.pause_learning(timeout_secs);
                None
            }
            ClientMessage::ReloadLearning { .. } => {
                self.reload_learning_from_disk();
                None
            }
            ClientMessage::SetResumeToken { session, token } => {
                self.apply_resume_token(session, token);
                None
            }
            ClientMessage::SetSessionKey {
                session,
                key,
                token,
            } => {
                self.apply_session_key(session, key, token);
                None
            }
            ClientMessage::CommitAck {
                acked_commit_seq, ..
            } => {
                self.ack_commit_seq(acked_commit_seq);
                None
            }
            ClientMessage::CommitAckV2 {
                commit_id,
                acked_commit_seq,
                ..
            } => {
                let _ = self.ack_commit_id(commit_id, acked_commit_seq);
                None
            }
            ClientMessage::ReconcileTerminated {
                session,
                comp_gen,
                flushed_op_seq,
            } => {
                // 仅当客户端报告了真实已落盘操作且匹配当前组句代次时才收起（`WBK.2`）。
                if flushed_op_seq > 0
                    && self.focused == Some(session)
                    && (comp_gen == 0 || comp_gen == self.comp_gen)
                    && !self.engine.composition().is_empty()
                {
                    let _ = self.commit_raw_for(session);
                }
                None
            }
            ClientMessage::ReconcileTerminatedV2 {
                session,
                key,
                comp_gen,
                edit_seq,
                host_flushed_utf16,
                flushed_op_seq,
            } => {
                let key_ok = match self.sessions.get(&session).and_then(|i| i.session_key) {
                    Some(expected) => {
                        expected.client_pid == key.client_pid
                            && expected.context_id == key.context_id
                            && (expected.focus_epoch == 0
                                || key.focus_epoch == 0
                                || expected.focus_epoch == key.focus_epoch)
                    }
                    None => true,
                };
                let gen_ok = comp_gen == 0 || comp_gen == self.comp_gen;
                // WBK.2: 若 host_flushed_utf16 > 0 且 flushed_op_seq == 0，说明是宿主瞬态 Terminated，
                // 保留服务端缓冲返回缓冲字数供前端续接对账，绝不误清空造成 `jian -> ji` / `ying -> y`。
                let committed = if key_ok
                    && gen_ok
                    && flushed_op_seq > 0
                    && self.focused == Some(session)
                    && !self.engine.composition().is_empty()
                {
                    let _ = self.commit_raw_for(session);
                    true
                } else {
                    false
                };
                let server_buffered_chars = if self.focused == Some(session) {
                    self.engine.composition().text().chars().count() as u32
                } else {
                    0
                };
                let commit_id = ((session.0 as u128) << 64) | (edit_seq as u128);
                let _ = (committed, host_flushed_utf16);
                Some(ServerMessage::CommitAck {
                    session,
                    commit_id,
                    acked_commit_seq: self.commit_seq,
                    accepted: key_ok && gen_ok,
                    server_buffered_chars,
                })
            }
            ClientMessage::SwitchScheme { session, request } => {
                let result = self.switch_scheme_with_hud(request, false);
                Some(ServerMessage::SwitchSchemeResult { session, result })
            }
            ClientMessage::PreviewPopup {
                scheme_toast,
                english,
                ..
            } => {
                let event = if scheme_toast {
                    super::StatusEvent::PreviewSchemeToast
                } else {
                    super::StatusEvent::PreviewModeIcon { english }
                };
                self.handle_status_event(event);
                None
            }
            ClientMessage::CloseSession { session } => {
                self.sessions.remove(&session);
                // 失焦关闭时清理该会话尚未拉取的点选上屏。
                let _ = self.take_clicked(session);
                let _ = self.take_clicked_caret(session);
                if self.mode_session == Some(session) {
                    self.mode_session = None;
                }
                if self.focused == Some(session) {
                    self.reset_composition();
                    self.focused = None;
                }
                self.schedule_learning_flush(super::LEARNING_CLOSE_FLUSH_MIN);
                tracing::debug!(?session, "会话关闭");
                None
            }
        }
    }

    /// 英文音标表里 `word` 的音标（大小写共用一份数据）；表没装或查不到就是 `None`。
    /// 这里不看 `[general] show_english_pronunciation`：那个只管候选框画不画，不影响发音。
    fn pronunciation(&self, word: &str) -> Option<&str> {
        let lowered = word.trim().to_ascii_lowercase();
        self.engine
            .english_pronunciations()
            .and_then(|table| table.pronunciation(&lowered))
    }

    fn handle_key(&mut self, session: SessionId, event: KeyEvent) -> ServerMessage {
        self.ensure_focus(session);
        if !self
            .config
            .delete_user_code_word
            .is_some_and(|combo| combo.matches(&event))
        {
            self.user_code_undo = None;
        }
        self.pending_caret = None;
        self.notice = None;
        if !event.repeat {
            self.word_notice = None;
            self.scheme_switch_toast = false;
        }
        self.candidates.close_menu();
        if self.translation.is_some() {
            return self.handle_translation_review(session, &event);
        }
        // 发音快捷键（`[shortcut] pronounce`，缺省不绑定）取当前高亮的候选词。只在组句且有候选时
        // 接管，其余时候照常往下分派（没在组句的键归应用）。译文是英文词且能查到音标就按译文发音，
        // 否则按候选自己的音标发音；都没有只记日志，不改组句。
        if !self.is_private()
            && let Some(combo) = self.config.pronounce.filter(|combo| combo.matches(&event))
            && self.composing()
            && let Some(candidate) = self.layout_candidate(self.highlight)
        {
            let name = combo.label();
            let translation = self.engine.candidate_translation(&candidate.text);
            let translated = translation
                .as_ref()
                .and_then(|translation| translation.senses().first())
                .map(|sense| sense.text.trim());
            let translated_ipa = translated.and_then(|word| self.pronunciation(word));
            let own_ipa = self.pronunciation(&candidate.text);
            tracing::info!(
                word = candidate.text,
                ?translated,
                ?translated_ipa,
                ?own_ipa,
                "pronounce shortcut {name}: candidate translation and IPA"
            );
            // 有音标的优先：译文是英文词就读译文，否则读候选自己（英文候选）
            let word = translated
                .filter(|_| translated_ipa.is_some())
                .or_else(|| own_ipa.is_some().then_some(candidate.text.as_str()));
            if let Some(word) = word {
                crate::speech::speak(word);
            } else {
                tracing::info!("pronounce shortcut {name}: no IPA, not speaking");
            }
            return ServerMessage::KeyResult {
                session,
                outcome: KeyOutcome::Consumed,
                commit: None,
                frame: self.current_frame(),
                english: None,
                caret: None,
                updated_input: None,
            };
        }
        if self.engine.composition().is_empty()
            && !self.panel_open()
            && self.matches_translate_panel_combo(&event)
            && self.open_translate_panel()
        {
            tracing::debug!(?session, "translate panel opened by shortcut");
            let (shown, frame) = self.frame_pair();
            self.reconcile_candidates(&shown);
            return ServerMessage::KeyResult {
                session,
                outcome: KeyOutcome::Consumed,
                commit: None,
                frame,
                english: None,
                caret: None,
                updated_input: None,
            };
        }
        if !self.is_private()
            && self.engine.composition().is_empty()
            && !self.panel_open()
            && self.engine.translation_enabled()
            && self.matches_translate_combo(&event)
        {
            self.selection_seq += 1;
            self.pending_selection = Some(self.selection_seq);
            tracing::debug!(
                ?session,
                request = self.selection_seq,
                "翻译选中文字：请 DLL 读选区"
            );
            return ServerMessage::RequestSelection {
                session,
                request: self.selection_seq,
            };
        }
        let (commit, outcome) = match self.apply_key(&event) {
            Effect::Changed(commit) => {
                if !event.modifiers.vietnamese_mode {
                    self.recompose();
                }
                (commit, KeyOutcome::Consumed)
            }
            Effect::Navigated => (None, KeyOutcome::Consumed),
            Effect::Passthrough => (None, KeyOutcome::Passthrough),
        };
        // 点击上屏的字还没等到轮询就来了键：接在这次结果前面，免得丢
        let clicked_caret = self.take_clicked_caret(session);
        let merged_with_clicked = match (self.take_clicked(session), commit) {
            (Some(clicked), None) => (Some(clicked), clicked_caret),
            (Some(clicked), Some(next)) => (Some(clicked + &next), None),
            (None, next) => (next, None),
        };
        let (commit, fallback_caret) = merged_with_clicked;
        if self.pending_caret.is_none() {
            self.pending_caret = fallback_caret;
        }
        // 选词没选完一段拼音时 Core 把词留在组句里、上屏文本是空串：不让 DLL 结束组句
        let commit = commit
            .filter(|text| !text.is_empty())
            .and_then(|text| self.finalize_commit(text));
        if let Some(text) = commit.as_deref() {
            let _ = self.record_commit_journal(text);
        }
        self.poll_prediction();
        self.engine.tick_panel_translation(Instant::now());
        // 自绘窗吃未降级的帧；发给 DLL 的那份按老协议降级，共算一帧避免重复 annotate/构建。
        let (shown, frame) = self.frame_pair();
        self.reconcile_candidates(&shown);
        // WBD.9: 按会话记录已下发的 settings_seq，杜绝双宿主交替聚焦时单次清全局标记漏同步。
        let session_stale = self
            .sessions
            .get(&session)
            .is_some_and(|info| info.settings_seq != self.settings_seq);
        let updated_input = if self.pending_input_sync || session_stale {
            self.pending_input_sync = false;
            if let Some(info) = self.sessions.get_mut(&session) {
                info.settings_seq = self.settings_seq;
            }
            Some(Box::new(self.input_settings(session)))
        } else {
            None
        };
        ServerMessage::KeyResult {
            session,
            outcome,
            commit,
            frame,
            english: None,
            caret: self.pending_caret.take(),
            updated_input,
        }
    }

    /// 云联想轮询：聚焦会话拉一次异步结果回最新一帧，否则回空帧。释义兜底与本地整句模型也借这个节拍收。
    fn handle_poll(&mut self, session: SessionId) -> ServerMessage {
        self.tick();
        let learned = self.engine.poll_glosses();
        if learned > 0 {
            tracing::info!(learned, "释义兜底写入个人释义表");
        }
        let frame = if self.focused == Some(session) {
            self.poll_prediction();
            self.engine.tick_panel_translation(Instant::now());
            let (shown, frame) = self.frame_pair();
            self.reconcile_candidates(&shown);
            frame
        } else {
            Frame::default()
        };
        ServerMessage::Update {
            session,
            frame,
            commit: self.take_clicked(session),
            caret: self.take_clicked_caret(session),
        }
    }
}

/// 协议里的点击目标换成渲染器的目标：两边值一一对应，选中后走同一条 `handle_click`。
fn hit_target(hit: CandidateHit) -> yiime_render::HitTarget {
    match hit {
        CandidateHit::Candidate(offset) => yiime_render::HitTarget::Candidate(offset),
        CandidateHit::Translation { candidate, sense } => {
            yiime_render::HitTarget::Translation { candidate, sense }
        }
        CandidateHit::Page(step) => yiime_render::HitTarget::Page(step),
    }
}
