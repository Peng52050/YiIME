//! 「输入 → 音码类」主方案、双拼、整句与方案简码区。

use crate::i18n::tr;
use crate::i18n::tr_args;
use crate::message::Message;
use crate::message::Popup;
use crate::message::ShortcodeImportChoice;
use crate::support::Feature;
use crate::view::Page;
use crate::view::parts::actions::with_notice;
use crate::view::parts::branch::branch;
use crate::view::parts::branch::nested;
use crate::view::parts::controls::choice;
use crate::view::parts::controls::select;
use crate::view::parts::controls::switch;
use crate::view::parts::controls::toggle_info;
use crate::view::parts::menus::scheme_options;
use bamboo_slip::Branch;
use bamboo_slip::Button;
use bamboo_slip::Checkbox;
use bamboo_slip::RenderError;
use bamboo_slip::Segmented;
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
) -> Result<(Vec<NodeId>, String), RenderError> {
    let theme = &page.theme;
    let config = &page.settings.config;
    let general = &config.general;
    let mut out = Vec::new();

    let scheme = general.scheme();
    let options = scheme_options(page);
    let current = match general.custom_shuangpin() {
        // 配置里写的方案找不到（目录删了）时照写 id，引擎这时按全拼
        Some(id) => options.iter().find(|(_, key)| *key == id).map_or_else(
            || tr_args("input.missing", &[("id", &id)]),
            |(label, _)| label.clone(),
        ),
        None => options
            .iter()
            .find(|(_, key)| *key == scheme.key())
            .map_or_else(|| scheme.label().to_owned(), |(label, _)| label.clone()),
    };
    let names: Vec<&str> = options.iter().map(|(label, _)| label.as_str()).collect();
    let control = select(ui, page, Popup::Scheme, (&current, &names), 220.0, false)?;
    let pinyin = SettingRow::new(tr("input.pinyin"))
        .info(if Feature::Schemes.here() {
            tr("input.pinyin_info")
        } else {
            tr("input.pinyin_info_keys")
        })
        .control(control)
        .build(ui, theme)?;
    let show_builtin = general.show_builtin_schemes;
    let show_custom = general.show_custom_schemes;
    let custom_code_count = page
        .settings
        .library
        .code_schemes
        .iter()
        .filter(|e| !e.bundled)
        .count();
    let custom_count = custom_code_count
        + page.settings.library.shuangpin_schemes.len()
        + page.settings.library.aux_schemes.len();
    let builtin_cb = Checkbox::new(show_builtin, tr("input.scheme_builtin"))
        .disabled(show_builtin && !show_custom)
        .build(
            ui,
            theme,
            "scheme-filter-builtin",
            Message::set("general", "show_builtin_schemes", !show_builtin),
        )?;
    let custom_label = if custom_count > 0 {
        tr_args("input.scheme_custom_count", &[("count", &custom_count)])
    } else {
        tr("input.scheme_custom").to_owned()
    };
    let custom_cb = Checkbox::new(show_custom, &custom_label)
        .disabled(show_custom && !show_builtin)
        .build(
            ui,
            theme,
            "scheme-filter-custom",
            Message::set("general", "show_custom_schemes", !show_custom),
        )?;
    let open_dir_btn = Button::new(tr("dictionaries.scheme_open")).build(
        ui,
        theme,
        "open-schemes-dir",
        Message::OpenSchemesDir,
    )?;
    let apply_btn = Button::new(tr("input.scheme_reload")).build(
        ui,
        theme,
        "apply-reload-schemes",
        Message::ApplyAndReloadSchemes,
    )?;
    let filter_controls = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: bamboo_slip::taffy::AlignItems::CENTER,
            gap: page.gap(10.0),
            ..Style::default()
        },
        Visual::Group,
        &[builtin_cb, custom_cb, open_dir_btn, apply_btn],
    )?;
    let filter_row = with_notice(
        ui,
        page,
        SettingRow::new(tr("input.scheme_manage"))
            .detail(tr("input.scheme_manage_info"))
            .stacked()
            .control(filter_controls),
        "schemes_reload",
    )?;

    let schemes_dir_label = if general.schemes_dir.trim().is_empty() {
        tr("input.schemes_dir_default").to_owned()
    } else {
        general.schemes_dir.trim().to_owned()
    };
    let pick_schemes_btn = Button::new(tr("input.schemes_dir_pick")).build(
        ui,
        theme,
        "pick-schemes-dir",
        Message::PickSchemesDir,
    )?;
    let reset_schemes_btn = Button::new(tr("input.schemes_dir_reset"))
        .disabled(general.schemes_dir.trim().is_empty())
        .build(ui, theme, "clear-schemes-dir", Message::ClearSchemesDir)?;
    let schemes_dir_controls = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            gap: page.gap(8.0),
            ..Style::default()
        },
        Visual::Group,
        &[pick_schemes_btn, reset_schemes_btn],
    )?;
    let schemes_dir_info = tr_args("input.schemes_dir_info", &[("dir", &schemes_dir_label)]);
    let schemes_dir_row = with_notice(
        ui,
        page,
        SettingRow::new(tr("input.schemes_dir"))
            .info(&schemes_dir_info)
            .stacked()
            .control(schemes_dir_controls),
        "schemes_dir",
    )?;

    let mut rows = vec![Branch::leaf(filter_row), Branch::leaf(schemes_dir_row)];
    // WAX.9 / WAY.8：直接读取 `Settings` 缓存的方案装载健康账单，避免 `view()` 每帧读盘。
    if let Some(report) = &page.settings.scheme_health {
        let mask_label = if report.general_masked {
            "已屏蔽通用大词库"
        } else {
            "保留通用大词库"
        };
        let lexicon_label = report.active_lexicon.as_deref().unwrap_or("无代际编译词库");
        let mut detail = format!(
            "方案：{}（{}） · {} · 词库 {} 份 · {}",
            report.scheme_name,
            report.profile,
            mask_label,
            report.dict_files.len(),
            lexicon_label
        );
        if !report.key_override_notices.is_empty() {
            detail.push_str(&format!(
                "\n键位避让：{}",
                report.key_override_notices.join("；")
            ));
        }
        if !report.warnings.is_empty() {
            detail.push_str(&format!("\n告警：{}", report.warnings.join("；")));
        }
        rows.push(Branch::leaf(
            SettingRow::new("方案加载健康诊断")
                .info(&detail)
                .build(ui, theme)?,
        ));
    }
    if crate::support::Platform::CURRENT == crate::support::Platform::Windows {
        let migrate = Button::new(tr("language.migrate_legacy_files")).build(
            ui,
            theme,
            "migrate-legacy-schemes",
            Message::MigrateLegacySchemes,
        )?;
        rows.push(Branch::leaf(with_notice(
            ui,
            page,
            SettingRow::new(tr("language.migrate_legacy_files")).control(migrate),
            "migrate-schemes",
        )?));
    }
    rows.push(if scheme.is_shuangpin() {
        branch(ui, page, "shuangpin", pinyin, |ui| {
            super::phonetic_spelling::shuangpin(ui, page)
        })?
    } else {
        Branch::leaf(pinyin)
    });
    // WAL.3：整句输入独立设置项（音码与形码双栖总控）
    let sentence_on = general.sentence_input;
    let model_enabled = config.model.enabled;
    let sentence_subtitle = "连续输入长串拼音或形码时自动跨词组句；关闭后仅匹配单个词组与字词，适合逐词输入或形码即时顶功。建议配合「智能模型」中的微擎/章句或知意/含章本地模型使用，长句首选准确率最佳。";
    let sentence_row = SettingRow::new("整句输入（自动跨词组句）")
        .info(sentence_subtitle)
        .control(switch(page, sentence_on).build(
            ui,
            theme,
            "sentence-input-toggle",
            Message::set("general", "sentence_input", !sentence_on),
        )?)
        .build(ui, theme)?;
    rows.push(if sentence_on && !model_enabled {
        branch(ui, page, "sentence-input-hint", sentence_row, |ui| {
            let hint_btn = Button::new("去配置模型").build(
                ui,
                theme,
                "sentence-go-models",
                Message::Page(crate::page_id::PageId::Model),
            )?;
            Ok(vec![
                SettingRow::new("提示：当前仅按基础词频组句")
                    .info("前往「智能与扩展 → 智能模型」启用离线章句模型或知意/含章神经模型，可显著提升长句准确率。")
                    .control(hint_btn)
                    .build(ui, theme)?,
            ])
        })?
    } else {
        Branch::leaf(sentence_row)
    });
    // WAO.1：自定义方案按「形码类 / 音码类」双分类分离展示
    if Feature::Schemes.here() && custom_count > 0 {
        let active_code = general.code();
        let active_sp = general.custom_shuangpin();
        let custom_codes: Vec<_> = page
            .settings
            .library
            .code_schemes
            .iter()
            .filter(|e| !e.bundled)
            .collect();
        if !custom_codes.is_empty() {
            let code_head = SettingRow::new(&format!(
                "自定义形码方案（{} 套 · 定长 / 顶功 / 无格式顶功）",
                custom_codes.len()
            ))
            .build(ui, theme)?;
            rows.push(branch(
                ui,
                page,
                "custom-discovered-code",
                code_head,
                |ui| {
                    let mut custom_rows = Vec::new();
                    for e in &custom_codes {
                        let is_active = active_code.as_deref() == Some(e.id.as_str());
                        let detail = format!("{} · {}", tr("input.custom_kind_code"), e.id);
                        let btn = Button::new(tr(if is_active {
                            "input.custom_active"
                        } else {
                            "input.custom_use"
                        }))
                        .disabled(is_active)
                        .build(
                            ui,
                            theme,
                            ("activate-custom-code", e.id.clone()),
                            Message::ActivateCustomScheme {
                                id: e.id.clone(),
                                is_code: true,
                            },
                        )?;
                        custom_rows.push(
                            SettingRow::new(&e.label)
                                .detail(&detail)
                                .control(btn)
                                .build(ui, theme)?,
                        );
                    }
                    Ok(custom_rows)
                },
            )?);
        }
        let mut seen_phonetic = std::collections::HashSet::new();
        let sp_count = page.settings.library.shuangpin_schemes.len();
        let rime_count = page
            .settings
            .library
            .aux_schemes
            .iter()
            .filter(|e| seen_phonetic.insert(e.stem.clone()))
            .count();
        let phonetic_count = sp_count + rime_count;
        if phonetic_count > 0 {
            let ph_head = SettingRow::new(&format!(
                "自定义音码方案（{} 套 · 拼音 / 双拼 / 音形辅码）",
                phonetic_count
            ))
            .build(ui, theme)?;
            rows.push(branch(
                ui,
                page,
                "custom-discovered-phonetic",
                ph_head,
                |ui| {
                    let mut custom_rows = Vec::new();
                    let mut seen = std::collections::HashSet::new();
                    for e in &page.settings.library.shuangpin_schemes {
                        seen.insert(e.id.clone());
                        let is_active = active_sp.as_deref() == Some(e.id.as_str());
                        let detail = format!("{} · {}", tr("input.custom_kind_shuangpin"), e.id);
                        let btn = Button::new(tr(if is_active {
                            "input.custom_active"
                        } else {
                            "input.custom_use"
                        }))
                        .disabled(is_active)
                        .build(
                            ui,
                            theme,
                            ("activate-custom-sp", e.id.clone()),
                            Message::ActivateCustomScheme {
                                id: e.id.clone(),
                                is_code: false,
                            },
                        )?;
                        custom_rows.push(
                            SettingRow::new(&e.label)
                                .detail(&detail)
                                .control(btn)
                                .build(ui, theme)?,
                        );
                    }
                    for e in &page.settings.library.aux_schemes {
                        if !seen.insert(e.stem.clone()) {
                            continue;
                        }
                        let is_active = active_sp.as_deref() == Some(e.stem.as_str());
                        let detail = format!("{} · {}", tr("input.custom_kind_rime"), e.stem);
                        let btn = Button::new(tr(if is_active {
                            "input.custom_active"
                        } else {
                            "input.custom_use"
                        }))
                        .disabled(is_active)
                        .build(
                            ui,
                            theme,
                            ("activate-custom-rime", e.stem.clone()),
                            Message::ActivateCustomScheme {
                                id: e.stem.clone(),
                                is_code: false,
                            },
                        )?;
                        custom_rows.push(
                            SettingRow::new(&e.name)
                                .detail(&detail)
                                .control(btn)
                                .build(ui, theme)?,
                        );
                    }
                    Ok(custom_rows)
                },
            )?);
        }
    }
    if Feature::Schemes.here() {
        rows.push(super::super::input_schemes::scheme_favorites_branch(
            ui, page,
        )?);
    }
    if !page.settings.library.scheme_diagnostics.is_empty() {
        let diag_text = page
            .settings
            .library
            .scheme_diagnostics
            .iter()
            .map(|(folder, reason)| format!("{folder}: {reason}"))
            .collect::<Vec<_>>()
            .join("\n");
        rows.push(Branch::leaf(
            SettingRow::new(tr("input.scan_skipped_title"))
                .detail(&diag_text)
                .build(ui, theme)?,
        ));
    }
    // 零声母简写在全拼切分时生效；切换方案不限制修改设置。
    rows.push(Branch::leaf(toggle_info(
        ui,
        page,
        tr("input.zero_initial_abbreviation"),
        Some(tr("input.zero_initial_abbreviation_info")),
        ("general", "zero_initial_abbreviation"),
        general.zero_initial_abbreviation,
        false,
    )?));
    rows.push(Branch::leaf(toggle_info(
        ui,
        page,
        tr("input.hold_selections"),
        Some(tr("input.hold_selections_info")),
        ("general", "hold_selections"),
        general.hold_selections,
        false,
    )?));
    rows.push(Branch::leaf(toggle_info(
        ui,
        page,
        tr("input.letter_guide_runv"),
        Some(tr("input.letter_guide_runv_info")),
        ("general", "letter_guide_runv"),
        general.letter_guide_runv,
        false,
    )?));
    if Feature::SchemeShortcodes.here() {
        rows.push(Branch::leaf(paragraph(
            ui,
            theme,
            tr("dictionaries.priority_hint"),
            Some(theme.colors.secondary),
        )?));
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
                    Button::new(tr(key)).build(
                        ui,
                        theme,
                        key,
                        Message::ShortcodeImportChoice(choice),
                    )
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
    }
    if scheme.is_shuangpin() && Feature::KeyHint.here() {
        rows.push(super::shape::key_hint(ui, page)?);
    }
    out.push(section_title(ui, theme, tr("input.section_scheme"))?);
    out.push(nested(ui, page, rows)?);
    Ok((out, current))
}
