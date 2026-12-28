//! 统一反查控制中心（`WBI.9`）：
//! 聚合多路反查总开关、双向回显、全拼/双拼反查音码方案、5 路反查前缀与开关（含实时冲突/生效状态徽章）、
//! 纯音码下置灰形码单键快查（`z`），以及关联的 `?` 问字反查与大写 `R/U/N/V` 快速引导开关。

use crate::i18n::{tr, tr_args};
use crate::message::{FieldId, Message};
use crate::view::Page;
use crate::view::parts::actions::with_notice;
use crate::view::parts::controls::{pick, switch, toggle_info};
use bamboo_slip::taffy::{AlignItems, FlexDirection, FlexWrap, NodeId, Style};
use bamboo_slip::{Button, RenderError, SettingRow, TextField, Ui, Visual, group, section_title};

pub(super) fn render(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let rev = &page.settings.config.reverse_lookup;
    let general = &page.settings.config.general;
    let active_code = general.code().unwrap_or_default();
    let is_code_only = !active_code.is_empty() && general.scheme() == yiime_platform::Scheme::Off;
    let is_pure_phonetic = active_code.is_empty();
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
    // 总引导符：一键批量替换 ` / `b / `x / `y 四路基础引导符
    if let Some(edit) = page.settings.fields.get(&FieldId::ReverseMasterPrefix) {
        let input = TextField::new(edit)
            .placeholder("`")
            .width(84.0)
            .disabled(!rev.enabled)
            .build(
                ui,
                theme,
                ("field", FieldId::ReverseMasterPrefix),
                |edit| Message::Edit(FieldId::ReverseMasterPrefix, edit),
                Some(Message::Commit(FieldId::ReverseMasterPrefix)),
                Some(Message::Cancel(FieldId::ReverseMasterPrefix)),
            )?;
        rows.push(
            SettingRow::new(tr("input.reverse_master_prefix"))
                .info(tr("input.reverse_master_prefix_info"))
                .control(input)
                .build(ui, theme)?,
        );
    }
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

    // 反查音码方案（全拼 + 常用/已启用双拼，现已同时作用于 `y 与 z）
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
    }

    rows.push(toggle_info(
        ui,
        page,
        tr("input.mixed_enabled_title"),
        Some(tr("input.mixed_enabled_info")),
        ("general", "mixed_enabled"),
        general.mixed_enabled,
        false,
    )?);

    // 5 路反查前缀与开关 + 实时状态徽章（纯音码下置灰形码单键快查）
    let routes = [
        (
            FieldId::ReverseChaiziPrefix,
            "chaizi_enabled",
            rev.chaizi_enabled,
            rev.chaizi_prefix.as_str(),
            tr("input.reverse_chaizi_prefix"),
            tr("input.reverse_chaizi_prefix_info"),
            "`",
            false,
        ),
        (
            FieldId::ReverseStrokePrefix,
            "stroke_enabled",
            rev.stroke_enabled,
            rev.stroke_prefix.as_str(),
            tr("input.reverse_stroke_prefix"),
            tr("input.reverse_stroke_prefix_info"),
            "`b",
            false,
        ),
        (
            FieldId::ReverseShapePrefix,
            "shape_enabled",
            rev.shape_enabled,
            rev.shape_prefix.as_str(),
            tr("input.reverse_shape_prefix"),
            tr("input.reverse_shape_prefix_info"),
            "`x",
            false,
        ),
        (
            FieldId::ReverseStandalonePinyinPrefix,
            "standalone_pinyin_enabled",
            rev.standalone_pinyin_enabled,
            rev.standalone_pinyin_prefix.as_str(),
            tr("input.reverse_standalone_pinyin_prefix"),
            tr("input.reverse_standalone_pinyin_prefix_info"),
            "`y",
            false,
        ),
        (
            FieldId::ReversePinyinPrefix,
            "pinyin_enabled",
            rev.pinyin_enabled,
            rev.pinyin_prefix.as_str(),
            tr("input.reverse_pinyin_prefix"),
            tr("input.reverse_pinyin_prefix_info"),
            "z",
            true,
        ),
    ];

    for (id, toggle_key, route_on, raw_pfx, title, info, placeholder, code_only_route) in routes {
        let disabled_by_mode = code_only_route && is_pure_phonetic;
        let pfx = raw_pfx.trim();
        let status_note = if disabled_by_mode {
            Some(tr("input.reverse_status_code_only").to_owned())
        } else if !rev.enabled || !route_on || pfx.is_empty() {
            None
        } else if pfx.chars().next().is_some_and(|c| c.is_ascii_lowercase()) && !is_code_only {
            Some(tr("input.reverse_status_lowercase_conflict").to_owned())
        } else {
            Some(tr("input.reverse_status_active").to_owned())
        };
        let row_info = match status_note {
            Some(badge) => format!("{info} [{badge}]"),
            None => info.to_owned(),
        };
        if let Some(edit) = page.settings.fields.get(&id) {
            let input = TextField::new(edit)
                .placeholder(placeholder)
                .width(84.0)
                .disabled(!rev.enabled || !route_on || disabled_by_mode)
                .build(
                    ui,
                    theme,
                    ("field", id),
                    move |edit| Message::Edit(id, edit),
                    Some(Message::Commit(id)),
                    Some(Message::Cancel(id)),
                )?;
            let toggle = switch(page, route_on)
                .disabled(!rev.enabled || disabled_by_mode)
                .build(
                    ui,
                    theme,
                    ("toggle", "reverse_lookup", toggle_key),
                    Message::Set("reverse_lookup", toggle_key, (!route_on).into()),
                )?;
            let pair = ui.scene().node(
                Style {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::CENTER,
                    gap: page.gap(10.0),
                    ..Style::default()
                },
                Visual::Group,
                &[input, toggle],
            )?;
            rows.push(
                SettingRow::new(title)
                    .info(&row_info)
                    .control(pair)
                    .build(ui, theme)?,
            );
        }
    }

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

    // 聚合关联的 `?` 问字反查与自定义 `R/U/N/V` 引导开关（均跟随反查总开关联动关闭，总开关开时可各自单独关闭）
    rows.push(toggle_info(
        ui,
        page,
        tr("input.reverse_question_mark"),
        Some(tr("input.reverse_question_mark_info")),
        ("shortcut", "question_mark"),
        page.settings.config.shortcut.mode.question_mark,
        !rev.enabled,
    )?);
    rows.push(toggle_info(
        ui,
        page,
        tr("input.letter_guide_runv"),
        Some(tr("input.letter_guide_runv_info")),
        ("general", "letter_guide_runv"),
        general.letter_guide_runv,
        !rev.enabled,
    )?);
    if let Some(edit) = page.settings.fields.get(&FieldId::LetterGuideRunvKeys) {
        let input = TextField::new(edit)
            .placeholder("RUNV")
            .width(96.0)
            .disabled(!rev.enabled || !general.letter_guide_runv)
            .build(
                ui,
                theme,
                ("field", FieldId::LetterGuideRunvKeys),
                |edit| Message::Edit(FieldId::LetterGuideRunvKeys, edit),
                Some(Message::Commit(FieldId::LetterGuideRunvKeys)),
                Some(Message::Cancel(FieldId::LetterGuideRunvKeys)),
            )?;
        rows.push(
            SettingRow::new(tr("input.letter_guide_runv_keys"))
                .info(tr("input.letter_guide_runv_keys_info"))
                .control(input)
                .build(ui, theme)?,
        );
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
