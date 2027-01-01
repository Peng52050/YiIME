//! 「词库」页：随包领域词库（两列勾选），我的词库（导入的拼音与五笔词库、下载的词库：开关、移除、导入），从词库仓库下载的词库。基础词库一直启用，不列。
//! 下载的词库装进用户词库目录，和导入的一样列在「我的词库」里开关、移除；下载的释义表装进用户目录 `glossaries/`，输入法换上就用。
//! 可下载的清单在设置窗口打开时取（见 `yiime_download::dicts`）。

use std::time::SystemTime;

use bamboo_slip::taffy::{FlexDirection, FlexWrap, NodeId, Style};
use bamboo_slip::{
    Button, DownloadRow, FieldValue, Link, Look, RenderError, Segmented, SettingRow, TextField, Ui,
    Visual, field_points, fields, group, paragraph, section_title, toolbar,
};

use yiime_core::{Language, learning_languages};
use yiime_download::dicts::{DictEntry, IndexState};
use yiime_download::{Item, Status};

use crate::i18n::{tr, tr_args};
use crate::jobs::dict_index::Shelf;
use crate::jobs::download::describe;
use crate::library::Kind;
use crate::message::{FieldId, Message, Popup};
use crate::page_id::PageId;
use crate::stats::language_name;
use crate::view::Page;
use crate::view::parts::branch::nested;
use crate::view::parts::controls::{select, toggle_info};
use crate::view::parts::download::{DownloadStatus, labels, megabytes};
use crate::view::parts::dual_pane::{badge_wrap, finish_dual, note_box, side_card, status_row};
use crate::view::parts::lists::{
    domain_grid, entry_row, import_row, license_label, toggle_disabled, with_actions,
};

fn toggle_glossary_disabled(disabled: &[String], stem: &str) -> Message {
    let list: Vec<String> = if disabled.iter().any(|name| name == stem) {
        disabled
            .iter()
            .filter(|name| *name != stem)
            .cloned()
            .collect()
    } else {
        disabled
            .iter()
            .cloned()
            .chain(std::iter::once(stem.to_owned()))
            .collect()
    };
    Message::SetList("dictionaries", "disabled_glossaries", list)
}

