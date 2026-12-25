//! 「短语与符号 → 引导符号与方案简码」区（自「输入」页无损迁入，`WBA.1` 深化）。

use bamboo_slip::taffy::{FlexDirection, FlexWrap, NodeId, Style};
use bamboo_slip::{
    Branch, Button, RenderError, Segmented, SettingRow, Ui, Visual, group, paragraph, section_title,
};

use crate::i18n::{tr, tr_args};
use crate::message::{Message, ShortcodeImportChoice};
use crate::shortcut::Shortcut;
use crate::support::Feature;
use crate::view::Page;
use crate::view::parts::actions::with_notice;
use crate::view::parts::branch::nested;
use crate::view::parts::controls::{choice, switch};

pub(super) fn render(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let mut out = Vec::new();
    if crate::support::Platform::CURRENT == crate::support::Platform::Windows {
        out.push(section_title(
            ui,
            theme,
            tr("language.semicolon_guide_title"),
        )?);
        let semicolon = semicolon_guide_rows(ui, page)?;
        out.push(nested(ui, page, semicolon)?);
    }
    if Feature::SchemeShortcodes.here() {
        out.push(section_title(ui, theme, tr("shortcodes.title"))?);
        let sc = scheme_shortcode_rows(ui, page)?;
        out.push(nested(ui, page, sc)?);
    }
    Ok(out)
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
    let winning_scope = if scheme_count > 0 {
        tr_args("phrases.symbol_scope_scheme", &[("scope", &scope)])
    } else if global_count > 0 {
        tr("phrases.symbol_scope_public").to_owned()
    } else {
        tr("phrases.symbol_scope_builtin").to_owned()
    };
    let shadow_note = if scheme_count > 0 && global_count > 0 {
        let g_s = global_count.to_string();
        let s_s = scheme_count.to_string();
        tr_args(
            "phrases.symbol_scope_shadow",
            &[("global", &g_s), ("scheme", &s_s)],
        )
    } else {
        String::new()
    };
    let (global_digest, scheme_digest, punct_summary) = crate::system::paths::user_dirs()
        .map(|dirs| {
            let schemes = dirs.schemes_dir(&page.settings.config.general.schemes_dir);
            let gd = page
                .settings
                .semicolon_status
                .as_ref()
                .and_then(|s| s.global_path.as_deref())
                .and_then(yiime_core::symbol_file_digest_short);
            let sd = page
                .settings
                .semicolon_status
                .as_ref()
                .and_then(|s| s.scheme_path.as_deref())
                .and_then(yiime_core::symbol_file_digest_short);
            let (pp, pc) = yiime_core::direct_punctuation_status(&schemes, &scope);
            let pd = pp.as_deref().and_then(yiime_core::symbol_file_digest_short);
            let psum = match (pp, pd) {
                (Some(p), Some(d)) => {
                    let file = p
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("punctuation.yaml");
                    tr_args(
                        "language.punct_summary_with_digest",
                        &[("file", &file), ("count", &pc), ("digest", &d)],
                    )
                }
                (Some(p), None) => {
                    let file = p
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("punctuation.yaml");
                    tr_args(
                        "language.punct_summary_no_digest",
                        &[("file", &file), ("count", &pc)],
                    )
                }
                _ => tr("language.punct_summary_builtin").to_owned(),
            };
            (gd, sd, psum)
        })
        .unwrap_or((None, None, tr("language.punct_summary_builtin").to_owned()));
    let global_digest_tag = global_digest
        .map(|d| tr_args("language.digest_tag", &[("digest", &d)]))
        .unwrap_or_default();
    let scheme_digest_tag = scheme_digest
        .map(|d| tr_args("language.digest_tag", &[("digest", &d)]))
        .unwrap_or_default();
    detail.push('\n');
    detail.push_str(&tr_args(
        "language.symbols_three_domains",
        &[
            ("global_count", &global_count),
            ("global_digest_tag", &global_digest_tag),
            ("scope", &scope),
            ("scheme_count", &scheme_count),
            ("scheme_digest_tag", &scheme_digest_tag),
            ("punct_summary", &punct_summary),
        ],
    ));
    detail.push('\n');
    detail.push_str(&tr_args(
        "language.symbols_override_order",
        &[
            ("winning_scope", &winning_scope),
            ("shadow_note", &shadow_note),
        ],
    ));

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
        Branch::leaf(paragraph(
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
        rows.push(Branch::leaf(paragraph(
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

fn scheme_shortcode_rows(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<Branch>, RenderError> {
    let theme = &page.theme;
    let config = &page.settings.config;
    let mut rows = vec![Branch::leaf(paragraph(
        ui,
        theme,
        tr("dictionaries.priority_hint"),
        Some(theme.colors.secondary),
    )?)];
    let busy = page.settings.shortcode_import_busy();
    let prompt = page.settings.shortcode_import_prompt();
    let import_scheme_sc = Button::new(tr(if busy {
        "shortcodes.import_working"
    } else {
        "shortcodes.import"
    }))
    .disabled(busy || prompt.is_some())
    .build(
        ui,
        theme,
        "import-shortcodes-scheme",
        Message::ImportShortcodes,
    )?;
    let scope_global = page.settings.shortcode_global;
    let current_scope = config.shortcode_scope();
    let current_name = page.settings.shortcode_name(&current_scope);
    let scope_labels = [
        tr("common.scope_global").to_owned(),
        tr_args("common.scope_scheme", &[("name", &current_name)]),
    ];
    let scope_refs: Vec<&str> = scope_labels.iter().map(String::as_str).collect();
    let scope_selector = Segmented::new(&scope_refs, usize::from(!scope_global)).build(
        ui,
        theme,
        "shortcode-scope-select",
        |idx| Message::ShortcodeScope(idx == 0),
    )?;
    let scope = if scope_global {
        yiime_core::SYMBOLS_SHARED_DIR.to_owned()
    } else {
        current_scope
    };
    let name = page.settings.shortcode_name(&scope);
    let scope_info = tr_args("shortcodes.scope", &[("name", &name), ("id", &scope)]);
    let info = format!("{scope_info} {}", tr("shortcodes.import_help"));
    rows.push(Branch::leaf(
        SettingRow::new(tr("common.import_scope"))
            .control(scope_selector)
            .build(ui, theme)?,
    ));
    rows.push(Branch::leaf(with_notice(
        ui,
        page,
        SettingRow::new(tr("shortcodes.title"))
            .detail(&info)
            .stacked()
            .control(import_scheme_sc),
        "shortcodes",
    )?));
    if let Some((note, columns)) = prompt {
        use ShortcodeImportChoice::{Cancel, CodeFirst, Merge, Replace, WordFirst};
        let options = if columns {
            [
                ("shortcodes.code_first", CodeFirst),
                ("shortcodes.word_first", WordFirst),
            ]
        } else {
            [("shortcodes.merge", Merge), ("shortcodes.replace", Replace)]
        };
        let detail = paragraph(ui, theme, note, None)?;
        let buttons = options
            .into_iter()
            .chain([("shortcodes.cancel", Cancel)])
            .map(|(key, choice)| {
                Button::new(tr(key)).build(ui, theme, key, Message::ShortcodeImportChoice(choice))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let buttons = ui.scene().node(
            Style {
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                gap: page.gap(8.0),
                ..Style::default()
            },
            Visual::Group,
            &buttons,
        )?;
        rows.push(Branch::leaf(group(ui, theme, &[detail, buttons])?));
    }
    let undo = Button::new(tr("shortcodes.undo"))
        .disabled(busy || prompt.is_some())
        .build(ui, theme, "undo-shortcodes", Message::UndoShortcodes)?;
    let clear_sc = crate::view::parts::actions::clear_button(
        ui,
        page,
        crate::message::ClearTarget::Shortcodes,
    )?;
    let sc_actions = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            gap: page.gap(8.0),
            ..Style::default()
        },
        Visual::Group,
        &[undo, clear_sc],
    )?;
    rows.push(Branch::leaf(
        SettingRow::new(tr("shortcodes.backup"))
            .detail(tr("shortcodes.backup_help"))
            .control(sc_actions)
            .build(ui, theme)?,
    ));
    let priority_mode = config.shortcode_priority_mode().key();
    rows.push(Branch::leaf(
        SettingRow::new(tr("shortcodes.pin"))
            .info(tr("shortcodes.pin_info"))
            .control(choice(
                ui,
                page,
                "shortcodes-priority",
                &["top", "boost", "normal"],
                priority_mode,
                |v| match v {
                    "boost" => tr("candidates.priority_boost"),
                    "normal" => tr("candidates.priority_normal"),
                    _ => tr("candidates.priority_top"),
                },
                Message::ShortcodePriority,
            )?)
            .build(ui, theme)?,
    ));
    Ok(rows)
}
