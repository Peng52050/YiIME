//! 「候选」页：每页几个、译文、输出字形、拼音行声调，候选后面的 emoji / 颜文字 / 符号，排序（学习、本地整句模型），英文词。

use bamboo_slip::taffy::{Dimension, FlexDirection, FlexWrap, JustifyContent, NodeId, Style};
use bamboo_slip::{
    Branch, Button, RenderError, SettingRow, Stepper, TextField, Ui, Visual, group, section_title,
};
use yiime_core::{ENGLISH_CANDIDATES_MAX, TraditionalVariant};
use yiime_platform::{EmojiCount, MAX_PAGE_SIZE, NumpadDigit};

use crate::i18n::{tr, tr_args};
use crate::message::{FieldId, Message, Popup};
use crate::support::Feature;
use crate::view::Page;
use crate::view::parts::branch::{branch, nested};
use crate::view::parts::controls::{choice, select, toggle_info, toggle_with};
use crate::view::parts::dual_pane::{badge_wrap, finish_dual, note_box, side_card, status_row};

pub fn candidates(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let config = &page.settings.config;
    let general = &config.general;
    let mut out = Vec::new();

    let size = general.page_size();
    let stepper = Stepper::new(&size.to_string())
        .limits(size > 1, size < MAX_PAGE_SIZE)
        .build(
            ui,
            theme,
            "page-size",
            Message::set("general", "page_size", (size - 1) as i64),
            Message::set("general", "page_size", (size + 1) as i64),
        )?;
    let traditional = select(
        ui,
        page,
        Popup::Traditional,
        (
            general.traditional().label(),
            &TraditionalVariant::ALL.map(TraditionalVariant::label),
        ),
        150.0,
        false,
    )?;
    let mut rows = vec![
        SettingRow::new(tr("candidates.page_size"))
            .control(stepper)
            .build(ui, theme)?,
        SettingRow::new(tr("candidates.traditional"))
            .info(tr("candidates.traditional_info"))
            .control(traditional)
            .build(ui, theme)?,
    ];
    if Feature::NumpadDigit.here() {
        let numpad = choice(
            ui,
            page,
            "numpad-digit",
            &NumpadDigit::ALL,
            general.numpad_digit,
            NumpadDigit::label,
            |value| Message::set("general", "numpad_digit", value.key()),
        )?;
        rows.insert(
            1,
            SettingRow::new(tr("candidates.numpad_digit"))
                .info(tr("candidates.numpad_digit_info"))
                .control(numpad)
                .build(ui, theme)?,
        );
    }
    if Feature::ShowTones.here() {
        rows.push(toggle_info(
            ui,
            page,
            tr("candidates.show_tones"),
            Some(tr("candidates.show_tones_info")),
            ("general", "show_tones"),
            general.show_tones,
            false,
        )?);
    }
    let (sub_tab, sub_bar) = crate::view::content::page_subtabs(
        ui,
        page,
        crate::page_id::PageId::Candidates,
        "candidates-tab",
        &[
            tr("candidates.summary_tab_display"),
            tr("candidates.summary_tab_sources"),
            tr("candidates.summary_tab_ranking"),
            tr("candidates.summary_tab_tips"),
        ],
    )?;
    let show_all = sub_bar.is_none();
    if show_all || sub_tab == 0 {
        out.push(section_title(ui, theme, tr("candidates.section_display"))?);
        out.push(group(ui, theme, &rows)?);
    }

    let rows = vec![
        count(
            ui,
            page,
            Popup::Emoji,
            tr("candidates.emoji"),
            tr("candidates.emoji_info"),
            general.emoji,
        )?,
        count(
            ui,
            page,
            Popup::Kaomoji,
            tr("candidates.kaomoji"),
            tr("candidates.kaomoji_info"),
            general.kaomoji,
        )?,
        count(
            ui,
            page,
            Popup::Symbols,
            tr("candidates.symbols"),
            tr("candidates.symbols_info"),
            general.symbols,
        )?,
    ];
    if show_all || sub_tab == 0 {
        out.push(section_title(ui, theme, tr("candidates.section_extras"))?);
        out.push(group(ui, theme, &rows)?);
    }

    let rows = vec![
        toggle_info(
            ui,
            page,
            tr("candidates.learning"),
            Some(tr("candidates.learning_info")),
            ("general", "learning"),
            general.learning,
            false,
        )?,
        toggle_info(
            ui,
            page,
            tr("candidates.local_model"),
            Some(tr("candidates.local_model_info")),
            ("model", "enabled"),
            config.model.enabled,
            false,
        )?,
    ];
    if show_all || sub_tab == 2 {
        out.push(section_title(ui, theme, tr("candidates.section_ranking"))?);
        out.push(group(ui, theme, &rows)?);
    }

    let english = toggle_info(
        ui,
        page,
        tr("candidates.english_in_chinese"),
        Some("hello、compa → company"),
        ("general", "english_in_chinese"),
        general.english_in_chinese,
        false,
    )?;
    let english_branch = branch(ui, page, "english", english, |ui| {
        Ok(vec![
            SettingRow::new(tr("candidates.english_max"))
                .info(tr("candidates.english_max_info"))
                .control(english_max_stepper(
                    ui,
                    page,
                    general.english_max_in_chinese(),
                    !general.english_in_chinese,
                )?)
                .build(ui, theme)?,
            SettingRow::new(tr("candidates.english_position"))
                .info(tr("candidates.english_position_info"))
                .control(english_min_stepper(
                    ui,
                    page,
                    general.english_min_position(),
                    !general.english_in_chinese,
                )?)
                .build(ui, theme)?,
            toggle_with(
                ui,
                page,
                tr("candidates.chinese_first"),
                ("general", "chinese_first"),
                general.chinese_first,
                !general.english_in_chinese,
            )?,
        ])
    })?;
    if show_all || sub_tab == 0 {
        out.push(nested(ui, page, vec![english_branch])?);
    }

    let sc = &config.super_comment;
    let sc_enabled = toggle_info(
        ui,
        page,
        tr("candidates.marker_show"),
        Some(tr("candidates.marker_help")),
        ("super_comment", "enabled"),
        sc.enabled,
        false,
    )?;
    let priority_row = SettingRow::new(tr("candidates.user_word_priority"))
        .info(tr("candidates.user_word_priority_info"))
        .control(choice(
            ui,
            page,
            "user-word-priority",
            &["top", "boost", "normal"],
            match sc.user_word_priority.trim() {
                "boost" => "boost",
                "normal" => "normal",
                _ => "top",
            },
            |v| match v {
                "boost" => tr("candidates.priority_boost"),
                "normal" => tr("candidates.priority_normal"),
                _ => tr("candidates.priority_top"),
            },
            |val| Message::set("super_comment", "user_word_priority", val),
        )?)
        .build(ui, theme)?;
    let delimiter_row = SettingRow::new(tr("candidates.delimiter_single_char"))
        .info(tr("candidates.delimiter_single_char_info"))
        .control(choice(
            ui,
            page,
            "delimiter-single-char",
            &["aux_and_trailing", "always", "off"],
            match general.delimiter_single_char_first.trim() {
                "always" => "always",
                "off" => "off",
                _ => "aux_and_trailing",
            },
            |v| match v {
                "always" => tr("candidates.delimiter_always"),
                "off" => tr("candidates.delimiter_off"),
                _ => tr("candidates.delimiter_aux_trailing"),
            },
            |val| Message::set("general", "delimiter_single_char_first", val),
        )?)
        .build(ui, theme)?;
    let auto_word_row = SettingRow::new(tr("candidates.auto_word_mode"))
        .info(tr("candidates.auto_word_mode_info"))
        .control(choice(
            ui,
            page,
            "auto-word-mode",
            &["explicit_only", "auto", "off"],
            match general.auto_word_mode.trim() {
                "auto" => "auto",
                "off" => "off",
                _ => "explicit_only",
            },
            |v| match v {
                "auto" => tr("candidates.auto_word_auto"),
                "off" => tr("candidates.auto_word_off"),
                _ => tr("candidates.auto_word_explicit"),
            },
            |val| Message::set("general", "auto_word_mode", val),
        )?)
        .build(ui, theme)?;
    let code_rule_row = SettingRow::new(tr("candidates.user_word_code_rule"))
        .info(tr("candidates.user_word_code_rule_info"))
        .control(choice(
            ui,
            page,
            "user-word-code-rule",
            &["per_char", "phrase_2", "phrase_4", "pinyin_only"],
            match general.user_word_code_rule.trim() {
                "phrase_2" => "phrase_2",
                "phrase_4" => "phrase_4",
                "pinyin_only" => "pinyin_only",
                _ => "per_char",
            },
            |v| match v {
                "phrase_2" => tr("candidates.code_rule_phrase_2"),
                "phrase_4" => tr("candidates.code_rule_phrase_4"),
                "pinyin_only" => tr("candidates.code_rule_pinyin_only"),
                _ => tr("candidates.code_rule_per_char"),
            },
            |val| Message::set("general", "user_word_code_rule", val),
        )?)
        .build(ui, theme)?;
    let sc_branch = branch(ui, page, "super-comment", sc_enabled, |ui| {
        let scale_pct = (sc.clamped_scale() * 100.0).round() as i64;
        let opacity_pct = (sc.clamped_opacity() * 100.0).round() as i64;
        // 窄窗口下让标题独占一行，给数值控件和输入框预留完整宽度。
        let marker_row = |label| {
            let row = SettingRow::new(label);
            if page.content_width < page.px(430.0) {
                row.stacked()
            } else {
                row
            }
        };
        let mut children = vec![
            marker_row(tr("candidates.marker_position"))
                .control(choice(
                    ui,
                    page,
                    "marker-position",
                    &["suffix", "prefix", "comment", "superscript", "subscript"],
                    sc.normalized_position(),
                    |v| match v {
                        "prefix" => tr("candidates.marker_pos_prefix"),
                        "comment" => tr("candidates.marker_pos_comment"),
                        "superscript" => tr("candidates.marker_pos_sup"),
                        "subscript" => tr("candidates.marker_pos_sub"),
                        _ => tr("candidates.marker_pos_suffix"),
                    },
                    |val| Message::set("super_comment", "marker_position", val),
                )?)
                .build(ui, theme)?,
            marker_row(tr("candidates.marker_scale"))
                .info(tr("candidates.marker_scale_info"))
                .control(
                    bamboo_slip::Stepper::new(&format!("{scale_pct}%"))
                        .limits(scale_pct > 40, scale_pct < 100)
                        .build(
                            ui,
                            theme,
                            "marker-scale",
                            Message::set(
                                "super_comment",
                                "marker_scale",
                                ((scale_pct - 5).max(40) as f64) / 100.0,
                            ),
                            Message::set(
                                "super_comment",
                                "marker_scale",
                                ((scale_pct + 5).min(100) as f64) / 100.0,
                            ),
                        )?,
                )
                .build(ui, theme)?,
            marker_row(tr("candidates.marker_opacity"))
                .info(tr("candidates.marker_opacity_info"))
                .control(
                    bamboo_slip::Stepper::new(&format!("{opacity_pct}%"))
                        .limits(opacity_pct > 20, opacity_pct < 100)
                        .build(
                            ui,
                            theme,
                            "marker-opacity",
                            Message::set(
                                "super_comment",
                                "marker_opacity",
                                ((opacity_pct - 5).max(20) as f64) / 100.0,
                            ),
                            Message::set(
                                "super_comment",
                                "marker_opacity",
                                ((opacity_pct + 5).min(100) as f64) / 100.0,
                            ),
                        )?,
                )
                .build(ui, theme)?,
        ];
        // 符号区单独占一行，实际宽度由卡片内边距和缩放决定。
        let mut buttons = Vec::with_capacity(yiime_platform::BUILTIN_MARKER_SYMBOLS.len());
        for &symbol in yiime_platform::BUILTIN_MARKER_SYMBOLS {
            let button = Button::new(symbol).build(
                ui,
                theme,
                ("marker-sym", symbol),
                Message::CopyMarker(symbol),
            )?;
            ui.scene().restyle(button, |style| {
                style.size.width = Dimension::length(page.px(40.0));
                style.size.height = Dimension::length(page.px(36.0));
                style.justify_content = JustifyContent::CENTER;
                style.padding.left = bamboo_slip::taffy::LengthPercentage::length(0.0);
                style.padding.right = style.padding.left;
            })?;
            buttons.push(button);
        }
        let palette = ui.scene().node(
            Style {
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                gap: page.gap(6.0),
                ..Style::default()
            },
            Visual::Group,
            &buttons,
        )?;
        let feedback = match &page.settings.notice {
            Some(("marker-copy", text)) => text.as_str(),
            _ => tr("candidates.marker_copy"),
        };
        children.push(
            SettingRow::new(tr("candidates.marker_picker"))
                .detail(feedback)
                .stacked()
                .control(palette)
                .build(ui, theme)?,
        );
        for (field, label) in [
            ("show_tone_pinyin", tr("candidates.show_tone_pinyin")),
            ("show_aux_hint", tr("candidates.show_aux_hint")),
            ("show_chaizi", tr("candidates.show_chaizi")),
        ] {
            let value = match field {
                "show_tone_pinyin" => sc.show_tone_pinyin,
                "show_aux_hint" => sc.show_aux_hint,
                _ => sc.show_chaizi,
            };
            children.push(toggle_info(
                ui,
                page,
                label,
                None,
                ("super_comment", field),
                value,
                false,
            )?);
        }
        for (id, label, placeholder) in [
            (
                FieldId::MarkerShortcode,
                tr("candidates.marker_shortcode"),
                tr("candidates.marker_shortcode_ph"),
            ),
            (
                FieldId::MarkerUserPhrase,
                tr("candidates.marker_user_phrase"),
                tr("candidates.marker_user_phrase_ph"),
            ),
            (
                FieldId::MarkerUserDict,
                tr("candidates.marker_user_dict"),
                tr("candidates.marker_user_dict_ph"),
            ),
            (
                FieldId::MarkerSystemWord,
                tr("candidates.marker_system_word"),
                tr("candidates.marker_system_word_ph"),
            ),
            (
                FieldId::MarkerAiWord,
                tr("candidates.marker_ai_word"),
                tr("candidates.marker_ai_word_ph"),
            ),
            (
                FieldId::MarkerCustomPhrase,
                tr("candidates.marker_custom_phrase"),
                tr("candidates.marker_optional_ph"),
            ),
            (
                FieldId::MarkerSentence,
                tr("candidates.marker_sentence"),
                tr("candidates.marker_optional_ph"),
            ),
        ] {
            if let Some(edit) = page.settings.fields.get(&id) {
                let input = TextField::new(edit)
                    .placeholder(placeholder)
                    .width(160.0)
                    .build(
                        ui,
                        theme,
                        ("field", id),
                        move |edit| Message::Edit(id, edit),
                        Some(Message::Commit(id)),
                        Some(Message::Cancel(id)),
                    )?;
                children.push(marker_row(label).control(input).build(ui, theme)?);
            }
        }
        Ok(children)
    })?;
    if show_all || sub_tab == 1 {
        out.push(section_title(ui, theme, tr("candidates.section_markers"))?);
        out.push(nested(
            ui,
            page,
            vec![
                sc_branch,
                Branch::leaf(priority_row),
                Branch::leaf(delimiter_row),
                Branch::leaf(auto_word_row),
                Branch::leaf(code_rule_row),
            ],
        )?);
    }

    let st = &config.super_tips;
    let st_enabled = toggle_info(
        ui,
        page,
        tr("candidates.super_tips_enabled"),
        Some(tr("candidates.super_tips_enabled_info")),
        ("super_tips", "enabled"),
        st.enabled,
        false,
    )?;
    let st_branch = branch(ui, page, "super-tips", st_enabled, |ui| {
        let mut children = Vec::new();
        if let Some(edit) = page.settings.fields.get(&FieldId::SuperTipsCommitKey) {
            let input = TextField::new(edit).placeholder(".").width(100.0).build(
                ui,
                theme,
                ("field", FieldId::SuperTipsCommitKey),
                move |edit| Message::Edit(FieldId::SuperTipsCommitKey, edit),
                Some(Message::Commit(FieldId::SuperTipsCommitKey)),
                Some(Message::Cancel(FieldId::SuperTipsCommitKey)),
            )?;
            let conflict_msg = st
                .conflicts_with_page_keys(general.page_keys())
                .then_some(tr("candidates.super_tips_commit_key_conflict"));
            let info_text = conflict_msg.unwrap_or(tr("candidates.super_tips_commit_key_info"));
            children.push(
                SettingRow::new(tr("candidates.super_tips_commit_key"))
                    .info(info_text)
                    .control(input)
                    .build(ui, theme)?,
            );
        }
        let import_btn = Button::new(tr("candidates.tips_import")).build(
            ui,
            theme,
            "import-tips",
            Message::ImportTips,
        )?;
        children.push(crate::view::parts::actions::with_notice(
            ui,
            page,
            SettingRow::new(tr("candidates.tips_import_title"))
                .detail(tr("candidates.tips_import_help"))
                .stacked()
                .control(import_btn),
            "super_tips",
        )?);
        Ok(children)
    })?;
    if show_all || sub_tab == 3 {
        out.push(section_title(
            ui,
            theme,
            tr("candidates.section_super_tips"),
        )?);
        out.push(nested(ui, page, vec![st_branch])?);
    }

    let on_off = |on: bool| {
        if on {
            tr("common.on")
        } else {
            tr("common.off")
        }
    };
    let priority_label = match sc.user_word_priority.trim() {
        "boost" => tr("candidates.priority_boost"),
        "normal" => tr("candidates.priority_normal"),
        _ => tr("candidates.priority_top"),
    };
    let extras_summary = tr_args(
        "candidates.summary_extras",
        &[
            ("emoji", &general.emoji.get()),
            ("kaomoji", &general.kaomoji.get()),
            ("symbols", &general.symbols.get()),
        ],
    );
    let english_summary = if general.english_in_chinese {
        tr_args(
            "candidates.summary_english_max",
            &[
                ("max", &general.english_max_in_chinese()),
                ("position", &general.english_min_position()),
            ],
        )
    } else {
        tr("common.off").to_owned()
    };
    let marker_summary = if sc.enabled {
        tr_args(
            "candidates.summary_marker_scale",
            &[
                ("scale", &((sc.clamped_scale() * 100.0).round() as i64)),
                ("opacity", &((sc.clamped_opacity() * 100.0).round() as i64)),
            ],
        )
    } else {
        tr("common.off").to_owned()
    };
    let tips_summary = if st.enabled {
        let key = st.commit_key.trim();
        if key.is_empty() {
            tr("candidates.summary_tips_no_key").to_owned()
        } else {
            tr_args("candidates.summary_tips_commit_key", &[("key", &key)])
        }
    } else {
        tr("common.off").to_owned()
    };
    let tips_conflict = st.enabled && st.conflicts_with_page_keys(general.page_keys());
    let mut preview_body = vec![
        status_row(
            ui,
            page,
            tr("candidates.page_size"),
            &tr_args("candidates.summary_count", &[("count", &size)]),
            true,
        )?,
        status_row(
            ui,
            page,
            tr("candidates.traditional"),
            general.traditional().label(),
            false,
        )?,
        status_row(
            ui,
            page,
            tr("candidates.section_extras"),
            &extras_summary,
            false,
        )?,
        status_row(
            ui,
            page,
            tr("candidates.learning"),
            on_off(general.learning),
            general.learning,
        )?,
        status_row(
            ui,
            page,
            tr("candidates.local_model"),
            on_off(config.model.enabled),
            config.model.enabled,
        )?,
        status_row(
            ui,
            page,
            tr("candidates.english_in_chinese"),
            &english_summary,
            false,
        )?,
        status_row(
            ui,
            page,
            tr("candidates.marker_show"),
            &marker_summary,
            false,
        )?,
        status_row(
            ui,
            page,
            tr("candidates.user_word_priority"),
            priority_label,
            false,
        )?,
        status_row(
            ui,
            page,
            tr("candidates.super_tips_enabled"),
            &tips_summary,
            st.enabled,
        )?,
    ];
    let mut badges = Vec::new();
    if general.show_tones {
        badges.push((tr("candidates.summary_tone_display"), true));
    }
    if sc.show_tone_pinyin {
        badges.push((tr("candidates.summary_tone_pinyin"), false));
    }
    if sc.show_aux_hint {
        badges.push((tr("candidates.summary_aux_hint"), false));
    }
    if sc.show_chaizi {
        badges.push((tr("candidates.summary_chaizi_hint"), false));
    }
    if !badges.is_empty() {
        preview_body.push(badge_wrap(ui, page, &badges)?);
    }
    if tips_conflict {
        preview_body.push(note_box(
            ui,
            page,
            tr("candidates.super_tips_commit_key_conflict"),
        )?);
    } else {
        preview_body.push(note_box(ui, page, tr("candidates.summary_note"))?);
    }
    let right = vec![side_card(
        ui,
        page,
        tr("candidates.summary_title"),
        Some(if general.learning {
            tr("candidates.summary_live")
        } else {
            tr("candidates.summary_static")
        }),
        &preview_body,
    )?];
    let dual = finish_dual(ui, page, out, right)?;
    if let Some(bar) = sub_bar {
        let tip = crate::view::cq::tip_footer(ui, page, tr("candidates.summary_note2"))?;
        let mut res = Vec::with_capacity(dual.len() + 2);
        res.push(bar);
        res.extend(dual);
        res.push(tip);
        Ok(res)
    } else {
        Ok(dual)
    }
}

