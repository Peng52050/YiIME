//! 轮询定时器：组句期间每隔一小段时间向 Server 拉一次异步结果（云端候选 / 整句补全）；
//! 没在组句、本线程在前台时，隔几拍向 Server 取一次全局中英模式（别的应用、悬浮状态条可能切过），顺带看任务栏深浅变没变。
//! 云端结果几百毫秒后才回，那时往往没有新按键来「顺手收一次」，所以在 TSF 线程上挂一个 `WM_TIMER`；
//! 传输仍是一问一答。定时器挂在隐藏的消息窗口上，与按键同在 STA 消息泵上跑。回调上下文在 [`context`]。
//! 鼠标点候选窗口上屏的文本也是这样拉回来的（Server 不能直接写文档），拉到就开编辑会话写进去。

mod context;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::mem::ManuallyDrop;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClassNameW, GetForegroundWindow,
    GetWindowThreadProcessId, HWND_MESSAGE, KillTimer, SetTimer, WINDOW_EX_STYLE, WINDOW_STYLE,
    WM_TIMER, WNDCLASSEXW,
};
use windows::core::{PCWSTR, Result, w};

use yiime_ipc::protocol::Frame;

use self::context::PollContext;
use super::composition::{Shared, preedit_string};
use super::edit::request_update;
use super::log::log;
use super::service::SharedClient;
use super::window_class::WindowClass;

const CLASS_NAME: PCWSTR = w!("YimaPollWindow");
static CLASS: WindowClass = WindowClass::new();

const TIMER_ID: usize = 1;
const INTERVAL_MS: u32 = 80;

/// `YiBus v5` 事件驱动提交唤醒消息（`WM_APP + 0x51`，`WBU.5`）：
/// 服务端通过 `PostMessageW` 直推时可立即收帧，无需等待 80ms 定时器节拍。
pub(crate) const WM_YI_BUS_COMMIT: u32 = 0x8000 + 0x51;

/// 没在组句时每几拍问一次状态条的切模式请求（320 ms 一次，点了状态条肉眼看不出延迟）。
/// 按键行为设置（切换键、内置英文模式）也跟着这一拍取回，所以设置改完同样是约 320 ms 生效。
const MODE_SYNC_EVERY: u32 = 4;

thread_local! {
    /// 本线程活着的定时器：消息窗口 → 回调上下文。查不到（已析构）就忽略这一拍。
    /// 上下文里有 TSF 对象，应用退出时不析构，理由同 `service` 的 `ACTIVE`。
    static TIMERS: ManuallyDrop<RefCell<HashMap<isize, Rc<PollContext>>>> =
        ManuallyDrop::new(RefCell::new(HashMap::new()));
}

/// 承载轮询定时器的隐藏消息窗口；`Drop` 里停表、销毁窗口、注销上下文。
pub(crate) struct PollTimer {
    hwnd: HWND,
    active: Cell<bool>,
    event_driven: Cell<bool>,
}

impl PollTimer {
    /// 失败返回 `Err`，调用方降级为只在按键时收云结果；初始空闲时不启动 80ms 定时器。
    pub(crate) fn new(engine: SharedClient, shared: Rc<Shared>, client_id: u32) -> Result<Self> {
        CLASS.ensure(|| WNDCLASSEXW {
            lpfnWndProc: Some(wndproc),
            hInstance: super::dll_instance(),
            lpszClassName: CLASS_NAME,
            ..Default::default()
        })?;
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                CLASS_NAME,
                w!(""),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                Some(super::dll_instance()),
                None,
            )?
        };
        let timer = Self {
            hwnd,
            active: Cell::new(false),
            event_driven: Cell::new(false),
        };
        TIMERS.with(|timers| {
            timers.borrow_mut().insert(
                hwnd.0 as isize,
                Rc::new(PollContext {
                    engine,
                    shared,
                    ticks: Cell::new(0),
                    client_id,
                    consecutive_timeouts: Cell::new(0),
                    visible_state: RefCell::new(
                        crate::com::visible_state::VisibleStateReader::default(),
                    ),
                    last_async_seq: Cell::new(0),
                    last_settings_seq: Cell::new(0),
                }),
            )
        });
        Ok(timer)
    }

    /// 仅在组句/翻译/待定 Shift 时启用 80ms 定时器，空闲或已进入事件直推模式时 `KillTimer` 避免空转唤醒。
    pub(crate) fn sync_active(&self, active: bool) {
        let want_timer = active && !self.event_driven.get();
        if self.active.get() == want_timer {
            return;
        }
        if want_timer {
            if unsafe { SetTimer(Some(self.hwnd), TIMER_ID, INTERVAL_MS, None) } != 0 {
                self.active.set(true);
            }
        } else {
            unsafe {
                let _ = KillTimer(Some(self.hwnd), TIMER_ID);
            }
            self.active.set(false);
        }
    }

    /// 切换 `YiBus v5` 事件直推模式（开启后停用高频 `WM_TIMER` 轮询，由 `WM_YI_BUS_COMMIT` 驱动）。
    #[allow(dead_code)]
    pub(crate) fn set_event_driven(&self, on: bool) {
        self.event_driven.set(on);
        if on && self.active.get() {
            unsafe {
                let _ = KillTimer(Some(self.hwnd), TIMER_ID);
            }
            self.active.set(false);
        }
    }

    /// 当前消息窗口句柄（供 `YiBus v5` 事件通知注册 `PostMessageW` 目标）。
    #[allow(dead_code)]
    pub(crate) fn hwnd(&self) -> HWND {
        self.hwnd
    }
}

