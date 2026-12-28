//! `Wave BW` 净室增量特性设置卡片（挂载于「剪贴板与实验」页）。

use bamboo_slip::taffy::{FlexDirection, FlexWrap, NodeId, Style};
use bamboo_slip::{
    Button, RenderError, SettingRow, Stepper, TextField, Ui, Visual, group, paragraph,
    section_title,
};

use crate::i18n::tr;
use crate::message::{FieldId, Message};
use crate::view::Page;
use crate::view::parts::controls::{choice, toggle_info};

pub(super) fn render(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let cfg = &page.settings.config.wave_bw;
    let long_syl = Stepper::new(&cfg.long_input_syllables.to_string())
        .limits(cfg.long_input_syllables > 0, cfg.long_input_syllables < 12)
        .build(
            ui,
            theme,
            "wave-bw-long-syllables",
            Message::set(
                "wave_bw",
                "long_input_syllables",
                cfg.long_input_syllables.saturating_sub(1) as i64,
            ),
            Message::set(
                "wave_bw",
                "long_input_syllables",
                (cfg.long_input_syllables + 1) as i64,
            ),
        )?;
    let shown = Stepper::new(&cfg.shown_sentences.to_string())
        .limits(cfg.shown_sentences > 1, cfg.shown_sentences < 5)
        .build(
            ui,
            theme,
            "wave-bw-shown-sentences",
            Message::set(
                "wave_bw",
                "shown_sentences",
                cfg.shown_sentences.saturating_sub(1) as i64,
            ),
            Message::set(
                "wave_bw",
                "shown_sentences",
                (cfg.shown_sentences + 1) as i64,
            ),
        )?;
    let rank_pos = choice(
        ui,
        page,
        "wave-bw-rank-position",
        &[1usize, 2],
        if cfg.context_rank_position >= 2 { 2 } else { 1 },
        |pos| {
            if pos == 1 {
                tr("wave_bw.rank_pos_1")
            } else {
                tr("wave_bw.rank_pos_2")
            }
        },
        |pos| Message::set("wave_bw", "context_rank_position", pos as i64),
    )?;
    let cand_latin = page
        .settings
        .fields
        .get(&FieldId::WaveBwCandidateLatinFont)
        .map(|edit| {
            TextField::new(edit)
                .raw_keys()
                .placeholder("JetBrains Mono")
                .build(
                    ui,
                    theme,
                    "wave-bw-cand-latin",
                    |e| Message::Edit(FieldId::WaveBwCandidateLatinFont, e),
                    Some(Message::Commit(FieldId::WaveBwCandidateLatinFont)),
                    None,
                )
        })
        .transpose()?;
    let anno_latin = page
        .settings
        .fields
        .get(&FieldId::WaveBwAnnotationLatinFont)
        .map(|edit| {
            TextField::new(edit).raw_keys().placeholder("Inter").build(
                ui,
                theme,
                "wave-bw-anno-latin",
                |e| Message::Edit(FieldId::WaveBwAnnotationLatinFont, e),
                Some(Message::Commit(FieldId::WaveBwAnnotationLatinFont)),
                None,
            )
        })
        .transpose()?;
    let anno_weight = cfg.annotation_font_weight;
    let weight_step = Stepper::new(&anno_weight.to_string())
        .limits(anno_weight >= 100, anno_weight <= 800)
        .build(
            ui,
            theme,
            "wave-bw-anno-weight",
            Message::set(
                "wave_bw",
                "annotation_font_weight",
                (if anno_weight <= 100 {
                    0
                } else {
                    anno_weight - 100
                }) as i64,
            ),
            Message::set(
                "wave_bw",
                "annotation_font_weight",
                (if anno_weight == 0 {
                    400
                } else {
                    (anno_weight + 100).min(900)
                }) as i64,
            ),
        )?;
    let mut rows = vec![
        SettingRow::new(tr("wave_bw.long_input_syllables"))
            .info(tr("wave_bw.long_input_syllables_info"))
            .control(long_syl)
            .build(ui, theme)?,
        SettingRow::new(tr("wave_bw.shown_sentences"))
            .control(shown)
            .build(ui, theme)?,
        toggle_info(
            ui,
            page,
            tr("wave_bw.context_rank"),
            None,
            ("wave_bw", "context_rank"),
            cfg.context_rank,
            false,
        )?,
        toggle_info(
            ui,
            page,
            tr("wave_bw.context_compose"),
            None,
            ("wave_bw", "context_compose"),
            cfg.context_compose,
            false,
        )?,
        toggle_info(
            ui,
            page,
            tr("wave_bw.context_predict"),
            None,
            ("wave_bw", "context_predict"),
            cfg.context_predict,
            false,
        )?,
        SettingRow::new(tr("wave_bw.context_rank_position"))
            .control(rank_pos)
            .build(ui, theme)?,
        toggle_info(
            ui,
            page,
            tr("wave_bw.autocorrect_deletion"),
            None,
            ("wave_bw", "autocorrect_deletion"),
            cfg.autocorrect_deletion,
            false,
        )?,
        toggle_info(
            ui,
            page,
            tr("wave_bw.autocorrect_insertion"),
            None,
            ("wave_bw", "autocorrect_insertion"),
            cfg.autocorrect_insertion,
            false,
        )?,
        toggle_info(
            ui,
            page,
            tr("wave_bw.direct_aux_first"),
            None,
            ("wave_bw", "direct_aux_first"),
            cfg.direct_aux_first,
            false,
        )?,
        toggle_info(
            ui,
            page,
            tr("wave_bw.mispronunciation_tolerance"),
            None,
            ("wave_bw", "mispronunciation_tolerance"),
            cfg.mispronunciation_tolerance,
            false,
        )?,
        toggle_info(
            ui,
            page,
            tr("wave_bw.commit_sentence_on_switch"),
            None,
            ("wave_bw", "commit_sentence_on_switch"),
            cfg.commit_sentence_on_switch,
            false,
        )?,
        toggle_info(
            ui,
            page,
            tr("wave_bw.ctrl_quick_select"),
            None,
            ("wave_bw", "ctrl_quick_select"),
            cfg.ctrl_quick_select,
            false,
        )?,
        toggle_info(
            ui,
            page,
            tr("wave_bw.english_auto_punct"),
            None,
            ("wave_bw", "english_auto_punct"),
            cfg.english_auto_punct,
            false,
        )?,
        toggle_info(
            ui,
            page,
            tr("wave_bw.mcp_enabled"),
            Some(tr("wave_bw.mcp_enabled_info")),
            ("wave_bw", "mcp_enabled"),
            cfg.mcp_enabled,
            false,
        )?,
        SettingRow::new(tr("wave_bw.annotation_font_weight"))
            .control(weight_step)
            .build(ui, theme)?,
    ];
    if let Some(ctrl) = cand_latin {
        rows.push(
            SettingRow::new(tr("wave_bw.candidate_latin_font"))
                .control(ctrl)
                .build(ui, theme)?,
        );
    }
    if let Some(ctrl) = anno_latin {
        rows.push(
            SettingRow::new(tr("wave_bw.annotation_latin_font"))
                .control(ctrl)
                .build(ui, theme)?,
        );
    }
    let mut out = vec![
        section_title(ui, theme, tr("wave_bw.section"))?,
        group(ui, theme, &rows)?,
    ];
    out.push(section_title(ui, theme, tr("wave_bw.unified_table_title"))?);
    let mut tnodes = Vec::new();
    if let Some(search_edit) = page.settings.fields.get(&FieldId::UnifiedTableSearch) {
        let search = TextField::new(search_edit)
            .raw_keys()
            .placeholder(tr("wave_bw.unified_table_search"))
            .build(
                ui,
                theme,
                "wave-bw-table-search",
                |e| Message::Edit(FieldId::UnifiedTableSearch, e),
                None,
                None,
            )?;
        tnodes.push(search);
    }
    let tbl = &page.settings.blocked_table;
    let sel_cnt = tbl.selected_count();
    let del_btn = Button::new(tr("wave_bw.unified_table_delete"))
        .disabled(sel_cnt == 0)
        .build(
            ui,
            theme,
            "wave-bw-tbl-del",
            Message::BlockedTableDeleteSelected,
        )?;
    let undo_btn = Button::new(tr("wave_bw.unified_table_undo")).build(
        ui,
        theme,
        "wave-bw-tbl-undo",
        Message::BlockedTableUndo,
    )?;
    let imp_btn = Button::new(tr("wave_bw.unified_table_import")).build(
        ui,
        theme,
        "wave-bw-tbl-imp",
        Message::BlockedTableImportTsv,
    )?;
    let exp_btn = Button::new(tr("wave_bw.unified_table_export")).build(
        ui,
        theme,
        "wave-bw-tbl-exp",
        Message::BlockedTableExportTsv,
    )?;
    tnodes.push(ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            gap: page.gap(6.0),
            ..Style::default()
        },
        Visual::Group,
        &[del_btn, undo_btn, imp_btn, exp_btn],
    )?);
    let vis = tbl.visible_indices();
    if vis.is_empty() {
        tnodes.push(paragraph(
            ui,
            theme,
            tr("wave_bw.unified_table_empty"),
            None,
        )?);
    } else {
        let mut rnodes = Vec::new();
        for idx in vis.into_iter().take(20) {
            if let Some(entry) = tbl.entries().get(idx) {
                let btn = Button::new("选择").build(
                    ui,
                    theme,
                    ("wave-bw-tbl-row", idx),
                    Message::BlockedTableToggle(idx),
                )?;
                rnodes.push(SettingRow::new(&entry.key).control(btn).build(ui, theme)?);
            }
        }
        tnodes.push(group(ui, theme, &rnodes)?);
    }
    if let Some(("wave-bw-table", note)) = page.settings.notice.as_ref() {
        tnodes.push(paragraph(ui, theme, note, None)?);
    }
    out.extend(tnodes);
    Ok(out)
}
