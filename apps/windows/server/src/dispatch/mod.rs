//! 协议分派：把 DLL 发来的 [`ClientMessage`] 交给 Engine，产出回给 DLL 的 [`ServerMessage`]。
//! 消息分派在 `message`，会话在 `session`，组句展示状态在 `composed`，按键在 `key`，
//! 候选窗口输出在 `candidates`，状态条在 `status`，翻译选中文字在 `translate`，配置热加载在 `reload`，
//! 本地整句模型在 `rescore`，形码码表在 `code`，符号面板在 `panel`。

mod candidates;
pub mod clipboard_source;
mod composed;
mod config;
mod key;
mod key_hint;
mod macros;
mod message;
mod mode;
mod panel;
mod reload;
mod rescore;
mod schemes;
mod session;
mod status;
mod trace;
mod translate;
#[cfg(windows)]
mod visible_state;

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use yiime_core::candidate::arrows::Focus;
use yiime_core::{Engine, Grid, TelexComposer};
use yiime_platform::logs::CompositionTrace;
use yiime_platform::protocol::{
    CaretEdit, ClientMessage, Frame, IndicatorState, InputSettings, ScreenRect, ServerMessage,
    SessionId,
};
use yiime_platform::{LocalModelConfig, SchemeSlot};
use yiime_render::Mode;

pub use self::candidates::{
    CandidateMenu, CandidateMouse, CandidateSink, NoopSink, RenderSettings,
};
use self::composed::Composed;
pub use self::config::RouterConfig;
use self::key_hint::KeyHintState;
pub use self::key_hint::{KeyHintContent, KeyHintView};
use self::panel::PanelGrid;
pub use self::panel::{PanelCell, PanelFrame, PanelMouse};
use self::reload::ConfigReload;
pub use self::reload::{DataDirs, apply_engine_settings, attach_cloud};
pub use self::rescore::{ModelDirs, find_model};
use self::rescore::{ModelLoader, ModelReaper, RescoreState};
pub use self::schemes::{find_bundled_reverse, find_bundled_schemes};
use self::session::SessionInfo;
pub use self::status::{
    IndicatorMenu, NoopStatusSink, PopupIconStyle, SchemeMenuItem, StatusEvent, StatusSink,
    StatusView, ToastPosition, TransientPopupKind, TransientPopupView, alpha_for_elapsed,
};
use self::translate::Translation;

/// 学习数据落盘间隔（与 macOS 壳一致）；只在空闲 `tick` 且距离上次落盘满间隔时写入。
const LEARNING_FLUSH_INTERVAL: Duration = Duration::from_secs(60);
const LEARNING_CLOSE_FLUSH_MIN: Duration = Duration::from_secs(5);

/// 同一时刻只有一个应用有键盘焦点，所以一个 Engine 持当前组句；焦点切到别的会话时先清掉上一个的残留。
pub struct Router {
    /// 输入内核，进程内唯一。
    engine: Engine,

    /// 每页候选数 / 云端槽位 / 排布 / 外观 / 翻页键等。
    config: RouterConfig,

    /// 活跃会话及各自的宿主应用。
    sessions: HashMap<SessionId, SessionInfo>,

    /// 当前持有组句的会话。
    focused: Option<SessionId>,

    /// 当前组句的展示状态；没在组句时为 `None`。
    composed: Option<Composed>,

    /// 「翻译选中文字」进行态；与 `composed` 互斥。
    translation: Option<Translation>,

    /// 已发出、等 DLL 回选区的请求号；对不上的 `Selection` 丢弃。
    pending_selection: Option<u64>,

    /// 鼠标点候选窗口上屏、还没交给 DLL 的文本（哪个会话的）：下一拍轮询或下一个键带走。
    clicked: Option<(SessionId, String)>,

    /// 鼠标点候选/符号面板上屏成对符号时需附带的光标编辑。
    clicked_caret: Option<(SessionId, CaretEdit)>,

    /// 「翻译选中文字」请求号计数器。
    selection_seq: u64,

    /// 这一键要 DLL 对文档做的成对符号编辑（#928），随这次 `KeyResult` 带走。
    pending_caret: Option<CaretEdit>,

    /// 整句补全（preedit 右侧、Tab 上屏）；缓冲变化时清空。
    sentence: Option<String>,

    /// 删候选后的屏幕提示，随下一帧下发、下一次按键清。
    notice: Option<String>,

    word_notice: Option<(String, Instant)>,

    /// 当前 `word_notice` 是否来自方案切换提示（Embedded/Blind 模式下也需显示）。
    scheme_switch_toast: bool,

    user_code_undo: Option<yiime_core::CodeWordUndo>,

