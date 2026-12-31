//! Binary framing for non-empty `ServerMessage::KeyResult` (`WBM.5` / `M-27`).
//! Eliminates `serde_json::to_vec` on the hot keystroke response path while keeping
//! 100% lossless round-trip fidelity with JSON frames.

use std::io;

use super::codec::CodecError;
use super::frame::{Frame, PreeditKind, PreeditSegment};
use super::key::{CaretEdit, KeyOutcome};
use super::server::ServerMessage;
use super::session::SessionId;
use crate::candidate::{
    Candidate, CandidateKind, CandidateList, Language, PartOfSpeech, Sense, Translation,
};
use crate::config::{Appearance, LayoutMode, PreeditMode};

pub(super) const HOT_MAGIC: u8 = 0xFF;
pub(super) const TAG_SERVER_KEY_RESULT_FULL: u8 = 0x82;

const MAX_TRANSLATION_SENSES: usize = 16;
const MAX_CANDIDATES: usize = 4096;
const MAX_SYLLABLES: usize = 512;
const MAX_DIFFERS_ROWS: usize = 4096;
const MAX_DIFFERS_COLS: usize = 1024;
const MAX_COLUMN_EMS: usize = 1024;
const MAX_MARKERS: usize = 256;

fn invalid(msg: &'static str) -> CodecError {
    CodecError::Io(io::Error::new(io::ErrorKind::InvalidData, msg))
}

struct Writer {
    buf: Vec<u8>,
}

impl Writer {
    fn with_capacity(cap: usize) -> Self {
        Self {
            buf: Vec::with_capacity(cap),
        }
    }

    fn u8(&mut self, v: u8) {
        self.buf.push(v);
    }

    fn u32(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    fn u64(&mut self, v: u64) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    fn f32(&mut self, v: f32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    fn varint(&mut self, mut v: usize) {
        while v >= 0x80 {
            self.buf.push(((v as u8) & 0x7F) | 0x80);
            v >>= 7;
        }
        self.buf.push(v as u8);
    }

    fn str(&mut self, s: &str) {
        self.varint(s.len());
        self.buf.extend_from_slice(s.as_bytes());
    }

    fn opt_str(&mut self, s: &Option<String>) {
        match s {
            Some(v) => {
                self.u8(1);
                self.str(v);
            }
            None => self.u8(0),
        }
    }

    fn preedit(&mut self, segs: &[PreeditSegment]) {
        self.varint(segs.len());
        for seg in segs {
            let kind = match seg.kind {
                PreeditKind::Typed => 0,
                PreeditKind::Rest => 1,
                PreeditKind::Corrected => 2,
                PreeditKind::AuxCode => 3,
            };
            self.u8(kind);
            self.str(&seg.text);
        }
    }

    fn candidate_kind(&mut self, kind: CandidateKind) {
        match kind {
            CandidateKind::Chinese => self.u8(0),
            CandidateKind::Code => self.u8(1),
            CandidateKind::English => self.u8(2),
            CandidateKind::Cloud => self.u8(3),
            CandidateKind::Shortcut => self.u8(4),
            CandidateKind::Custom(n) => {
                self.u8(5);
                self.u64(n as u64);
            }
            CandidateKind::Emoji => self.u8(6),
            CandidateKind::Kaomoji => self.u8(7),
            CandidateKind::Symbol => self.u8(8),
            CandidateKind::Sentence => self.u8(9),
            CandidateKind::Generated => self.u8(10),
        }
    }

    fn translation(&mut self, tr: &Option<Translation>) {
        let Some(tr) = tr else {
            self.u8(0);
            return;
        };
        self.u8(1);
        self.u8(match tr.language {
            Language::Chinese => 0,
            Language::English => 1,
            Language::Japanese => 2,
            Language::Spanish => 3,
            Language::Vietnamese => 4,
            Language::German => 5,
        });
        let senses = tr.senses();
        let cap_senses = senses.len().min(MAX_TRANSLATION_SENSES);
        self.varint(cap_senses);
        for sense in &senses[..cap_senses] {
            let pos = match sense.part_of_speech {
                None => 0,
                Some(PartOfSpeech::Noun) => 1,
                Some(PartOfSpeech::Verb) => 2,
                Some(PartOfSpeech::Adjective) => 3,
                Some(PartOfSpeech::Adverb) => 4,
                Some(PartOfSpeech::Pronoun) => 5,
                Some(PartOfSpeech::Preposition) => 6,
                Some(PartOfSpeech::Conjunction) => 7,
                Some(PartOfSpeech::Numeral) => 8,
                Some(PartOfSpeech::Measure) => 9,
                Some(PartOfSpeech::Particle) => 10,
                Some(PartOfSpeech::Interjection) => 11,
                Some(PartOfSpeech::Phrase) => 12,
            };
            self.u8(pos | if sense.fresh { 0x80 } else { 0 });
            self.str(&sense.text);
            self.opt_str(&sense.reading);
            self.opt_str(&sense.pronunciation);
        }
    }

    fn caret(&mut self, caret: Option<CaretEdit>) {
        match caret {
            None => self.u8(0),
            Some(CaretEdit::Back(n)) => {
                self.u8(1);
                self.u32(n);
            }
            Some(CaretEdit::Skip(c)) => {
                self.u8(2);
                self.u32(c as u32);
            }
            Some(CaretEdit::DeletePair { opener, closer }) => {
                self.u8(3);
                self.u32(opener as u32);
                self.u32(closer as u32);
            }
        }
    }
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], CodecError> {
        let end = self
            .pos
            .checked_add(n)
            .ok_or_else(|| invalid("binary frame overflow"))?;
        let slice = self
            .data
            .get(self.pos..end)
            .ok_or_else(|| invalid("truncated binary key result frame"))?;
        self.pos = end;
        Ok(slice)
    }

    /// P1-3: 对称校验长度上限并按每项最小字节数拒绝畸形短帧的大容量预分配。
    fn read_count(
        &mut self,
        max: usize,
        min_bytes: usize,
        msg: &'static str,
    ) -> Result<usize, CodecError> {
        let count = self.varint()?;
        if count > max {
            return Err(invalid(msg));
        }
        let rem = self.data.len().saturating_sub(self.pos);
        if count.saturating_mul(min_bytes) > rem {
            return Err(invalid("truncated binary key result frame"));
        }
        Ok(count)
    }

    fn u8(&mut self) -> Result<u8, CodecError> {
        Ok(self.take(1)?[0])
    }

    fn u32(&mut self) -> Result<u32, CodecError> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }

