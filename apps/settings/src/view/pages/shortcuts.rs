//! 「快捷键」页：翻页与模式（翻页键，平台接了的额外翻页键、高亮移动键、标点切换键，表达式、问字、? 进问字），候选上的键（平台接了的上屏键、译词上屏、删除、翻译选中文字），
//! 恢复默认，页底列组句中固定的键。

use bamboo_slip::taffy::{FlexDirection, LengthPercentage, NodeId, Rect, Style};
use bamboo_slip::{
    Branch, Button, Checkbox, KeyRecorder, RenderError, SettingRow, Ui, Visual, group, paragraph,
    section_title,
};
use yiime_core::ModeKeys;
use yiime_platform::{HighlightKeys, KeyCombo, PAGE_KEY_OPTIONS, QuickSelectKeys};

use crate::i18n::{tr, tr_args};
use crate::message::Message;
use crate::shortcut::Shortcut;
use crate::support::Feature;
use crate::view::Page;
use crate::view::parts::actions::with_notice;
use crate::view::parts::branch::{branch, nested};
use crate::view::parts::controls::{choice, pick, switch, toggle_info};
use crate::view::parts::dual_pane::{badge_wrap, finish_dual, note_box, side_card, status_row};

pub fn shortcuts(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let config = &page.settings.config;
    let mut out = Vec::new();

    let (previous, next) = config.general.page_keys();
    let pair = format!("{previous}{next}");
    let labels: Vec<String> = PAGE_KEY_OPTIONS
        .iter()
        .map(|keys| keys.chars().map(String::from).collect::<Vec<_>>().join(" "))
        .collect();
    let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
    let selected = PAGE_KEY_OPTIONS
        .iter()
        .position(|keys| *keys == pair)
        .unwrap_or(0);
    let page_keys = pick(ui, page, "page-keys", (&labels, selected), false, |index| {
        Message::set("general", "page_keys", PAGE_KEY_OPTIONS[index])
    })?;
    let mode = config.shortcut.mode.sanitized();
    let mut rows = vec![
        SettingRow::new(tr("shortcuts.page_keys"))
            .info(tr("shortcuts.page_keys_info"))
            .control(page_keys)
            .build(ui, theme)?,
    ];
    rows.extend(extra_keys(ui, page, &labels)?);
    rows.extend([
        SettingRow::new(tr("shortcuts.expression"))
            .info(tr("shortcuts.expression_info"))
            .control(mode_key(ui, page, "expression", mode.expression)?)
            .build(ui, theme)?,
        SettingRow::new(tr("shortcuts.lookup"))
            .info(tr("shortcuts.lookup_info"))
            .control(mode_key(ui, page, "question", mode.question)?)
            .build(ui, theme)?,
        toggle_info(
            ui,
            page,
            tr("shortcuts.question_lookup"),
            None,
            ("shortcut", "question_mark"),
            mode.question_mark,
            false,
        )?,
        toggle_info(
            ui,
            page,
            tr("shortcuts.calendar_first"),
            Some(tr("shortcuts.calendar_first_info")),
            ("general", "calendar_shortcuts_first"),
            config.general.calendar_shortcuts_first,
            false,
        )?,
    ]);
    if Feature::VClipboardArg.here() {
        rows.push(toggle_info(
            ui,
            page,
            tr("shortcuts.v_clipboard_cb"),
            Some(tr("shortcuts.v_clipboard_cb_info")),
            ("general", "v_mode_clipboard_cb"),
            config.general.v_mode_clipboard_cb,
            false,
        )?);
    }
    let (sub_tab, sub_bar) = crate::view::content::page_subtabs(
        ui,
        page,
        crate::page_id::PageId::Shortcuts,
        "shortcuts-tab",
        &["翻页与选词", "功能快捷键", "录制与冲突"],
    )?;
    let show_all = sub_bar.is_none();
    if show_all || sub_tab == 0 {
        out.push(section_title(ui, theme, tr("shortcuts.section_paging"))?);
        out.push(group(ui, theme, &rows)?);
    }

    let mut rows = Vec::new();
    if Feature::EnterTranslation.here() {
        rows.push(toggle_info(
            ui,
            page,
            tr("shortcuts.enter_translation"),
            Some(tr("shortcuts.enter_translation_info")),
            ("shortcut", "enter_translation"),
            config.shortcut.enter_translation,
            false,
        )?);
    }
    if Feature::CommitKeys.here() {
        rows.push(recorder(ui, page, Shortcut::CommitCandidate, None, false)?);
        rows.push(recorder(ui, page, Shortcut::CommitRaw, None, false)?);
    }
    rows.extend([
        recorder(
            ui,
            page,
            Shortcut::Translation,
            Some(tr("shortcuts.translation_info")),
            false,
        )?,
        recorder(
            ui,
            page,
            Shortcut::TranslationSecond,
            Some(tr("shortcuts.translation_second_info")),
            false,
        )?,
        recorder(
            ui,
            page,
            Shortcut::TranslateSelection,
            Some(tr("shortcuts.translate_selection_info")),
            false,
        )?,
    ]);
    if Feature::CloudRequestControls.here() {
        rows.push(recorder(
            ui,
            page,
            Shortcut::Predict,
            Some(tr("shortcuts.predict_info")),
            false,
        )?);
    }
    if Feature::Pronounce.here() {
        rows.push(recorder(
            ui,
            page,
            Shortcut::Pronounce,
            Some(tr("shortcuts.pronounce_info")),
            false,
        )?);
    }
    if Feature::PickChar.here() {
        let mut pick_labels: Vec<String> = vec![tr("common.off").to_owned()];
        let mut pick_values: Vec<&'static str> = vec![""];
        for (pair, label) in PAGE_KEY_OPTIONS.iter().zip(labels.iter()) {
            pick_labels.push((*label).to_owned());
            pick_values.push(pair);
        }
        let pick_label_refs: Vec<&str> = pick_labels.iter().map(String::as_str).collect();
        let current_pair = config.shortcut.pick_char_keys.as_str();
        let pick_selected = pick_values
            .iter()
            .position(|v| *v == current_pair)
            .unwrap_or(0);
        let pick_pair_ctrl = pick(
            ui,
            page,
            "pick-char-keys",
            (&pick_label_refs, pick_selected),
            false,
            move |index| Message::set("shortcut", "pick_char_keys", pick_values[index]),
        )?;
        let pick_pair_row = SettingRow::new(tr("shortcuts.pick_char_keys"))
            .info(tr("shortcuts.pick_char_keys_info"))
            .control(pick_pair_ctrl);
        rows.push(with_notice(ui, page, pick_pair_row, "pick_char_keys")?);
        rows.push(recorder(
            ui,
            page,
            Shortcut::PickChar,
            Some(tr("shortcuts.pick_char_info")),
            false,
        )?);
    }
    if Feature::TranslatePanel.here() {
        rows.push(recorder(
            ui,
            page,
            Shortcut::TranslatePanel,
            Some(tr("shortcuts.translate_panel_info")),
            false,
        )?);
    }
    let mut rows: Vec<Branch> = rows.into_iter().map(Branch::leaf).collect();
    if Feature::SingleChars.here() {
        let enabled = config.shortcut.single_chars.is_some();
        let switch = switch(page, enabled).build(
            ui,
            theme,
            "single-chars",
            Message::set(
                "shortcut",
                "single_chars",
                if enabled {
                    String::new()
                } else {
                    KeyCombo::SINGLE_CHARS_DEFAULT.key_string()
                },
            ),
        )?;
        let head = SettingRow::new(tr("shortcuts.single_chars"))
            .info(tr("shortcuts.single_chars_info"))
            .control(switch)
            .build(ui, theme)?;
        rows.push(if enabled {
            branch(ui, page, "single-chars", head, |ui| {
                Ok(vec![recorder(
                    ui,
                    page,
                    Shortcut::SingleChars,
                    None,
                    false,
                )?])
            })?
        } else {
            Branch::leaf(head)
        });
    }
    if Feature::NextWord.here() {
        let enabled = config.shortcut.next_word.is_some();
        let switch = switch(page, enabled).build(
            ui,
            theme,
            "next-word",
            Message::set(
                "shortcut",
                "next_word",
                if enabled {
                    String::new()
                } else {
                    KeyCombo::NEXT_WORD_DEFAULT.key_string()
                },
            ),
        )?;
        let head = SettingRow::new(tr("shortcuts.next_word"))
            .info(tr("shortcuts.next_word_info"))
            .control(switch)
            .build(ui, theme)?;
        rows.push(if enabled {
            branch(ui, page, "next-word", head, |ui| {
                Ok(vec![recorder(ui, page, Shortcut::NextWord, None, false)?])
            })?
        } else {
            Branch::leaf(head)
        });
    }
    if Feature::SyllableJump.here() {
        let ctrl = control_key();
        let info = tr_args("shortcuts.syllable_jump_info", &[("ctrl", &ctrl)]);
        rows.push(Branch::leaf(toggle_info(
            ui,
            page,
            tr("shortcuts.syllable_jump"),
            Some(&info),
            ("shortcut", "syllable_jump"),
            config.shortcut.syllable_jump,
            false,
        )?));
    }
    let second_enabled = config.shortcut.select_second.is_some();
    let second_default = if config.shortcut.select_third == Some(QuickSelectKeys::SECOND_DEFAULT) {
        ","
    } else {
        ";"
    };
    let second_switch = switch(page, second_enabled).build(
        ui,
        theme,
        "select-second",
        Message::set(
            "shortcut",
            "select_second",
            if second_enabled { "" } else { second_default },
        ),
    )?;
    let second_head = SettingRow::new(tr("shortcuts.select_second"))
        .info(tr("shortcuts.select_second_info"))
        .control(second_switch)
        .build(ui, theme)?;
    rows.push(if second_enabled {
        branch(ui, page, "select-second", second_head, |ui| {
            Ok(vec![recorder(
                ui,
                page,
                Shortcut::SelectSecond,
                None,
                false,
            )?])
        })?
    } else {
        Branch::leaf(second_head)
    });

    let third_enabled = config.shortcut.select_third.is_some();
    let third_default = if config.shortcut.select_second == Some(QuickSelectKeys::THIRD_DEFAULT) {
        ","
    } else {
        "'"
    };
    let third_switch = switch(page, third_enabled).build(
        ui,
        theme,
        "select-third",
        Message::set(
            "shortcut",
            "select_third",
            if third_enabled { "" } else { third_default },
        ),
    )?;
    let third_head = SettingRow::new(tr("shortcuts.select_third"))
        .info(tr("shortcuts.select_third_info"))
        .control(third_switch)
        .build(ui, theme)?;
    rows.push(if third_enabled {
        branch(ui, page, "select-third", third_head, |ui| {
            Ok(vec![recorder(
                ui,
                page,
                Shortcut::SelectThird,
                None,
                false,
            )?])
        })?
    } else {
        Branch::leaf(third_head)
    });
    if cfg!(windows) {
        rows.push(Branch::leaf(toggle_info(
            ui,
            page,
            tr("shortcuts.shift_quick_select"),
            Some(tr("shortcuts.shift_quick_select_info")),
            ("shortcut", "shift_quick_select"),
            config.shortcut.shift_quick_select,
            false,
        )?));
        rows.push(Branch::leaf(recorder(
            ui,
            page,
            Shortcut::SequenceForward,
            None,
            false,
        )?));
        rows.push(Branch::leaf(recorder(
            ui,
            page,
            Shortcut::SequenceBackward,
            None,
            false,
        )?));
        rows.push(Branch::leaf(recorder(
            ui,
            page,
            Shortcut::SequencePin,
            None,
            false,
        )?));
        rows.push(Branch::leaf(recorder(
            ui,
            page,
            Shortcut::SequenceReset,
            None,
            false,
        )?));
        rows.push(Branch::leaf(recorder(
            ui,
            page,
            Shortcut::CharsetFilter,
            None,
            false,
        )?));
        rows.push(Branch::leaf(recorder(
            ui,
            page,
            Shortcut::SwitchScheme,
            Some(tr("shortcuts.switch_scheme_info")),
            false,
        )?));
        rows.push(Branch::leaf(recorder(
            ui,
            page,
            Shortcut::SwitchSchemePrev,
            Some("按逆序轮切到上一个可用方案（可选，留空禁用）。"),
            false,
        )?));
        rows.push(Branch::leaf(recorder(
            ui,
            page,
            Shortcut::SwitchSchemeBack,
            Some("按最近切换历史返回上一套已生效方案（可选，留空禁用）。"),
            false,
        )?));
        rows.push(Branch::leaf(recorder(
            ui,
            page,
            Shortcut::ToggleStatusBar,
            Some("一键显示或隐藏悬浮状态条，默认 Ctrl + Shift + L。"),
            false,
        )?));
        rows.push(Branch::leaf(recorder(
            ui,
            page,
            Shortcut::WordMakingKey,
            Some(tr("shortcuts.word_making_info")),
            false,
        )?));
        rows.push(Branch::leaf(recorder(
            ui,
            page,
            Shortcut::CommitMakeWord,
            Some(tr("shortcuts.commit_make_word_info")),
            false,
        )?));
        if cfg!(windows) {
            rows.push(Branch::leaf(recorder(
                ui,
                page,
                Shortcut::DeleteUserCodeWord,
                Some(tr("user_code_edit.shortcut_info")),
                false,
            )?));
        }
        rows.push(Branch::leaf(recorder(
            ui,
            page,
            Shortcut::ToggleDingMode,
            Some(tr("shortcuts.toggle_ding_mode_info")),
            false,
        )?));
        rows.push(Branch::leaf(recorder(
            ui,
            page,
            Shortcut::SuperTipsToggle,
            Some(tr("shortcuts.super_tips_toggle_info")),
            false,
        )?));
    }
    if show_all || sub_tab == 1 {
        out.push(section_title(
            ui,
            theme,
            tr("shortcuts.section_candidates"),
        )?);
        out.push(nested(ui, page, rows)?);
    }

    let reset = Button::new(tr("shortcuts.reset")).build(
        ui,
        theme,
        "reset-shortcuts",
        Message::ResetShortcuts,
    )?;
    let reset = SettingRow::new(tr("shortcuts.shortcuts"))
        .control(reset)
        .build(ui, theme)?;
    let fixed = if Feature::EnterTranslation.here() && config.shortcut.enter_translation {
        tr("shortcuts.fixed_enter_translation")
    } else if Feature::CommitKeys.here() {
        tr("shortcuts.fixed_without_commit")
    } else {
        tr("shortcuts.fixed")
    };
    let fixed = paragraph(ui, theme, fixed, None)?;
    // 与分组标题一样往里缩一点
    let inset = LengthPercentage::length(page.px(4.0));
    let fixed = ui.scene().node(
        Style {
            padding: Rect {
                left: inset,
                right: inset,
                top: LengthPercentage::length(0.0),
                bottom: LengthPercentage::length(0.0),
            },
            ..Style::default()
        },
        Visual::Group,
        &[fixed],
    )?;
    if show_all || sub_tab == 2 {
        out.push(group(ui, theme, &[reset])?);
        out.push(fixed);
    }

    let active_shortcuts = [
        Shortcut::CommitCandidate,
        Shortcut::CommitRaw,
        Shortcut::Translation,
        Shortcut::TranslationSecond,
        Shortcut::TranslateSelection,
        Shortcut::Predict,
        Shortcut::Pronounce,
        Shortcut::PickChar,
        Shortcut::TranslatePanel,
        Shortcut::SingleChars,
        Shortcut::NextWord,
        Shortcut::SelectSecond,
        Shortcut::SelectThird,
        Shortcut::TogglePunctuation,
        Shortcut::ToggleTraditional,
        Shortcut::SequenceForward,
        Shortcut::SequenceBackward,
        Shortcut::SequencePin,
        Shortcut::SequenceReset,
        Shortcut::CharsetFilter,
        Shortcut::SwitchScheme,
        Shortcut::SwitchSchemePrev,
        Shortcut::SwitchSchemeBack,
        Shortcut::ToggleStatusBar,
        Shortcut::WordMakingKey,
        Shortcut::CommitMakeWord,
        Shortcut::DeleteUserCodeWord,
        Shortcut::ToggleDingMode,
        Shortcut::SuperTipsToggle,
    ];
    let bound_count = active_shortcuts
        .iter()
        .filter(|sc| {
            let k = sc.current(config);
            !k.trim().is_empty() && k.trim() != "未设置"
        })
        .count();
    // WCE.9: 复用底层权威 validate_key_bindings 引擎（含作用域分桶、修饰键归一化与 scheme overlay）。
    let overlay = Shortcut::active_scheme_overlay(config);
    let conflicts: Vec<(String, Vec<&'static str>)> =
        yiime_platform::validate_key_bindings(config, overlay.as_ref())
            .into_iter()
            .map(|c| {
                (
                    c.key_label,
                    vec![
                        crate::shortcut::binding_title(c.primary),
                        crate::shortcut::binding_title(c.secondary),
                    ],
                )
            })
            .collect();
    let display_key = |sc: Shortcut| {
        let k = sc.current(config);
        if k.trim().is_empty() {
            "未绑定".to_owned()
        } else {
            k
        }
    };
    let cycle_scope = if config.general.enabled_schemes.is_empty() {
        "全部已启用方案".to_owned()
    } else {
        format!("{} 个方案", config.general.enabled_schemes.len())
    };
    let conflict_badge = if conflicts.is_empty() {
        "无冲突"
    } else {
        "有冲突"
    };
    let mut digest_body = vec![
        crate::view::cq::keycap_row(
            ui,
            page,
            tr("shortcuts.page_keys"),
            &format!("{previous} / {next}"),
        )?,
        crate::view::cq::keycap_row(
            ui,
            page,
            Shortcut::SwitchScheme.title(),
            &display_key(Shortcut::SwitchScheme),
        )?,
        crate::view::cq::keycap_row(
            ui,
            page,
            Shortcut::SwitchSchemePrev.title(),
            &display_key(Shortcut::SwitchSchemePrev),
        )?,
        crate::view::cq::keycap_row(
            ui,
            page,
            Shortcut::SwitchSchemeBack.title(),
            &display_key(Shortcut::SwitchSchemeBack),
        )?,
        status_row(
            ui,
            page,
            Shortcut::ToggleDingMode.title(),
            &display_key(Shortcut::ToggleDingMode),
            false,
        )?,
        status_row(
            ui,
            page,
            Shortcut::ToggleStatusBar.title(),
            &display_key(Shortcut::ToggleStatusBar),
            false,
        )?,
        status_row(ui, page, "轮切范围", &cycle_scope, false)?,
        status_row(
            ui,
            page,
            tr("shortcuts.expression"),
            &mode.expression.to_string(),
            false,
        )?,
        status_row(
            ui,
            page,
            tr("shortcuts.lookup"),
            &mode.question.to_string(),
            false,
        )?,
        status_row(ui, page, "已绑定动作", &format!("{bound_count} 项"), false)?,
        badge_wrap(
            ui,
            page,
            &[
                (
                    if mode.question_mark {
                        "? 进问字：开"
                    } else {
                        "? 进问字：关"
                    },
                    mode.question_mark,
                ),
                (
                    if config.shortcut.extra_candidate_navigation {
                        "Ctrl 导航：开"
                    } else {
                        "Ctrl 导航：关"
                    },
                    config.shortcut.extra_candidate_navigation,
                ),
                (conflict_badge, conflicts.is_empty()),
            ],
        )?,
    ];
    if conflicts.is_empty() {
        digest_body.push(note_box(
            ui,
            page,
            "当前已检测的快捷键未发现重复键位。点击左侧任一录制按钮即可直接修改。",
        )?);
    } else {
        let lines: Vec<String> = conflicts
            .iter()
            .take(4)
            .map(|(k, names)| format!("{k}：{}", names.join(" / ")))
            .collect();
        digest_body.push(note_box(
            ui,
            page,
            &format!("检测到重复键位：\n{}", lines.join("\n")),
        )?);
    }
    let right = vec![side_card(
        ui,
        page,
        "键位与冲突摘要",
        Some(conflict_badge),
        &digest_body,
    )?];
    let dual = finish_dual(ui, page, out, right)?;
    if let Some(bar) = sub_bar {
        let tip = crate::view::cq::tip_footer(
            ui,
            page,
            "双击键帽可重新录制；检测到冲突时会在右侧摘要卡实时列出重复绑定。",
        )?;
        let mut res = Vec::with_capacity(dual.len() + 2);
        res.push(bar);
        res.extend(dual);
        res.push(tip);
        Ok(res)
    } else {
        Ok(dual)
    }
}

/// 额外翻页键、高亮移动键、切换全半角标点与简繁，平台的输入法接了哪个显示哪个。
fn extra_keys(
    ui: &mut Ui<Message>,
    page: &Page,
    labels: &[&str],
) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let shortcut = &page.settings.config.shortcut;
    let mut rows = Vec::new();
    if Feature::ExtraPageKeys.here() {
        rows.push(
            SettingRow::new(tr("shortcuts.extra_page_keys"))
                .info(tr("shortcuts.extra_page_keys_info"))
                .control(page_key_boxes(ui, page, labels)?)
                .build(ui, theme)?,
        );
    }
    if Feature::HighlightKeys.here() {
        let highlight = choice(
            ui,
            page,
            "highlight-keys",
            &HighlightKeys::ALL,
            shortcut.highlight_keys,
            HighlightKeys::label,
            |value| Message::set("shortcut", "highlight_keys", value.key()),
        )?;
        rows.push(
            SettingRow::new(tr("shortcuts.highlight_keys"))
                .info(tr("shortcuts.highlight_keys_info"))
                .control(highlight)
                .build(ui, theme)?,
        );
    }
    if Feature::ExtraCandidateNavigation.here() {
        let enabled = shortcut.extra_candidate_navigation;
        let ctrl = control_key();
        let keys = format!("{}F/B/N/P/A/E", key_prefix(&ctrl));
        let info = tr_args(
            "shortcuts.extra_candidate_navigation_info",
            &[("ctrl", &ctrl)],
        );
        let checkbox = Checkbox::new(enabled, &keys).build(
            ui,
            theme,
            "extra-candidate-navigation",
            Message::set("shortcut", "extra_candidate_navigation", !enabled),
        )?;
        rows.push(
            SettingRow::new(tr("shortcuts.extra_candidate_navigation"))
                .info(&info)
                .control(checkbox)
                .build(ui, theme)?,
        );
    }
    if Feature::TogglePunctuation.here() {
        let punctuation_title = tr_args(
            "shortcuts.punctuation_width",
            &[("key", &format!("{}.", key_prefix(&control_key())))],
        );
        let punctuation = shortcut.toggle_punctuation.is_some();
        let switch = switch(page, punctuation).build(
            ui,
            theme,
            "toggle-punctuation",
            Message::set(
                "shortcut",
                "toggle_punctuation",
                if punctuation { "" } else { "ctrl+." },
            ),
        )?;
        rows.push(
            SettingRow::new(&punctuation_title)
                .control(switch)
                .build(ui, theme)?,
        );
        if punctuation {
            rows.push(recorder(
                ui,
                page,
                Shortcut::TogglePunctuation,
                None,
                false,
            )?);
        }
    }
    if Feature::ToggleTraditional.here() {
        let traditional = shortcut.toggle_traditional.is_some();
        let switch = switch(page, traditional).build(
            ui,
            theme,
            "toggle-traditional",
            Message::set(
                "shortcut",
                "toggle_traditional",
                if traditional { "" } else { "ctrl+shift+f" },
            ),
        )?;
        rows.push(
            SettingRow::new(tr("shortcuts.traditional"))
                .info(tr("shortcuts.traditional_info"))
                .control(switch)
                .build(ui, theme)?,
        );
        if traditional {
            rows.push(recorder(
                ui,
                page,
                Shortcut::ToggleTraditional,
                None,
                false,
            )?);
        }
    }
    Ok(rows)
}