impl Drop for PollTimer {
    fn drop(&mut self) {
        TIMERS.with(|timers| timers.borrow_mut().remove(&(self.hwnd.0 as isize)));
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TIMER_ID);
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_TIMER || msg == WM_YI_BUS_COMMIT {
        // 先 clone 出来放开表的借用。
        let context = TIMERS.with(|timers| timers.borrow().get(&(hwnd.0 as isize)).cloned());
        if let Some(context) = context {
            // 从消息泵调进来：panic 不能越过 FFI。
            let _ = catch_unwind(AssertUnwindSafe(|| poll_once(&context)));
        }
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// 组句期轮询错误处置策略：偶发 I/O 超时只跳过本拍，连续超时达到上限或真实断管才断开重连并收口组句。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PollErrorAction {
    SkipTick,
    DisconnectAndReset,
}

const MAX_CONSECUTIVE_POLL_TIMEOUTS: u32 = 3;

fn classify_poll_error(is_timeout: bool, consecutive_timeouts: u32) -> PollErrorAction {
    if is_timeout && consecutive_timeouts < MAX_CONSECUTIVE_POLL_TIMEOUTS {
        PollErrorAction::SkipTick
    } else {
        PollErrorAction::DisconnectAndReset
    }
}

fn is_poll_timeout(error: &crate::error::ClientError) -> bool {
    matches!(
        error,
        crate::error::ClientError::Codec(yiime_ipc::protocol::CodecError::Io(io_err))
            if io_err.kind() == std::io::ErrorKind::TimedOut
    )
}

/// 组句中或翻译评审中拉云结果；否则前台时隔几拍问一次切模式（顺路取回按键行为设置）。引擎正被按键处理借用时跳过这一拍；偶发超时不断管。
fn poll_once(context: &PollContext) {
    super::service::on_shift_tick();
    let tick = context.ticks.get().wrapping_add(1);
    context.ticks.set(tick);
    // WBP.2: 若微失焦宽限期（120ms）真正到期，统一经单一 expire_and_flush 入口原子落定并收场。
    if context.shared.focus_expire_grace(std::time::Instant::now()) {
        super::service::on_focus_grace_expired();
        return;
    }
    // FW-02: 若上拍 RequestEditSession 被宿主同步拒锁，在 STA 定时器拍内主动泵出 RetryPending 队列。
    if let Some(last_ctx) = context.shared.last_context() {
        super::edit::retry_pending(
            &last_ctx,
            context.client_id,
            context.engine.clone(),
            context.shared.clone(),
        );
    }
    let translating = context.shared.translating();
    if !context.shared.composing() && !translating {
        context.consecutive_timeouts.set(0);
        if tick.is_multiple_of(MODE_SYNC_EVERY) && in_foreground(context) {
            super::service::on_theme_tick();
            sync_mode(context);
        }
        super::service::on_composing_keys_changed();
        return;
    }
    // 无在飞异步重排/云联想时放宽组句期轮询至 160ms（兼顾鼠标点选上屏），有在飞任务时保持 80ms。
    if !translating && !context.shared.async_pending() && !tick.is_multiple_of(2) {
        return;
    }
    // WBC.2：先读 64B 共享内存信号总线，若服务端未产出新异步帧且无待上屏点击则零 IPC 跳过本拍。
    if !translating && let Some(snap) = context.visible_state.borrow_mut().read() {
        let has_click = snap.has_extra_flag(yiime_ipc::EXTRA_FLAG_CLICK_COMMIT_PENDING);
        if !has_click && snap.async_frame_seq == context.last_async_seq.get() {
            if snap.settings_seq != context.last_settings_seq.get() {
                context.last_settings_seq.set(snap.settings_seq);
                sync_mode(context);
            }
            return;
        }
        context.last_async_seq.set(snap.async_frame_seq);
    }
    let Ok(mut guard) = context.engine.try_borrow_mut() else {
        return;
    };
    let Some(client) = guard.as_mut() else {
        return;
    };
    let prev_timeout = client.stream().set_io_timeout_ms(120);
    let reply = client.poll();
    client.stream().set_io_timeout_ms(prev_timeout);
    match reply {
        Ok((frame, Some(commit), caret)) => {
            context.consecutive_timeouts.set(0);
            drop(guard);
            commit_clicked(context, &frame, commit, caret);
        }
        Ok((frame, None, _)) => {
            context.consecutive_timeouts.set(0);
            context
                .shared
                .candidate_list()
                .show(&frame, context.shared.last_context().as_ref());
            // 轮询送来的新帧（云联想补词、整句重排）：进程内候选窗原地重画一次。
            context.shared.set_last_frame(&frame);
            context.shared.refresh_remote();
            if frame.symbol_panel {
                drop(guard);
                context.shared.follow_frame(&frame);
                follow_inline_preedit(context, &frame);
                return;
            }
            if frame.preedit_mode.shows_lead_inline() && !frame.is_empty() {
                drop(guard);
                context.shared.follow_frame(&frame);
                follow_inline_preedit(context, &frame);
                return;
            }
            // 翻译评审时回空帧 = 翻译已在 Server 侧结束（云端没给译文）。
            if translating && frame.is_empty() {
                drop(guard);
                context.shared.set_translating(false);
                context.shared.hide_candidates();
            } else if frame.is_empty() && !context.shared.has_composition() {
                // 没在组句时打开的符号面板被鼠标关掉了：文档里没有组句要收，回到没在组句
                context.shared.set_composing(false);
            }
        }
        Err(error) => {
            let timeout = is_poll_timeout(&error);
            let next_timeouts = if timeout {
                context.consecutive_timeouts.get().saturating_add(1)
            } else {
                MAX_CONSECUTIVE_POLL_TIMEOUTS
            };
            match classify_poll_error(timeout, next_timeouts) {
                PollErrorAction::SkipTick => {
                    context.consecutive_timeouts.set(next_timeouts);
                    log(&format!(
                        "轮询瞬时超时（第 {next_timeouts}/{MAX_CONSECUTIVE_POLL_TIMEOUTS} 次），保留连接与当前组句: {error}"
                    ));
                }
                PollErrorAction::DisconnectAndReset => {
                    context.consecutive_timeouts.set(0);
                    log(&format!(
                        "轮询失败，断开并在下一键重连（安全降级，不直塞 raw preedit）: {error}"
                    ));
                    *guard = None;
                    drop(guard);
                    // WBK.3 / M-02: 严禁在超时/断连时把 raw preedit 直塞宿主文档造成提前乱码上屏。
                    context.shared.end_composing();
                }
            }
        }
    }
}

/// 符号面板翻译组译文或内嵌/盲打模式异步重排换首选后，同步刷新宿主文档行内文本（避免所见非所上）。
fn follow_inline_preedit(context: &PollContext, frame: &Frame) {
    let preedit = if frame.preedit_mode.inline() {
        preedit_string(frame)
    } else {
        String::new()
    };
    if preedit == context.shared.preedit() {
        return;
    }
    let Some(document) = context.shared.last_context() else {
        return;
    };
    if let Err(error) = request_update(
        &document,
        context.client_id,
        context.engine.clone(),
        context.shared.clone(),
        None,
        preedit,
        None,
    ) {
        log(&format!("inline preedit sync update rejected: {error}"));
    }
}

/// 鼠标点候选窗口上屏：与按键结果一样经异步编辑会话写进文档，剩下的拼音接着组句。
fn commit_clicked(
    context: &PollContext,
    frame: &Frame,
    commit: String,
    caret: Option<yiime_ipc::protocol::CaretEdit>,
) {
    let Some(document) = context.shared.last_context() else {
        log(&format!(
            "clicked commit has no context, dropped {} chars",
            commit.chars().count()
        ));
        return;
    };
    // 「只在候选窗口」模式应用里不放行内拼音，与按键路径一致
    let preedit = if frame.preedit_mode.inline() {
        preedit_string(frame)
    } else {
        String::new()
    };
    context.shared.note_committed(&commit);
    context.shared.follow_frame(frame);
    context
        .shared
        .candidate_list()
        .show(frame, context.shared.last_context().as_ref());
    context.shared.refresh_remote();
    if !context.shared.is_private() {
        log(&format!(
            "clicked commit: {} chars, preedit_len={}",
            commit.chars().count(),
            preedit.chars().count()
        ));
    }
    if let Err(error) = request_update(
        &document,
        context.client_id,
        context.engine.clone(),
        context.shared.clone(),
        Some(commit),
        preedit,
        caret,
    ) {
        log(&format!(
            "edit session for the clicked commit was rejected: {error}"
        ));
    }
}

/// 本进程是不是在前台：当场看前台窗口属于谁，不只信线程焦点标记（后台进程的标记可能一直不清，
/// 它来取模式会让 Server 以为逸码仍是当前输入法）。UWP 应用的前台窗口在 ApplicationFrameHost 进程，那时退回看标记。
fn in_foreground(context: &PollContext) -> bool {
    let window = unsafe { GetForegroundWindow() };
    if window.is_invalid() {
        return false;
    }
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    pid == unsafe { GetCurrentProcessId() } || (is_uwp_frame(window) && context.shared.foreground())
}

/// UWP 应用的框架窗口（类名 `ApplicationFrameWindow`）。
fn is_uwp_frame(window: HWND) -> bool {
    let mut name = [0u16; 32];
    let len = unsafe { GetClassNameW(window, &mut name) };
    usize::try_from(len)
        .is_ok_and(|len| String::from_utf16_lossy(&name[..len]) == "ApplicationFrameWindow")
}

/// 取一次全局中英模式，顺路取回 Server 下发的按键行为设置。切模式要落定组句、会借引擎，
/// 所以先放掉借用再切。
fn sync_mode(context: &PollContext) {
    let Ok(mut guard) = context.engine.try_borrow_mut() else {
        return;
    };
    let Some(client) = guard.as_mut() else {
        // 没连着（Server 起得晚 / 重启过）：不等下一键，这一拍就补连（自带退避）。
        drop(guard);
        super::service::on_reconnect_tick();
        return;
    };
    let prev_timeout = client.stream().set_io_timeout_ms(150);
    let res = client.sync_mode();
    client.stream().set_io_timeout_ms(prev_timeout);
    let reply = match res {
        Ok(reply) => reply,
        Err(error) => {
            log(&format!("同步中英模式失败，断开，下一键重连: {error}"));
            *guard = None;
            return;
        }
    };
    drop(guard);
    // 按键行为设置每一拍都带（DLL 不读配置文件），切换键与内置英文模式开关改完靠它生效。
    super::service::on_input_settings(reply.input);
    super::service::on_indicator_state(reply.indicator);
    if let Some(english) = reply.english {
        super::service::on_mode_sync(english, reply.vietnamese);
    }
}

#[cfg(test)]
mod tests {
    use super::{MAX_CONSECUTIVE_POLL_TIMEOUTS, PollErrorAction, classify_poll_error};

    #[test]
    fn transient_poll_timeouts_skip_tick_without_disconnect() {
        assert_eq!(classify_poll_error(true, 1), PollErrorAction::SkipTick);
        assert_eq!(
            classify_poll_error(true, MAX_CONSECUTIVE_POLL_TIMEOUTS - 1),
            PollErrorAction::SkipTick
        );
        assert_eq!(
            classify_poll_error(true, MAX_CONSECUTIVE_POLL_TIMEOUTS),
            PollErrorAction::DisconnectAndReset
        );
        assert_eq!(
            classify_poll_error(false, 1),
            PollErrorAction::DisconnectAndReset
        );
    }
}
