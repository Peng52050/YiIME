//! 词库/释义表书架、状态与下载行渲染（自 `dictionaries.rs` 拆分，`WBG.2`）。

use super::*;

/// 下载、删除出错时的一句。
pub(super) fn notice(ui: &mut Ui<Message>, page: &Page) -> Result<Option<NodeId>, RenderError> {
    match &page.settings.notice {
        Some(("dicts_download", error)) => Ok(Some(paragraph(ui, &page.theme, error, None)?)),
        _ => Ok(None),
    }
}

/// 两种原生外观：「更多分类词库（默认折叠）」「选配的释义表（含本地导入与格式范例）」。
/// 核心词库（`base-phrases` / `general` / `component-reverse`）已上提合并至顶部「核心系统词库」。
pub(super) fn both_shelves(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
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
        let count = more_dicts.len();
        let toggle_label = if expanded {
            tr_args("dictionaries.collapse_more_dicts", &[("count", &count)])
        } else {
            tr_args("dictionaries.expand_more_dicts", &[("count", &count)])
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
    let gloss_count = glossaries.len();
    let gloss_toggle_label = if gloss_expanded {
        if glossaries.is_empty() {
            tr("dictionaries.collapse_glossaries_empty").to_owned()
        } else {
            tr_args(
                "dictionaries.collapse_glossaries",
                &[("count", &gloss_count)],
            )
        }
    } else if glossaries.is_empty() {
        tr("dictionaries.expand_glossaries_empty").to_owned()
    } else {
        tr_args("dictionaries.expand_glossaries", &[("count", &gloss_count)])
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
        let import_gloss_btn = Button::new(tr("dictionaries.import_local_glossary_btn")).build(
            ui,
            theme,
            "import-local-glossary",
            Message::ImportGlossary,
        )?;
        let local_gloss_row = SettingRow::new(tr("dictionaries.import_local_glossary_title"))
            .detail(tr("dictionaries.import_local_glossary_detail"))
            .stacked()
            .control(import_gloss_btn)
            .build(ui, theme)?;
        out.push(group(ui, theme, &[local_gloss_row])?);
    }
    Ok(out)
}

/// 清单里属于这一类的。
pub(super) fn shelf_entries(index: &IndexState, shelf: Shelf) -> Vec<&DictEntry> {
    index
        .items
        .iter()
        .filter(|entry| shelf.holds(entry))
        .collect()
}

/// 列表是什么时候取的、这次取得怎么样；取到了但一本也没有时写 `empty`。
pub(super) fn status_text(index: &IndexState, none: bool, empty: &str) -> String {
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
pub(super) fn downloads(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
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
        let import_gloss_btn = Button::new(tr("dictionaries.import_local_glossary_btn")).build(
            ui,
            theme,
            "import-local-glossary-plain",
            Message::ImportGlossary,
        )?;
        let local_gloss_row = SettingRow::new(tr("dictionaries.import_local_glossary_title"))
            .detail(tr("dictionaries.import_local_glossary_detail_short"))
            .stacked()
            .control(import_gloss_btn)
            .build(ui, theme)?;
        out.push(group(ui, theme, &[local_gloss_row])?);
    }
    Ok(out)
}

/// WBC.9：已由模型卡片基于真实 `weights_sha256` 哈希直亮「更新」按钮，不再渲染硬编码 `ZHIYI_BASELINE_VERSION` 文本差异栏。
pub(crate) fn dual_source_diff_bar(
    _ui: &mut Ui<Message>,
    _page: &Page,
) -> Result<Vec<NodeId>, RenderError> {
    Ok(Vec::new())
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
pub(super) fn dict_row(
    ui: &mut Ui<Message>,
    page: &Page,
    entry: &DictEntry,
) -> Result<NodeId, RenderError> {
    let theme = &page.theme;
    let settings = page.settings;
    let id = entry.id.as_str();
    let library = &settings.library;
    let stem = entry.stem();
    let outdated = if entry.kind == yiime_download::dicts::DictKind::Reverse {
        let rev_stem = entry.id.strip_suffix("-reverse").unwrap_or(&entry.id);
        match settings.reverse_versions.get(rev_stem) {
            Some(Some(installed_ver)) => Some(installed_ver.trim() != entry.version.as_str()),
            Some(None) => Some(false),
            None => None,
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
pub(super) fn blocked(ui: &mut Ui<Message>, page: &Page) -> Result<NodeId, RenderError> {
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
