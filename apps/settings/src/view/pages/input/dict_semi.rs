//! 「输入 → 音码类」自定义方案词库管理区（`WBA.1`：引导符号与方案简码已迁至「短语与符号」页）。

use crate::i18n::tr;
use crate::i18n::tr_args;
use crate::message::Message;
use crate::support::Feature;
use crate::view::Page;
use crate::view::parts::actions::with_notice;
use crate::view::parts::branch::branch;
use crate::view::parts::branch::nested;
use crate::view::parts::controls::switch;
use bamboo_slip::Branch;
use bamboo_slip::Button;
use bamboo_slip::Checkbox;
use bamboo_slip::RenderError;
use bamboo_slip::SettingRow;
use bamboo_slip::Ui;
use bamboo_slip::Visual;
use bamboo_slip::group;
use bamboo_slip::paragraph;
use bamboo_slip::section_title;
use bamboo_slip::taffy::FlexDirection;
use bamboo_slip::taffy::FlexWrap;
use bamboo_slip::taffy::NodeId;
use bamboo_slip::taffy::Style;

pub(super) fn render(
    ui: &mut Ui<Message>,
    page: &Page,
    current: &str,
) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let mut out = Vec::new();
    {
        let mut jump_buttons = vec![
            Button::new(tr("page.dictionaries")).build(
                ui,
                theme,
                "scheme-summary-dicts",
                Message::PageAtRow(
                    crate::page_id::PageId::Dictionaries,
                    "dictionaries.section_imported",
                ),
            )?,
            Button::new(tr("page.shortcuts")).build(
                ui,
                theme,
                "scheme-summary-shortcuts",
                Message::PageAtRow(crate::page_id::PageId::Shortcuts, "shortcuts.page_keys"),
            )?,
            Button::new(tr("shortcodes.title")).build(
                ui,
                theme,
                "scheme-summary-shortcodes",
                Message::PageAtRow(crate::page_id::PageId::Phrases, "shortcodes.title"),
            )?,
        ];
        if Feature::AutoPhrase.here() {
            jump_buttons.push(Button::new(tr("input.section_auto_phrase")).build(
                ui,
                theme,
                "scheme-summary-auto-phrase",
                Message::PageAtRow(crate::page_id::PageId::Input, "input.section_auto_phrase"),
            )?);
        }
        let jump_row = ui.scene().node(
            Style {
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                gap: page.gap(8.0),
                ..Style::default()
            },
            Visual::Group,
            &jump_buttons,
        )?;
        let summary_row = SettingRow::new(current)
            .control(jump_row)
            .build(ui, theme)?;
        out.push(group(ui, theme, &[summary_row])?);
    }
    if Feature::Schemes.here()
        && let Some((scheme_id, _)) = page.settings.active_scheme_dir()
    {
        out.push(section_title(
            ui,
            theme,
            tr("dictionaries.scheme_dicts_manager_title"),
        )?);
        let dicts_branch = custom_scheme_dicts_branch(ui, page, &scheme_id)?;
        out.push(nested(ui, page, vec![dicts_branch])?);
    }
    Ok(out)
}

