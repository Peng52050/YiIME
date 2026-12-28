//! 轻量 IPC 协议、命名管道校验、便携目录约定与纯候选数据结构。
//!
//! 供 Windows TSF DLL（注入全系统应用进程）与各前端壳直接依赖，
//! 不引入词库、推理、配置解析库或渲染器等重依赖。

pub mod candidate;
pub mod config;
pub mod diag_ring;
pub mod dirs;
pub mod logs;
#[cfg(windows)]
pub mod pipe;
pub mod protocol;
pub mod shm_journal;
pub mod visible_state;
pub use visible_state::{
    EXTRA_FLAG_CLICK_COMMIT_PENDING, EXTRA_FLAG_UPDATE_AVAILABLE, FLAG_CANTONESE,
    FLAG_CHINESE_PUNCT, FLAG_ENGLISH, FLAG_FULL_WIDTH, FLAG_TRADITIONAL, FLAG_TSF_LOG,
    FLAG_VIETNAMESE, VISIBLE_STATE_V2_SIZE, VisibleStateClock, VisibleStateExtV2,
    VisibleStateSnapshot, visible_state_name, visible_state_name_for_session,
};

pub use candidate::{
    Candidate, CandidateKind, CandidateList, FuriganaSegment, LEARNING_LANGUAGE_OFF, Language,
    MarkedKind, MarkedSegment, PartOfSpeech, Sense, SurroundingText, Translation, UnknownLanguage,
    UnknownPartOfSpeech, blockable, furigana,
};
pub use config::{
    Appearance, FontSize, KeyCombo, LayoutMode, MAX_PAGE_SIZE, Modifiers, PanelDensity,
    PreeditMode, SwitchKey, SwitchKeys, ThirdInputMethod, slot_label,
};