    /// 用户从菜单发起、正在等待的模型译文生成；第三项是独立输入法指定的目标语言，中文候选为 `None`。
    candidate_translation: Option<(u64, yiime_core::Candidate, Option<yiime_core::Language>)>,

    /// 当前高亮候选在布局里的下标（跨页）。
    highlight: usize,

    /// 横排展开成矩阵时的视口；`None` 是单行。新一轮查询收回单行（与 macOS 壳的 `Session` 一致）。
    grid: Option<Grid>,

    /// 方向键归拼音行还是候选（`arrows::route`）。改拼音时每敲一键都重查，所以跨查询保留，缓冲清空才回到候选。
    focus: Focus,

    /// 这轮查询里动过高亮：动过就不再拿重排结果换掉候选；注音模式数字键动过之后才选词。
    navigated: bool,

    /// 上次把学习数据落盘的时间。
    last_flush: Instant,

    /// 最早允许触发学习数据延后落盘的时间（由消息收口或会话关闭排程，仅在空闲 `tick` 执行）。
    pending_learning_flush: Option<Instant>,

    /// 备份恢复/同步期间暂停学习落盘的截止时间（超时自动恢复，防止内存旧数据覆盖刚恢复的文件）。
    learning_paused_until: Option<Instant>,

    /// 最近一次活跃输入/焦点交互时刻，用于 120s 空闲后执行工作集与字形缓存裁剪。
    last_activity: Instant,
    idle_trimmed: bool,

    /// 配置热加载状态；`None` 表示不热加载。
    reload: Option<ConfigReload>,

    /// 候选窗口输出端；Windows 上由 [`crate::ui`] 注入。
    candidates: Box<dyn CandidateSink>,

    /// 悬浮状态条输出端；Windows 上由 [`crate::ui`] 注入。
    status: Box<dyn StatusSink>,

    /// 当前中英模式（`true` 英文）；按应用记忆时是 `mode_session` 对应的那份。
    english: bool,

    /// 当前是否为越南语第三输入法。
    vietnamese_mode: bool,

    /// 越南语 Simple Telex 当前词。
    vietnamese: TelexComposer,

    /// 越南语输入候选词表。
    vietnamese_words: Option<yiime_dictionary::WordList>,

    /// 越南语候选的中文释义：个人模型译词优先，随包反向词库兜底。
    vietnamese_glossary: Option<yiime_translate::LayeredTranslator>,

    /// 最近同步中英状态的会话，与持有组句的 `focused` 分开，切模式不抢走待上屏的组句。
    mode_session: Option<SessionId>,

    /// 应用 exe 名（小写）到中英状态；会话断开仍保留，Server 重启后清空。
    app_modes: HashMap<String, (bool, bool)>,

    /// 当前输入法是不是逸码：有 DLL 来取模式就是，切成别的输入法或前台切到无逸码窗口后收起。状态条只在这时显示。
    ime_active: bool,

    /// `WCB.1`: 最近一次已处理的用户主动模式切换 `(session, switch_seq)`，防重发双弹同时根治竞态吞弹。
    last_mode_switch: Option<(SessionId, u64)>,

    /// 来自前台逸码 DLL 的活跃消息单调序号（`SyncMode` / `ModeChanged` / `Key` / `Poll` / `Selection`）；
    /// 与 UI 线程共享，用来在切窗宽限期后无竞态地确认新前台是否还在用逸码。
    ime_activity_seq: u64,

    /// 聚焦会话最近报来的光标矩形；云联想异步到达时按它原地重摆候选窗口。
    last_rect: Option<ScreenRect>,

    /// Hook 没有应用内预编辑宿主。
    hook_without_inline_host: bool,

    /// 上次提交给窗口的帧与位置（`Arc` 共享避免每帧双克隆）；鼠标只认可此帧的生成号。
    last_shown: Option<(std::sync::Arc<Frame>, Mode, ScreenRect, Option<KeyHintView>)>,
    candidate_display_generation: u64,

    /// 符号面板当前分类的格子；面板没开时为 `None`。
    panel: Option<PanelGrid>,

    /// 上次显示的面板与光标矩形，没变就不重画；面板没在显示时为 `None`。
    last_panel: Option<(PanelFrame, Option<ScreenRect>)>,

    /// 去哪找本地模型。
    model_dirs: ModelDirs,

    /// 随包的方案目录（启动时找好的，见 [`schemes::find_bundled_schemes`]）；没有为 `None`。
    bundled_schemes: Option<PathBuf>,

    /// 随包内置反查词典目录（`data/reverse/`）；没有为 `None`。
    bundled_reverse: Option<PathBuf>,

