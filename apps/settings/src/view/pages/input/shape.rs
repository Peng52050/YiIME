//! 「输入 → 形码类」形码方案、顶功规则、单字码表与五笔字根图区。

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
use crate::view::parts::controls::percent_slider;
use crate::view::parts::controls::pick;
use crate::view::parts::controls::select;
use crate::view::parts::controls::switch;
use crate::view::parts::menus::code_options;
use bamboo_slip::Branch;
use bamboo_slip::Button;
use bamboo_slip::RenderError;
use bamboo_slip::SettingRow;
use bamboo_slip::TextField;
use bamboo_slip::Ui;
use bamboo_slip::Visual;
use bamboo_slip::section_title;
use bamboo_slip::taffy::FlexDirection;
use bamboo_slip::taffy::FlexWrap;
use bamboo_slip::taffy::NodeId;
use bamboo_slip::taffy::Style;
use yiime_core::CodeInputMode;
use yiime_core::EmptyCodeAction;
use yiime_platform::KeyHintMode;
use yiime_platform::Scheme;
use yiime_platform::code_schemes;

pub(super) fn render(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let general = &page.settings.config.general;
    let mut rows = Vec::new();
    if Feature::Schemes.here() {
        rows.push(code(ui, page)?);
    }
    let roots = general.code().as_deref() == Some(code_schemes::WUBI86);
    if roots && Feature::KeyHint.here() {
        rows.push(key_hint(ui, page)?);
    }
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    Ok(vec![
        section_title(ui, theme, tr("input.section_scheme"))?,
        nested(ui, page, rows)?,
    ])
}

