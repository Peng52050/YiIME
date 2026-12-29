//! Server ↔ 前端壳的 IPC 协议类型。

mod client;
mod codec;
mod codec_bin;
mod indicator;
mod scheme_switch;
mod screen_rect;
mod server;
mod session;

pub const PROTOCOL_VERSION: u32 = 13;
pub const SESSION_OPENED_SINCE: u32 = 6;

pub mod frame;
pub mod key;
pub mod linux;

pub use client::{CandidateHit, ClientMessage};
pub use codec::{
    CodecError, read_client_envelope, read_client_message, read_message, read_server_envelope,
    read_server_message, write_client_envelope, write_client_message, write_message,
    write_server_envelope, write_server_message,
};
pub use frame::{Frame, PreeditKind, PreeditSegment};
pub use indicator::{IndicatorCommand, IndicatorState};
pub use key::{CaretEdit, KeyEvent, KeyModifiers, KeyOutcome};
pub use scheme_switch::{
    PrimarySchemeId, SchemeEpoch, ServerInstanceId, SwitchRequest, SwitchResult,
};
pub use screen_rect::ScreenRect;
pub use server::{InputSettings, ReloadState, ServerMessage};
pub use session::{InputPrivacy, SessionId, SessionKey};