    /// 2 字符造词引导键的第一击缓冲（例如 ``"``"`` 的第一下 ``'`'``）。
    pending_word_making: Option<char>,

    /// 装着的形码方案（名字给状态条与主题显示），配置没动它时不重读码表。
    scheme_slot: SchemeSlot,

    /// 进行中的模型加载；加载完接到 Engine 上就清掉。
    model_loader: Option<ModelLoader>,

    /// 后台异步模型 / 推理线程池回收器（`WBX.6`）。
    model_reaper: ModelReaper,

    /// 上次套用的 `[model]`，变了才重载 / 卸载。
    applied_model: LocalModelConfig,

    /// 当前启用模型的目录文件快照：原地更新或补齐模型文件时自动热重载。
    applied_model_stamp: yiime_platform::ModelFilesStamp,

    /// DLL 报来的聚焦会话光标前文：云联想按它带 `before` 上下文。TSF 只读光标前文，
    /// `after` 恒为空；组句结束 / 焦点切换即作废（新的组句 DLL 会再送）。
    surrounding_before: String,

    /// 重排的防抖 / 轮询进行态。
    rescore: RescoreState,

    /// 键位提示「卡住时显示」的进行态。
    key_hint: KeyHintState,

    /// 正在进行的这段组句的按键账；没在组句为 `None`。
    trace: Option<CompositionTrace>,

    /// 最近 64 键轻量隐私脱敏环形诊断缓冲（排查吞键路径与耗时尖刺）。
    key_trace: trace::KeyTraceRing,

    /// 最近一次非空上屏文本，供 `{重复上屏}` / `{repeat}` 动态宏展开。
    last_committed: Option<String>,

    /// 公共反查库（`user/reverse/*.ymrev`）缓存：按 `(文件路径, 字节长, 修改时间戳)` 避免配置热重载时重复读盘。
    reverse_cache: HashMap<PathBuf, (u64, u64, std::sync::Arc<yiime_core::ReverseTable>)>,

    /// 本机零文本「个人输入效率看板」统计（`user/profile_stats.json`，跳过密码/无痕态，空闲落盘）。
    profile_stats: Option<(
        PathBuf,
        yiime_platform::profile_stats::ProfileStatsStore,
        bool,
    )>,

    /// 切换方案 / 顶功模式后标记当帧需随 `KeyResult` 下发最新 `InputSettings`（消灭 TSF 250ms 盲窗，`WAX.2`）。
    pending_input_sync: bool,

    /// 64B 共享信号总线单调序号（`WBC.2`：异步重排/云联想/点选提交时递增 `async_frame_seq`，设置变更递增 `settings_seq`）。
    async_frame_seq: u32,
    settings_seq: u32,
    server_alive_tick: u16,

    /// `WBX.1` / `WBX.2`: 方案切换世代号、服务实例 ID 与最近双方案记忆（供 `recent-2` 闪切）。
    scheme_epoch: u64,
    server_instance: u64,
    recent_schemes: [Option<String>; 2],

    /// 管道异常断开时按会话隔离暂存的活跃组句快照（`WBD.1`：上限 8 条、TTL 500ms，
    /// 须验明 `resume_token` + `app` + `scheme_id` + 隐私兼容后才续接，绝不被其他连接 `OpenSession` 破坏）。
    parked_sessions: Vec<session::ParkedComposition>,

    /// 组句代次与不可丢失上屏账本（`WBD.2` / `WBK.1`：上限 32 条，待前端 `CommitAck` 回收 + `commit_id: u128` 幂等去重）。
    comp_gen: u64,
    commit_seq: u64,
    commit_journal: std::collections::VecDeque<(u64, String)>,
    acked_commit_ids: std::collections::VecDeque<u128>,

    /// 不可变表驱动 6 级键位映射（`WAX.1`：切方案原子替换，L2 编码键铁律不被 L4 抢占）。
    compiled_keymap: std::sync::Arc<yiime_core::CompiledKeymap>,

    /// 零拷贝 LRU-2 热方案多词库整包缓存（`WAX.7` / `WAZ.12`：切走整包移入槽位，切回 `< 0.1 ms` 零读盘）。
    scheme_dict_lru: std::collections::VecDeque<(Vec<PathBuf>, Vec<yiime_dictionary::Dictionary>)>,
    /// WBR.5 / D01: 每份热缓存词库包的内容指纹（长度 + mtime + 首尾 64B 哈希），替换同名同长表即刻失效。
    scheme_dict_stamps: std::collections::HashMap<Vec<PathBuf>, Vec<u64>>,
    active_scheme_lexicon_paths: Vec<PathBuf>,

