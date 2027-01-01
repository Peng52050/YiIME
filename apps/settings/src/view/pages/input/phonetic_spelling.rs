//! 「输入 → 音码类」自动造词、Rime 导入、模糊音、容错与纠错区。

use crate::i18n::tr;
use crate::i18n::tr_args;
use crate::message::FieldId;
use crate::message::Message;
use crate::message::Popup;
use crate::support::Feature;
use crate::view::Page;
use crate::view::parts::actions::with_notice;
use crate::view::parts::branch::branch;
use crate::view::parts::branch::nested;
use crate::view::parts::controls::select;
use crate::view::parts::controls::toggle_info;
use bamboo_slip::Button;
use bamboo_slip::Checkbox;
use bamboo_slip::RenderError;
use bamboo_slip::SettingRow;
use bamboo_slip::TextField;
use bamboo_slip::Ui;
use bamboo_slip::Visual;
use bamboo_slip::group;
use bamboo_slip::paragraph;
use bamboo_slip::section_title;
use bamboo_slip::taffy::Dimension;
use bamboo_slip::taffy::FlexDirection;
use bamboo_slip::taffy::FlexWrap;
use bamboo_slip::taffy::LengthPercentage;
use bamboo_slip::taffy::NodeId;
use bamboo_slip::taffy::Rect;
use bamboo_slip::taffy::Size;
use bamboo_slip::taffy::Style;
use yiime_core::FuzzyRules;
use yiime_platform::Scheme;

/// 自定义模糊音输入框的宽：放得下三四条规则。
const FUZZY_CUSTOM_WIDTH: f32 = 220.0;