fn english_max_stepper(
    ui: &mut Ui<Message>,
    page: &Page,
    current: usize,
    disabled: bool,
) -> Result<NodeId, RenderError> {
    Stepper::new(&current.to_string())
        .limits(current > 1, current < ENGLISH_CANDIDATES_MAX)
        .disabled(disabled)
        .build(
            ui,
            &page.theme,
            "english-max",
            Message::set("general", "english_max_in_chinese", (current - 1) as i64),
            Message::set("general", "english_max_in_chinese", (current + 1) as i64),
        )
}

fn english_min_stepper(
    ui: &mut Ui<Message>,
    page: &Page,
    current: usize,
    disabled: bool,
) -> Result<NodeId, RenderError> {
    Stepper::new(&current.to_string())
        .limits(current > 1, current < MAX_PAGE_SIZE)
        .disabled(disabled)
        .build(
            ui,
            &page.theme,
            "english-min-position",
            Message::set("general", "english_min_position", (current - 1) as i64),
            Message::set("general", "english_min_position", (current + 1) as i64),
        )
}

/// 候选后面一次最多配几个：不显示、1–3 个。
fn count(
    ui: &mut Ui<Message>,
    page: &Page,
    popup: Popup,
    title: &str,
    example: &str,
    current: EmojiCount,
) -> Result<NodeId, RenderError> {
    let labels: Vec<String> = (0..=EmojiCount::MAX).map(EmojiCount::label).collect();
    let options: Vec<&str> = labels.iter().map(String::as_str).collect();
    let control = select(
        ui,
        page,
        popup,
        (&EmojiCount::label(current.get()), &options),
        120.0,
        false,
    )?;
    SettingRow::new(title)
        .info(example)
        .control(control)
        .build(ui, &page.theme)
}
