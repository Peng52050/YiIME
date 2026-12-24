use std::io::{self, Read, Write};

use serde::Serialize;
use serde::de::DeserializeOwned;

use super::client::ClientMessage;
use super::frame::Frame;
use super::key::{KeyEvent, KeyModifiers, KeyOutcome};
use super::server::ServerMessage;
use super::session::SessionId;

const MAX_FRAME: u32 = 512 * 1024;
/// 零 JSON 二进制热帧魔数（JSON 帧首字节恒为 `b'{' = 0x7B`，绝无碰撞，`WR.4`）。
const HOT_MAGIC: u8 = 0xFF;
const TAG_CLIENT_KEY: u8 = 0x01;
const TAG_CLIENT_COMMIT: u8 = 0x02;
const TAG_CLIENT_POLL: u8 = 0x03;
const TAG_CLIENT_HIDE: u8 = 0x04;
const TAG_CLIENT_SYNC_MODE: u8 = 0x05;
const TAG_SERVER_KEY_RESULT_EMPTY: u8 = 0x81;

#[derive(Debug, thiserror::Error)]
pub enum CodecError {
    #[error("io: {0}")]
    Io(#[from] io::Error),

    #[error("json: {0}")]
    Json(#[from] serde_json::Error),

    #[error("frame too large: {0} bytes")]
    TooLarge(usize),
}

pub fn write_message<W: Write, T: Serialize>(writer: &mut W, value: &T) -> Result<(), CodecError> {
    let body = serde_json::to_vec(value)?;
    let len = u32::try_from(body.len()).map_err(|_| CodecError::TooLarge(body.len()))?;
    if len > MAX_FRAME {
        return Err(CodecError::TooLarge(body.len()));
    }
    writer.write_all(&len.to_le_bytes())?;
    writer.write_all(&body)?;
    writer.flush()?;
    Ok(())
}

pub fn read_message<R: Read, T: DeserializeOwned>(reader: &mut R) -> Result<Option<T>, CodecError> {
    let mut len_buf = [0u8; 4];
    if !read_fully_or_eof(reader, &mut len_buf)? {
        return Ok(None);
    }
    let len = u32::from_le_bytes(len_buf);
    if len > MAX_FRAME {
        return Err(CodecError::TooLarge(len as usize));
    }
    let mut body = vec![0u8; len as usize];
    reader.read_exact(&mut body)?;
    Ok(Some(serde_json::from_slice(&body)?))
}

fn write_raw_frame<W: Write>(writer: &mut W, body: &[u8]) -> Result<(), CodecError> {
    let len = u32::try_from(body.len()).map_err(|_| CodecError::TooLarge(body.len()))?;
    if len > MAX_FRAME {
        return Err(CodecError::TooLarge(body.len()));
    }
    writer.write_all(&len.to_le_bytes())?;
    writer.write_all(body)?;
    writer.flush()?;
    Ok(())
}

fn read_raw_frame<R: Read>(reader: &mut R) -> Result<Option<Vec<u8>>, CodecError> {
    let mut len_buf = [0u8; 4];
    if !read_fully_or_eof(reader, &mut len_buf)? {
        return Ok(None);
    }
    let len = u32::from_le_bytes(len_buf);
    if len > MAX_FRAME {
        return Err(CodecError::TooLarge(len as usize));
    }
    let mut body = vec![0u8; len as usize];
    reader.read_exact(&mut body)?;
    Ok(Some(body))
}

fn pack_mods(m: KeyModifiers, repeat: bool) -> u8 {
    u8::from(m.ctrl)
        | (u8::from(m.shift) << 1)
        | (u8::from(m.alt) << 2)
        | (u8::from(m.win) << 3)
        | (u8::from(m.caps) << 4)
        | (u8::from(m.english_mode) << 5)
        | (u8::from(m.vietnamese_mode) << 6)
        | (u8::from(repeat) << 7)
}

fn unpack_mods(b: u8) -> (KeyModifiers, bool) {
    (
        KeyModifiers {
            ctrl: (b & (1 << 0)) != 0,
            shift: (b & (1 << 1)) != 0,
            alt: (b & (1 << 2)) != 0,
            win: (b & (1 << 3)) != 0,
            caps: (b & (1 << 4)) != 0,
            english_mode: (b & (1 << 5)) != 0,
            vietnamese_mode: (b & (1 << 6)) != 0,
        },
        (b & (1 << 7)) != 0,
    )
}

/// 写客户端消息：高频 `Key` / `Commit` / `Poll` / `HideCandidates` / `SyncMode` 走零 JSON 定长二进制热帧（`WR.4`）。
pub fn write_client_message<W: Write>(
    writer: &mut W,
    msg: &ClientMessage,
) -> Result<(), CodecError> {
    match msg {
        ClientMessage::Key { session, event } => {
            let mut buf = [0u8; 19];
            buf[0] = HOT_MAGIC;
            buf[1] = TAG_CLIENT_KEY;
            buf[2..10].copy_from_slice(&session.0.to_le_bytes());
            buf[10..14].copy_from_slice(&event.virtual_key.to_le_bytes());
            let ch_bits = event.character.map_or(u32::MAX, |c| c as u32);
            buf[14..18].copy_from_slice(&ch_bits.to_le_bytes());
            buf[18] = pack_mods(event.modifiers, event.repeat);
            write_raw_frame(writer, &buf)
        }
        ClientMessage::Commit { session }
        | ClientMessage::Poll { session }
        | ClientMessage::HideCandidates { session }
        | ClientMessage::SyncMode { session } => {
            let tag = match msg {
                ClientMessage::Commit { .. } => TAG_CLIENT_COMMIT,
                ClientMessage::Poll { .. } => TAG_CLIENT_POLL,
                ClientMessage::HideCandidates { .. } => TAG_CLIENT_HIDE,
                ClientMessage::SyncMode { .. } => TAG_CLIENT_SYNC_MODE,
                _ => unreachable!(),
            };
            let mut buf = [0u8; 10];
            buf[0] = HOT_MAGIC;
            buf[1] = tag;
            buf[2..10].copy_from_slice(&session.0.to_le_bytes());
            write_raw_frame(writer, &buf)
        }
        _ => write_message(writer, msg),
    }
}

/// 读客户端消息：自动识别 `HOT_MAGIC` 二进制热帧与传统 JSON 帧（向后 100% 兼容）。
pub fn read_client_message<R: Read>(reader: &mut R) -> Result<Option<ClientMessage>, CodecError> {
    let Some(body) = read_raw_frame(reader)? else {
        return Ok(None);
    };
    if body.first() != Some(&HOT_MAGIC) {
        return Ok(Some(serde_json::from_slice(&body)?));
    }
    if body.len() < 10 {
        return Err(CodecError::Io(io::Error::new(
            io::ErrorKind::InvalidData,
            "truncated binary client frame",
        )));
    }
    let session = SessionId(u64::from_le_bytes(body[2..10].try_into().unwrap()));
    let msg = match body[1] {
        TAG_CLIENT_KEY if body.len() == 19 => {
            let virtual_key = u32::from_le_bytes(body[10..14].try_into().unwrap());
            let ch_bits = u32::from_le_bytes(body[14..18].try_into().unwrap());
            let character = if ch_bits == u32::MAX {
                None
            } else {
                char::from_u32(ch_bits)
            };
            let (modifiers, repeat) = unpack_mods(body[18]);
            ClientMessage::Key {
                session,
                event: KeyEvent {
                    virtual_key,
                    character,
                    modifiers,
                    repeat,
                },
            }
        }
        TAG_CLIENT_COMMIT if body.len() == 10 => ClientMessage::Commit { session },
        TAG_CLIENT_POLL if body.len() == 10 => ClientMessage::Poll { session },
        TAG_CLIENT_HIDE if body.len() == 10 => ClientMessage::HideCandidates { session },
        TAG_CLIENT_SYNC_MODE if body.len() == 10 => ClientMessage::SyncMode { session },
        _ => {
            return Err(CodecError::Io(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid binary client hot frame",
            )));
        }
    };
    Ok(Some(msg))
}

/// 写服务端消息：无候选框/无 `updated_input`/无 `caret` 的热 `KeyResult` 走零 JSON 二进制热帧（`WR.4`）。
pub fn write_server_message<W: Write>(
    writer: &mut W,
    msg: &ServerMessage,
) -> Result<(), CodecError> {
    if let ServerMessage::KeyResult {
        session,
        outcome,
        commit,
        frame,
        english,
        caret: None,
        updated_input: None,
    } = msg
        && *frame == Frame::default()
        && commit.as_ref().is_none_or(|c| c.len() <= u16::MAX as usize)
    {
        let commit_bytes = commit.as_deref().map_or(&[][..], str::as_bytes);
        let mut buf = Vec::with_capacity(13 + commit_bytes.len());
        buf.push(HOT_MAGIC);
        buf.push(TAG_SERVER_KEY_RESULT_EMPTY);
        buf.extend_from_slice(&session.0.to_le_bytes());
        let outcome_bit = u8::from(*outcome == KeyOutcome::Consumed);
        let eng_bits = match english {
            None => 0u8,
            Some(false) => 1u8 << 1,
            Some(true) => 2u8 << 1,
        };
        buf.push(outcome_bit | eng_bits);
        buf.extend_from_slice(&(commit_bytes.len() as u16).to_le_bytes());
        buf.extend_from_slice(commit_bytes);
        return write_raw_frame(writer, &buf);
    }
    write_message(writer, msg)
}

/// 读服务端消息：自动识别 `HOT_MAGIC` 二进制热帧与传统 JSON 帧（向后 100% 兼容）。
pub fn read_server_message<R: Read>(reader: &mut R) -> Result<Option<ServerMessage>, CodecError> {
    let Some(body) = read_raw_frame(reader)? else {
        return Ok(None);
    };
    if body.first() != Some(&HOT_MAGIC) {
        return Ok(Some(serde_json::from_slice(&body)?));
    }
    if body.len() < 13 || body[1] != TAG_SERVER_KEY_RESULT_EMPTY {
        return Err(CodecError::Io(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid binary server hot frame",
        )));
    }
    let session = SessionId(u64::from_le_bytes(body[2..10].try_into().unwrap()));
    let flags = body[10];
    let outcome = if (flags & 1) != 0 {
        KeyOutcome::Consumed
    } else {
        KeyOutcome::Passthrough
    };
    let english = match (flags >> 1) & 0b11 {
        1 => Some(false),
        2 => Some(true),
        _ => None,
    };
    let commit_len = u16::from_le_bytes(body[11..13].try_into().unwrap()) as usize;
    if body.len() != 13 + commit_len {
        return Err(CodecError::Io(io::Error::new(
            io::ErrorKind::InvalidData,
            "truncated binary server commit",
        )));
    }
    let commit = if commit_len == 0 {
        None
    } else {
        let s = std::str::from_utf8(&body[13..]).map_err(|_| {
            CodecError::Io(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid utf8 in binary server commit",
            ))
        })?;
        Some(s.to_owned())
    };
    Ok(Some(ServerMessage::KeyResult {
        session,
        outcome,
        commit,
        frame: Frame::default(),
        english,
        caret: None,
        updated_input: None,
    }))
}