pub(super) fn render(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let config = &page.settings.config;
    let general = &config.general;
    let scheme = general.scheme();
    let mut out = Vec::new();
    if Feature::AutoPhrase.here() {
        let auto_phrase = &config.auto_phrase;
        let enabled = toggle_info(
            ui,
            page,
            tr("input.auto_phrase"),
            Some(tr("input.auto_phrase_info")),
            ("auto_phrase", "enabled"),
            auto_phrase.enabled,
            false,
        )?;
        let labels: Vec<String> = (2..=10)
            .map(|n| tr_args("input.phrase_chars", &[("n", &n)]))
            .collect();
        let names: Vec<&str> = labels.iter().map(String::as_str).collect();
        let current = &labels[auto_phrase.max_chars.clamp(2, 10) - 2];
        let control = select(
            ui,
            page,
            Popup::AutoPhraseLength,
            (current, &names),
            120.0,
            !auto_phrase.enabled,
        )?;
        let length = SettingRow::new(tr("input.auto_phrase_length"))
            .info(tr("input.auto_phrase_length_info"))
            .control(control);
        let preset_btn = Button::new(tr("input.deterministic_shape_preset_btn")).build(
            ui,
            theme,
            "deterministic-shape-preset",
            Message::ApplyDeterministicShapePreset,
        )?;
        let preset_row = SettingRow::new(tr("input.deterministic_shape_preset_btn"))
            .info(tr("input.deterministic_shape_preset_info"))
            .control(preset_btn)
            .build(ui, theme)?;
        let rows = vec![branch(ui, page, "auto-phrase", enabled, |ui| {
            Ok(vec![length.build(ui, theme)?])
        })?];
        out.push(section_title(ui, theme, tr("input.section_auto_phrase"))?);
        out.push(nested(ui, page, rows)?);
        out.push(bamboo_slip::group(ui, theme, &[preset_row])?);
    }

    out.push(section_title(
        ui,
        theme,
        tr("input.section_pinyin_spelling"),
    )?);
    let import_rime_btn = Button::new(tr("input.import_rime_config_btn")).build(
        ui,
        theme,
        "import-rime-config",
        Message::ImportRimeConfig,
    )?;
    let clear_rime_btn = crate::view::parts::actions::clear_button(
        ui,
        page,
        crate::message::ClearTarget::RimeImported,
    )?;
    let mut rime_action_nodes = vec![import_rime_btn, clear_rime_btn];
    if page.settings.has_rime_backup() {
        rime_action_nodes.push(Button::new(tr("input.restore_rime_backup_btn")).build(
            ui,
            theme,
            "restore-rime-backup",
            Message::RestoreRimeBackup,
        )?);
    }
    let rime_controls = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            gap: page.gap(8.0),
            ..Style::default()
        },
        Visual::Group,
        &rime_action_nodes,
    )?;
    let mut rime_cards = vec![with_notice(
        ui,
        page,
        SettingRow::new(tr("input.import_rime_config"))
            .detail(tr("input.import_rime_config_info"))
            .stacked()
            .control(rime_controls),
        "rime-import",
    )?];
    let pulling = page.settings.recipe_pulling.is_some();
    let mut recipe_buttons = Vec::new();
    for recipe in yiime_download::recipes::BUILTIN_RECIPES {
        let label = if page.settings.recipe_pulling.as_deref() == Some(recipe.id) {
            format!("{}…", recipe.name)
        } else {
            recipe.name.to_owned()
        };
        recipe_buttons.push(Button::new(&label).disabled(pulling).build(
            ui,
            theme,
            ("pull-recipe", recipe.id),
            Message::PullRimeRecipe(recipe.id),
        )?);
    }
    let recipe_bar = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            gap: page.gap(8.0),
            ..Style::default()
        },
        Visual::Group,
        &recipe_buttons,
    )?;
    rime_cards.push(
        SettingRow::new("在线拉取社区 Rime 方案（plum-next）")
            .detail("纯 HTTP ZIP 拉取并写入 user/schemes/<id>/，支持镜像嗅探与 SHA-256 幂等跳过。")
            .stacked()
            .control(recipe_bar)
            .build(ui, theme)?,
    );
    if let Some(report) = &page.settings.rime_import {
        let mut links: Vec<(&str, crate::page_id::PageId, &'static str)> = Vec::new();
        if report.fuzzy_added > 0 {
            links.push((
                tr("input.rime_tag_fuzzy"),
                crate::page_id::PageId::Input,
                tr("input.fuzzy_custom"),
            ));
        }
        if report.tolerant_added > 0 {
            links.push((
                tr("input.rime_tag_tolerant"),
                crate::page_id::PageId::Input,
                tr("input.tolerant_spelling"),
            ));
        }
        if report.correction_added > 0 {
            links.push((
                tr("input.rime_tag_correction"),
                crate::page_id::PageId::Input,
                tr("input.spelling_correction"),
            ));
        }
        if report.super_abbrev_added > 0 {
            links.push((
                tr("input.super_abbreviation"),
                crate::page_id::PageId::Input,
                tr("input.super_abbreviation"),
            ));
        }
        if report.punctuation_count > 0 {
            links.push((
                tr("input.rime_tag_punctuation"),
                crate::page_id::PageId::Language,
                tr("language.rime_heading"),
            ));
        }
        if report.symbols_count > 0 {
            links.push((
                tr("input.rime_tag_symbols"),
                crate::page_id::PageId::Language,
                tr("language.symbols_import_title"),
            ));
        }
        if report.semicolon_added > 0 {
            links.push((
                tr("input.rime_tag_semicolon"),
                crate::page_id::PageId::Phrases,
                tr("language.semicolon_guide_title"),
            ));
        }
        if report.shortcodes_added > 0 {
            links.push((
                tr("input.rime_tag_shortcodes"),
                crate::page_id::PageId::Phrases,
                tr("shortcodes.title"),
            ));
        }
        if report.pairs_added > 0 {
            links.push((
                tr("input.rime_tag_pairs"),
                crate::page_id::PageId::Language,
                tr("language.pair_custom"),
            ));
        }
        if report.switches_applied > 0 {
            links.push((
                tr("input.rime_tag_switches"),
                crate::page_id::PageId::Language,
                tr("language.section_english"),
            ));
        }
        if report.page_size.is_some() {
            links.push((
                tr("input.rime_tag_page_size"),
                crate::page_id::PageId::Candidates,
                tr("candidates.page_size"),
            ));
        }
        if report.page_keys.is_some() {
            links.push((
                tr("input.rime_tag_page_keys"),
                crate::page_id::PageId::Shortcuts,
                tr("shortcuts.page_keys"),
            ));
        }
        if !links.is_empty() {
            let btns = links
                .iter()
                .map(|&(label, target_page, target_row)| {
                    Button::new(&tr_args("input.rime_view_btn", &[("label", &label)])).build(
                        ui,
                        theme,
                        ("rime-jump", label),
                        Message::PageAtRow(target_page, target_row),
                    )
                })
                .collect::<Result<Vec<_>, _>>()?;
            let btn_row = ui.scene().node(
                Style {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    gap: page.gap(8.0),
                    ..Style::default()
                },
                Visual::Group,
                &btns,
            )?;
            let bak_note = report
                .backup_path
                .as_ref()
                .map(|p| {
                    let path = p.display().to_string();
                    tr_args("input.rime_backup_note", &[("path", &path)])
                })
                .unwrap_or_else(|| tr("input.rime_applied_note").to_owned());
            rime_cards.push(SettingRow::new(&bak_note).below(btn_row).build(ui, theme)?);
        }
        if !report.companion_files.is_empty() {
            let files = report.companion_files.join(", ");
            rime_cards.push(paragraph(
                ui,
                theme,
                &tr_args("input.rime_companion_note", &[("files", &files)]),
                None,
            )?);
        }
        if !report.unmapped_hints.is_empty() {
            let hints = report.unmapped_hints.join("；");
            rime_cards.push(paragraph(
                ui,
                theme,
                &tr_args("input.rime_unmapped_note", &[("items", &hints)]),
                Some(theme.colors.secondary),
            )?);
        }
    }
    out.push(group(ui, theme, &rime_cards)?);

    let fuzzy_header = SettingRow::new(tr("input.section_fuzzy"))
        .detail(tr("input.fuzzy_note"))
        .build(ui, theme)?;
    let fuzzy = fuzzy(ui, page, scheme == Scheme::Off)?;
    let custom = fuzzy_custom(ui, page)?;
    out.push(group(ui, theme, &[fuzzy_header, fuzzy, custom])?);

    let pinyin_spelling = [
        toggle_info(
            ui,
            page,
            tr("input.super_abbreviation"),
            Some(tr("input.super_abbreviation_info")),
            ("general", "super_abbreviation"),
            general.super_abbreviation,
            false,
        )?,
        toggle_info(
            ui,
            page,
            tr("input.uv_equivalence"),
            Some(tr("input.uv_equivalence_info")),
            ("general", "uv_equivalence"),
            general.uv_equivalence,
            false,
        )?,
    ];
    out.push(group(ui, theme, &pinyin_spelling)?);
    let tolerant = toggle_info(
        ui,
        page,
        tr("input.tolerant_spelling"),
        Some(tr("input.tolerant_spelling_info")),
        ("general", "tolerant_spelling"),
        general.tolerant_spelling,
        false,
    )?;
    let mut tolerant_card = vec![tolerant];
    tolerant_card.extend(super::super::spelling::rules(
        ui,
        page,
        crate::settings::spelling::SpellingKind::Tolerant,
    )?);
    out.push(group(ui, theme, &tolerant_card)?);
    out.push(bamboo_slip::paragraph(
        ui,
        theme,
        tr("input.pinyin_spelling_only"),
        None,
    )?);

    let correction = toggle_info(
        ui,
        page,
        tr("input.spelling_correction"),
        Some(tr("input.spelling_correction_info")),
        ("general", "spelling_correction"),
        general.spelling_correction,
        false,
    )?;
    let mut correction_card = vec![correction];
    correction_card.extend(super::super::spelling::rules(
        ui,
        page,
        crate::settings::spelling::SpellingKind::Correction,
    )?);
    out.push(group(ui, theme, &correction_card)?);

    Ok(out)
}

