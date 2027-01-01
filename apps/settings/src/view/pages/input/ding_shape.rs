//! 「输入 → 顶功类」《顶功·集萃》分类、预设、大小码集合与实时沙盒（`WBC.10`）。

use bamboo_slip::taffy::{FlexDirection, FlexWrap, NodeId, Style};
use bamboo_slip::{Branch, Button, RenderError, SettingRow, TextField, Ui, Visual, section_title};
use yiime_core::CodeInputMode;

use crate::i18n::{tr, tr_args};
use crate::message::{FieldId, Message, Popup};
use crate::support::Feature;
use crate::view::Page;
use crate::view::parts::actions::with_notice;
use crate::view::parts::branch::{branch, nested};
use crate::view::parts::controls::{pick, select, switch};
use crate::view::parts::menus::code_options;

pub(super) fn render(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    if !Feature::Schemes.here() {
        return Ok(Vec::new());
    }
    let theme = &page.theme;
    let config = &page.settings.config;
    let general = &config.general;
    let schemes = &page.settings.library.code_schemes;
    let code = general.code();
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
        .build(ui, theme)?;
    let entry = code.as_ref().and_then(|id| {
        let rules = config.code_rules(id);
        schemes
            .iter()
            .find(|entry| entry.id == *id)
            .map(|entry| entry.clone().with_rules(rules))
    });
    let body = match entry {
        None => {
            if code.is_some() {
                branch(ui, page, "ding-code-missing", head, |ui| {
                    super::super::ding_preview::rows(ui, page, None)
                })?
            } else {
                Branch::leaf(head)
            }
        }
        Some(entry) => branch(ui, page, "ding-code", head, |ui| {
            let mode_labels = [
                tr("input.code_mode_ding_set"),
                tr("input.code_mode_ding_sparse"),
                tr("input.code_mode_no_pattern"),
            ];
            let mode_sel = match entry.input_mode {
                CodeInputMode::DingSparse => 1,
                CodeInputMode::DingNoPattern => 2,
                _ => 0,
            };
            let mode_ctrl = pick(
                ui,
                page,
                "ding-code-mode",
                (&mode_labels, mode_sel),
                false,
                |idx| {
                    let v = match idx {
                        1 => "ding_sparse",
                        2 => "no_pattern",
                        _ => "ding_set",
                    };
                    Message::SetCodeRuleStr("mode", v)
                },
            )?;
            let mut children = vec![
                SettingRow::new(tr("input.code_mode_title"))
                    .info(tr("input.code_mode_info"))
                    .control(mode_ctrl)
                    .build(ui, theme)?,
            ];
            if let Some((pair, is_42)) = yiime_platform::scheme_family::family_pair_for(&entry.id) {
                let fam_labels = [tr("single_codes.grand_42"), tr("single_codes.grand_fixed3")];
                let fam_sel = if is_42 { 0 } else { 1 };
                let fam_ctrl = bamboo_slip::Segmented::new(&fam_labels, fam_sel).build(
                    ui,
                    theme,
                    "ding-family-switch",
                    move |idx| {
                        let target = if idx == 0 {
                            pair.ding_42_id
                        } else {
                            pair.fixed_3_id
                        };
                        Message::set("general", "code", target.to_owned())
                    },
                )?;
                children.push(
                    SettingRow::new(tr("input.code_mode_title"))
                        .info(&format!("{} <-> {}", pair.ding_42_id, pair.fixed_3_id))
                        .control(fam_ctrl)
                        .build(ui, theme)?,
                );
            }
            let current_ding = &entry.ding_rule;
            if entry.input_mode != CodeInputMode::DingSparse {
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
                        .build(ui, theme)?,
                );
                let mut preset_btns = Vec::new();
                for preset in yiime_core::BUILTIN_DING_PRESETS {
                    preset_btns.push(Button::new(preset.name).build(
                        ui,
                        theme,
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
                        .build(ui, theme)?,
                );
            }
            children.push(
                SettingRow::new(tr("input.ding_no_conflict_top"))
                    .info(tr("input.ding_no_conflict_top_info"))
                    .control(switch(page, current_ding.no_conflict_top).build(
                        ui,
                        theme,
                        "ding-no-conflict-top",
                        Message::SetCodeRule("no_conflict_top", !current_ding.no_conflict_top),
                    )?)
                    .build(ui, theme)?,
            );
            children.push(
                SettingRow::new(tr("input.ding_forbid_minor_start"))
                    .info(tr("input.ding_forbid_minor_start_info"))
                    .control(switch(page, current_ding.forbid_minor_start).build(
                        ui,
                        theme,
                        "ding-forbid-minor-start",
                        Message::SetCodeRule(
                            "forbid_minor_start",
                            !current_ding.forbid_minor_start,
                        ),
                    )?)
                    .build(ui, theme)?,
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
                            theme,
                            ("field", id),
                            move |edit| Message::Edit(id, edit),
                            Some(Message::Commit(id)),
                            Some(Message::Cancel(id)),
                        )?;
                    let row = SettingRow::new(label).info(hint).control(input);
                    if matches!(id, FieldId::DingMinorKeys | FieldId::DingPattern) {
                        children.push(with_notice(ui, page, row, "code_ding")?);
                    } else {
                        children.push(row.build(ui, theme)?);
                    }
                }
            }
            children.push(
                SettingRow::new("26 键大小码矩阵")
                    .detail("直观核查 A 大码 / B 小码覆盖、冲突与漏键（如 v 键）。")
                    .stacked()
                    .control(crate::view::cq::ding_key_matrix(
                        ui,
                        page,
                        &current_ding.major_keys,
                        &current_ding.minor_keys,
                    )?)
                    .build(ui, theme)?,
            );
            let has_override = config.code.contains_key(&entry.id);
            children.push(
                SettingRow::new("规则来源")
                    .control(crate::view::cq::source_badge(
                        ui,
                        page,
                        if has_override {
                            "个人覆写"
                        } else {
                            "方案默认"
                        },
                        has_override,
                    )?)
                    .build(ui, theme)?,
            );
            if !entry.top
                && matches!(
                    entry.input_mode,
                    CodeInputMode::DingSet | CodeInputMode::DingNoPattern
                )
            {
                children.push(crate::view::cq::tip_box(
                    ui,
                    page,
                    "检测到当前顶功模式 top=false，键入字母不会触发顶字！可直接打开下方「顶字上屏」开关恢复。",
                    true,
                )?);
            }
            if matches!(
                entry.input_mode,
                CodeInputMode::DingSet | CodeInputMode::DingNoPattern
            ) {
                children.push(super::fixed_shape::code_rule(ui, page, "top", entry.top)?);
            }
            children.extend(super::super::ding_preview::rows(ui, page, Some(&entry))?);
            Ok(children)
        })?,
    };
    Ok(vec![
        section_title(ui, theme, tr("input.tab_ding"))?,
        nested(ui, page, vec![body])?,
    ])
}