    /// 64 字节跨进程共享可见状态页写入端（`WAX.2`：供 TSF `OnTestKeyDown` 0ms 查 `EatBitmap`）。
    #[cfg(windows)]
    visible_state: Option<visible_state::VisibleStateWriter>,
}

impl Router {
    pub fn new(mut engine: Engine, config: RouterConfig) -> Self {
        let english = config.english_mode && config.default_english;
        engine.set_pair_punctuation(config.pair_punctuation, config.english_pair_punctuation);
        engine.set_pair_rules(config.pair_disabled.clone(), config.pair_custom.clone());
        Self {
            engine,
            config: RouterConfig {
                page_size: config.page_size.max(1),
                ..config
            },
            sessions: HashMap::new(),
            focused: None,
            composed: None,
            translation: None,
            pending_selection: None,
            clicked: None,
            clicked_caret: None,
            selection_seq: 0,
            pending_caret: None,
            sentence: None,
            notice: None,
            word_notice: None,
            scheme_switch_toast: false,
            user_code_undo: None,
            candidate_translation: None,
            highlight: 0,
            grid: None,
            focus: Focus::default(),
            navigated: false,
            last_flush: Instant::now(),
            pending_learning_flush: None,
            learning_paused_until: None,
            reload: None,
            candidates: Box::new(NoopSink),
            status: Box::new(NoopStatusSink),
            english,
            vietnamese_mode: false,
            vietnamese: TelexComposer::default(),
            vietnamese_words: None,
            vietnamese_glossary: None,
            mode_session: None,
            app_modes: HashMap::new(),
            ime_active: false,
            last_mode_switch: None,
            ime_activity_seq: 0,
            last_rect: None,
            hook_without_inline_host: false,
            last_shown: None,
            candidate_display_generation: 0,
            panel: None,
            last_panel: None,
            trace: None,
            key_trace: trace::KeyTraceRing::default(),
            model_dirs: ModelDirs::default(),
            bundled_schemes: None,
            bundled_reverse: None,
            pending_word_making: None,
            scheme_slot: SchemeSlot::default(),
            model_loader: None,
            model_reaper: ModelReaper::default(),
            applied_model: LocalModelConfig::default(),
            applied_model_stamp: Vec::new(),
            surrounding_before: String::new(),
            rescore: RescoreState::default(),
            key_hint: KeyHintState::default(),
            last_committed: None,
            reverse_cache: HashMap::new(),
            profile_stats: None,
            last_activity: Instant::now(),
            idle_trimmed: false,
            pending_input_sync: false,
            async_frame_seq: 0,
            settings_seq: 0,
            server_alive_tick: 0,
            scheme_epoch: 1,
            server_instance: Self::generate_server_instance_id(),
            recent_schemes: [None, None],
            parked_sessions: Vec::new(),
            comp_gen: 0,
            commit_seq: 0,
            commit_journal: std::collections::VecDeque::with_capacity(32),
            acked_commit_ids: std::collections::VecDeque::with_capacity(64),
            compiled_keymap: std::sync::Arc::new(yiime_core::CompiledKeymap::compile(
                &yiime_core::KeymapSpec {
                    page_keys: Some(config.page_keys),
                    extra_page_keys: yiime_platform::PAGE_KEY_OPTIONS
                        .iter()
                        .filter(|pair| config.extra_page_keys.contains(pair))
                        .filter_map(|pair| {
                            let mut chars = pair.chars();
                            Some((chars.next()?, chars.next()?))
                        })
                        .collect(),
                    select_second: config.quick_select.second,
                    select_third: config.quick_select.third,
                    pick_char_pair: config.pick_char_pair,
                    punct_commits: config.punct_commits,
                    ..yiime_core::KeymapSpec::default()
                },
            )),
            scheme_dict_lru: std::collections::VecDeque::with_capacity(2),
            scheme_dict_stamps: std::collections::HashMap::new(),
            active_scheme_lexicon_paths: Vec::new(),
            #[cfg(windows)]
            visible_state: visible_state::VisibleStateWriter::create(),
        }
    }

    pub(in crate::dispatch) fn mark_input_settings_dirty(&mut self) {
        self.pending_input_sync = true;
        self.settings_seq = self.settings_seq.wrapping_add(1);
        self.publish_visible_state();
    }

    pub(in crate::dispatch) fn bump_async_frame_seq(&mut self) {
        self.async_frame_seq = self.async_frame_seq.wrapping_add(1);
        self.publish_visible_state();
    }