/// 双拼的三个细项：三选一行内/候选区显示（`bian` / `bm` / `bm(bian)`）、候选窗覆盖与同时用全拼。
pub(super) fn shuangpin(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let general = &page.settings.config.general;
    let mode = general.effective_shuangpin_display_mode();
    let mode_labels = [
        tr("input.display_mode_expanded"),
        tr("input.display_mode_raw"),
        tr("input.display_mode_both"),
    ];
    let selected = yiime_core::ShuangpinDisplayMode::ALL
        .iter()
        .position(|m| *m == mode)
        .unwrap_or(0);
    let control = bamboo_slip::Segmented::new(&mode_labels, selected).build(
        ui,
        theme,
        "shuangpin-display-mode",
        |idx| {
            let next = yiime_core::ShuangpinDisplayMode::ALL
                .get(idx)
                .copied()
                .unwrap_or_default();
            Message::Set("general", "shuangpin_display_mode", next.key().into())
        },
    )?;
    let mut rows = vec![
        SettingRow::new(tr("input.display_mode"))
            .info(tr("input.display_mode_info"))
            .control(control)
            .build(ui, theme)?,
    ];
    if Feature::ShuangpinRawWindow.here()
        && mode == yiime_core::ShuangpinDisplayMode::Expanded
    {
        rows.push(toggle_info(
            ui,
            page,
            tr("input.raw_window"),
            Some(tr("input.raw_window_info")),
            ("general", "shuangpin_raw_window"),
            general.shuangpin_raw_window,
            false,
        )?);
    }
    rows.push(toggle_info(
        ui,
        page,
        tr("input.full_pinyin"),
        Some(tr("input.full_pinyin_info")),
        ("general", "shuangpin_full_pinyin"),
        general.shuangpin_full_pinyin,
        false,
    )?);
    Ok(rows)
}

