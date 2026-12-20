//! 候选词数据模型（纯 IPC 类型由 `yiime-ipc` 提供并在此原样重导出）。

mod diff;
mod language;
mod layout;

pub use diff::differs_from_lead;
pub use language::learning_languages;
pub use layout::{
    BASE_CELL_EMS, CandidateLayout, Cell, GRID_ROWS, Grid, GridSpan, MAX_CELL_EMS, arrows,
    build_flow_spans, estimate_ems, truncate_middle_70_30,
};
pub use yiime_ipc::{
    Candidate, CandidateKind, CandidateList, FuriganaSegment, LEARNING_LANGUAGE_OFF, Language,
    PartOfSpeech, Sense, Translation, UnknownLanguage, UnknownPartOfSpeech, blockable, furigana,
};