    /// 管道异常断开：若当前聚焦会话正处于组句态，将其快照隔离存入 `parked_sessions`（TTL 500ms），
    /// 并立即清理当前 `focused`，避免其他连接抢先 `OpenSession` 时销毁或跨窗劫持（`WBD.1`）。
    pub fn park_session(&mut self, session: SessionId) {
        let info = self.sessions.remove(&session);
        if self.mode_session == Some(session) {
            self.mode_session = None;
        }
        let composing = !self.engine.composition().is_empty() || !self.vietnamese.is_empty();
        if self.focused == Some(session) && composing {
            let now = Instant::now();
            self.expire_parked_focus(now);
            let app = info.as_ref().and_then(|i| i.app.clone());
            let resume_token = info.as_ref().map_or(0, |i| i.resume_token);
            let session_key = info.as_ref().and_then(|i| i.session_key);
            let privacy = info
                .as_ref()
                .map_or(yiime_core::InputPrivacy::Password, |i| i.privacy);
            let raw_keys = if !self.vietnamese.is_empty() {
                self.vietnamese.raw().to_owned()
            } else {
                self.engine.composition().text().to_owned()
            };
            let is_vietnamese = !self.vietnamese.is_empty();
            let clicked = self.take_clicked(session);
            let clicked_caret = self.take_clicked_caret(session);
            if self.parked_sessions.len() >= session::MAX_PARKED_SESSIONS {
                self.parked_sessions.remove(0);
            }
            self.parked_sessions.push(session::ParkedComposition {
                app,
                resume_token,
                session_key,
                privacy,
                scheme_id: self.active_primary_scheme().canonical_key(),
                raw_keys,
                is_vietnamese,
                clicked,
                clicked_caret,
                deadline: now + Duration::from_millis(500),
            });
            self.reset_composition();
            self.focused = None;
            tracing::debug!(?session, resume_token, "管道断开，组句快照隔离暂存 500ms");
            self.publish_visible_state();
            return;
        }
        let _ = self.take_clicked(session);
        let _ = self.take_clicked_caret(session);
        if self.focused == Some(session) {
            self.reset_composition();
            self.focused = None;
        }
        self.schedule_learning_flush(LEARNING_CLOSE_FLUSH_MIN);
    }

    pub(in crate::dispatch) fn expire_parked_focus(&mut self, now: Instant) {
        let before = self.parked_sessions.len();
        self.parked_sessions.retain(|entry| now < entry.deadline);
        if self.parked_sessions.len() != before {
            self.schedule_learning_flush(LEARNING_CLOSE_FLUSH_MIN);
            self.publish_visible_state();
        }
    }

    /// 推送当前可见状态标志、短标、`EatBitmap` 与信号总线至 64B 共享内存页（`WAX.2` / `WBC.2`）。
    pub(in crate::dispatch) fn publish_visible_state(&mut self) {
        #[cfg(windows)]
        {
            if self.visible_state.is_none() {
                return;
            }
            let mut flags = 0u32;
            if self.english {
                flags |= yiime_platform::visible_state::FLAG_ENGLISH;
            }
            if self.engine.full_width_punctuation() {
                flags |= yiime_platform::visible_state::FLAG_CHINESE_PUNCT;
            }
            if self.full_width_for(self.english) {
                flags |= yiime_platform::visible_state::FLAG_FULL_WIDTH;
            }
            if self.engine.traditional() != yiime_core::TraditionalVariant::Off {
                flags |= yiime_platform::visible_state::FLAG_TRADITIONAL;
            }
            if self.vietnamese_mode {
                flags |= yiime_platform::visible_state::FLAG_VIETNAMESE;
            }
            if self.config.log_level.enables_tsf() {
                flags |= yiime_platform::visible_state::FLAG_TSF_LOG;
            }
            let mut extra_flags = 0u32;
            if self.update_available() {
                extra_flags |= yiime_platform::visible_state::EXTRA_FLAG_UPDATE_AVAILABLE;
            }
            if self.clicked.is_some() {
                extra_flags |= yiime_platform::visible_state::EXTRA_FLAG_CLICK_COMMIT_PENDING;
            }
            if self.engine.has_recent_commits() {
                extra_flags |= yiime_platform::visible_state::EXTRA_FLAG_HAS_RECENT_COMMITS;
            }
            let active_comp_len = if !self.vietnamese.is_empty() {
                self.vietnamese.raw().len().min(u16::MAX as usize) as u16
            } else {
                self.engine
                    .composition()
                    .text()
                    .len()
                    .min(u16::MAX as usize) as u16
            };
            let badge = self.scheme_name();
            let (eat_lo, eat_hi) = self.compiled_keymap.eat_bitmap();
            let (comp_lo, comp_hi) = self.compiled_keymap.composing_bitmap();
            let active_family = self.compiled_keymap.family().as_u8();
            let punct_policy = self.compiled_keymap.punct_policy().as_u8();
            let async_seq = self.async_frame_seq;
            let settings_seq = self.settings_seq;
            let alive_tick = self.server_alive_tick;
            if let Some(writer) = &mut self.visible_state {
                writer.publish(
                    flags,
                    &badge,
                    eat_lo,
                    eat_hi,
                    comp_lo,
                    comp_hi,
                    active_family,
                    punct_policy,
                    async_seq,
                    settings_seq,
                    active_comp_len,
                    alive_tick,
                    extra_flags,
                );
            }
        }
    }

