use serde::{Deserialize, Serialize};

use super::frame::Frame;
use super::indicator::IndicatorState;
use super::key::{CaretEdit, KeyOutcome};
use super::session::SessionId;
use crate::config::{FontSize, KeyCombo, SwitchKeys, ThirdInputMethod};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct InputSettings {
    #[serde(default)]
    pub toggle_punctuation: Option<KeyCombo>,
    pub switch_mode: SwitchKeys,
    pub english_mode: bool,
    #[serde(default)]
    pub double_shift_input: ThirdInputMethod,
    #[serde(default)]
    pub shift_letter_compose: bool,
    #[serde(default)]
    pub restore_mode: bool,
    #[serde(default)]
    pub toggle_traditional: Option<KeyCombo>,
    #[serde(default = "english_candidates_default")]
    pub english_candidates: bool,
    #[serde(default)]
    pub predict: Option<KeyCombo>,
    #[serde(default)]
    pub pronounce: Option<KeyCombo>,
    #[serde(default)]
    pub show_english_pronunciation: bool,
    #[serde(default)]
    pub single_chars: Option<KeyCombo>,
    #[serde(default)]
    pub next_word: Option<KeyCombo>,
    #[serde(default)]
    pub sequence_forward: Option<KeyCombo>,
    #[serde(default)]
    pub sequence_backward: Option<KeyCombo>,
    #[serde(default)]
    pub sequence_reset: Option<KeyCombo>,
    #[serde(default)]
    pub sequence_pin: Option<KeyCombo>,
    #[serde(default)]
    pub charset_filter: Option<KeyCombo>,
    #[serde(default)]
    pub syllable_jump: bool,
    #[serde(default)]
    pub candidate_font_size: FontSize,
    #[serde(default)]
    pub annotation_font_size: FontSize,
    #[serde(default)]
    pub candidate_weight: Option<u16>,
    #[serde(default)]
    pub reverse_above: bool,
    #[serde(default)]
    pub tsf_log: bool,
    #[serde(default)]
    pub zhuyin: bool,
    #[serde(default)]
    pub commit_make_word: Option<KeyCombo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub word_making_key: Option<char>,
    #[serde(default)]
    pub toggle_tips: Option<KeyCombo>,
    #[serde(default)]
    pub toggle_ding_mode: Option<KeyCombo>,
    #[serde(default)]
    pub delete_user_code_word: Option<KeyCombo>,
    #[serde(default)]
    pub switch_scheme: Option<KeyCombo>,
    #[serde(default)]
    pub switch_scheme_prev: Option<KeyCombo>,
    #[serde(default)]
    pub switch_scheme_back: Option<KeyCombo>,
    #[serde(default)]
    pub toggle_status_bar: Option<KeyCombo>,
    #[serde(default)]
    pub pick_char: Option<KeyCombo>,
    #[serde(default)]
    pub translate_selection: Option<KeyCombo>,
    #[serde(default)]
    pub translate_panel: Option<KeyCombo>,
    #[serde(default = "passthrough_fullscreen_default")]
    pub passthrough_fullscreen_games: bool,
    /// 当前生效方案世代号（`WBX.1`/`WBX.2`）。
    #[serde(default)]
    pub scheme_epoch: u64,
    /// 服务端实例标识（`WBX.1`/`WBX.2`）。
    #[serde(default)]
    pub server_instance: u64,
}

fn english_candidates_default() -> bool {
    true
}

fn passthrough_fullscreen_default() -> bool {
    true
}

impl Default for InputSettings {
    fn default() -> Self {
        Self {
            toggle_punctuation: None,
            switch_mode: SwitchKeys::default(),
            english_mode: true,
            double_shift_input: ThirdInputMethod::Off,
            shift_letter_compose: false,
            restore_mode: false,
            toggle_traditional: None,
            english_candidates: true,
            predict: None,
            pronounce: None,
            show_english_pronunciation: false,
            single_chars: None,
            next_word: None,
            sequence_forward: None,
            sequence_backward: None,
            sequence_reset: None,
            sequence_pin: None,
            charset_filter: None,
            syllable_jump: false,
            candidate_font_size: FontSize::default(),
            annotation_font_size: FontSize::default(),
            candidate_weight: None,
            reverse_above: false,
            tsf_log: false,
            zhuyin: false,
            commit_make_word: None,
            word_making_key: None,
            toggle_tips: None,
            toggle_ding_mode: None,
            delete_user_code_word: None,
            switch_scheme: None,
            switch_scheme_prev: None,
            switch_scheme_back: None,
            toggle_status_bar: None,
            pick_char: None,
            translate_selection: None,
            translate_panel: None,
            passthrough_fullscreen_games: true,
            scheme_epoch: 0,
            server_instance: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ServerMessage {
    SessionOpened {
        session: SessionId,
        input: InputSettings,
    },
    KeyResult {
        session: SessionId,
        outcome: KeyOutcome,
        commit: Option<String>,
        frame: Frame,
        #[serde(default)]
        english: Option<bool>,
        #[serde(default)]
        caret: Option<CaretEdit>,
        /// 仅在切换方案 / 顶功模式等改变按键契约的帧内填充，供 TSF 0ms 当帧刷新键位。
        #[serde(default, skip_serializing_if = "Option::is_none")]
        updated_input: Option<Box<InputSettings>>,
    },
    Committed {
        session: SessionId,
        text: Option<String>,
    },
    Update {
        session: SessionId,
        frame: Frame,
        #[serde(default)]
        commit: Option<String>,
        #[serde(default)]
        caret: Option<CaretEdit>,
    },
    ModeSync {
        session: SessionId,
        english: Option<bool>,
        #[serde(default)]
        vietnamese: Option<bool>,
        #[serde(default)]
        input: InputSettings,
        #[serde(default)]
        indicator: IndicatorState,
    },
    RequestSelection {
        session: SessionId,
        request: u64,
    },
    /// 服务端对 `ReconcileTerminatedV2` / `CommitAckV2` 的幂等回执（`WBK.1` / `WBK.2`）。
    CommitAck {
        session: SessionId,
        commit_id: u128,
        acked_commit_seq: u64,
        #[serde(default)]
        accepted: bool,
        #[serde(default)]
        server_buffered_chars: u32,
    },
    /// 服务端对 `ReloadBinaries` / `ReloadBinariesV2` 的热重载结果回执（`WBL.6` / `M-17` / `A02`）。
    ReloadAck {
        session: SessionId,
        ok: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        state: Option<ReloadState>,
    },
    /// 事务化方案切换结果回执（`WBX.2`）。
    SwitchSchemeResult {
        session: SessionId,
        result: super::scheme_switch::SwitchResult,
    },
}

/// 热重载回执五态（`A02`）：仅 `Applied` 可视为生效；旧客户端按 `ok` 兼容读取。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReloadState {
    Accepted,
    Deferred,
    Applied,
    Rejected,
    Superseded,
}

impl ServerMessage {
    pub fn session_mut(&mut self) -> &mut SessionId {
        match self {
            Self::SessionOpened { session, .. }
            | Self::KeyResult { session, .. }
            | Self::Committed { session, .. }
            | Self::Update { session, .. }
            | Self::ModeSync { session, .. }
            | Self::RequestSelection { session, .. }
            | Self::CommitAck { session, .. }
            | Self::ReloadAck { session, .. }
            | Self::SwitchSchemeResult { session, .. } => session,
        }
    }
}
