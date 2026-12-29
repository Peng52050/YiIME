use std::io::{Read, Write};

use yiime_ipc::protocol::{
    CaretEdit, ClientMessage, CodecError, Frame, IndicatorCommand, InputPrivacy, InputSettings,
    KeyEvent, PROTOCOL_VERSION, ScreenRect, ServerMessage, SessionId, SessionKey, read_message,
    read_server_envelope, write_client_envelope, write_client_message, write_message,
};

use super::{KeyReply, KeyResponse, ModeSyncReply};
use crate::error::ClientError;

/// 连 Server 的一个会话客户端，开在一条已连好的双工流上（Windows 下是命名管道，测试里是内存流）。
/// 传输是一问一答；开关会话与通知类消息单向发。
pub struct EngineClient<S> {
    stream: S,

    /// 本会话标识，随每条消息带上。
    session: SessionId,

    /// 上次报给 Server 的三级隐私状态；`None` 是还没报过（Server 按密码隔离起算）。
    privacy: Option<InputPrivacy>,

    /// 请求-应答单调序号（`WBC.1`：跳过超时残留的过期应答帧）。
    next_req_id: u64,

    /// 若流曾遭遇帧中截断或协议错位则标记污损，调用方须立即丢弃并重连。
    tainted: bool,
}

impl<S: Read + Write> EngineClient<S> {
    /// 开一个会话；Server 随即回一次按键行为设置（切换键、内置英文模式），带出来交给调用方。
    /// `app` 是宿主应用的 exe 文件名，Server 据此查按应用的设置。
    pub fn open(
        mut stream: S,
        session: SessionId,
        app: Option<String>,
    ) -> Result<(Self, InputSettings), ClientError> {
        write_message(
            &mut stream,
            &ClientMessage::OpenSession {
                session,
                app,
                protocol: PROTOCOL_VERSION,
            },
        )?;
        let input = match read_message(&mut stream)?.ok_or(ClientError::Closed)? {
            ServerMessage::SessionOpened { input, .. } => input,
            _ => InputSettings::default(),
        };
        Ok((
            Self {
                stream,
                session,
                privacy: None,
                next_req_id: 1,
                tainted: false,
            },
            input,
        ))
    }

    pub fn is_tainted(&self) -> bool {
        self.tainted
    }

    pub fn session(&self) -> SessionId {
        self.session
    }

    #[cfg(windows)]
    pub(crate) fn stream(&self) -> &S {
        &self.stream
    }

    /// 在一条临时流上通知 Server「本线程切成了别的输入法」（状态条收起）。不开会话、不回话。
    pub fn notify_ime_switched(mut stream: S, session: SessionId) -> Result<(), ClientError> {
        write_message(&mut stream, &ClientMessage::ImeSwitched { session })?;
        Ok(())
    }

    /// 送一个按键等结果。触发「翻译选中文字」快捷键时回 [`KeyReply::NeedSelection`]，
    /// 调用方须读当前选区再用 [`Self::selection`] 回给 Server。
    pub fn key(&mut self, event: KeyEvent) -> Result<KeyReply, ClientError> {
        let message = ClientMessage::Key {
            session: self.session,
            event,
        };
        match self.call(&message)? {
            ServerMessage::KeyResult {
                outcome,
                commit,
                frame,
                caret,
                updated_input,
                ..
            } => Ok(KeyReply::Result(Box::new(KeyResponse {
                outcome,
                commit,
                frame,
                caret,
                updated_input,
            }))),
            ServerMessage::RequestSelection { request, .. } => {
                Ok(KeyReply::NeedSelection { request })
            }
            _ => Err(ClientError::Unexpected("expected key result")),
        }
    }

    /// 把读到的选区发给 Server，等它回翻译候选帧。空选区时 Server 不进入翻译、回空帧。
    pub fn selection(
        &mut self,
        request: u64,
        text: String,
        rect: ScreenRect,
    ) -> Result<KeyResponse, ClientError> {
        let message = ClientMessage::Selection {
            session: self.session,
            request,
            text,
            rect,
        };
        match self.call(&message)? {
            ServerMessage::KeyResult {
                outcome,
                commit,
                frame,
                caret,
                updated_input,
                ..
            } => Ok(KeyResponse {
                outcome,
                commit,
                frame,
                caret,
                updated_input,
            }),
            _ => Err(ClientError::Unexpected("expected key result for selection")),
        }
    }