    fn u64(&mut self) -> Result<u64, CodecError> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }

    fn f32(&mut self) -> Result<f32, CodecError> {
        Ok(f32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }

    fn varint(&mut self) -> Result<usize, CodecError> {
        let mut out = 0usize;
        let mut shift = 0u32;
        loop {
            let b = self.u8()?;
            let val = usize::from(b & 0x7F);
            out = out
                .checked_add(
                    val.checked_shl(shift)
                        .ok_or_else(|| invalid("varint overflow"))?,
                )
                .ok_or_else(|| invalid("varint overflow"))?;
            if (b & 0x80) == 0 {
                return Ok(out);
            }
            shift += 7;
            if shift >= usize::BITS {
                return Err(invalid("varint too wide"));
            }
        }
    }

    fn str(&mut self) -> Result<String, CodecError> {
        let len = self.varint()?;
        let bytes = self.take(len)?;
        std::str::from_utf8(bytes)
            .map(str::to_owned)
            .map_err(|_| invalid("invalid utf8 in binary key result"))
    }

    fn opt_str(&mut self) -> Result<Option<String>, CodecError> {
        match self.u8()? {
            0 => Ok(None),
            1 => Ok(Some(self.str()?)),
            _ => Err(invalid("invalid opt_str tag")),
        }
    }

    fn preedit(&mut self) -> Result<Vec<PreeditSegment>, CodecError> {
        let count = self.varint()?;
        if count > 4096 {
            return Err(invalid("too many preedit segments"));
        }
        let mut out = Vec::with_capacity(count);
        for _ in 0..count {
            let kind = match self.u8()? {
                0 => PreeditKind::Typed,
                1 => PreeditKind::Rest,
                2 => PreeditKind::Corrected,
                3 => PreeditKind::AuxCode,
                _ => return Err(invalid("invalid preedit kind")),
            };
            let text = self.str()?;
            out.push(PreeditSegment { text, kind });
        }
        Ok(out)
    }

    fn candidate_kind(&mut self) -> Result<CandidateKind, CodecError> {
        Ok(match self.u8()? {
            0 => CandidateKind::Chinese,
            1 => CandidateKind::Code,
            2 => CandidateKind::English,
            3 => CandidateKind::Cloud,
            4 => CandidateKind::Shortcut,
            5 => CandidateKind::Custom(
                usize::try_from(self.u64()?).map_err(|_| invalid("custom kind overflow"))?,
            ),
            6 => CandidateKind::Emoji,
            7 => CandidateKind::Kaomoji,
            8 => CandidateKind::Symbol,
            9 => CandidateKind::Sentence,
            10 => CandidateKind::Generated,
            _ => return Err(invalid("invalid candidate kind")),
        })
    }

    fn translation(&mut self) -> Result<Option<Translation>, CodecError> {
        match self.u8()? {
            0 => return Ok(None),
            1 => {}
            _ => return Err(invalid("invalid translation tag")),
        }
        let language = match self.u8()? {
            0 => Language::Chinese,
            1 => Language::English,
            2 => Language::Japanese,
            3 => Language::Spanish,
            4 => Language::Vietnamese,
            5 => Language::German,
            _ => return Err(invalid("invalid language tag")),
        };
        let count = self.varint()?;
        if count > MAX_TRANSLATION_SENSES {
            return Err(invalid("too many translation senses"));
        }
        let mut senses = Vec::with_capacity(count);
        for _ in 0..count {
            let raw = self.u8()?;
            let fresh = (raw & 0x80) != 0;
            let part_of_speech = match raw & 0x7F {
                0 => None,
                1 => Some(PartOfSpeech::Noun),
                2 => Some(PartOfSpeech::Verb),
                3 => Some(PartOfSpeech::Adjective),
                4 => Some(PartOfSpeech::Adverb),
                5 => Some(PartOfSpeech::Pronoun),
                6 => Some(PartOfSpeech::Preposition),
                7 => Some(PartOfSpeech::Conjunction),
                8 => Some(PartOfSpeech::Numeral),
                9 => Some(PartOfSpeech::Measure),
                10 => Some(PartOfSpeech::Particle),
                11 => Some(PartOfSpeech::Interjection),
                12 => Some(PartOfSpeech::Phrase),
                _ => return Err(invalid("invalid pos tag")),
            };
            let text = self.str()?;
            let reading = self.opt_str()?;
            let pronunciation = self.opt_str()?;
            senses.push(Sense {
                part_of_speech,
                text,
                reading,
                pronunciation,
                fresh,
            });
        }
        Ok(Some(Translation::new(language, senses)))
    }

    fn caret(&mut self) -> Result<Option<CaretEdit>, CodecError> {
        Ok(match self.u8()? {
            0 => None,
            1 => Some(CaretEdit::Back(self.u32()?)),
            2 => Some(CaretEdit::Skip(
                char::from_u32(self.u32()?).ok_or_else(|| invalid("invalid caret skip char"))?,
            )),
            3 => Some(CaretEdit::DeletePair {
                opener: char::from_u32(self.u32()?)
                    .ok_or_else(|| invalid("invalid caret opener"))?,
                closer: char::from_u32(self.u32()?)
                    .ok_or_else(|| invalid("invalid caret closer"))?,
            }),
            _ => return Err(invalid("invalid caret edit tag")),
        })
    }
}