/// 额外翻页键的九个勾选排成一行。
fn page_key_boxes(
    ui: &mut Ui<Message>,
    page: &Page,
    labels: &[&str],
) -> Result<NodeId, RenderError> {
    let extra = page.settings.config.shortcut.extra_page_keys;
    let mut boxes = Vec::new();
    for (pair, label) in PAGE_KEY_OPTIONS.into_iter().zip(labels) {
        let on = extra.contains(pair);
        boxes.push(Checkbox::new(on, label).build(
            ui,
            &page.theme,
            ("extra-page-keys", pair),
            Message::SetList("shortcut", "extra_page_keys", extra.with(pair, !on).into()),
        )?);
    }
    ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            flex_wrap: bamboo_slip::taffy::FlexWrap::Wrap,
            gap: page.gap(12.0),
            ..Style::default()
        },
        Visual::Group,
        &boxes,
    )
}

fn mode_key(
    ui: &mut Ui<Message>,
    page: &Page,
    key: &'static str,
    current: char,
) -> Result<NodeId, RenderError> {
    let labels: Vec<String> = ModeKeys::CANDIDATES.iter().map(char::to_string).collect();
    let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
    let selected = ModeKeys::CANDIDATES
        .iter()
        .position(|letter| *letter == current)
        .unwrap_or(0);
    let local = match key {
        "expression" => "mode-key-expression",
        _ => "mode-key-lookup",
    };
    pick(ui, page, local, (&labels, selected), false, move |index| {
        Message::ModeKey(key, ModeKeys::CANDIDATES[index])
    })
}