fn fuzzy(ui: &mut Ui<Message>, page: &Page, disabled: bool) -> Result<NodeId, RenderError> {
    let rules = &page.settings.config.fuzzy;
    let mut boxes = Vec::new();
    for key in FuzzyRules::NAMES {
        let on = rules.is_on(key);
        let checkbox = Checkbox::new(on, &FuzzyRules::label(key))
            .disabled(disabled)
            .build(
                ui,
                &page.theme,
                ("fuzzy", key),
                Message::set("fuzzy", key, !on),
            )?;
        boxes.push(checkbox);
    }
    for rule in &rules.custom {
        let on = !rules.custom_off.contains(rule);
        let off: Vec<&String> = if on {
            rules.custom_off.iter().chain([rule]).collect()
        } else {
            rules.custom_off.iter().filter(|r| *r != rule).collect()
        };
        let checkbox = Checkbox::new(on, &FuzzyRules::label(rule))
            .disabled(disabled)
            .build(
                ui,
                &page.theme,
                ("fuzzy-custom", rule.as_str()),
                Message::set("fuzzy", "custom_off", toml_edit::Array::from_iter(off)),
            )?;
        boxes.push(checkbox);
    }
    let columns = if page.content_width >= page.px(520.0) {
        3.0
    } else if page.content_width >= page.px(300.0) {
        2.0
    } else {
        1.0
    };
    let mut cells = Vec::new();
    for checkbox in boxes {
        cells.push(ui.scene().node(
            Style {
                size: Size {
                    width: Dimension::percent(1.0 / columns),
                    height: Dimension::auto(),
                },
                ..Style::default()
            },
            Visual::Group,
            &[checkbox],
        )?);
    }
    let gap = LengthPercentage::length(page.px(14.0));
    ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            gap: Size {
                width: LengthPercentage::length(0.0),
                height: gap,
            },
            padding: Rect {
                top: gap,
                bottom: gap,
                ..Rect::zero()
            },
            ..Style::default()
        },
        Visual::Group,
        &cells,
    )
}

/// 自定义模糊音：几条 `音=音` 空格隔开，回车或失焦存；认不出的在下面提示。
fn fuzzy_custom(ui: &mut Ui<Message>, page: &Page) -> Result<NodeId, RenderError> {
    let id = FieldId::FuzzyCustom;
    let row = SettingRow::new(tr("input.fuzzy_custom")).info(tr("input.fuzzy_custom_info"));
    let Some(edit) = page.settings.fields.get(&id) else {
        return row.build(ui, &page.theme);
    };
    let input = TextField::new(edit)
        .placeholder("ian=iang fa=hua")
        .width(FUZZY_CUSTOM_WIDTH)
        .build(
            ui,
            &page.theme,
            ("field", id),
            move |edit| Message::Edit(id, edit),
            Some(Message::Commit(id)),
            Some(Message::Cancel(id)),
        )?;
    let clear_btn = crate::view::parts::actions::clear_button(
        ui,
        page,
        crate::message::ClearTarget::FuzzyCustom,
    )?;
    let controls = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: bamboo_slip::taffy::AlignItems::CENTER,
            gap: page.gap(8.0),
            ..Style::default()
        },
        Visual::Group,
        &[input, clear_btn],
    )?;
    with_notice(ui, page, row.control(controls), "fuzzy-custom")
}
