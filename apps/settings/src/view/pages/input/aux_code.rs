//! 「输入 → 辅码类」辅码设置、码表试打与多路反查区。

use crate::i18n::tr;
use crate::library::Kind;
use crate::message::FieldId;
use crate::message::Message;
use crate::message::Popup;
use crate::shortcut::Shortcut;
use crate::support::Feature;
use crate::view::Page;
use crate::view::parts::actions::with_notice;
use crate::view::parts::branch::branch;
use crate::view::parts::branch::nested;
use crate::view::parts::controls::select;
use crate::view::parts::controls::toggle_info;
use crate::view::parts::controls::toggle_with;
use crate::view::parts::lists::entry_row;
use crate::view::parts::lists::import_row;
use crate::view::parts::lists::with_actions;
use bamboo_slip::RenderError;
use bamboo_slip::SettingRow;
use bamboo_slip::TextField;
use bamboo_slip::Ui;
use bamboo_slip::group;
use bamboo_slip::paragraph;
use bamboo_slip::section_title;
use bamboo_slip::taffy::NodeId;
use yiime_platform::Scheme;
use yiime_platform::code_tables;

pub(super) fn render(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let mut out = Vec::new();
    if Feature::AuxCode.here() {
        out.extend(aux_code(ui, page)?);
    }
    Ok(out)
}

/// 辅码：开关、显示、触发键，再一组码表（随包的、导入的、导入按钮）。
fn aux_code(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let config = &page.settings.config;
    let general = &config.general;
    let mut out = Vec::new();
    let aux = &config.aux_code;
    let enabled = toggle_info(
        ui,
        page,
        tr("input.aux_enabled"),
        Some(tr("input.aux_enabled_info")),
        ("aux_code", "enabled"),
        aux.enabled,
        false,
    )?;
    let direct = general.aux_code_mode() == yiime_core::AuxCodeMode::Direct;
    let rows = vec![branch(ui, page, "aux", enabled, |ui| {
        let mut children = vec![aux_mode(ui, page)?];
        // WCL.2: 实时辅码诊断条（表数 / 模式 / 键集，便于排查静默退回字母）。
        let diag_mode = if direct { "direct+;" } else { "trigger(;)" };
        let diag_alpha = if aux.alphabet.trim().is_empty() {
            "a-z"
        } else {
            aux.alphabet.trim()
        };
        let diag_info = format!(
            "tables={} | mode={diag_mode} | alphabet={diag_alpha}",
            page.settings.library.aux_options().len()
        );
        children.push(
            SettingRow::new("Aux diag")
                .info(&diag_info)
                .build(ui, theme)?,
        );
        // FP04: 用户选择「直接辅码」但运行时不可用时，显式提示回退原因与实际模式。
        if aux.enabled && direct {
            let reason_key = if page.settings.library.aux_options().is_empty() {
                Some("input.aux_direct_inactive_no_table")
            } else if !matches!(general.scheme(), Scheme::Shuangpin(_)) {
                Some("input.aux_direct_inactive_full_pinyin")
            } else if general.active_code().is_some() {
                Some("input.aux_direct_inactive_mixed")
            } else {
                None
            };
            if let Some(key) = reason_key {
                children.push(paragraph(ui, theme, tr(key), Some(theme.colors.accent))?);
            }
        }
        children.extend([
            toggle_with(
                ui,
                page,
                tr("input.aux_show"),
                ("general", "aux_code_show"),
                general.aux_code_show,
                !aux.enabled,
            )?,
            toggle_info(
                ui,
                page,
                tr("input.aux_weighting"),
                Some(tr("input.aux_weighting_info")),
                ("general", "aux_code_weighting"),
                general.aux_code_weighting,
                !aux.enabled,
            )?,
        ]);
        children.push(toggle_info(
            ui,
            page,
            tr("input.phrase_aux"),
            Some(tr("input.phrase_aux_info")),
            ("general", "phrase_aux_enabled"),
            general.phrase_aux_enabled,
            !aux.enabled,
        )?);
        if !direct {
            children.push(toggle_with(
                ui,
                page,
                tr("input.aux_keep_empty"),
                ("general", "aux_code_keep_empty"),
                general.aux_code_keep_empty,
                !aux.enabled,
            )?);
        }
        children.push(aux_scheme(ui, page)?);
        if direct {
            let gather_enabled = general.aux_code_gather_key().is_some();
            let toggle_gather = bamboo_slip::Switch::new(gather_enabled)
                .disabled(!aux.enabled)
                .build(
                    ui,
                    theme,
                    "aux_code_gather_enabled",
                    Message::set(
                        "general",
                        "aux_code_gather_key",
                        if gather_enabled {
                            String::new()
                        } else {
                            yiime_core::DEFAULT_AUX_GATHER_KEY.to_string()
                        },
                    ),
                )?;
            children.push(
                SettingRow::new(tr("input.aux_gather_enabled"))
                    .info(tr("input.aux_gather_key_info"))
                    .control(toggle_gather)
                    .build(ui, theme)?,
            );
            if gather_enabled {
                children.push(super::super::shortcuts::recorder(
                    ui,
                    page,
                    Shortcut::AuxCodeGatherKey,
                    None,
                    !aux.enabled,
                )?);
            }
            if let Some(conflict_key) = yiime_platform::gather_symbol_guide_conflict(config) {
                children.push(paragraph(
                    ui,
                    theme,
                    &crate::i18n::tr_args(
                        "input.gather_symbol_conflict",
                        &[("key", &conflict_key)],
                    ),
                    Some(theme.colors.accent),
                )?);
            }
        } else {
            children.push(super::super::shortcuts::recorder(
                ui,
                page,
                Shortcut::AuxCodeKey,
                Some(tr("input.aux_key_info")),
                !aux.enabled,
            )?);
        }
        if let Some(edit) = page.settings.fields.get(&FieldId::AuxSeparator) {
            let input = TextField::new(edit)
                .placeholder(tr("input.aux_separator_ph"))
                .width(120.0)
                .disabled(!aux.enabled || direct)
                .build(
                    ui,
                    theme,
                    ("field", FieldId::AuxSeparator),
                    |edit| Message::Edit(FieldId::AuxSeparator, edit),
                    Some(Message::Commit(FieldId::AuxSeparator)),
                    Some(Message::Cancel(FieldId::AuxSeparator)),
                )?;
            children.push(
                SettingRow::new(tr("input.aux_separator"))
                    .info(tr("input.aux_separator_info"))
                    .control(input)
                    .build(ui, theme)?,
            );
        }
        if let Some(edit) = page.settings.fields.get(&FieldId::AuxAlphabet) {
            let input = TextField::new(edit)
                .placeholder(tr("input.aux_alphabet_ph"))
                .width(180.0)
                .disabled(!aux.enabled)
                .build(
                    ui,
                    theme,
                    ("field", FieldId::AuxAlphabet),
                    |edit| Message::Edit(FieldId::AuxAlphabet, edit),
                    Some(Message::Commit(FieldId::AuxAlphabet)),
                    Some(Message::Cancel(FieldId::AuxAlphabet)),
                )?;
            children.push(crate::view::parts::actions::with_notice(
                ui,
                page,
                SettingRow::new(tr("input.aux_alphabet"))
                    .info(tr("input.aux_alphabet_info"))
                    .control(input),
                "aux_custom",
            )?);
        }
        Ok(children)
    })?];
    out.push(section_title(ui, theme, tr("input.section_aux"))?);
    out.push(nested(ui, page, rows)?);

    if !matches!(general.scheme(), Scheme::Off | Scheme::Zhuyin) {
        out.extend(super::super::aux_preview::cards(ui, page)?);
    }

    let library = &page.settings.library;
    let mut rows = Vec::new();
    for (entry, removable) in library
        .bundled_codes
        .iter()
        .map(|entry| (entry, false))
        .chain(library.codes.iter().map(|entry| (entry, true)))
        .chain(library.aux_schemes.iter().map(|entry| (entry, false)))
    {
        let info =
            (!removable && entry.stem == code_tables::STROKE).then_some(tr("input.stroke_info"));
        rows.push(entry_row(
            ui,
            page,
            Kind::CodeTable,
            entry,
            None,
            removable,
            info,
        )?);
    }
    let import = import_row(
        ui,
        page,
        Kind::CodeTable,
        tr("input.import_code_table"),
        tr("input.import_code_table_info"),
    )?;
    let mut table_actions = vec![import];
    if !library.codes.is_empty() {
        let clear_btn = crate::view::parts::actions::clear_button(
            ui,
            page,
            crate::message::ClearTarget::CustomCodeTables,
        )?;
        table_actions.push(with_notice(
            ui,
            page,
            SettingRow::new(tr("input.clear_code_tables")).control(clear_btn),
            "code_tables",
        )?);
    }
    let rows = with_actions(rows, table_actions);
    out.push(group(ui, theme, &rows)?);
    Ok(out)
}

