//! 「输入 → 音码类」自定义方案词库与 `;` 引导符号管理区。

use crate::i18n::tr;
use crate::i18n::tr_args;
use crate::message::Message;
use crate::shortcut::Shortcut;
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
    if crate::support::Platform::CURRENT == crate::support::Platform::Windows {
        out.push(section_title(
            ui,
            theme,
            tr("language.semicolon_guide_title"),
        )?);
        let semicolon = semicolon_guide_rows(ui, page)?;
        out.push(nested(ui, page, semicolon)?);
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
    let ind_label = if plan.independent_dict { "开" } else { "关" };
    let summary = format!(
        "已启用 {enabled_count} / {total_count} 份词库 · 独立主词库：{ind_label}（点击展开勾选与调序）"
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

fn semicolon_guide_rows(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<Branch>, RenderError> {
    let theme = &page.theme;
    let scope = page.settings.config.shortcode_scope();
    let sym_on = page.settings.config.general.symbol_guide_key().is_some();
    let sym_toggle = switch(page, sym_on).build(
        ui,
        theme,
        "symbol-guide-toggle",
        Message::set("general", "symbol_guide_key", if sym_on { "" } else { "/" }),
    )?;
    let sym_toggle_row = SettingRow::new(tr("language.symbols_guide_toggle"))
        .info(tr("language.symbols_guide_info"))
        .control(sym_toggle)
        .build(ui, theme)?;

    let (global_count, scheme_count, merged_count, has_global_bak, has_scheme_bak) = page
        .settings
        .semicolon_status
        .as_ref()
        .map_or((0, 0, 0, false, false), |s| {
            (
                s.global_count,
                s.scheme_count,
                s.merged_count,
                s.has_global_backup,
                s.has_scheme_backup,
            )
        });
    let semicolon_summary = tr_args(
        "language.semicolon_status",
        &[
            ("global", &global_count),
            ("scope", &scope),
            ("scheme", &scheme_count),
            ("merged", &merged_count),
        ],
    );
    let guide_source_line = page.settings.symbol_guide_status.as_ref().map(|status| {
        if let Some(path) = status.scheme_path.as_ref().or(status.active_path.as_ref()) {
            let p = path.display().to_string();
            tr_args(
                "language.symbols_source_path",
                &[("path", &p), ("count", &status.entry_count)],
            )
        } else {
            tr_args(
                "language.symbols_source_builtin",
                &[("count", &status.entry_count)],
            )
        }
    });
    let mut detail = format!(
        "{}\n{semicolon_summary}",
        tr("language.semicolon_guide_info")
    );
    if let Some(line) = guide_source_line {
        detail.push('\n');
        detail.push_str(&line);
    }

    let import_global = Button::new(tr("language.semicolon_import_global")).build(
        ui,
        theme,
        "import-semicolon-global",
        Message::ImportSemicolon { global: true },
    )?;
    let import_scheme = Button::new(tr("language.semicolon_import_scheme")).build(
        ui,
        theme,
        "import-semicolon-scheme",
        Message::ImportSemicolon { global: false },
    )?;
    let mut actions = vec![import_global, import_scheme];
    if has_global_bak {
        actions.push(Button::new(tr("language.semicolon_restore_global")).build(
            ui,
            theme,
            "restore-semicolon-global",
            Message::RestoreSemicolon { global: true },
        )?);
    }
    if has_scheme_bak {
        actions.push(Button::new(tr("language.semicolon_restore_scheme")).build(
            ui,
            theme,
            "restore-semicolon-scheme",
            Message::RestoreSemicolon { global: false },
        )?);
    }
    let controls = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            gap: page.gap(8.0),
            ..Style::default()
        },
        Visual::Group,
        &actions,
    )?;
    let mut rows = vec![
        Branch::leaf(bamboo_slip::paragraph(
            ui,
            theme,
            tr("language.symbols_priority_hint"),
            Some(theme.colors.accent),
        )?),
        Branch::leaf(sym_toggle_row),
        Branch::leaf(with_notice(
            ui,
            page,
            SettingRow::new(tr("language.semicolon_guide_title"))
                .detail(&detail)
                .stacked()
                .control(controls),
            "semicolon-guide",
        )?),
    ];
    if let Some((_, _, count)) = &page.settings.semicolon_split_shortcodes {
        let split_btn = Button::new(&tr_args(
            "language.semicolon_split_shortcodes",
            &[("n", count)],
        ))
        .build(
            ui,
            theme,
            "import-semicolon-split-shortcodes",
            Message::ImportSemicolonShortcodesSplit,
        )?;
        rows.push(Branch::leaf(
            SettingRow::new(tr("shortcodes.title"))
                .control(split_btn)
                .build(ui, theme)?,
        ));
    }
    rows.push(Branch::leaf(super::super::shortcuts::recorder(
        ui,
        page,
        Shortcut::SymbolGuideKey,
        Some(tr("language.symbols_guide_key_info")),
        !sym_on,
    )?));
    if let Some(conflict_key) = yiime_platform::gather_symbol_guide_conflict(&page.settings.config)
    {
        rows.push(Branch::leaf(bamboo_slip::paragraph(
            ui,
            theme,
            &tr_args("input.gather_symbol_conflict", &[("key", &conflict_key)]),
            Some(theme.colors.accent),
        )?));
    }
    let check = Button::new(tr("input.symbol_check")).build(
        ui,
        theme,
        "check-symbols",
        Message::CheckSymbols,
    )?;
    let restore = Button::new(tr("input.symbol_restore")).build(
        ui,
        theme,
        "restore-symbols",
        Message::RestoreSymbols,
    )?;
    rows.push(Branch::leaf(
        SettingRow::new(tr("input.symbol_check"))
            .info(tr("input.symbol_check_info"))
            .control(check)
            .build(ui, theme)?,
    ));
    rows.push(Branch::leaf(
        SettingRow::new(tr("input.symbol_restore"))
            .info(tr("input.symbol_restore_info"))
            .control(restore)
            .build(ui, theme)?,
    ));
    let clear_global = crate::view::parts::actions::clear_button(
        ui,
        page,
        crate::message::ClearTarget::SemicolonGlobal,
    )?;
    let clear_scheme = crate::view::parts::actions::clear_button(
        ui,
        page,
        crate::message::ClearTarget::SemicolonScheme,
    )?;
    let clear_symbols = crate::view::parts::actions::clear_button(
        ui,
        page,
        crate::message::ClearTarget::SymbolGuide,
    )?;
    rows.push(Branch::leaf(
        SettingRow::new(tr("language.semicolon_clear_global"))
            .control(clear_global)
            .build(ui, theme)?,
    ));
    rows.push(Branch::leaf(
        SettingRow::new(tr("language.semicolon_clear_scheme"))
            .control(clear_scheme)
            .build(ui, theme)?,
    ));
    rows.push(Branch::leaf(
        SettingRow::new(tr("language.symbols_clear"))
            .control(clear_symbols)
            .build(ui, theme)?,
    ));
    Ok(rows)
}
