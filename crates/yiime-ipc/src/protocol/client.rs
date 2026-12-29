use serde::{Deserialize, Serialize};

use super::indicator::IndicatorCommand;
use super::key::KeyEvent;
use super::screen_rect::ScreenRect;
use super::session::{InputPrivacy, SessionId, SessionKey};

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
        /// `WCB.1`: 是否为用户主动按切换键/菜单触发（即使异步状态已提前同步 `english`，仍按 `switch_seq` 去重必弹图标）。
        #[serde(default)]
        user_initiated: bool,
        /// `WCB.1`: 单调切换序号（非 0 时服务端按 `(session, switch_seq)` 幂等去重）。
        #[serde(default)]
        switch_seq: u64,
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
    /// `YiIPC v2` 绑定完整 `SessionKey { client_pid, context_id, focus_epoch }` 与恢复令牌（`WBK.1`）。
    SetSessionKey {
        session: SessionId,
        key: SessionKey,
        token: u64,
    },
    /// `YiIPC v2` 基于 `commit_id: u128` 的幂等上屏确认（`WBK.1` / `WBK.2`）。
    CommitAckV2 {
        session: SessionId,
        commit_id: u128,
        acked_commit_seq: u64,
    },
    /// `YiIPC v2` 终止对账：显式上报 `session_key`、`edit_seq` 与宿主已固化 UTF-16 长度（`WBK.2`）。
    ReconcileTerminatedV2 {
        session: SessionId,
        key: SessionKey,
        comp_gen: u64,
        edit_seq: u64,
        host_flushed_utf16: u32,
        flushed_op_seq: u64,
    },
    /// 请求热重载并返回 `ServerMessage::ReloadAck` 结果回执（`WBL.6` / `M-17`）。
    ReloadBinariesV2 {
        session: SessionId,
    },
    /// 事务化方案切换请求（`WBX.2`）：返回 `ServerMessage::SwitchSchemeResult`。
    SwitchScheme {
        session: SessionId,
        request: super::scheme_switch::SwitchRequest,
    },
    /// 无副作用鼠标旁切换提示预览（`WBY.5`）：不修改真实中英/方案/组句状态。
    PreviewPopup {
        session: SessionId,
        scheme_toast: bool,
        english: bool,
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
            | Self::ReloadBinariesV2 { session }
            | Self::PauseLearning { session, .. }
            | Self::ReloadLearning { session }
            | Self::SetResumeToken { session, .. }
            | Self::SetSessionKey { session, .. }
            | Self::CommitAck { session, .. }
            | Self::CommitAckV2 { session, .. }
            | Self::ReconcileTerminated { session, .. }
            | Self::ReconcileTerminatedV2 { session, .. }
            | Self::SwitchScheme { session, .. }
            | Self::PreviewPopup { session, .. }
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