/// 形码方案，单用形码时下面带满码上屏与顶字两条规则（混输下满码后的字母可能在接着打拼音）。
fn code(ui: &mut Ui<Message>, page: &Page) -> Result<Branch, RenderError> {
    let config = &page.settings.config;
    let general = &config.general;
    let schemes = &page.settings.library.code_schemes;
    let code = general.code();
    // 配置里写的方案找不到（目录删了）时照写 id，让人知道选的是什么
    let current = match &code {
        None => tr("common.off").to_owned(),
        Some(id) => schemes.iter().find(|entry| entry.id == *id).map_or_else(
            || tr_args("input.missing", &[("id", &id)]),
            |entry| entry.label.clone(),
        ),
    };
    let options = code_options(page);
    let names: Vec<&str> = options.iter().map(|(label, _)| label.as_str()).collect();
    let control = select(ui, page, Popup::Code, (&current, &names), 220.0, false)?;
    let head = SettingRow::new(tr("input.code"))
        .info(tr("input.code_info"))
        .control(control)
        .build(ui, &page.theme)?;
    let entry = code.as_ref().and_then(|id| {
        let rules = config.code_rules(id);
        schemes
            .iter()
            .find(|entry| entry.id == *id)
            .map(|entry| entry.clone().with_rules(rules))
    });
    let Some(entry) = entry else {
        return if code.is_some() {
            branch(ui, page, "code-table-missing", head, |ui| {
                super::super::ding_preview::rows(ui, page, None)
            })
        } else {
            Ok(Branch::leaf(head))
        };
    };
    let (auto_key, top_key, auto_on, top_on) = if general.scheme() == Scheme::Off {
        ("auto_commit", "top", entry.auto_commit, entry.top)
    } else {
        (
            "mixed_auto_commit",
            "mixed_top",
            entry.mixed_auto_commit,
            entry.mixed_top,
        )
    };
    branch(ui, page, "code", head, |ui| {
        let mode_labels = [
            tr("input.code_mode_auto"),
            tr("input.code_mode_fixed3"),
            tr("input.code_mode_fixed4"),
            tr("input.code_mode_ding_set"),
            tr("input.code_mode_ding_sparse"),
            tr("input.code_mode_no_pattern"),
        ];
        let mode_sel = match entry.input_mode {
            CodeInputMode::Fixed3 => 1,
            CodeInputMode::Fixed4 => 2,
            CodeInputMode::DingSet => 3,
            CodeInputMode::DingSparse => 4,
            CodeInputMode::DingNoPattern => 5,
            CodeInputMode::Auto => 0,
        };
        let mode_ctrl = pick(
            ui,
            page,
            "code-mode",
            (&mode_labels, mode_sel),
            false,
            |idx| {
                let v = match idx {
                    1 => "fixed_3",
                    2 => "fixed_4",
                    3 => "ding_set",
                    4 => "ding_sparse",
                    5 => "no_pattern",
                    _ => "auto",
                };
                Message::SetCodeRuleStr("mode", v)
            },
        )?;
        let mut children = vec![
            SettingRow::new(tr("input.code_mode_title"))
                .info(tr("input.code_mode_info"))
                .control(mode_ctrl)
                .build(ui, &page.theme)?,
            code_rule(ui, page, auto_key, auto_on)?,
            code_rule(ui, page, top_key, top_on)?,
        ];
        children.extend(single_code_rows(ui, page, &entry)?);
        if matches!(
            entry.input_mode,
            CodeInputMode::DingSet
                | CodeInputMode::DingNoPattern
                | CodeInputMode::Fixed3
                | CodeInputMode::DingSparse
        ) {
            let current_ding = &entry.ding_rule;
            if entry.input_mode == CodeInputMode::DingSet {
                let cat_labels: Vec<&str> = yiime_core::DingCategory::ALL
                    .iter()
                    .map(|c| c.label())
                    .collect();
                let cat_sel = yiime_core::DingCategory::ALL
                    .iter()
                    .position(|c| *c == current_ding.category)
                    .unwrap_or(1);
                let cat_ctrl = pick(
                    ui,
                    page,
                    "ding-category",
                    (&cat_labels, cat_sel),
                    false,
                    |idx| {
                        let cat = yiime_core::DingCategory::ALL[idx];
                        Message::SetCodeRuleStr("ding_category", cat.key())
                    },
                )?;
                children.push(
                    SettingRow::new(tr("input.ding_category_title"))
                        .info(tr("input.ding_category_info"))
                        .control(cat_ctrl)
                        .build(ui, &page.theme)?,
                );
                let mut preset_btns = Vec::new();
                for preset in yiime_core::BUILTIN_DING_PRESETS {
                    preset_btns.push(bamboo_slip::Button::new(preset.name).build(
                        ui,
                        &page.theme,
                        ("ding-preset", preset.id),
                        Message::ApplyDingPreset(preset.id),
                    )?);
                }
                let preset_group = ui.scene().node(
                    Style {
                        flex_direction: FlexDirection::Row,
                        flex_wrap: FlexWrap::Wrap,
                        gap: page.gap(8.0),
                        ..Style::default()
                    },
                    Visual::Group,
                    &preset_btns,
                )?;
                children.push(
                    SettingRow::new(tr("input.ding_preset_title"))
                        .info(tr("input.ding_preset_info"))
                        .control(preset_group)
                        .build(ui, &page.theme)?,
                );
            }
            children.push(
                SettingRow::new(tr("input.ding_no_conflict_top"))
                    .info(tr("input.ding_no_conflict_top_info"))
                    .control(switch(page, current_ding.no_conflict_top).build(
                        ui,
                        &page.theme,
                        "ding-no-conflict-top",
                        Message::SetCodeRule("no_conflict_top", !current_ding.no_conflict_top),
                    )?)
                    .build(ui, &page.theme)?,
            );
            if matches!(
                entry.input_mode,
                CodeInputMode::DingSet | CodeInputMode::DingNoPattern | CodeInputMode::Fixed3
            ) {
                children.push(
                    SettingRow::new(tr("input.ding_forbid_minor_start"))
                        .info(tr("input.ding_forbid_minor_start_info"))
                        .control(switch(page, current_ding.forbid_minor_start).build(
                            ui,
                            &page.theme,
                            "ding-forbid-minor-start",
                            Message::SetCodeRule(
                                "forbid_minor_start",
                                !current_ding.forbid_minor_start,
                            ),
                        )?)
                        .build(ui, &page.theme)?,
                );
                for (id, label, placeholder, hint) in [
                    (
                        FieldId::DingMajorKeys,
                        tr("input.ding_major_keys"),
                        tr("input.ding_major_keys_ph"),
                        tr("input.ding_major_keys_info"),
                    ),
                    (
                        FieldId::DingMinorKeys,
                        tr("input.ding_minor_keys"),
                        tr("input.ding_minor_keys_ph"),
                        tr("input.ding_minor_keys_info"),
                    ),
                    (
                        FieldId::DingPattern,
                        tr("input.ding_pattern"),
                        tr("input.ding_pattern_ph"),
                        tr("input.ding_pattern_info"),
                    ),
                ] {
                    if let Some(edit) = page.settings.fields.get(&id) {
                        let input = TextField::new(edit)
                            .placeholder(placeholder)
                            .width(200.0)
                            .build(
                                ui,
                                &page.theme,
                                ("field", id),
                                move |edit| Message::Edit(id, edit),
                                Some(Message::Commit(id)),
                                Some(Message::Cancel(id)),
                            )?;
                        let row = SettingRow::new(label).info(hint).control(input);
                        if matches!(id, FieldId::DingMinorKeys | FieldId::DingPattern) {
                            children.push(with_notice(ui, page, row, "code_ding")?);
                        } else {
                            children.push(row.build(ui, &page.theme)?);
                        }
                    }
                }
            }
        }
        children.extend(super::super::ding_preview::rows(ui, page, Some(&entry))?);
        if general.scheme() == Scheme::Off {
            let empty_labels = [
                tr("input.empty_action_keep"),
                tr("input.empty_action_clear"),
                tr("input.empty_action_block"),
                tr("input.empty_action_commit_prev"),
            ];
            let empty_sel = match entry.empty_action {
                EmptyCodeAction::Clear => 1,
                EmptyCodeAction::Block => 2,
                EmptyCodeAction::CommitPrev => 3,
                EmptyCodeAction::Keep => 0,
            };
            let empty_ctrl = pick(
                ui,
                page,
                "code-empty-action",
                (&empty_labels, empty_sel),
                false,
                |idx| {
                    let v = match idx {
                        1 => "clear",
                        2 => "block",
                        3 => "commit_prev",
                        _ => "keep",
                    };
                    Message::SetCodeRuleStr("empty_action", v)
                },
            )?;
            children.push(
                SettingRow::new(tr("input.empty_action_title"))
                    .info(tr("input.empty_action_info"))
                    .control(empty_ctrl)
                    .build(ui, &page.theme)?,
            );
            children.push(code_rule(ui, page, "clear_on_empty", entry.clear_on_empty)?);
        }
        children.push(code_rule(ui, page, "show_code", entry.show_code)?);
        Ok(children)
    })
}

