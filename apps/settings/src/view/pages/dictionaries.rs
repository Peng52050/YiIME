//! 「词库」页：随包领域词库（两列勾选），我的词库（导入的拼音与五笔词库、下载的词库：开关、移除、导入），从词库仓库下载的词库。基础词库一直启用，不列。
//! 下载的词库装进用户词库目录，和导入的一样列在「我的词库」里开关、移除；下载的释义表装进用户目录 `glossaries/`，输入法换上就用。
//! 可下载的清单在设置窗口打开时取（见 `yiime_download::dicts`）。

use std::time::SystemTime;

use bamboo_slip::taffy::{FlexDirection, FlexWrap, NodeId, Style};
use bamboo_slip::{
    Button, DownloadRow, FieldValue, Link, Look, RenderError, Segmented, SettingRow, Stepper,
    TextField, Ui, Visual, field_points, fields, group, paragraph, section_title, toolbar,
};

use yiime_core::{ENGLISH_CANDIDATES_MAX, Language, learning_languages};
use yiime_download::dicts::{DictEntry, IndexState};
use yiime_download::{Item, Status};
use yiime_platform::MAX_PAGE_SIZE;

use crate::i18n::{tr, tr_args};
use crate::jobs::dict_index::Shelf;
use crate::jobs::download::describe;
use crate::library::Kind;
use crate::message::{FieldId, Message, Popup};
use crate::page_id::PageId;
use crate::stats::language_name;
use crate::view::Page;
use crate::view::parts::branch::{branch, nested};
use crate::view::parts::controls::{select, toggle_info, toggle_with};
use crate::view::parts::download::{DownloadStatus, labels, megabytes};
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

    let native = theme.look != Look::Plain;
    out.push(section_title(
        ui,
        theme,
        if native {
            "核心系统词库"
        } else {
            tr("dictionaries.section_bundled")
        },
    )?);
    out.push(paragraph(
        ui,
        theme,
        tr("dictionaries.priority_hint"),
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
            Some(
                "开启后仅跳过通用扩展词库（general.yi）以降低内存占用；基础词组包、分类词库、个人词库与构字部件反查库仍可独立启停。",
            ),
            ("dictionaries", "independent_main_dict"),
            config.independent_main_dict,
            false,
        )?;
        core_rows.push(independent_main);
        if config.independent_main_dict {
            core_rows.push(paragraph(
                ui,
                theme,
                "已启用「独立主词库」：通用扩展词库（general.yi）已跳过；基础词组包、分类词库与构字部件反查库仍可独立启停。",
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
    out.push(group(ui, theme, &core_rows)?);
    let has_base_phrases = crate::system::paths::bundled("data/generated/dicts/base-phrases.yi")
        .is_some()
        || crate::system::paths::bundled("data/generated/dict.yi").is_some()
        || crate::jobs::download::downloads_dir()
            .is_some_and(|dl| dl.join("dicts/base-phrases.yi").is_file());
    let phonetic_active = page.settings.config.general.code().is_none();
    if phonetic_active && !has_base_phrases && !config.independent_main_dict {
        out.push(paragraph(
            ui,
            theme,
            "当前仅随包纯单字读音底座（dict-chars.yi）；如需约 30 万基础词组，请在上方「基础词组包」按需下载。",
            Some(theme.colors.secondary),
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
    out.push(section_title(
        ui,
        theme,
        tr("dictionaries.section_imported"),
    )?);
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
    out.push(group(ui, theme, &rows)?);
    out.extend(dictionary_management(ui, page)?);

    // 系统词库行为与英文候选设置（从原「候选」页统一归口至「词库中心」）
    out.extend(system_dict_behavior(ui, page)?);

    // 屏蔽词：导入的词库带进来一堆用不上的词时，把词挡掉（含它的整条都不出）
    out.push(section_title(
        ui,
        theme,
        tr("dictionaries.section_blocked"),
    )?);
    out.push(blocked(ui, page)?);

    if theme.look == Look::Plain {
        out.push(section_title(
            ui,
            theme,
            tr("dictionaries.section_download"),
        )?);
        out.extend(notice(ui, page)?);
        out.extend(downloads(ui, page)?);
    } else {
        out.extend(both_shelves(ui, page)?);
    }
    Ok(out)
}

/// 系统词库排序与英文候选词库设置（统一归口至词库中心；自定义方案词库保持在「输入」页）。
fn system_dict_behavior(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let general = &page.settings.config.general;
    let mut out = Vec::new();

    out.push(section_title(ui, theme, "系统词库行为与英文候选")?);
    let auto_freq = toggle_info(
        ui,
        page,
        "系统词库自动调频排序",
        Some(
            "关闭后按词库与方案固定顺序显示候选，不再按历史词频重排（仍保留手动造词、删词与置顶）",
        ),
        ("general", "auto_frequency"),
        general.auto_frequency,
        false,
    )?;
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
    out.push(nested(
        ui,
        page,
        vec![bamboo_slip::Branch::leaf(auto_freq), english_branch],
    )?);
    Ok(out)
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

/// 下载、删除出错时的一句。
fn notice(ui: &mut Ui<Message>, page: &Page) -> Result<Option<NodeId>, RenderError> {
    match &page.settings.notice {
        Some(("dicts_download", error)) => Ok(Some(paragraph(ui, &page.theme, error, None)?)),
        _ => Ok(None),
    }
}

/// 两种原生外观：「更多分类词库（默认折叠）」「选配的释义表（含本地导入与格式范例）」。
/// 核心词库（`base-phrases` / `general` / `component-reverse`）已上提合并至顶部「核心系统词库」。
fn both_shelves(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let index = page.settings.dict_index.state();
    let more_dicts: Vec<&DictEntry> = shelf_entries(&index, Shelf::Dictionaries)
        .into_iter()
        .filter(|entry| {
            !matches!(
                entry.id.as_str(),
                "base-phrases" | "general" | "component-reverse"
            )
        })
        .collect();
    let mut out = Vec::new();
    if !more_dicts.is_empty() {
        let expand_key = bamboo_slip::Key::ROOT.child("more-category-dicts");
        let expanded = page.settings.expanded.contains(&expand_key);
        let toggle_label = if expanded {
            format!("收起更多分类词库（{} 项）", more_dicts.len())
        } else {
            format!("展开更多分类词库（{} 项）", more_dicts.len())
        };
        let toggle_btn = Button::new(&toggle_label).build(
            ui,
            theme,
            "toggle-more-category-dicts",
            Message::Expand(expand_key),
        )?;
        out.push(section_title(
            ui,
            theme,
            tr("dictionaries.section_download_dicts"),
        )?);
        out.push(toolbar(ui, theme, &[toggle_btn])?);
        if expanded {
            out.extend(shelf_groups(ui, page, Shelf::Dictionaries, more_dicts)?);
        }
    }

    let glossaries = shelf_entries(&index, Shelf::Glossaries);
    let gloss_expand_key = bamboo_slip::Key::ROOT.child("optional-glossaries");
    let gloss_expanded = page.expand_all || page.settings.expanded.contains(&gloss_expand_key);
    let gloss_toggle_label = if gloss_expanded {
        if glossaries.is_empty() {
            "收起选配释义表".to_owned()
        } else {
            format!("收起选配释义表（{} 项）", glossaries.len())
        }
    } else if glossaries.is_empty() {
        "展开选配释义表（按需使用）".to_owned()
    } else {
        format!("展开选配释义表（{} 项，按需使用）", glossaries.len())
    };
    let gloss_toggle_btn = Button::new(&gloss_toggle_label).build(
        ui,
        theme,
        "toggle-optional-glossaries",
        Message::Expand(gloss_expand_key),
    )?;
    out.push(section_title(
        ui,
        theme,
        tr("dictionaries.section_download_glossaries"),
    )?);
    out.push(toolbar(ui, theme, &[gloss_toggle_btn])?);
    if gloss_expanded {
        out.push(glossary_settings_group(ui, page)?);
        if glossaries.is_empty() {
            if index.status == Status::Fetched {
                let empty = paragraph(ui, theme, tr("dictionaries.no_glossaries"), None)?;
                out.push(toolbar(ui, theme, &[empty])?);
            }
        } else {
            out.extend(shelf_groups(ui, page, Shelf::Glossaries, glossaries)?);
        }
        // 导入本地释义表：直接弹出文件选择器并自动转换/落盘，附标准 UTF-8 Tab 分隔格式范例
        let import_gloss_btn = Button::new("选择文件导入").build(
            ui,
            theme,
            "import-local-glossary",
            Message::ImportGlossary,
        )?;
        let local_gloss_row = SettingRow::new("导入本地释义表")
            .detail(
                "支持导入 UTF-8 制表符分隔的 `.tsv` / `.txt`（自动编译为 `.yi`），或 `.yi` / `.yiz` / `.qj` / `.qjz` 释义表（自动解包归一为 `YIMA` 魔数）。\n\
                 标准 UTF-8 Tab 分隔格式范例（每行：中文词<Tab>译文，可带词性前缀）：\n\
                 开发\tv. develop\n\
                 输入法\tn. input method",
            )
            .stacked()
            .control(import_gloss_btn)
            .build(ui, theme)?;
        out.push(group(ui, theme, &[local_gloss_row])?);
    }
    Ok(out)
}

/// 清单里属于这一类的。
fn shelf_entries(index: &IndexState, shelf: Shelf) -> Vec<&DictEntry> {
    index
        .items
        .iter()
        .filter(|entry| shelf.holds(entry))
        .collect()
}

/// 列表是什么时候取的、这次取得怎么样；取到了但一本也没有时写 `empty`。
fn status_text(index: &IndexState, none: bool, empty: &str) -> String {
    let time = index.fetched_at.map(fetched_time);
    match (&index.status, &time) {
        (Status::Loading, Some(_)) => tr("dictionaries.list_refreshing").to_owned(),
        (Status::Loading | Status::Idle, None) => tr("dictionaries.list_loading").to_owned(),
        (Status::Failed(error), Some(time)) => tr_args(
            "dictionaries.list_stale",
            &[("error", &describe(error)), ("time", time)],
        ),
        (Status::Failed(error), None) => {
            tr_args("dictionaries.index_failed", &[("error", &describe(error))])
        }
        (Status::Fetched, _) if none => empty.to_owned(),
        (Status::Fetched | Status::Idle, Some(time)) => {
            tr_args("dictionaries.list_source", &[("time", time)])
        }
        (Status::Fetched, None) => empty.to_owned(),
    }
}

/// 一类的卡片：词库按语言分组（不止一种语言时每组上面写语言名），释义表一张一门语言、名字里就有，不分组。
fn shelf_groups(
    ui: &mut Ui<Message>,
    page: &Page,
    shelf: Shelf,
    shown: Vec<&DictEntry>,
) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let shelves = match shelf {
        Shelf::Dictionaries => by_language(&shown),
        Shelf::Glossaries if shown.is_empty() => Vec::new(),
        Shelf::Glossaries => vec![(String::new(), shown)],
    };
    let titled = shelves.len() > 1;
    let mut out = Vec::new();
    for (language, entries) in shelves {
        if titled {
            let title = paragraph(ui, theme, &language_label(&language), None)?;
            out.push(toolbar(ui, theme, &[title])?);
        }
        let mut rows = Vec::new();
        for entry in entries {
            rows.push(dict_row(ui, page, entry)?);
        }
        out.push(group(ui, theme, &rows)?);
    }
    Ok(out)
}

/// 竹青：分组标题下先一行「词库 ｜ 释义表」与「刷新」，再一行小字写列表是什么时候取的、这次取得怎么样；
/// 再是选着那一类的卡片，一本一行。
fn downloads(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    downloads_for_shelf(ui, page, page.settings.dict_shelf)
}

pub(crate) fn downloads_for_shelf(
    ui: &mut Ui<Message>,
    page: &Page,
    shelf: Shelf,
) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let settings = page.settings;
    let index = settings.dict_index.state();
    let shown = shelf_entries(&index, shelf);
    let empty = match shelf {
        Shelf::Dictionaries => tr("dictionaries.no_downloads"),
        Shelf::Glossaries => tr("dictionaries.no_glossaries"),
    };
    let text = status_text(&index, shown.is_empty(), empty);
    let labels = [
        tr("dictionaries.shelf_dicts"),
        tr("dictionaries.shelf_glossaries"),
    ];
    let selected = Shelf::ALL
        .iter()
        .position(|item| *item == shelf)
        .unwrap_or(0);
    let tabs = Segmented::new(&labels, selected).build(ui, theme, "dict-shelf", |index| {
        Message::DictShelf(Shelf::ALL[index])
    })?;
    let checking = index.status == Status::Loading || page.settings.update.zhiyi_running();
    let refresh = Button::new(tr("scheme_favorites.dual_check_update"))
        .disabled(checking)
        .build(ui, theme, "dict-index", Message::CheckDualUpdates)?;
    let mut out = vec![toolbar(ui, theme, &[tabs, refresh])?];
    let note = paragraph(ui, theme, &text, None)?;
    out.push(toolbar(ui, theme, &[note])?);
    out.extend(dual_source_diff_bar(ui, page)?);
    if shelf == Shelf::Glossaries {
        out.push(glossary_settings_group(ui, page)?);
    }
    let region_key = ui.key(match shelf {
        Shelf::Dictionaries => "shelf-dicts",
        Shelf::Glossaries => "shelf-glossaries",
    });
    let groups = ui.region(region_key, |ui| shelf_groups(ui, page, shelf, shown))?;
    out.extend(groups);
    if shelf == Shelf::Glossaries {
        let import_gloss_btn = Button::new("选择文件导入").build(
            ui,
            theme,
            "import-local-glossary-plain",
            Message::ImportGlossary,
        )?;
        let local_gloss_row = SettingRow::new("导入本地释义表")
            .detail(
                "支持 `.tsv` / `.txt`（UTF-8 Tab 分隔：中文词<Tab>译文）及 `.yi` / `.yiz` / `.qj` / `.qjz`。",
            )
            .stacked()
            .control(import_gloss_btn)
            .build(ui, theme)?;
        out.push(group(ui, theme, &[local_gloss_row])?);
    }
    Ok(out)
}

/// 渲染版本差异提示栏（纯页内状态展示，不提供外部网页跳转）。
pub(crate) fn dual_source_diff_bar(
    ui: &mut Ui<Message>,
    page: &Page,
) -> Result<Vec<NodeId>, RenderError> {
    let Some(latest) = &page.settings.update.zhiyi.latest else {
        return Ok(Vec::new());
    };
    let theme = &page.theme;
    let ahead = page.settings.update.zhiyi_available().is_some();
    let msg = if ahead {
        tr_args(
            "scheme_favorites.dual_diff_ahead",
            &[
                ("zhiyi", &latest.version),
                ("base", &yiime_update::ZHIYI_BASELINE_VERSION),
            ],
        )
    } else {
        tr_args(
            "scheme_favorites.dual_diff_synced",
            &[("zhiyi", &latest.version)],
        )
    };
    let note = paragraph(ui, theme, &msg, None)?;
    Ok(vec![toolbar(ui, theme, &[note])?])
}

/// 按语言分组，组的先后照清单里第一次出现的顺序；只有一种语言时调用方不写组名。
fn by_language<'a>(entries: &[&'a DictEntry]) -> Vec<(String, Vec<&'a DictEntry>)> {
    let mut groups: Vec<(String, Vec<&'a DictEntry>)> = Vec::new();
    for entry in entries {
        let language = entry.language.clone().unwrap_or_default();
        match groups.iter_mut().find(|(code, _)| *code == language) {
            Some((_, list)) => list.push(entry),
            None => groups.push((language, vec![entry])),
        }
    }
    groups
}

/// 组名：认得的语言写名字，不认得的照写代码。
fn language_label(code: &str) -> String {
    code.parse::<Language>().map_or_else(
        |_| code.to_owned(),
        |language| language_name(language).to_owned(),
    )
}

/// 清单取到的时间，按本机时区写到分钟。
fn fetched_time(at: SystemTime) -> String {
    jiff::Timestamp::try_from(at)
        .map(|stamp| {
            stamp
                .to_zoned_datetime(jiff::tz::TimeZone::system())
                .strftime("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_default()
}

/// 一本可下载的词库或释义表：一行下载项（见 [`DownloadRow`]），说明下面写作者（有主页的能点）、大小、许可。
fn dict_row(ui: &mut Ui<Message>, page: &Page, entry: &DictEntry) -> Result<NodeId, RenderError> {
    let theme = &page.theme;
    let settings = page.settings;
    let id = entry.id.as_str();
    let library = &settings.library;
    let stem = entry.stem();
    let outdated = if entry.kind == yiime_download::dicts::DictKind::Reverse {
        let rev_stem = entry.id.strip_suffix("-reverse").unwrap_or(&entry.id);
        let dl_file = crate::jobs::download::downloads_dir().and_then(|dl| {
            [format!("{rev_stem}.yirev"), format!("{rev_stem}.ymrev")]
                .into_iter()
                .map(|name| dl.join("reverse").join(name))
                .find(|p| p.is_file())
        });
        if let Some(path) = dl_file {
            let sidecar = path.with_extension(format!(
                "{}.version",
                path.extension()
                    .and_then(|ext| ext.to_str())
                    .unwrap_or("yirev")
            ));
            let installed_ver = std::fs::read_to_string(sidecar).ok();
            Some(installed_ver.as_deref().map(str::trim) != Some(entry.version.as_str()))
        } else if crate::system::paths::bundled(&format!("data/reverse/{rev_stem}.yirev")).is_some()
            || crate::system::paths::bundled(&format!("data/reverse/{rev_stem}.ymrev")).is_some()
        {
            Some(false)
        } else {
            None
        }
    } else if entry.glossary_language().is_some() {
        library
            .glossaries
            .iter()
            .find(|installed| installed.stem == stem)
            .map(|installed| installed.version != entry.version)
    } else {
        library
            .dictionaries
            .iter()
            .find(|installed| installed.stem == stem)
            .map(|installed| installed.version != entry.version)
            .or_else(|| {
                (entry.id == "base-phrases"
                    && (crate::system::paths::bundled("data/generated/dicts/base-phrases.yi")
                        .is_some()
                        || crate::system::paths::bundled("data/generated/dict.yi").is_some()))
                .then_some(false)
            })
            .or_else(|| {
                (entry.id == "general"
                    && (crate::system::paths::bundled("data/generated/dicts/general.yi").is_some()
                        || crate::system::paths::bundled("data/generated/general.yi").is_some()
                        || crate::system::paths::bundled("data/dicts/general.yi").is_some()))
                .then_some(false)
            })
    };
    let status = DownloadStatus::of(page, &Item::Dict(entry.id.clone()));
    let native = theme.look != Look::Plain;
    let current = entry.glossary_language().is_some_and(|language| {
        native && language.code() == settings.config.general.learning_language
    });
    let extra_switch = if entry.id == "base-phrases" {
        let on = settings.config.dictionaries.base;
        Some(crate::view::parts::controls::switch(page, on).build(
            ui,
            theme,
            ("dict-enable", id),
            Message::set("dictionaries", "base", !on),
        )?)
    } else if entry.kind == yiime_download::dicts::DictKind::Reverse
        && entry.id == "component-reverse"
    {
        let on = settings.config.dictionaries.component_reverse;
        Some(crate::view::parts::controls::switch(page, on).build(
            ui,
            theme,
            ("dict-enable", id),
            Message::set("dictionaries", "component_reverse", !on),
        )?)
    } else if entry.glossary_language().is_some() {
        let on = settings.config.dictionaries.is_glossary_enabled(&stem);
        Some(crate::view::parts::controls::switch(page, on).build(
            ui,
            theme,
            ("glossary-enable", id),
            toggle_glossary_disabled(&settings.config.dictionaries.disabled_glossaries, &stem),
        )?)
    } else {
        let on = settings.config.dictionaries.is_enabled(&stem);
        Some(crate::view::parts::controls::switch(page, on).build(
            ui,
            theme,
            ("dict-enable", id),
            toggle_disabled(
                Kind::Dictionary,
                &settings.config.dictionaries.disabled,
                &stem,
            ),
        )?)
    };
    DownloadRow::new(&entry.name, status.state(outdated), labels())
        .detail(entry.description.trim_end_matches(['。', '.']))
        .badge((!entry.official).then(|| tr("dictionaries.third_party")))
        .highlight(current.then(|| tr("dictionaries.current_language")))
        .mark_installed(native)
        .caption(|ui| caption(ui, page, entry))
        .blocked(entry.needs_newer_app())
        .armed(settings.dict_remove_armed.as_deref() == Some(id))
        .extra(extra_switch)
        .build(
            ui,
            theme,
            ("dict", id),
            (
                Message::DownloadDict(entry.id.clone()),
                Message::CancelDownload(Item::Dict(entry.id.clone())),
                Message::RemoveDownload(entry.id.clone()),
            ),
        )
}

/// 作者（有主页的能点）、大小、许可。
fn caption(ui: &mut Ui<Message>, page: &Page, entry: &DictEntry) -> Result<NodeId, RenderError> {
    let theme = &page.theme;
    let size = megabytes(entry.bytes);
    let license = license_label(&entry.license);
    let mut items = Vec::new();
    if !entry.author.name.is_empty() {
        let author = match entry.author.link() {
            Some(url) => FieldValue::Node(
                Link::new(&entry.author.name)
                    .points(field_points(theme))
                    .build(
                        ui,
                        theme,
                        ("dict-author", entry.id.as_str()),
                        Message::OpenLink(url.to_owned()),
                    )?,
            ),
            None => FieldValue::Text(&entry.author.name),
        };
        items.push((tr("dictionaries.author"), author));
    }
    items.push((tr("dictionaries.size"), FieldValue::Text(&size)));
    items.push((tr("dictionaries.license"), FieldValue::Text(&license)));
    fields(ui, theme, &items)
}

/// 「屏蔽词」区：最上面一个输入框回车加进去，下面是已挡掉的词（新加的在前，右侧「移除」）。
///
/// 判定：候选文本里含有其中任何一个就整条不出 —— 挡 `优惠券` 也就挡掉了 `优惠券领取`。
/// 自定义短语不受影响（那是用户自己写下的原文）。
fn blocked(ui: &mut Ui<Message>, page: &Page) -> Result<NodeId, RenderError> {
    let theme = &page.theme;
    let mut rows = Vec::new();
    // 输入框放在列表前面：词多了也不用翻到底才能加。用短语那套编辑字段（不存配置，提交时读文本清空）
    if let Some(edit) = page.settings.fields.get(&FieldId::BlockedWord) {
        let input = TextField::new(edit)
            .placeholder(tr("dictionaries.blocked_placeholder"))
            .build(
                ui,
                theme,
                ("field", FieldId::BlockedWord),
                |edit| Message::Edit(FieldId::BlockedWord, edit),
                Some(Message::Commit(FieldId::BlockedWord)),
                Some(Message::Cancel(FieldId::BlockedWord)),
            )?;
        rows.push(
            SettingRow::new(tr("dictionaries.blocked_new"))
                .info(tr("dictionaries.blocked_info"))
                .control(input)
                .build(ui, theme)?,
        );
    }
    for word in page.settings.config.dictionaries.blocked.iter().rev() {
        let remove = Button::new(tr("dictionaries.blocked_remove")).build(
            ui,
            theme,
            ("unblock", word.as_str()),
            Message::BlockWord(word.clone(), false),
        )?;
        rows.push(
            SettingRow::new(word.as_str())
                .control(remove)
                .build(ui, theme)?,
        );
    }
    group(ui, theme, &rows)
}