fn import_link(
    ui: &mut Ui<Message>,
    page: &Page,
    target: (PageId, &'static str),
    title: &'static str,
    detail: &'static str,
) -> Result<NodeId, RenderError> {
    let theme = &page.theme;
    let help = tr(detail);
    let button = Button::new(tr("dictionaries.open_import_page")).build(
        ui,
        theme,
        ("resource-import-link", target.0, target.1),
        Message::PageAtRow(target.0, target.1),
    )?;
    SettingRow::new(tr(title))
        .detail(help)
        .info(help)
        .stacked()
        .control(button)
        .build(ui, theme)
}

pub fn dictionaries(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let library = &page.settings.library;
    let config = &page.settings.config.dictionaries;
    let mut out = Vec::new();

    let (sub_tab, sub_bar) = crate::view::content::page_subtabs(
        ui,
        page,
        crate::page_id::PageId::Dictionaries,
        "dicts-tab",
        &[
            tr("dictionaries.summary_tab_overview"),
            tr("dictionaries.summary_tab_personal"),
            tr("dictionaries.summary_tab_download"),
            tr("dictionaries.summary_tab_blocked"),
        ],
    )?;
    let show_all = sub_bar.is_none();
    let native = theme.look != Look::Plain;
    if show_all || sub_tab == 0 {
        out.push(section_title(
            ui,
            theme,
            if native {
                tr("dictionaries.section_core_system")
            } else {
                tr("dictionaries.section_bundled")
            },
        )?);
    }
    out.push(paragraph(
        ui,
        theme,
        tr("dictionaries.priority_hint"),
        Some(theme.colors.secondary),
    )?);
    let top_order = yiime_core::TopRankLayer::normalize_order(&config.top_rank_order);
    let preview_layers = yiime_core::RankingPolicy::preview_layers_with_order(
        page.settings.config.shortcode_priority_mode().to_core(),
        page.settings.config.super_comment.priority_top(),
        config.independent_main_dict,
        top_order,
    );
    let preview_text = format!(
        "{}{}",
        tr("dictionaries.effective_order_prefix"),
        preview_layers
            .into_iter()
            .map(|layer| tr(layer.locale_key()))
            .collect::<Vec<_>>()
            .join(" › ")
    );
    out.push(paragraph(
        ui,
        theme,
        &preview_text,
        Some(theme.colors.secondary),
    )?);
    let mut core_rows = Vec::new();
    if native {
        out.extend(notice(ui, page)?);
        let index = page.settings.dict_index.state();
        let all_dicts = shelf_entries(&index, Shelf::Dictionaries);
        let core_entries: Vec<&DictEntry> = all_dicts
            .into_iter()
            .filter(|e| {
                matches!(
                    e.id.as_str(),
                    "base-phrases" | "general" | "component-reverse"
                )
            })
            .collect();
        let text = status_text(
            &index,
            core_entries.is_empty(),
            tr("dictionaries.no_downloads"),
        );
        if !text.is_empty() {
            out.push(paragraph(ui, theme, &text, None)?);
        }
        let checking = index.status == Status::Loading || page.settings.update.zhiyi_running();
        let refresh = Button::new(tr("scheme_favorites.dual_check_update"))
            .disabled(checking)
            .build(ui, theme, "dict-index", Message::CheckDualUpdates)?;
        let actions = ui.scene().node(
            Style {
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                gap: page.gap(8.0),
                ..Style::default()
            },
            Visual::Group,
            &[refresh],
        )?;
        out.push(actions);
        out.extend(dual_source_diff_bar(ui, page)?);
        let independent_main = toggle_info(
            ui,
            page,
            tr("dictionaries.independent_main_dict"),
            Some(tr("dictionaries.independent_main_dict_info")),
            ("dictionaries", "independent_main_dict"),
            config.independent_main_dict,
            false,
        )?;
        core_rows.push(independent_main);
        if config.independent_main_dict {
            core_rows.push(paragraph(
                ui,
                theme,
                tr("dictionaries.independent_main_dict_active"),
                Some(theme.colors.secondary),
            )?);
        }
        for entry in core_entries {
            core_rows.push(dict_row(ui, page, entry)?);
        }
    } else {
        let independent_main = toggle_info(
            ui,
            page,
            tr("dictionaries.independent_main_dict"),
            Some(tr("dictionaries.independent_main_dict_info")),
            ("dictionaries", "independent_main_dict"),
            config.independent_main_dict,
            false,
        )?;
        core_rows.push(independent_main);
    }
    if library.base.is_some() || !library.domains.is_empty() {
        core_rows.push(domain_grid(ui, page)?);
    } else if !native {
        core_rows.push(paragraph(ui, theme, tr("dictionaries.no_bundled"), None)?);
    }
    if show_all || sub_tab == 0 {
        out.push(group(ui, theme, &core_rows)?);
        out.push(rank_order::render_card(ui, page, config)?);
    }
    let has_base_phrases = page.settings.has_base_phrases;
    let has_char_base = crate::system::paths::bundled("data/generated/dict-chars.yi").is_some()
        || crate::system::paths::bundled("data/generated/dict.yi").is_some();
    let char_status = if has_char_base {
        tr("dictionaries.status_installed_enabled")
    } else {
        tr("dictionaries.status_not_installed")
    };
    let phrase_status = if config.independent_main_dict {
        tr("dictionaries.status_phrase_skipped")
    } else if has_base_phrases {
        tr("dictionaries.status_installed_enabled")
    } else {
        tr("dictionaries.status_phrase_missing")
    };
    out.push(paragraph(
        ui,
        theme,
        &tr_args(
            "dictionaries.base_tier_summary",
            &[
                ("char_status", &char_status),
                ("phrase_status", &phrase_status),
            ],
        ),
        Some(theme.colors.secondary),
    )?);
    let reserved_conflicts: Vec<String> = library
        .dictionaries
        .iter()
        .chain(library.code_words.iter())
        .filter(|entry| {
            let stem = entry.stem.as_str();
            matches!(
                stem,
                "dict" | "dict-chars" | "base-phrases" | "general" | "idioms"
            ) || stem.starts_with("domain-")
        })
        .map(|entry| entry.stem.clone())
        .collect();
    if !reserved_conflicts.is_empty() {
        let names = reserved_conflicts.join(", ");
        out.push(paragraph(
            ui,
            theme,
            &tr_args("dictionaries.reserved_name_conflict", &[("names", &names)]),
            Some(theme.colors.accent),
        )?);
    }

    let mut rows = Vec::new();
    let imported = library
        .dictionaries
        .iter()
        .map(|entry| (Kind::Dictionary, entry))
        .chain(
            library
                .code_words
                .iter()
                .map(|entry| (Kind::CodeWords, entry)),
        );
    for (kind, entry) in imported {
        let toggle = toggle_disabled(kind, &config.disabled, &entry.stem);
        rows.push(entry_row(
            ui,
            page,
            kind,
            entry,
            Some((config.is_enabled(&entry.stem), toggle)),
            true,
            None,
        )?);
    }
    if show_all || sub_tab == 1 {
        out.push(section_title(
            ui,
            theme,
            tr("dictionaries.section_imported"),
        )?);
    }
    let shape_target = page.settings.code_target();
    let import_shape = page.settings.dict_import_shape && shape_target.is_some();
    let mut actions = Vec::new();
    if let Some(target) = &shape_target {
        let scope_labels = [
            tr("common.scope_global").to_owned(),
            tr_args("common.scope_scheme", &[("name", &target.label)]),
        ];
        let scope_refs: Vec<&str> = scope_labels.iter().map(String::as_str).collect();
        let scope_selector = Segmented::new(&scope_refs, usize::from(import_shape)).build(
            ui,
            theme,
            "dict-import-scope",
            |idx| Message::DictImportScope(idx == 1),
        )?;
        actions.push(
            SettingRow::new(tr("common.import_scope"))
                .control(scope_selector)
                .build(ui, theme)?,
        );
    }
    let (dict_kind, dict_detail) = if let (true, Some(target)) = (import_shape, &shape_target) {
        (
            Kind::CodeWords,
            tr_args(
                "dictionaries.shape_import_info",
                &[("scheme", &target.label)],
            ),
        )
    } else {
        (Kind::Dictionary, tr("dictionaries.import_info").to_owned())
    };
    let unified_import = import_row(ui, page, dict_kind, tr("dictionaries.import"), &dict_detail)?;
    actions.push(unified_import);
    let phrases = import_link(
        ui,
        page,
        (PageId::Phrases, "phrases.transfer"),
        "dictionaries.phrase_link",
        "dictionaries.phrase_link_info",
    )?;
    actions.push(phrases);
    if !library.dictionaries.is_empty() || !library.code_words.is_empty() {
        let clear_dicts = crate::view::parts::actions::clear_button(
            ui,
            page,
            crate::message::ClearTarget::ImportedDictionaries,
        )?;
        actions.push(crate::view::parts::actions::with_notice(
            ui,
            page,
            SettingRow::new(tr("dictionaries.clear_imported")).control(clear_dicts),
            "dictionaries",
        )?);
    }
    let rows = with_actions(rows, actions);
    if show_all || sub_tab == 1 {
        out.push(group(ui, theme, &rows)?);
        out.extend(dictionary_management(ui, page)?);
    }

    // 系统词库行为与英文候选设置（从原「候选」页统一归口至「词库中心」）
    if show_all || sub_tab == 0 {
        out.extend(system_dict_behavior(ui, page)?);
    }

    // 屏蔽词：导入的词库带进来一堆用不上的词时，把词挡掉（含它的整条都不出）
    if show_all || sub_tab == 3 {
        out.push(section_title(
            ui,
            theme,
            tr("dictionaries.section_blocked"),
        )?);
        out.push(blocked(ui, page)?);
    }

    if theme.look == Look::Plain {
        out.push(section_title(
            ui,
            theme,
            tr("dictionaries.section_download"),
        )?);
        out.extend(notice(ui, page)?);
        out.extend(downloads(ui, page)?);
        return Ok(out);
    } else if show_all || sub_tab == 2 {
        out.extend(both_shelves(ui, page)?);
    }

    let enabled_domains = library
        .domains
        .iter()
        .filter(|d| config.is_enabled(&d.stem))
        .count();
    let enabled_user_dicts = library
        .dictionaries
        .iter()
        .chain(library.code_words.iter())
        .filter(|d| config.is_enabled(&d.stem))
        .count();
    let total_user_dicts = library.dictionaries.len() + library.code_words.len();
    let blocked_count = config.blocked.len();
    let order_summary = yiime_core::RankingPolicy::preview_layers_with_order(
        page.settings.config.shortcode_priority_mode().to_core(),
        page.settings.config.super_comment.priority_top(),
        config.independent_main_dict,
        top_order,
    )
    .into_iter()
    .map(|layer| tr(layer.locale_key()))
    .collect::<Vec<_>>()
    .join(" › ");
    let health_label = page.settings.scheme_health.as_ref().map_or(
        tr("dictionaries.summary_not_detected").to_owned(),
        |report| {
            tr_args(
                "dictionaries.summary_tables_and_alerts",
                &[
                    ("tables", &report.dict_files.len()),
                    ("alerts", &report.warnings.len()),
                ],
            )
        },
    );
    let mut dict_summary = vec![
        status_row(
            ui,
            page,
            tr("dictionaries.summary_char_base"),
            char_status,
            has_char_base,
        )?,
        status_row(
            ui,
            page,
            tr("dictionaries.base"),
            phrase_status,
            has_base_phrases && !config.independent_main_dict,
        )?,
        status_row(
            ui,
            page,
            tr("dictionaries.summary_domain_dict"),
            &tr_args(
                "dictionaries.summary_domains_enabled",
                &[
                    ("enabled_domains", &enabled_domains),
                    ("total", &library.domains.len()),
                ],
            ),
            false,
        )?,
        status_row(
            ui,
            page,
            tr("dictionaries.summary_user_dict"),
            &tr_args(
                "dictionaries.summary_user_dicts_enabled",
                &[
                    ("enabled_user_dicts", &enabled_user_dicts),
                    ("total_user_dicts", &total_user_dicts),
                ],
            ),
            enabled_user_dicts > 0,
        )?,
        status_row(
            ui,
            page,
            tr("dictionaries.summary_blocked_entries"),
            &tr_args(
                "dictionaries.summary_blocked_count",
                &[("blocked_count", &blocked_count)],
            ),
            false,
        )?,
        status_row(
            ui,
            page,
            tr("dictionaries.summary_health_items"),
            &health_label,
            false,
        )?,
        badge_wrap(
            ui,
            page,
            &[
                (
                    if config.independent_main_dict {
                        tr("dictionaries.summary_independent_main_on")
                    } else {
                        tr("dictionaries.summary_independent_main_off")
                    },
                    config.independent_main_dict,
                ),
                (
                    if page.settings.config.general.auto_frequency {
                        tr("dictionaries.summary_auto_frequency_on")
                    } else {
                        tr("dictionaries.summary_auto_frequency_off")
                    },
                    page.settings.config.general.auto_frequency,
                ),
            ],
        )?,
        note_box(
            ui,
            page,
            &tr_args(
                "dictionaries.summary_effective_order",
                &[("order_summary", &order_summary)],
            ),
        )?,
    ];
    if !reserved_conflicts.is_empty() {
        dict_summary.push(note_box(
            ui,
            page,
            &tr_args(
                "dictionaries.summary_reserved_conflict",
                &[(
                    "names",
                    &reserved_conflicts.join(tr("common.list_separator")),
                )],
            ),
        )?);
    }
    let mut right = vec![side_card(
        ui,
        page,
        tr("dictionaries.summary_title"),
        Some(if config.independent_main_dict {
            tr("dictionaries.summary_independent_main")
        } else {
            tr("dictionaries.summary_standard_layers")
        }),
        &dict_summary,
    )?];
    if let Some(report) = &page.settings.scheme_health {
        let active_lex = report
            .active_lexicon
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or(tr("dictionaries.summary_default_scheme"));
        let mut health_body = vec![
            status_row(
                ui,
                page,
                tr("dictionaries.summary_current_scheme"),
                &report.scheme_name,
                true,
            )?,
            status_row(
                ui,
                page,
                tr("dictionaries.summary_scheme_id"),
                &report.scheme_id,
                false,
            )?,
            status_row(
                ui,
                page,
                tr("dictionaries.summary_runtime_profile"),
                &report.profile,
                false,
            )?,
            status_row(
                ui,
                page,
                tr("dictionaries.summary_main_dict_file"),
                active_lex,
                false,
            )?,
            status_row(
                ui,
                page,
                tr("dictionaries.summary_mounted_tables"),
                &tr_args(
                    "dictionaries.summary_mounted_count",
                    &[("count", &report.dict_files.len())],
                ),
                false,
            )?,
            status_row(
                ui,
                page,
                tr("dictionaries.summary_masked_general"),
                if report.general_masked {
                    tr("common.yes")
                } else {
                    tr("common.no")
                },
                report.general_masked,
            )?,
        ];
        if !report.key_override_notices.is_empty() {
            health_body.push(crate::view::cq::tip_box(
                ui,
                page,
                &tr_args(
                    "dictionaries.summary_key_override",
                    &[("notices", &report.key_override_notices.join("\n"))],
                ),
                false,
            )?);
        }
        if !report.warnings.is_empty() {
            health_body.push(crate::view::cq::tip_box(
                ui,
                page,
                &tr_args(
                    "dictionaries.summary_health_notices",
                    &[("notices", &report.warnings.join("\n"))],
                ),
                true,
            )?);
        }
        right.push(side_card(
            ui,
            page,
            tr("dictionaries.summary_health_title"),
            Some(if report.warnings.is_empty() {
                tr("dictionaries.summary_health_ok")
            } else {
                tr("dictionaries.summary_health_warn")
            }),
            &health_body,
        )?);
    }
    let dual = finish_dual(ui, page, out, right)?;
    if let Some(bar) = sub_bar {
        let tip = crate::view::cq::tip_footer(ui, page, tr("dictionaries.summary_layers_note"))?;
        let mut res = Vec::with_capacity(dual.len() + 2);
        res.push(bar);
        res.extend(dual);
        res.push(tip);
        Ok(res)
    } else {
        Ok(dual)
    }
}

/// 系统词库排序与英文候选词库设置（统一归口至词库中心；自定义方案词库保持在「输入」页）。
fn system_dict_behavior(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let general = &page.settings.config.general;
    let mut out = Vec::new();

    out.push(section_title(
        ui,
        theme,
        tr("dictionaries.section_system_behavior"),
    )?);
    let auto_freq = toggle_info(
        ui,
        page,
        tr("dictionaries.auto_frequency"),
        Some(tr("dictionaries.auto_frequency_info")),
        ("general", "auto_frequency"),
        general.auto_frequency,
        false,
    )?;
    out.push(nested(
        ui,
        page,
        vec![bamboo_slip::Branch::leaf(auto_freq)],
    )?);
    Ok(out)
}

/// 候选旁释义与音标设置（统一归口在「选配的释义表」区上方）。
fn glossary_settings_group(ui: &mut Ui<Message>, page: &Page) -> Result<NodeId, RenderError> {
    let theme = &page.theme;
    let general = &page.settings.config.general;
    let languages = learning_languages();
    let current = languages
        .iter()
        .find(|(code, _)| *code == general.learning_language)
        .map_or(general.learning_language.as_str(), |(_, label)| label);
    let names: Vec<&str> = languages.iter().map(|(_, name)| *name).collect();
    let language = select(
        ui,
        page,
        Popup::LearningLanguage,
        (current, &names),
        120.0,
        false,
    )?;
    let rows = vec![
        SettingRow::new(tr("candidates.translation"))
            .info(tr("candidates.translation_info"))
            .control(language)
            .build(ui, theme)?,
        toggle_info(
            ui,
            page,
            tr("candidates.translation_pos"),
            Some(tr("candidates.translation_pos_info")),
            ("general", "translation_pos"),
            general.translation_pos,
            general.learning_language_off(),
        )?,
        toggle_info(
            ui,
            page,
            tr("candidates.english_pronunciation"),
            Some(tr("candidates.english_pronunciation_info")),
            ("general", "show_english_pronunciation"),
            general.show_english_pronunciation,
            false,
        )?,
    ];
    group(ui, theme, &rows)
}

/// Moving an imported dictionary is independent of its disable switch or learned words.
fn dictionary_management(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let mut out = Vec::new();
    let count_text = |words: Option<usize>| {
        words.map_or_else(|| tr("library.count_unknown").to_owned(), |n| n.to_string())
    };
    if let Some(preview) = &page.settings.dictionary_removal {
        let path = preview.path.display();
        let backup = preview.backup_root.display();
        let count = count_text(preview.words());
        let detail = tr_args(
            "library.remove_preview",
            &[("path", &path), ("backup", &backup), ("count", &count)],
        );
        let confirm = Button::new(tr("library.remove_confirm")).build(
            ui,
            theme,
            "dictionary-remove-confirm",
            Message::ConfirmDictRemoval,
        )?;
        let cancel = Button::new(tr("library.remove_cancel")).build(
            ui,
            theme,
            "dictionary-remove-cancel",
            Message::CancelDictRemoval,
        )?;
        let heading = paragraph(ui, theme, &detail, None)?;
        let buttons = toolbar(ui, theme, &[confirm, cancel])?;
        out.push(group(ui, theme, &[heading, buttons])?);
    }
    if let Some(removed) = &page.settings.removed_dictionary {
        let path = removed.backup.display();
        let count = count_text(removed.words());
        let detail = tr_args(
            "library.remove_backup",
            &[("path", &path), ("count", &count)],
        );
        let restore = Button::new(tr("library.restore_dictionary")).build(
            ui,
            theme,
            "dictionary-restore",
            Message::RestoreRemovedDictionary,
        )?;
        out.push(
            SettingRow::new(tr("library.restore_dictionary"))
                .detail(&detail)
                .stacked()
                .control(restore)
                .build(ui, theme)?,
        );
    }
    if let Some(("dict-removal", notice)) = &page.settings.notice {
        out.push(paragraph(ui, theme, notice, None)?);
    }
    out.push(section_title(ui, theme, tr("library.learned_words"))?);
    let preview = Button::new(tr("library.inspect_learned")).build(
        ui,
        theme,
        "inspect-learned-words",
        Message::InspectLearnedWords,
    )?;
    let row = SettingRow::new(tr("library.inspect_learned"))
        .detail(tr("library.learned_words_info"))
        .stacked()
        .control(preview)
        .build(ui, theme)?;
    let mut rows = vec![row];
    if let Some(("learned-words", notice)) = &page.settings.notice {
        rows.push(paragraph(ui, theme, notice, None)?);
    }
    out.push(group(ui, theme, &rows)?);
    Ok(out)
}

mod rank_order;
mod shelves;
pub use shelves::downloads;
pub(crate) use shelves::downloads_for_shelf;
pub(crate) use shelves::dual_source_diff_bar;
use shelves::{blocked, both_shelves, dict_row, notice, shelf_entries, status_text};