    /// 按当前引擎方案家族与 `Config` 重编不可变 `Arc<CompiledKeymap>` 并同步至共享内存页（`WAX.1` / `WBT.5`）。
    pub fn rebuild_compiled_keymap(&mut self, config: &yiime_platform::Config) {
        let contract = self.engine.alphabet_contract();
        let family = contract.family;
        let code_keys = contract.extra_keys_vec();
        let initial_keys: Vec<char> = contract
            .initials
            .chars()
            .filter(|c| !c.is_ascii_alphabetic())
            .collect();
        // WBI.8: 统一从 to_core_settings().active_prefixes() 读取已启用的全 5 路反查起手键（含大写 ASCII），
        // 彻底杜绝关闭总开关/子开关后 EatBitmap 仍继续吃键的泄漏问题。
        let mut reverse_starts = Vec::new();
        let rev_settings = config.reverse_lookup.to_core_settings();
        for prefix in rev_settings.active_prefixes() {
            if let Some(ch) = prefix.chars().next()
                && ch.is_ascii()
                && !reverse_starts.contains(&ch)
            {
                reverse_starts.push(ch);
            }
        }
        let mut extra_page_keys = Vec::new();
        for pair in yiime_platform::PAGE_KEY_OPTIONS {
            if self.config.extra_page_keys.contains(pair) {
                let mut chars = pair.chars();
                if let (Some(a), Some(b)) = (chars.next(), chars.next()) {
                    extra_page_keys.push((a, b));
                }
            }
        }
        let punct_policy = if self.config.punct_commits {
            self.config.punct_commit_policy
        } else {
            yiime_core::PunctCommitPolicy::RawFallback
        };
        let compiled = yiime_core::CompiledKeymap::compile_with_shape_mix_tier(
            &yiime_core::KeymapSpec {
                scheme_label: self.scheme_name(),
                family,
                code_keys,
                initial_keys,
                reverse_starts,
                // WBD.9 (K1): 优先使用方案覆写后的有效辅码触发键，避免编译表与运行时键位分叉。
                aux_trigger: ((config.aux_code.enabled || !self.engine.aux_codes().is_empty())
                    && self.engine.aux_enabled())
                .then_some(self.config.aux_code_key),
                separator: contract.delimiter.chars().next(),
                symbol_guide: config.general.symbol_guide_key.trim().chars().next(),
                word_make: config.general.word_making_key(),
                page_keys: Some(self.config.page_keys),
                extra_page_keys,
                select_second: self.config.quick_select.second,
                select_third: self.config.quick_select.third,
                pick_char_pair: self.config.pick_char_pair,
                punct_commits: self.config.punct_commits,
                punct_policy,
            },
            self.engine.shape_mix_tier(),
        );
        self.compiled_keymap = std::sync::Arc::new(compiled);
        self.publish_visible_state();
    }

    /// Hook 不提供行内宿主；保留界面设置，内嵌模式在候选窗保留首选，盲打始终不显示。
    pub fn set_hook_without_inline_host(&mut self) {
        self.hook_without_inline_host = true;
    }

    /// 展开动态宏（日期、时间、重复上屏等）并记录最近一次上屏结果。
    pub(super) fn finalize_commit(&mut self, raw: String) -> Option<String> {
        if raw.is_empty() {
            return None;
        }
        let remembered = if self.is_private() {
            None
        } else {
            self.last_committed.as_deref()
        };
        let expanded = macros::expand_macros(&raw, remembered);
        if !self.is_private() && !expanded.is_empty() && !macros::is_repeat_macro(&raw) {
            self.last_committed = Some(expanded.clone());
            self.record_profile_commit(&expanded);
        }
        (!expanded.is_empty()).then_some(expanded)
    }

