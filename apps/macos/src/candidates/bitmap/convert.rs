//! 壳的帧类型 → 渲染器的帧类型。两边字段一一对应，spike 定型后壳直接用渲染器的类型，这层就没了。

use crate::candidates::frame::Frame;
use crate::candidates::preedit::{Preedit, PreeditStyle};
use crate::candidates::row::{Row, Tone};

pub(super) fn frame(frame: &Frame) -> yiime_render::Frame {
    yiime_render::Frame {
        preedit: frame.preedit.as_ref().map(preedit),
        rows: frame.rows.iter().map(row).collect(),
        highlighted: Some(frame.highlighted),
        columns: frame.columns,
        column_ems: frame.column_ems.clone(),
        footer: frame.footer.clone(),
        previous_page: frame.pages_around.0,
        next_page: frame.pages_around.1,
        sentence: frame.sentence.clone(),
        status: frame.status.clone(),
        mode: frame.mode.clone(),
        reversed: frame.reversed,
        keep_annotation_line: frame.keep_annotation_line,
    }
}

fn preedit(preedit: &Preedit) -> yiime_render::Preedit {
    yiime_render::Preedit {
        segments: preedit
            .segments
            .iter()
            .map(|segment| yiime_render::PreeditSegment {
                text: segment.text.clone(),
                style: match segment.style {
                    PreeditStyle::Typed => yiime_render::PreeditStyle::Typed,
                    PreeditStyle::Rest => yiime_render::PreeditStyle::Rest,
                    PreeditStyle::Struck => yiime_render::PreeditStyle::Struck,
                },
            })
            .collect(),
        cursor: preedit.cursor,
    }
}

fn row(row: &Row) -> yiime_render::Row {
    yiime_render::Row {
        index: row.index.clone(),
        text: row.text.clone(),
        diff: row.diff.clone(),
        code: row.code.clone(),
        marker: row.marker.clone(),
        annotation: row
            .annotation
            .iter()
            .map(|(text, tone)| {
                let tone = match tone {
                    Tone::Gloss => yiime_render::Tone::Gloss,
                    Tone::Fresh => yiime_render::Tone::Fresh,
                    Tone::Faint => yiime_render::Tone::Faint,
                    Tone::Pos => yiime_render::Tone::Pos,
                    Tone::Separator => yiime_render::Tone::Separator,
                };
                (text.clone(), tone)
            })
            .collect(),
        cloud: row.cloud,
    }
}