    /// 组句期间定时拉一次云联想的异步结果，回最新一帧，外加鼠标点候选窗口上屏的文本（没点过为 `None`）。
    pub fn poll(&mut self) -> Result<(Frame, Option<String>, Option<CaretEdit>), ClientError> {
        match self.call(&ClientMessage::Poll {
            session: self.session,
        })? {
            ServerMessage::Update {
                frame,
                commit,
                caret,
                ..
            } => Ok((frame, commit, caret)),
            _ => Err(ClientError::Unexpected("expected update for poll")),
        }
    }

    /// 让 Server 清空缓冲，拿回要原样上屏的文本（没在组句时为 `None`）。
    pub fn commit(&mut self) -> Result<Option<String>, ClientError> {
        match self.call(&ClientMessage::Commit {
            session: self.session,
        })? {
            ServerMessage::Committed { text, .. } => Ok(text),
            _ => Err(ClientError::Unexpected("expected committed for commit")),
        }
    }

    /// 组句起始时把应用光标前的文字送给 Server（本地整句模型的前文）。不回话。
    pub fn surrounding(&mut self, text: String) -> Result<(), ClientError> {
        self.send(&ClientMessage::Surrounding {
            session: self.session,
            text,
        })
    }

    /// 起组句前同步输入框三级隐私状态；相同级别不重复发送。不回话。
    pub fn set_privacy(&mut self, level: InputPrivacy) -> Result<(), ClientError> {
        if self.privacy == Some(level) {
            return Ok(());
        }
        self.send(&ClientMessage::PrivacyLevel {
            session: self.session,
            level,
        })?;
        self.privacy = Some(level);
        Ok(())
    }

    /// 兼容调用方按布尔切换私密（`true -> Password`、`false -> Standard`）。
    pub fn set_private(&mut self, private: bool) -> Result<(), ClientError> {
        self.set_privacy(if private {
            InputPrivacy::Password
        } else {
            InputPrivacy::Standard
        })
    }

    /// 报组句范围的屏幕矩形，Server 据此摆候选窗口。不回话。
    pub fn position_candidates(&mut self, rect: ScreenRect) -> Result<(), ClientError> {
        self.send(&ClientMessage::PositionCandidates {
            session: self.session,
            rect,
        })
    }

    /// 系统界面宿主里那扇进程内候选窗被点了：把目标报回 Server，选词 / 翻页仍走它那条链路。不回话。
    pub fn candidate_hit(
        &mut self,
        hit: yiime_ipc::protocol::CandidateHit,
    ) -> Result<(), ClientError> {
        self.send(&ClientMessage::CandidateHit {
            session: self.session,
            hit,
        })
    }

    /// 问 Server 有没有待处理的目标模式，顺路取回最新的按键行为设置（每一拍都带）。
    pub fn sync_mode(&mut self) -> Result<ModeSyncReply, ClientError> {
        match self.call(&ClientMessage::SyncMode {
            session: self.session,
        })? {
            ServerMessage::ModeSync {
                english,
                vietnamese,
                input,
                indicator,
                ..
            } => Ok(ModeSyncReply {
                english,
                vietnamese,
                input,
                indicator,
            }),
            _ => Err(ClientError::Unexpected("expected mode sync")),
        }
    }

    /// 把当前会话的中英模式推给 Server（悬浮状态条与独立鼠标旁切换图标）。不回话。
    pub fn mode_changed(
        &mut self,
        english: bool,
        vietnamese: bool,
        user_initiated: bool,
        switch_seq: u64,
    ) -> Result<(), ClientError> {
        self.send(&ClientMessage::ModeChanged {
            session: self.session,
            english,
            vietnamese,
            user_initiated,
            switch_seq,
        })
    }

    /// 任务栏图标右键菜单里点的项交给 Server。不回话。
    pub fn indicator(&mut self, command: IndicatorCommand) -> Result<(), ClientError> {
        self.send(&ClientMessage::Indicator {
            session: self.session,
            command,
        })
    }

    /// 让 Server 收起候选窗口（组句在 DLL 侧结束、Server 无从知晓时用）。不回话。
    pub fn hide_candidates(&mut self) -> Result<(), ClientError> {
        self.send(&ClientMessage::HideCandidates {
            session: self.session,
        })
    }

    /// 上报当前文档归属短期恢复令牌（`WBD.1`）。不回话。
    pub fn set_resume_token(&mut self, token: u64) -> Result<(), ClientError> {
        self.send(&ClientMessage::SetResumeToken {
            session: self.session,
            token,
        })
    }

    /// `YiIPC v2` 绑定完整 `SessionKey { client_pid, context_id, focus_epoch }` 与恢复令牌（`WBK.1`）。
    pub fn set_session_key(&mut self, key: SessionKey, token: u64) -> Result<(), ClientError> {
        self.send(&ClientMessage::SetSessionKey {
            session: self.session,
            key,
            token,
        })
    }