/// 自定义方案词库管理（WAL.1：默认可折叠展开，头部实时汇总已启用词库数与独立词库状态）。
fn custom_scheme_dicts_branch(
    ui: &mut Ui<Message>,
    page: &Page,
    scheme_id: &str,
) -> Result<Branch, RenderError> {
    let theme = &page.theme;
    let Some(plan) = page.settings.scheme_dict_plan.as_ref() else {
        let row = SettingRow::new(tr("dictionaries.scheme_dicts_manager_title"))
            .info(&tr_args(
                "dictionaries.scheme_dicts_empty",
                &[("id", &scheme_id)],
            ))
            .build(ui, theme)?;
        return Ok(Branch::leaf(row));
    };

    let enabled_count = plan.items.iter().filter(|item| item.enabled).count();
    let total_count = plan.items.len();
    let ind_label = tr(if plan.independent_dict {
        "dictionaries.scheme_dicts_ind_on"
    } else {
        "dictionaries.scheme_dicts_ind_off"
    });
    let summary = tr_args(
        "dictionaries.scheme_dicts_summary",
        &[
            ("enabled", &enabled_count),
            ("total", &total_count),
            ("independent", &ind_label),
        ],
    );
    let head = SettingRow::new(tr("dictionaries.scheme_dicts_manager_title"))
        .info(&summary)
        .build(ui, theme)?;

    branch(ui, page, "custom-scheme-dicts", head, |ui| {
        let mut rows = Vec::new();
        rows.push(paragraph(
            ui,
            theme,
            tr("dictionaries.scheme_dicts_manager_info"),
            Some(theme.colors.secondary),
        )?);

        let independent = SettingRow::new(tr("dictionaries.scheme_dicts_independent"))
            .info(tr("dictionaries.scheme_dicts_independent_info"))
            .control(switch(page, plan.independent_dict).build(
                ui,
                theme,
                "scheme-dicts-independent",
                Message::ToggleSchemeIndependentDict,
            )?)
            .build(ui, theme)?;
        rows.push(independent);

        if plan.items.is_empty() {
            rows.push(paragraph(
                ui,
                theme,
                &tr_args("dictionaries.scheme_dicts_empty", &[("id", &scheme_id)]),
                Some(theme.colors.secondary),
            )?);
        } else {
            for (idx, item) in plan.items.iter().enumerate() {
                let mut controls = Vec::new();
                if idx > 0 {
                    controls.push(Button::new(tr("dictionaries.scheme_dicts_move_up")).build(
                        ui,
                        theme,
                        ("scheme-dict-up", idx),
                        Message::MoveSchemeDictUp(idx),
                    )?);
                }
                controls.push(Checkbox::new(item.enabled, "").build(
                    ui,
                    theme,
                    ("scheme-dict-check", idx),
                    Message::ToggleSchemeDictItem(item.rel_path.clone()),
                )?);
                let control_group = ui.scene().node(
                    Style {
                        flex_direction: FlexDirection::Row,
                        gap: page.gap(8.0),
                        ..Style::default()
                    },
                    Visual::Group,
                    &controls,
                )?;
                let mut detail_parts = Vec::new();
                if !item.group.is_empty() {
                    detail_parts.push(tr_args(
                        "dictionaries.scheme_dicts_group",
                        &[("group", &item.group)],
                    ));
                }
                if !item.comment.is_empty() {
                    detail_parts.push(item.comment.clone());
                }
                if !item.exists {
                    detail_parts.push(tr("dictionaries.scheme_dicts_missing_file").to_owned());
                }
                let detail_joined = detail_parts.join(" · ");
                let mut row = SettingRow::new(&item.rel_path).control(control_group);
                if !detail_joined.is_empty() {
                    row = row.detail(&detail_joined);
                }
                rows.push(row.build(ui, theme)?);
            }
        }

        let save_btn = Button::new(tr("dictionaries.scheme_dicts_save_deploy")).build(
            ui,
            theme,
            "scheme-dicts-save-deploy",
            Message::SaveAndDeploySchemeDicts,
        )?;
        let reset_btn = Button::new(tr("dictionaries.scheme_dicts_reset_default")).build(
            ui,
            theme,
            "scheme-dicts-reset-default",
            Message::ResetSchemeDictsDefault,
        )?;
        let sample_btn = Button::new(tr("dictionaries.scheme_dicts_write_sample")).build(
            ui,
            theme,
            "scheme-dicts-write-sample",
            Message::WriteYongSampleSchemeToml,
        )?;
        let action_bar = ui.scene().node(
            Style {
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                gap: page.gap(8.0),
                ..Style::default()
            },
            Visual::Group,
            &[save_btn, reset_btn, sample_btn],
        )?;
        rows.push(with_notice(
            ui,
            page,
            SettingRow::new(tr("dictionaries.scheme_dicts_save_deploy")).control(action_bar),
            "scheme_dict_mgr",
        )?);
        Ok(rows)
    })
}