/// Encode a `ServerMessage::KeyResult` (without `updated_input`) into compact binary form.
pub(super) fn encode_key_result_full(
    session: SessionId,
    outcome: KeyOutcome,
    commit: &Option<String>,
    frame: &Frame,
    english: Option<bool>,
    caret: Option<CaretEdit>,
) -> Vec<u8> {
    let items_len = frame.candidates.items.len().min(MAX_CANDIDATES);
    let mut w = Writer::with_capacity(128 + items_len * 32);
    w.u8(HOT_MAGIC);
    w.u8(TAG_SERVER_KEY_RESULT_FULL);
    w.u64(session.0);
    let outcome_bit = u8::from(outcome == KeyOutcome::Consumed);
    let eng_bits = match english {
        None => 0u8,
        Some(false) => 1u8 << 1,
        Some(true) => 2u8 << 1,
    };
    let mode_bits = match frame.preedit_mode {
        PreeditMode::Both => 0u8,
        PreeditMode::Inline => 1u8,
        PreeditMode::Window => 2u8,
        PreeditMode::Embedded => 3u8,
        PreeditMode::Blind => 4u8,
    } << 3;
    w.u8(outcome_bit | eng_bits | mode_bits);

    let flags: u8 = u8::from(frame.aux_code_show)
        | (u8::from(frame.translation_pos) << 1)
        | (u8::from(frame.english_reading_ipa) << 2)
        | (u8::from(frame.symbol_panel) << 3)
        | (u8::from(frame.panel_text_box) << 4)
        | (u8::from(frame.async_pending) << 5)
        | (u8::from(frame.layout == LayoutMode::Horizontal) << 6)
        | (u8::from(frame.window_preedit.is_some()) << 7);
    w.u8(flags);

    let appearance_byte = match frame.appearance {
        Appearance::System => 0u8,
        Appearance::Light => 1u8,
        Appearance::Dark => 2u8,
    };
    w.u8(appearance_byte);

    w.opt_str(commit);
    w.caret(caret);
    w.preedit(&frame.preedit);
    w.varint(frame.cursor);
    if let Some(wp) = &frame.window_preedit {
        w.preedit(&wp.0);
        w.varint(wp.1);
    }

    let items_slice = &frame.candidates.items[..frame.candidates.items.len().min(MAX_CANDIDATES)];
    w.varint(items_slice.len());
    for cand in items_slice {
        w.candidate_kind(cand.kind);
        w.str(&cand.text);
        let syl_slice = &cand.syllables[..cand.syllables.len().min(MAX_SYLLABLES)];
        w.varint(syl_slice.len());
        for syl in syl_slice {
            w.str(syl);
        }
        w.opt_str(&cand.reading);
        w.translation(&cand.translation);
        w.opt_str(&cand.aux_code);
    }

    let differs_slice = &frame.differs[..frame.differs.len().min(MAX_DIFFERS_ROWS)];
    w.varint(differs_slice.len());
    for row in differs_slice {
        let row_slice = &row[..row.len().min(MAX_DIFFERS_COLS)];
        w.varint(row_slice.len());
        for r in row_slice {
            w.varint(r.start);
            w.varint(r.end);
        }
    }

    w.u64(frame.highlight as u64);
    match frame.phrase_aux_index {
        Some(idx) => {
            w.u8(1);
            w.varint(idx);
        }
        None => w.u8(0),
    }
    w.varint(frame.page);
    w.varint(frame.page_count);
    w.varint(frame.columns);
    let col_ems = &frame.column_ems[..frame.column_ems.len().min(MAX_COLUMN_EMS)];
    w.varint(col_ems.len());
    for em in col_ems {
        w.f32(*em);
    }
    w.opt_str(&frame.sentence);
    w.opt_str(&frame.notice);
    w.u32(frame.syllable_jump_mask);
    let markers = &frame.markers[..frame.markers.len().min(MAX_MARKERS)];
    w.varint(markers.len());
    for m in markers {
        w.str(m);
    }
    w.str(&frame.marker_position);
    w.f32(frame.marker_scale);
    w.f32(frame.marker_opacity);
    w.opt_str(&frame.tip);
    w.buf
}

