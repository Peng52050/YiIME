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
                anno_weight.saturating_sub(100) as i64,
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
        toggle_info(
            ui,
            page,
            tr("wave_bw.input_graph_decoder"),
            Some(tr("wave_bw.input_graph_decoder_info")),
            ("wave_bw", "input_graph_decoder"),
            cfg.input_graph_decoder,
            false,
        )?,
        toggle_info(
            ui,
            page,
            tr("wave_bw.trellis_aux_lock"),
            Some(tr("wave_bw.trellis_aux_lock_info")),
            ("wave_bw", "trellis_aux_lock"),
            cfg.trellis_aux_lock,
            false,
        )?,
        toggle_info(
            ui,
            page,
            tr("wave_bw.step_trace"),
            Some(tr("wave_bw.step_trace_info")),
            ("wave_bw", "step_trace"),
            cfg.step_trace,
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
    let active_tab = page.settings.unified_table_tab.min(1);
    let tab_switch = choice(
        ui,
        page,
        "wave-bw-table-tab",
        &[0usize, 1],
        active_tab,
        |idx| {
            if idx == 0 {
                "屏蔽词"
            } else {
                "自定义短语"
            }
        },
        Message::UnifiedTableTab,
    )?;
    let total_label = if active_tab == 0 {
        let total = page.settings.config.dictionaries.blocked.len();
        if total > 20 {
            format!("20 / {total}")
        } else {
            format!("共 {total} 条")
        }
    } else {
        let total = page.settings.config.custom_phrases.len();
        if total > 20 {
            format!("20 / {total}")
        } else {
            format!("共 {total} 条")
        }
    };
    tnodes.push(
        SettingRow::new(&total_label)
            .control(tab_switch)
            .build(ui, theme)?,
    );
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
    if active_tab == 0 {
        let tbl = &page.settings.blocked_table;
        let sel_cnt = tbl.selected_count();
        let del_label = if sel_cnt > 0 {
            format!("{} ({sel_cnt})", tr("wave_bw.unified_table_delete"))
        } else {
            tr("wave_bw.unified_table_delete").to_owned()
        };
        let del_btn = Button::new(&del_label).disabled(sel_cnt == 0).build(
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
                    let selected = tbl.is_selected(idx);
                    let btn = Button::new(if selected { "已选" } else { "选择" }).build(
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
    } else {
        let query = page
            .settings
            .fields
            .get(&FieldId::UnifiedTableSearch)
            .map(|e| e.text().trim().to_lowercase())
            .unwrap_or_default();
        let exp_btn = Button::new(tr("wave_bw.unified_table_export")).build(
            ui,
            theme,
            "wave-bw-tbl-exp",
            Message::BlockedTableExportTsv,
        )?;
        let open_phrases = Button::new("前往短语页编辑").build(
            ui,
            theme,
            "wave-bw-tbl-open-phrases",
            Message::Page(crate::page_id::PageId::Phrases),
        )?;
        tnodes.push(ui.scene().node(
            Style {
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                gap: page.gap(6.0),
                ..Style::default()
            },
            Visual::Group,
            &[exp_btn, open_phrases],
        )?);
        let matches: Vec<_> = page
            .settings
            .config
            .custom_phrases
            .iter()
            .filter(|p| {
                query.is_empty()
                    || p.code.to_lowercase().contains(&query)
                    || p.text.to_lowercase().contains(&query)
            })
            .take(20)
            .collect();
        if matches.is_empty() {
            tnodes.push(paragraph(
                ui,
                theme,
                tr("wave_bw.unified_table_empty"),
                None,
            )?);
        } else {
            let mut rnodes = Vec::new();
            for p in matches {
                let preview = if p.text.chars().count() > 18 {
                    let s: String = p.text.chars().take(18).collect();
                    format!("{s}…")
                } else {
                    p.text.clone()
                };
                let state = if p.enabled {
                    format!("权重 {}", p.weight)
                } else {
                    "已停用".to_owned()
                };
                rnodes.push(
                    SettingRow::new(&format!("{} → {preview}", p.code))
                        .detail(&state)
                        .build(ui, theme)?,
                );
            }
            tnodes.push(group(ui, theme, &rnodes)?);
        }
    }
    if let Some(("wave-bw-table", note)) = page.settings.notice.as_ref() {
        tnodes.push(paragraph(ui, theme, note, None)?);
    }
    out.extend(tnodes);
    Ok(out)
}
