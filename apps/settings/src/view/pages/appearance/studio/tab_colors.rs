//! 色彩变量页签（`WBJ.4`）：32+ 通道 6+1 语义分组、浅/深双色板与同步锁定、
//! `ColorSwatchPicker` 2D 拾色器、HEX 双向校验、`accent` 一键填充渐变两端及自定义 `@var` 增删。

use bamboo_slip::taffy::{AlignItems, FlexDirection, FlexWrap, NodeId, Style};
use bamboo_slip::{
    Button, Color, ColorSwatchPicker, RenderError, Segmented, SettingRow, TextField, Ui, Visual,
    group, section_title,
};
use yiime_render::{STUDIO_COLOR_GROUPS, is_standard_color_var};

use crate::i18n::tr;
use crate::message::Message;
use crate::message::studio::{StudioMessage, StudioPaletteMode};
use crate::view::Page;

pub(super) fn render(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let st = &page.settings.studio;
    let Some(model) = &st.model else {
        return Ok(Vec::new());
    };
    let dark = st.editing_dark();

    let mode_seg = Segmented::new(
        &StudioPaletteMode::ALL
            .iter()
            .map(|m| m.label())
            .collect::<Vec<_>>(),
        StudioPaletteMode::ALL
            .iter()
            .position(|m| *m == st.palette_mode)
            .unwrap_or(0),
    )
    .build(ui, theme, "studio-palette-mode", |i| {
        Message::Studio(StudioMessage::PaletteMode(StudioPaletteMode::ALL[i]))
    })?;

    let fill_btn = Button::new(tr("appearance.studio_fill_accent_ends")).build(
        ui,
        theme,
        "studio-fill-accent-ends",
        Message::Studio(StudioMessage::FillAccentEnds),
    )?;

    let top_bar = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            align_items: AlignItems::CENTER,
            gap: page.gap(8.0),
            ..Style::default()
        },
        Visual::Group,
        &[mode_seg, fill_btn],
    )?;

    let mut out = vec![top_bar];

    for g in STUDIO_COLOR_GROUPS {
        let mut rows = Vec::new();
        for &var_name in g.vars {
            let color = model.var_color(var_name, dark, Color::rgb(128, 128, 128));
            let row = build_color_row(ui, page, var_name, color, false)?;
            rows.push(row);
        }
        out.push(section_title(ui, theme, tr(g.label_key))?);
        out.push(group(ui, theme, &rows)?);
    }

    // 自定义扩展 @var 分组
    let custom_vars: Vec<String> = model
        .variables
        .keys()
        .filter(|k| !is_standard_color_var(k))
        .cloned()
        .collect();
    let mut custom_rows = Vec::new();
    for var_name in custom_vars {
        let color = model.var_color(&var_name, dark, Color::rgb(128, 128, 128));
        custom_rows.push(build_color_row(ui, page, &var_name, color, true)?);
    }
    let add_field = TextField::new(&st.custom_var_edit)
        .placeholder(tr("appearance.studio_custom_var_placeholder"))
        .width(160.0)
        .build(
            ui,
            theme,
            "studio-custom-var-input",
            |e| Message::Studio(StudioMessage::EditCustomVarName(e)),
            Some(Message::Studio(StudioMessage::AddCustomVar)),
            None,
        )?;
    let add_btn = Button::new(tr("appearance.studio_add_var")).build(
        ui,
        theme,
        "studio-add-var",
        Message::Studio(StudioMessage::AddCustomVar),
    )?;
    let add_bar = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            gap: page.gap(8.0),
            ..Style::default()
        },
        Visual::Group,
        &[add_field, add_btn],
    )?;
    custom_rows.push(
        SettingRow::new(tr("appearance.studio_custom_var_new"))
            .control(add_bar)
            .build(ui, theme)?,
    );
    out.push(section_title(
        ui,
        theme,
        tr("appearance.studio_group_custom"),
    )?);
    out.push(group(ui, theme, &custom_rows)?);

    Ok(out)
}

fn build_color_row(
    ui: &mut Ui<Message>,
    page: &Page,
    name: &str,
    color: Color,
    removable: bool,
) -> Result<NodeId, RenderError> {
    let theme = &page.theme;
    let st = &page.settings.studio;
    let expanded = st.expanded_picker.as_deref() == Some(name);
    let modified = st.is_var_modified(name);
    let alpha_pct = format!("{}%", ((f32::from(color.a) / 255.0) * 100.0).round() as u8);

    let key_name = name.to_owned();
    let picker = ColorSwatchPicker::new(color)
        .expanded(expanded)
        .modified(modified)
        .label(&alpha_pct)
        .build(
            ui,
            theme,
            ("studio-picker", name),
            Message::Studio(StudioMessage::ToggleColorPicker(name.to_owned())),
            move |c, phase| Message::Studio(StudioMessage::ColorDrag(key_name.clone(), c, phase)),
        )?;

    let hex_edit = st
        .hex_edits
        .get(name)
        .cloned()
        .unwrap_or_else(|| bamboo_slip::TextEdit::new(&st.current_hex_text(name)));
    let n1 = name.to_owned();
    let n2 = name.to_owned();
    let n3 = name.to_owned();
    let hex_field = TextField::new(&hex_edit)
        .placeholder("#RRGGBBAA")
        .width(104.0)
        .build(
            ui,
            theme,
            ("studio-hex", name),
            move |e| Message::Studio(StudioMessage::EditHex(n1.clone(), e)),
            Some(Message::Studio(StudioMessage::CommitHex(n2))),
            Some(Message::Studio(StudioMessage::CommitHex(n3))),
        )?;

    let copy_btn = Button::new(tr("appearance.studio_copy")).build(
        ui,
        theme,
        ("studio-copy", name),
        Message::Studio(StudioMessage::CopyColor(name.to_owned())),
    )?;
    let reset_btn = Button::new(tr("appearance.studio_reset_item")).build(
        ui,
        theme,
        ("studio-reset", name),
        Message::Studio(StudioMessage::ResetColor(name.to_owned())),
    )?;

    let mut controls = vec![picker, hex_field, copy_btn, reset_btn];
    if removable {
        controls.push(Button::new(tr("appearance.studio_remove_var")).build(
            ui,
            theme,
            ("studio-rm", name),
            Message::Studio(StudioMessage::RemoveCustomVar(name.to_owned())),
        )?);
    }

    let ctrl_box = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            align_items: AlignItems::CENTER,
            gap: page.gap(6.0),
            ..Style::default()
        },
        Visual::Group,
        &controls,
    )?;

    SettingRow::new(&format!("@{name}"))
        .control(ctrl_box)
        .build(ui, theme)
}