fn read_fully_or_eof<R: Read>(reader: &mut R, buf: &mut [u8]) -> io::Result<bool> {
    let mut filled = 0;
    while filled < buf.len() {
        match reader.read(&mut buf[filled..])? {
            0 if filled == 0 => return Ok(false),
            0 => {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "connection closed mid-frame",
                ));
            }
            read => filled += read,
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wr4_binary_hot_frames_roundtrip_and_coexist_with_json() {
        let mut wire = Vec::new();
        let key_msg = ClientMessage::Key {
            session: SessionId(42),
            event: KeyEvent::new(
                0x41,
                Some('a'),
                KeyModifiers {
                    ctrl: true,
                    vietnamese_mode: true,
                    ..KeyModifiers::default()
                },
            )
            .with_repeat(true),
        };
        write_client_message(&mut wire, &key_msg).unwrap();
        // 验证确为 4B 长度 + 19B 二进制热帧（首字节 0xFF，零 JSON）
        assert_eq!(wire.len(), 23);
        assert_eq!(wire[4], HOT_MAGIC);

        let cold_msg = ClientMessage::Surrounding {
            session: SessionId(42),
            text: "你好".to_owned(),
        };
        write_client_message(&mut wire, &cold_msg).unwrap();

        let mut cur = io::Cursor::new(wire);
        assert_eq!(read_client_message(&mut cur).unwrap(), Some(key_msg));
        assert_eq!(read_client_message(&mut cur).unwrap(), Some(cold_msg));
        assert_eq!(read_client_message(&mut cur).unwrap(), None);

        let mut swire = Vec::new();
        let empty_res = ServerMessage::KeyResult {
            session: SessionId(42),
            outcome: KeyOutcome::Consumed,
            commit: Some("你".to_owned()),
            frame: Frame::default(),
            english: Some(false),
            caret: None,
            updated_input: None,
        };
        write_server_message(&mut swire, &empty_res).unwrap();
        assert_eq!(swire[4], HOT_MAGIC);
        let mut scur = io::Cursor::new(swire);
        assert_eq!(read_server_message(&mut scur).unwrap(), Some(empty_res));
    }
}