    /// `YiIPC v2` 基于 `commit_id: u128` 回报宿主已确认上屏，幂等去重并回收服务端账本（`WBK.2`）。
    pub fn commit_ack_v2(
        &mut self,
        commit_id: u128,
        acked_commit_seq: u64,
    ) -> Result<(), ClientError> {
        self.send(&ClientMessage::CommitAckV2 {
            session: self.session,
            commit_id,
            acked_commit_seq,
        })
    }

    /// `YiIPC v2` 终止对账：向服务端显式核对已固化前缀长度并返回幂等 `CommitAck`（`WBK.2`）。
    pub fn reconcile_terminated_v2(
        &mut self,
        key: SessionKey,
        comp_gen: u64,
        edit_seq: u64,
        host_flushed_utf16: u32,
        flushed_op_seq: u64,
    ) -> Result<(u128, bool, u32), ClientError> {
        match self.call(&ClientMessage::ReconcileTerminatedV2 {
            session: self.session,
            key,
            comp_gen,
            edit_seq,
            host_flushed_utf16,
            flushed_op_seq,
        })? {
            ServerMessage::CommitAck {
                commit_id,
                accepted,
                server_buffered_chars,
                ..
            } => Ok((commit_id, accepted, server_buffered_chars)),
            _ => Err(ClientError::Unexpected(
                "expected commit ack for reconcile_terminated_v2",
            )),
        }
    }

    /// 关闭会话，释放 Server 侧状态。不回话。
    pub fn close(mut self) -> Result<(), ClientError> {
        self.send(&ClientMessage::CloseSession {
            session: self.session,
        })
    }

    fn send(&mut self, message: &ClientMessage) -> Result<(), ClientError> {
        write_client_message(&mut self.stream, message)?;
        Ok(())
    }

    /// 一问一答；对端在帧边界关闭算 [`ClientError::Closed`]。
    /// 使用单调 `req_id` 信封（`WBC.1`）：自动丢弃超时后迟到的旧应答帧；帧中截断标记 `tainted`。
    fn call(&mut self, message: &ClientMessage) -> Result<ServerMessage, ClientError> {
        if self.tainted {
            return Err(ClientError::Closed);
        }
        let req_id = self.next_req_id;
        self.next_req_id = self.next_req_id.wrapping_add(1).max(1);
        if let Err(err) = write_client_envelope(&mut self.stream, req_id, message) {
            if matches!(err, CodecError::MidFrame(_)) {
                self.tainted = true;
            }
            return Err(err.into());
        }
        loop {
            match read_server_envelope(&mut self.stream) {
                Ok(Some((resp_id, reply))) => {
                    if resp_id == 0 || resp_id == req_id {
                        return Ok(reply);
                    }
                    if resp_id < req_id {
                        continue;
                    }
                    self.tainted = true;
                    return Err(ClientError::Unexpected("server req_id ahead of client"));
                }
                Ok(None) => return Err(ClientError::Closed),
                Err(err) => {
                    if matches!(err, CodecError::MidFrame(_)) {
                        self.tainted = true;
                    }
                    return Err(err.into());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use yiime_ipc::protocol::write_server_envelope;

    #[test]
    fn wbc1_call_skips_stale_reply_and_marks_tainted_on_mid_frame() {
        let mut wire = Vec::new();
        // 先写入一条过期的 req_id=1 应答，再写入匹配的 req_id=2 应答。
        write_server_envelope(
            &mut wire,
            1,
            &ServerMessage::Committed {
                session: SessionId(7),
                text: Some("stale".into()),
            },
        )
        .unwrap();
        write_server_envelope(
            &mut wire,
            2,
            &ServerMessage::Committed {
                session: SessionId(7),
                text: Some("fresh".into()),
            },
        )
        .unwrap();

        struct Duplex {
            read: Cursor<Vec<u8>>,
            write: Vec<u8>,
        }
        impl Read for Duplex {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                self.read.read(buf)
            }
        }
        impl Write for Duplex {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                self.write.extend_from_slice(buf);
                Ok(buf.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }

        let mut client = EngineClient {
            stream: Duplex {
                read: Cursor::new(wire),
                write: Vec::new(),
            },
            session: SessionId(7),
            privacy: None,
            next_req_id: 2,
            tainted: false,
        };
        assert_eq!(client.commit().unwrap().as_deref(), Some("fresh"));
        assert!(!client.is_tainted());

        // 构造 4 字节截断帧头，触发 CodecError::MidFrame 并置 tainted=true。
        client.stream.read = Cursor::new(vec![0x01, 0x02]);
        assert!(client.commit().is_err());
        assert!(client.is_tainted());
    }
}