    fn record_profile_commit(&mut self, text: &str) {
        let han = text
            .chars()
            .filter(|c| ('\u{4E00}'..='\u{9FFF}').contains(c))
            .count() as u64;
        let latin = text
            .split_whitespace()
            .filter(|tok| tok.chars().all(|c| c.is_ascii_alphanumeric()))
            .count() as u64;
        if han == 0 && latin == 0 {
            return;
        }
        if self.profile_stats.is_none()
            && let Some(dirs) = yiime_platform::dirs::user_dirs()
        {
            let path = dirs.root().join("profile_stats.json");
            let store = yiime_platform::profile_stats::ProfileStatsStore::load(&path);
            self.profile_stats = Some((path, store, false));
        }
        if let Some((_, store, dirty)) = &mut self.profile_stats {
            let now = macros::now_local();
            let today = format!("{:04}-{:02}-{:02}", now.year, now.month, now.day);
            let latency_ms = self.engine.last_trace().total_us / 1000;
            store.record_commit(&today, han, latin, latency_ms);
            *dirty = true;
        }
    }

    /// 下发给 DLL 的按键行为设置：`OpenSession` 的回包带一次，之后每拍 `SyncMode` 也跟着走，
    /// 所以 DLL 不用自己读配置文件，配置改了也不用重开会话。英文候选按这个会话的应用算。
    pub(super) fn input_settings(&self, session: SessionId) -> InputSettings {
        let app = self
            .sessions
            .get(&session)
            .and_then(|info| info.app.as_deref());
        InputSettings {
            toggle_punctuation: self.config.toggle_punctuation,
            switch_mode: self.config.switch_mode,
            english_mode: self.config.english_mode,
            double_shift_input: self.config.double_shift_input,
            shift_letter_compose: self.config.shift_letter_compose,
            restore_mode: self.config.default_english || self.config.remember_mode_per_app,
            toggle_traditional: self.config.toggle_traditional,
            english_candidates: self.config.english_candidates_in(app),
            predict: (self.config.cloud_enabled && self.engine.prediction_enabled())
                .then_some(self.config.predict)
                .flatten(),
            pronounce: self.config.pronounce,
            show_english_pronunciation: self.config.show_english_pronunciation,
            single_chars: self.config.single_chars,
            next_word: self.config.next_word,
            sequence_forward: self.config.sequence_forward,
            sequence_backward: self.config.sequence_backward,
            sequence_reset: self.config.sequence_reset,
            sequence_pin: self.config.sequence_pin,
            charset_filter: self.config.charset_filter,
            syllable_jump: self.config.syllable_jump,
            // 系统界面宿主里那扇 TSF 进程内候选窗由 DLL 自己画，字号 / 字重 / 动画只能由 Server 告诉它。
            candidate_font_size: self.config.font_sizes.0,
            annotation_font_size: self.config.font_sizes.1,
            candidate_weight: self.config.candidate_weight,
            reverse_above: self.config.reverse_above,
            tsf_log: self.config.log_level.enables_tsf(),
            zhuyin: self.config.zhuyin,
            commit_make_word: self.config.commit_make_word,
            word_making_key: self.config.word_making_key,
            toggle_tips: self.config.super_tips.toggle_shortcut,
            toggle_ding_mode: self.ding_toggle_shortcut(),
            delete_user_code_word: self.config.delete_user_code_word,
            switch_scheme: self.config.switch_scheme,
            switch_scheme_prev: self.config.switch_scheme_prev,
            switch_scheme_back: self.config.switch_scheme_back,
            toggle_status_bar: self.config.toggle_status_bar,
            pick_char: self.config.pick_char,
            translate_selection: self.config.translate_selection,
            translate_panel: self.config.translate_panel,
            passthrough_fullscreen_games: self.config.apps.passthrough_fullscreen_games,
            scheme_epoch: self.scheme_epoch,
            server_instance: self.server_instance,
        }
    }

    /// 任务栏图标右键菜单打勾用的开关状态与动态中文徽章，随 `ModeSync` 每一拍下发。
    pub(super) fn indicator_state(&self) -> IndicatorState {
        let mut state = IndicatorState {
            full_width_punctuation: self.config.full_width,
            english_full_width_punctuation: self.config.english_full_width,
            status_bar: self.config.status_enabled,
            update_available: self.update_available(),
            symbol_panel: self.panel_open(),
            badge_utf8: [0u8; 16],
            badge_len: 0,
        };
        if !self.config.status_bar.taskbar_scheme_badge {
            state.set_badge("中");
            return state;
        }
        let scheme_label = self.scheme_slot.scheme_label(self.config.scheme);
        let fallback = scheme_label
            .chars()
            .next()
            .map(|c| c.to_string())
            .unwrap_or_else(|| "逸".to_owned());
        let primary_id = self.active_primary_scheme();
        let badge_scheme_key = primary_id
            .badge_lookup_key()
            .map(|k| k.strip_prefix("scheme:").unwrap_or(&k).to_owned());
        let badge = self.config.status_bar.resolve_badge(
            if self.config.traditional {
                "zh_hant"
            } else {
                "zh_hans"
            },
            badge_scheme_key.as_deref(),
            Some(&fallback),
            "逸",
        );
        state.set_badge(&badge);
        state
    }

