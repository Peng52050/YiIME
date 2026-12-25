use serde::{Deserialize, Serialize};

use super::indicator::IndicatorCommand;
use super::key::KeyEvent;
use super::screen_rect::ScreenRect;
use super::session::{InputPrivacy, SessionId};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClientMessage {
    OpenSession {
        session: SessionId,
        #[serde(default)]
        app: Option<String>,
        #[serde(default)]
        protocol: u32,
    },
    Key {
        session: SessionId,
        event: KeyEvent,
    },
    Commit {
        session: SessionId,
    },
    Poll {
        session: SessionId,
    },
    Surrounding {
        session: SessionId,
        text: String,
    },
    Privacy {
        session: SessionId,
        private: bool,
    },
    PrivacyLevel {
        session: SessionId,
        level: InputPrivacy,
    },
    Selection {
        session: SessionId,
        request: u64,
        text: String,
        rect: ScreenRect,
    },
    PositionCandidates {
        session: SessionId,
        rect: ScreenRect,
    },
    HideCandidates {
        session: SessionId,
    },
    CandidateHit {
        session: SessionId,
        hit: CandidateHit,
    },
    ModeChanged {
        session: SessionId,
        english: bool,
        #[serde(default)]
        vietnamese: bool,
    },
    SyncMode {
        session: SessionId,
    },
    ImeSwitched {
        session: SessionId,
    },
    Indicator {
        session: SessionId,
        command: IndicatorCommand,
    },
    /// 请求服务端立即从磁盘热重载已编译二进制资源（替代运行期轮询）。
    ReloadBinaries {
        session: SessionId,
    },
    /// 备份恢复或同步前先落盘并暂停学习写回（带超时保护，防设置端异常退出后永久停写）。
    PauseLearning {
        session: SessionId,
        timeout_secs: u32,
    },
    /// 备份恢复或同步完成后解除暂停并从磁盘重载学习数据。
    ReloadLearning {
        session: SessionId,
    },
    /// 绑定当前会话的短期文档归属恢复令牌（仅同进程、同 `ITfContext`、同焦点代次可续接，`WBD.1`）。
    SetResumeToken {
        session: SessionId,
        token: u64,
    },
    /// 前端确认某 `commit_seq` 已被宿主文档真实写入（用于回收服务端 `PendingCommitJournal`，`WBD.2`）。
    CommitAck {
        session: SessionId,
        acked_commit_seq: u64,
    },
    /// 宿主强行终止当前组句代次时回报实际已落盘前缀序号，服务端保留之后在途按键（`WBD.3`）。
    ReconcileTerminated {
        session: SessionId,
        comp_gen: u64,
        flushed_op_seq: u64,
    },
    CloseSession {
        session: SessionId,
    },
}

impl ClientMessage {
    pub fn session_mut(&mut self) -> &mut SessionId {
        match self {
            Self::OpenSession { session, .. }
            | Self::Key { session, .. }
            | Self::Commit { session }
            | Self::Poll { session }
            | Self::Surrounding { session, .. }
            | Self::Privacy { session, .. }
            | Self::PrivacyLevel { session, .. }
            | Self::Selection { session, .. }
            | Self::PositionCandidates { session, .. }
            | Self::HideCandidates { session }
            | Self::CandidateHit { session, .. }
            | Self::ModeChanged { session, .. }
            | Self::SyncMode { session }
            | Self::ImeSwitched { session }
            | Self::Indicator { session, .. }
            | Self::ReloadBinaries { session }
            | Self::PauseLearning { session, .. }
            | Self::ReloadLearning { session }
            | Self::SetResumeToken { session, .. }
            | Self::CommitAck { session, .. }
            | Self::ReconcileTerminated { session, .. }
            | Self::CloseSession { session } => session,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CandidateHit {
    Candidate(usize),
    Translation { candidate: usize, sense: usize },
    Page(isize),
}