/// 辅码输入模式：引导键模式或双拼万象式直接辅码（全拼自动回退引导键）。
fn aux_mode(ui: &mut Ui<Message>, page: &Page) -> Result<NodeId, RenderError> {
    let aux = &page.settings.config.aux_code;
    let current = match page.settings.config.general.aux_code_mode() {
        yiime_core::AuxCodeMode::Trigger => tr("input.aux_mode_trigger"),
        yiime_core::AuxCodeMode::Direct => tr("input.aux_mode_direct"),
    };
    let names = [tr("input.aux_mode_trigger"), tr("input.aux_mode_direct")];
    let control = select(
        ui,
        page,
        Popup::AuxMode,
        (current, &names),
        160.0,
        !aux.enabled,
    )?;
    SettingRow::new(tr("input.aux_mode"))
        .info(tr("input.aux_mode_info"))
        .control(control)
        .build(ui, &page.theme)
}

/// 同一时间只用一套辅码：下拉框里列随包的、导入的与方案，选的没了时显示输入法实际退回的那套。
fn aux_scheme(ui: &mut Ui<Message>, page: &Page) -> Result<NodeId, RenderError> {
    let aux = &page.settings.config.aux_code;
    let options = page.settings.library.aux_options();
    let names: Vec<&str> = options.iter().map(|entry| entry.name.as_str()).collect();
    let current = aux
        .pick(options.iter().map(|entry| entry.stem.as_str()))
        .and_then(|id| options.iter().find(|entry| entry.stem == id))
        .map_or_else(
            || tr("input.no_code_table").to_owned(),
            |entry| entry.name.clone(),
        );
    let control = select(
        ui,
        page,
        Popup::AuxScheme,
        (&current, &names),
        160.0,
        !aux.enabled || options.is_empty(),
    )?;
    SettingRow::new(tr("input.aux_scheme"))
        .control(control)
        .build(ui, &page.theme)
}
