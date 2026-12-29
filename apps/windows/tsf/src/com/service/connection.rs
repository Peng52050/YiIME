//! 连 Server：激活 / 获焦时开会话，失败按 [`RECONNECT_INTERVAL`] 退避重试；转发出错就断开、下一键重连。

use std::time::Instant;

use super::launch;
use super::{LAUNCH_GRACE, RECONNECT_INTERVAL, TextService_Impl};
use crate::client::EngineClient;
use crate::client::pipe::connect_default;
use crate::com::log::log;

impl TextService_Impl {
    /// 连 Server 并开会话（会话号见 [`crate::com::session_id`]，带上宿主 exe 名）。
    pub(super) fn connect(&self) {
        let session = crate::com::session_id();
        let app = crate::com::host_app_name();
        let connected = connect_default()
            .map_err(|e| e.to_string())
            .and_then(|stream| EngineClient::open(stream, session, app).map_err(|e| e.to_string()));
        match connected {
            Ok((mut client, input)) => {
                let key = self.shared.session_key();
                let token = self.shared.ensure_resume_token();
                if client.set_session_key(key, token).is_ok() && key.is_valid() {
                    self.synced_session_key.set(key);
                } else {
                    self.synced_session_key
                        .set(yiime_ipc::protocol::SessionKey::default());
                }
                *self.engine.borrow_mut() = Some(client);
                self.last_connect_failure.set(None);
                self.launch_grace_until.set(None);
                self.launch_grace_logged.set(false);
                log("已连上 Server");
                // 按键行为设置随 `OpenSession` 的回包一起下来（DLL 不读配置文件，AppContainer 里读不到）。
                self.apply_input_settings(input);
            }
            Err(error) => {
                self.last_connect_failure.set(Some(Instant::now()));
                log(&format!(
                    "连 Server 失败（YiIMEServer.exe 没起？）: {error}"
                ));
                // Server 只在登录时由「启动」文件夹拉起，中途挂了以前只能等下次登录；
                // 这里自己起一次（进程内冷却 + 跨进程互斥体，不会砸出一串 Server）。
                match launch::launch_server() {
                    launch::LaunchOutcome::Requested => {
                        // 不等 RECONNECT_INTERVAL：Server 刚请求拉起，下一键就该重连试试。
                        self.last_connect_failure.set(None);
                        if self.launch_grace_until.get().is_none() {
                            self.launch_grace_until
                                .set(Some(Instant::now() + LAUNCH_GRACE));
                            self.launch_grace_logged.set(false);
                        }
                    }
                    launch::LaunchOutcome::InFlight => {
                        // WBX.6: 别处已在拉起或处于冷却期时严禁清零 `last_connect_failure`，
                        // 否则每次按键都绕过退避并重置 250ms 断连熔断器，造成反复吞键死循环。
                        if self.launch_grace_until.get().is_none() {
                            self.launch_grace_until
                                .set(Some(Instant::now() + LAUNCH_GRACE));
                            self.launch_grace_logged.set(false);
                        }
                    }
                    launch::LaunchOutcome::Refused => {
                        // 这个宿主里起不出 Server（登录界面 / 商店应用 / 找不到 exe）：
                        // 短期不会有 Server，宽限立即过期，字母直接放行——死键盘比漏字母难看。
                        self.launch_grace_until.set(Some(Instant::now()));
                    }
                }
            }
        }
    }

    /// 没连上就重连一次（距上次失败不到 [`RECONNECT_INTERVAL`] 则跳过）。返回此刻是否连着。
    pub(super) fn ensure_connected(&self) -> bool {
        if self.engine.borrow().is_some() {
            return true;
        }
        let recently_failed = self
            .last_connect_failure
            .get()
            .is_some_and(|at| at.elapsed() < RECONNECT_INTERVAL);
        if recently_failed {
            return false;
        }
        self.connect();
        let connected = self.engine.borrow().is_some();
        // 默认行为仍向重启后的 Server 报模式；配置了初始模式或应用记忆时以 Server 为准。
        if connected && self.shared.foreground() {
            if self
                .input_settings
                .get()
                .is_some_and(|input| input.restore_mode)
            {
                self.sync_mode_from_server();
            } else {
                self.report_mode();
            }
        }
        connected
    }

    /// 后台失焦且无组句超过 [`super::IDLE_PIPE_DISCONNECT`] 时主动关闭管道连接，避免常驻闲置线程。
    pub(super) fn maybe_sleep_idle_pipe(&self) {
        if self.shared.foreground() || self.shared.composing() {
            return;
        }
        if self.engine.borrow().is_some()
            && self
                .unfocused_since
                .get()
                .is_some_and(|at| at.elapsed() >= super::IDLE_PIPE_DISCONNECT)
        {
            log("idle pipe sleep (unfocused >= 60s), closing server connection");
            self.disconnect();
        }
    }

    /// 当首次拿到真实文档上下文或焦点代次变化后、发键前重新绑定 `SessionKey`（`P0-2`）。
    pub(super) fn sync_session_key_if_needed(
        &self,
        client: &mut EngineClient<crate::client::pipe::PipeStream>,
    ) {
        let key = self.shared.session_key();
        if !key.is_valid() || self.synced_session_key.get() == key {
            return;
        }
        let token = self.shared.ensure_resume_token();
        if client.set_session_key(key, token).is_ok() {
            self.synced_session_key.set(key);
        }
    }

    /// 转发失败后断开，下一键重连。
    pub(super) fn disconnect(&self) {
        *self.engine.borrow_mut() = None;
        self.synced_session_key
            .set(yiime_ipc::protocol::SessionKey::default());
        self.last_connect_failure.set(None);
        self.shared.end_composing();
    }
}