    pub fn set_candidate_sink(&mut self, sink: Box<dyn CandidateSink>) {
        sink.configure(self.config.render_settings());
        self.candidates = sink;
    }

    pub fn set_vietnamese_words(&mut self, words: Option<yiime_dictionary::WordList>) {
        self.vietnamese_words = words;
    }

    pub fn set_vietnamese_glossary(
        &mut self,
        glossary: Option<yiime_translate::LayeredTranslator>,
    ) {
        self.vietnamese_glossary = glossary;
    }

    /// 直接碰 Engine：测试里改模式键这类启动时才设的开关。
    pub fn engine_mut(&mut self) -> &mut Engine {
        &mut self.engine
    }

    /// 给明确支持顶功切换的当前方案或已拆分的 `yima_yi` / `yima_yi_fixed3` 对下发快捷键（`WCB.4`）。
    pub fn ding_toggle_shortcut(&self) -> Option<yiime_platform::KeyCombo> {
        let is_yima_yi_pair = matches!(
            self.config.code_id.as_deref(),
            Some("yima_yi" | "yima_yi_fixed3")
        );
        (is_yima_yi_pair || self.engine.supports_ding_toggle())
            .then_some(self.config.toggle_ding_mode)
            .flatten()
    }

    /// 只读访问当前路由配置（供 `--hook-mode` 钩子线程同步快捷键）。
    pub fn config(&self) -> &RouterConfig {
        &self.config
    }

    pub fn set_status_sink(&mut self, sink: Box<dyn StatusSink>) {
        self.status = sink;
    }

    /// 处理一条消息；`None` 表示不用回话。学习数据落盘延后到空闲 `tick`，不在按键回包热路径执行同步磁盘 I/O。
    pub fn handle(&mut self, message: ClientMessage) -> Option<ServerMessage> {
        let response = self.traced(message);
        if self.last_flush.elapsed() >= LEARNING_FLUSH_INTERVAL {
            self.schedule_learning_flush(Duration::ZERO);
        }
        response
    }

    pub(super) fn schedule_learning_flush(&mut self, min_interval: Duration) {
        let now = Instant::now();
        let target = (self.last_flush + min_interval).max(now);
        self.pending_learning_flush = Some(match self.pending_learning_flush {
            Some(existing) => existing.min(target),
            None => target,
        });
    }

    /// 先立即落盘并暂停学习写回（限定 5..=120 秒，防调用方崩溃后永久停写）。
    pub(super) fn pause_learning(&mut self, timeout_secs: u32) {
        self.learning_paused_until = None;
        self.flush_learning();
        let clamped = u64::from(timeout_secs.clamp(5, 120));
        self.learning_paused_until = Some(Instant::now() + Duration::from_secs(clamped));
        tracing::info!(
            timeout_secs = clamped,
            "学习写回已暂停（等待恢复/同步完成）"
        );
    }

    /// 解除学习暂停并从磁盘重新加载 `FrequencyLearner`。
    pub(super) fn reload_learning_from_disk(&mut self) {
        self.learning_paused_until = None;
        let learning_dir = self.reload.as_ref().and_then(|r| r.dirs.learning());
        let Some(dir) = learning_dir else {
            return;
        };
        let path = dir.join("user.tsv");
        match yiime_learning::FrequencyLearner::from_path(&path) {
            Ok(learner) => {
                self.engine.replace_learner(Box::new(learner));
                self.last_flush = Instant::now();
                self.pending_learning_flush = None;
                tracing::info!(path = %path.display(), "已从磁盘重载学习数据");
            }
            Err(error) => {
                tracing::warn!(path = %path.display(), %error, "重载学习数据失败，保留当前内存状态");
            }
        }
    }

    pub fn flush_learning(&mut self) {
        if let Some(until) = self.learning_paused_until {
            if Instant::now() < until {
                return;
            }
            self.learning_paused_until = None;
        }
        self.engine.flush_learning();
        if let Some((path, store, dirty)) = &mut self.profile_stats
            && *dirty
        {
            let path_clone = path.clone();
            let mut snapshot = store.clone();
            *dirty = false;
            let _ = std::thread::Builder::new()
                .name("yiime-stats-flush".into())
                .spawn(move || {
                    if let Err(error) = snapshot.save(
                        &path_clone,
                        yiime_platform::profile_stats::DEFAULT_KEEP_DAYS,
                    ) {
                        tracing::debug!(%error, "profile_stats 后台落盘失败");
                    }
                });
        }
        self.last_flush = Instant::now();
        self.pending_learning_flush = None;
    }
}
