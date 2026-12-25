//! 「输入 → 辅码类」辅码设置、码表试打与多路反查区。

use crate::i18n::tr;
use crate::i18n::tr_args;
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
use crate::view::parts::controls::pick;
use crate::view::parts::controls::select;
use crate::view::parts::controls::switch;
use crate::view::parts::controls::toggle_info;
use crate::view::parts::controls::toggle_with;
use crate::view::parts::lists::entry_row;
use crate::view::parts::lists::import_row;
use crate::view::parts::lists::with_actions;
use bamboo_slip::Button;
use bamboo_slip::RenderError;
use bamboo_slip::SettingRow;
use bamboo_slip::TextField;
use bamboo_slip::Ui;
use bamboo_slip::Visual;
use bamboo_slip::group;
use bamboo_slip::paragraph;
use bamboo_slip::section_title;
use bamboo_slip::taffy::FlexDirection;
use bamboo_slip::taffy::FlexWrap;
use bamboo_slip::taffy::NodeId;
use bamboo_slip::taffy::Style;
use yiime_platform::Scheme;
use yiime_platform::code_tables;

pub(super) fn render(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let mut out = Vec::new();
    if Feature::AuxCode.here() {
        out.extend(aux_code(ui, page)?);
    }
    out.extend(reverse_lookup_section(ui, page)?);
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
        let mut children = vec![
            aux_mode(ui, page)?,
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
        ];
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

/// 万象式统一多路反查（`user/reverse/` 公共反查池 + 拆字/笔画/形码/拼音反查与双向回显）。
fn reverse_lookup_section(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let rev = &page.settings.config.reverse_lookup;
    let mut rows = Vec::new();

    rows.push(toggle_info(
        ui,
        page,
        tr("input.reverse_enabled"),
        Some(tr("input.reverse_enabled_info")),
        ("reverse_lookup", "enabled"),
        rev.enabled,
        false,
    )?);
    rows.push(toggle_info(
        ui,
        page,
        tr("input.reverse_show_main_code"),
        Some(tr("input.reverse_show_main_code_info")),
        ("reverse_lookup", "show_main_code"),
        rev.show_main_code,
        !rev.enabled,
    )?);
    rows.push(toggle_info(
        ui,
        page,
        tr("input.reverse_show_toned_pinyin"),
        Some(tr("input.reverse_show_toned_pinyin_info")),
        ("reverse_lookup", "show_toned_pinyin"),
        rev.show_toned_pinyin,
        !rev.enabled,
    )?);

    // WAX.3: 反查音码方案下拉（全拼 + 用户设定的常用/已启用音码方案）。
    {
        let mut options: Vec<(String, String)> = vec![(
            "pinyin".to_owned(),
            tr("input.rev_scheme_pinyin").to_owned(),
        )];
        let builtin_sp = [
            ("xiaohe", tr("input.rev_scheme_xiaohe")),
            ("ziranma", tr("input.rev_scheme_ziranma")),
            ("microsoft", tr("input.rev_scheme_microsoft")),
            ("sogou", tr("input.rev_scheme_sogou")),
            ("abc", tr("input.rev_scheme_abc")),
            ("xiaolang", tr("input.rev_scheme_xiaolang")),
            ("shoudao", tr("input.rev_scheme_shoudao")),
            ("jiajia", tr("input.rev_scheme_jiajia")),
            ("ziguang", tr("input.rev_scheme_ziguang")),
        ];
        let general = &page.settings.config.general;
        for (id, label) in builtin_sp {
            if general.is_scheme_favorite(id)
                || general.is_scheme_enabled(id)
                || rev.pinyin_scheme == id
            {
                options.push((id.to_owned(), label.to_owned()));
            }
        }
        let labels: Vec<&str> = options.iter().map(|(_, l)| l.as_str()).collect();
        let selected = options
            .iter()
            .position(|(id, _)| id == rev.pinyin_scheme.trim())
            .unwrap_or(0);
        let ids: Vec<&'static str> = options
            .iter()
            .map(|(id, _)| match id.as_str() {
                "xiaohe" => "xiaohe",
                "ziranma" => "ziranma",
                "microsoft" => "microsoft",
                "sogou" => "sogou",
                "abc" => "abc",
                "xiaolang" => "xiaolang",
                "shoudao" => "shoudao",
                "jiajia" => "jiajia",
                "ziguang" => "ziguang",
                _ => "pinyin",
            })
            .collect();
        let control = pick(
            ui,
            page,
            "reverse-pinyin-scheme",
            (&labels, selected),
            !rev.enabled,
            move |idx| {
                Message::Set(
                    "reverse_lookup",
                    "pinyin_scheme",
                    ids.get(idx).copied().unwrap_or("pinyin").into(),
                )
            },
        )?;
        rows.push(
            SettingRow::new(tr("input.reverse_pinyin_scheme_label"))
                .info(tr("input.reverse_pinyin_scheme_info"))
                .control(control)
                .build(ui, theme)?,
        );
        // WAX.3: z 占码方案动态冲突提示。
        let active_code = page.settings.config.general.code().unwrap_or_default();
        if rev.enabled
            && rev.pinyin_enabled
            && rev.pinyin_prefix.trim() == "z"
            && !active_code.is_empty()
        {
            rows.push(
                SettingRow::new(tr("input.reverse_z_conflict_title"))
                    .info(&tr_args(
                        "input.reverse_z_conflict_info",
                        &[("active_code", &active_code)],
                    ))
                    .build(ui, theme)?,
            );
        }
    }

    // WAX.1: 显式「开启音形混输」开关（开启后支持方案切换快捷键直接轮切进出）。
    rows.push(toggle_info(
        ui,
        page,
        tr("input.mixed_enabled_title"),
        Some(tr("input.mixed_enabled_info")),
        ("general", "mixed_enabled"),
        page.settings.config.general.mixed_enabled,
        false,
    )?);

    for (id, toggle_key, route_on, title, info, placeholder) in [
        (
            FieldId::ReverseChaiziPrefix,
            "chaizi_enabled",
            rev.chaizi_enabled,
            tr("input.reverse_chaizi_prefix"),
            tr("input.reverse_chaizi_prefix_info"),
            "`",
        ),
        (
            FieldId::ReverseStrokePrefix,
            "stroke_enabled",
            rev.stroke_enabled,
            tr("input.reverse_stroke_prefix"),
            tr("input.reverse_stroke_prefix_info"),
            "`b",
        ),
        (
            FieldId::ReverseShapePrefix,
            "shape_enabled",
            rev.shape_enabled,
            tr("input.reverse_shape_prefix"),
            tr("input.reverse_shape_prefix_info"),
            "`x",
        ),
        (
            FieldId::ReverseStandalonePinyinPrefix,
            "standalone_pinyin_enabled",
            rev.standalone_pinyin_enabled,
            tr("input.reverse_standalone_pinyin_prefix"),
            tr("input.reverse_standalone_pinyin_prefix_info"),
            "`y",
        ),
        (
            FieldId::ReversePinyinPrefix,
            "pinyin_enabled",
            rev.pinyin_enabled,
            tr("input.reverse_pinyin_prefix"),
            tr("input.reverse_pinyin_prefix_info"),
            "z",
        ),
    ] {
        if let Some(edit) = page.settings.fields.get(&id) {
            let input = TextField::new(edit)
                .placeholder(placeholder)
                .width(84.0)
                .disabled(!rev.enabled || !route_on)
                .build(
                    ui,
                    theme,
                    ("field", id),
                    move |edit| Message::Edit(id, edit),
                    Some(Message::Commit(id)),
                    Some(Message::Cancel(id)),
                )?;
            let toggle = switch(page, route_on).disabled(!rev.enabled).build(
                ui,
                theme,
                ("toggle", "reverse_lookup", toggle_key),
                Message::Set("reverse_lookup", toggle_key, (!route_on).into()),
            )?;
            let pair = ui.scene().node(
                Style {
                    flex_direction: FlexDirection::Row,
                    align_items: bamboo_slip::taffy::AlignItems::CENTER,
                    gap: page.gap(10.0),
                    ..Style::default()
                },
                Visual::Group,
                &[input, toggle],
            )?;
            rows.push(
                SettingRow::new(title)
                    .info(info)
                    .control(pair)
                    .build(ui, theme)?,
            );
        }
    }

    let (global_count, scheme_count) = page.settings.reverse_counts();
    let scope = page.settings.config.shortcode_scope();
    let pool_info = tr_args(
        "input.reverse_import_scope_help",
        &[
            ("global", &global_count),
            ("scheme", &scheme_count),
            ("scope", &scope),
        ],
    );
    let import_global_btn = Button::new(tr("input.reverse_import_global")).build(
        ui,
        theme,
        "import-reverse-global-btn",
        Message::ImportReverse { global: true },
    )?;
    let import_scheme_btn = Button::new(tr("input.reverse_import_scheme")).build(
        ui,
        theme,
        "import-reverse-scheme-btn",
        Message::ImportReverse { global: false },
    )?;
    let import_actions = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            gap: page.gap(8.0),
            ..Style::default()
        },
        Visual::Group,
        &[import_global_btn, import_scheme_btn],
    )?;
    rows.push(with_notice(
        ui,
        page,
        SettingRow::new(tr("input.reverse_import_title"))
            .detail(&pool_info)
            .stacked()
            .control(import_actions),
        "reverse_lookup",
    )?);

    Ok(vec![
        section_title(ui, theme, tr("input.reverse_section"))?,
        group(ui, theme, &rows)?,
    ])
}