/// 一行录键：标题、ⓘ、录键按钮（可清空项旁附「清除」按钮），录得不对时下面一行说原因。
pub fn recorder(
    ui: &mut Ui<Message>,
    page: &Page,
    shortcut: Shortcut,
    info: Option<&str>,
    disabled: bool,
) -> Result<NodeId, RenderError> {
    let current = shortcut.current(&page.settings.config);
    let rec = KeyRecorder::new(&current)
        .prompt(shortcut.prompt())
        .disabled(disabled)
        .recording(page.settings.recording == Some(shortcut))
        .build(
            ui,
            &page.theme,
            ("recorder", shortcut),
            Message::Record(shortcut),
            move |press| Message::Recorded(shortcut, press.clone()),
            Message::StopRecording,
        )?;
    let control = if !disabled && shortcut.is_optional(&page.settings.config) {
        let (section, key) = shortcut.config_key();
        let clear = Button::new(tr("common.clear")).build(
            ui,
            &page.theme,
            ("recorder-clear", shortcut),
            Message::set(section, key, ""),
        )?;
        ui.scene().node(
            Style {
                flex_direction: FlexDirection::Row,
                align_items: bamboo_slip::taffy::AlignItems::CENTER,
                gap: page.gap(8.0),
                ..Style::default()
            },
            Visual::Group,
            &[rec, clear],
        )?
    } else {
        rec
    };
    with_notice(
        ui,
        page,
        match info {
            Some(info) => SettingRow::new(shortcut.title()).info(info),
            None => SettingRow::new(shortcut.title()),
        }
        .control(control),
        shortcut.title(),
    )
}

/// 修饰键接在按键前的写法：macOS 直接连写（⌃.），别的平台加「 + 」（Ctrl + .）。
fn key_prefix(modifier: &str) -> String {
    if cfg!(target_os = "macos") {
        modifier.to_owned()
    } else {
        format!("{modifier} + ")
    }
}

/// 按键名里的 Control：macOS 写 ⌃，别的平台按界面语言写键帽上的名字（德语是 Strg）。
fn control_key() -> String {
    if cfg!(target_os = "macos") {
        "⌃".to_owned()
    } else {
        tr("shortcuts.ctrl_key").to_owned()
    }
}