/// 键位提示（双拼键位、五笔字根图）：什么时候弹出、键盘大小、窗口透明度（关着时后两项不能调）。
pub(super) fn key_hint(ui: &mut Ui<Message>, page: &Page) -> Result<Branch, RenderError> {
    let theme = &page.theme;
    let general = &page.settings.config.general;
    let names: Vec<&str> = KeyHintMode::ALL.iter().map(|mode| mode.label()).collect();
    let control = select(
        ui,
        page,
        Popup::KeyHint,
        (general.key_hint.label(), &names),
        120.0,
        false,
    )?;
    let mode = SettingRow::new(tr("input.key_hint"))
        .info(tr("input.key_hint_info"))
        .control(control)
        .build(ui, theme)?;
    let off = general.key_hint == KeyHintMode::Off;
    branch(ui, page, "key-hint", mode, |ui| {
        let size = percent_slider(
            ui,
            page,
            (tr("input.key_hint_size"), ("general", "key_hint_size")),
            general.key_hint_size(),
            (60.0, 150.0),
            off,
        )?;
        let opacity = percent_slider(
            ui,
            page,
            (
                tr("input.key_hint_opacity"),
                ("general", "key_hint_opacity"),
            ),
            general.key_hint_opacity(),
            (30.0, 100.0),
            off,
        )?;
        Ok(vec![size, opacity])
    })
}

/// 当前形码方案的一条按键规则开关，写进 `[code.<id>]`。
fn code_rule(
    ui: &mut Ui<Message>,
    page: &Page,
    key: &'static str,
    on: bool,
) -> Result<NodeId, RenderError> {
    let switch = switch(page, on).build(
        ui,
        &page.theme,
        ("code", key),
        Message::SetCodeRule(key, !on),
    )?;
    let (title, info) = match key {
        "mixed_auto_commit" => (
            "input.mixed_auto_commit",
            Some("input.mixed_auto_commit_info"),
        ),
        "mixed_top" => ("input.mixed_top", Some("input.mixed_top_info")),
        "clear_on_empty" => ("input.clear_on_empty", Some("input.clear_on_empty_info")),
        "show_code" => ("input.show_code", Some("input.show_code_info")),
        "auto_commit" => ("input.auto_commit", None),
        _ => ("input.top", None),
    };
    let mut row = SettingRow::new(tr(title)).control(switch);
    if let Some(info) = info {
        row = row.info(tr(info));
    }
    row.build(ui, &page.theme)
}

fn single_code_rows(
    ui: &mut Ui<Message>,
    page: &Page,
    entry: &code_schemes::CodeSchemeEntry,
) -> Result<Vec<bamboo_slip::taffy::NodeId>, RenderError> {
    use crate::settings::SingleCodesAction;
    use code_schemes::SingleTable;
    let mut rows = Vec::new();
    for variant in [SingleTable::Primary, SingleTable::Fixed3] {
        if !variant.available(entry) {
            continue;
        }
        let label = match (entry.id.as_str(), variant) {
            ("yima_yi", SingleTable::Primary) => tr("single_codes.grand_42"),
            (_, SingleTable::Fixed3) => tr("single_codes.grand_fixed3"),
            _ => tr("single_codes.title"),
        };
        let status = if variant.override_path(entry).is_some() {
            tr("single_codes.custom")
        } else {
            tr("single_codes.factory")
        };
        let details = format!("{status} {}", tr("single_codes.help"));
        for (index, (action, key)) in [
            (SingleCodesAction::Replace, "single_codes.replace"),
            (SingleCodesAction::Export, "single_codes.export"),
            (SingleCodesAction::Restore, "single_codes.restore"),
        ]
        .into_iter()
        .enumerate()
        {
            let key_id = format!("single-codes-{variant:?}-{index}");
            let button = Button::new(tr(key)).build(
                ui,
                &page.theme,
                &key_id,
                Message::ManageSingleCodes(entry.id.clone(), variant, action),
            )?;
            let mut row = SettingRow::new(if index == 0 { label } else { tr(key) }).control(button);
            if index == 0 {
                row = row.detail(&details).stacked();
            }
            rows.push(row.build(ui, &page.theme)?);
        }
    }
    if !rows.is_empty() {
        rows.push(crate::view::parts::actions::with_notice(
            ui,
            page,
            SettingRow::new(tr("single_codes.current")),
            "single_codes",
        )?);
    }
    Ok(rows)
}