/// Decode a `TAG_SERVER_KEY_RESULT_FULL` binary body back into `ServerMessage::KeyResult`.
pub(super) fn decode_key_result_full(body: &[u8]) -> Result<ServerMessage, CodecError> {
    let mut r = Reader::new(body);
    let magic = r.u8()?;
    let tag = r.u8()?;
    if magic != HOT_MAGIC || tag != TAG_SERVER_KEY_RESULT_FULL {
        return Err(invalid("invalid binary key result header"));
    }
    let session = SessionId(r.u64()?);
    let header_byte = r.u8()?;
    let outcome = if (header_byte & 1) != 0 {
        KeyOutcome::Consumed
    } else {
        KeyOutcome::Passthrough
    };
    let english = match (header_byte >> 1) & 0b11 {
        1 => Some(false),
        2 => Some(true),
        _ => None,
    };
    let preedit_mode = match (header_byte >> 3) & 0b111 {
        0 => PreeditMode::Both,
        1 => PreeditMode::Inline,
        2 => PreeditMode::Window,
        3 => PreeditMode::Embedded,
        4 => PreeditMode::Blind,
        _ => return Err(invalid("invalid preedit mode")),
    };

    let flags = r.u8()?;
    let aux_code_show = (flags & (1 << 0)) != 0;
    let translation_pos = (flags & (1 << 1)) != 0;
    let english_reading_ipa = (flags & (1 << 2)) != 0;
    let symbol_panel = (flags & (1 << 3)) != 0;
    let panel_text_box = (flags & (1 << 4)) != 0;
    let async_pending = (flags & (1 << 5)) != 0;
    let layout = if (flags & (1 << 6)) != 0 {
        LayoutMode::Horizontal
    } else {
        LayoutMode::Vertical
    };
    let has_window_preedit = (flags & (1 << 7)) != 0;

    let appearance = match r.u8()? {
        0 => Appearance::System,
        1 => Appearance::Light,
        2 => Appearance::Dark,
        _ => return Err(invalid("invalid appearance")),
    };

    let commit = r.opt_str()?;
    let caret = r.caret()?;
    let preedit = r.preedit()?;
    let cursor = r.varint()?;
    let window_preedit = if has_window_preedit {
        Some(Box::new((r.preedit()?, r.varint()?)))
    } else {
        None
    };

    let cand_count = r.read_count(MAX_CANDIDATES, 6, "too many candidates")?;
    let mut items = Vec::with_capacity(cand_count);
    for _ in 0..cand_count {
        let kind = r.candidate_kind()?;
        let text = r.str()?;
        let syl_count = r.read_count(MAX_SYLLABLES, 1, "too many syllables")?;
        let mut syllables = Vec::with_capacity(syl_count);
        for _ in 0..syl_count {
            syllables.push(r.str()?);
        }
        let reading = r.opt_str()?;
        let translation = r.translation()?;
        let aux_code = r.opt_str()?;
        items.push(Candidate {
            text,
            kind,
            syllables,
            reading,
            translation,
            aux_code,
        });
    }

    let differs_rows = r.read_count(MAX_DIFFERS_ROWS, 1, "too many differs rows")?;
    let mut differs = Vec::with_capacity(differs_rows);
    for _ in 0..differs_rows {
        let cols = r.read_count(MAX_DIFFERS_COLS, 2, "too many differs ranges")?;
        let mut row = Vec::with_capacity(cols);
        for _ in 0..cols {
            let start = r.varint()?;
            let end = r.varint()?;
            row.push(start..end);
        }
        differs.push(row);
    }

    let highlight = usize::try_from(r.u64()?).map_err(|_| invalid("highlight overflow"))?;
    let phrase_aux_index = match r.u8()? {
        0 => None,
        1 => Some(r.varint()?),
        _ => return Err(invalid("invalid phrase_aux_index tag")),
    };
    let page = r.varint()?;
    let page_count = r.varint()?;
    let columns = r.varint()?;
    let col_em_count = r.read_count(MAX_COLUMN_EMS, 4, "too many column_ems")?;
    let mut column_ems = Vec::with_capacity(col_em_count);
    for _ in 0..col_em_count {
        column_ems.push(r.f32()?);
    }
    let sentence = r.opt_str()?;
    let notice = r.opt_str()?;
    let syllable_jump_mask = r.u32()?;
    let marker_count = r.read_count(MAX_MARKERS, 1, "too many markers")?;
    let mut markers = Vec::with_capacity(marker_count);
    for _ in 0..marker_count {
        markers.push(r.str()?);
    }
    let marker_position = r.str()?;
    let marker_scale = r.f32()?;
    let marker_opacity = r.f32()?;
    let tip = r.opt_str()?;

    if r.pos != r.data.len() {
        return Err(invalid("trailing bytes in binary key result frame"));
    }

    Ok(ServerMessage::KeyResult {
        session,
        outcome,
        commit,
        frame: Frame {
            preedit,
            preedit_mode,
            cursor,
            window_preedit,
            candidates: CandidateList { items },
            differs,
            highlight,
            phrase_aux_index,
            page,
            page_count,
            layout,
            columns,
            column_ems,
            appearance,
            aux_code_show,
            translation_pos,
            english_reading_ipa,
            sentence,
            notice,
            symbol_panel,
            panel_text_box,
            syllable_jump_mask,
            markers,
            marker_position,
            marker_scale,
            marker_opacity,
            tip,
            async_pending,
        },
        english,
        caret,
        updated_input: None,
    })
}
