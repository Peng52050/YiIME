//! 材质与元数据 + 字体与排版页签（`WBJ.5`）。

use bamboo_slip::taffy::NodeId;
use bamboo_slip::{
    Button, RenderError, Segmented, SettingRow, Slider, Switch, TextField, Ui, group, section_title,
};
use yiime_render::{StudioAppearance, StudioMaterial, glass_alpha_ok};

use crate::i18n::tr;
use crate::message::Message;
use crate::message::studio::{StudioMaterialKind, StudioMessage, StudioMetaEdit, StudioTextEdit};
use crate::view::Page;

pub(super) fn render(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let st = &page.settings.studio;
    let Some(model) = &st.model else {
        return Ok(Vec::new());
    };

    // 1. Meta 元数据
    let id_row = SettingRow::new(tr("appearance.studio_meta_id"))
        .control(TextField::new(&st.meta_id_edit).width(200.0).build(
            ui,
            theme,
            "studio-meta-id",
            |e| Message::Studio(StudioMessage::Meta(StudioMetaEdit::Id(e))),
            Some(Message::Studio(StudioMessage::ApplySource)),
            None,
        )?)
        .build(ui, theme)?;
    let name_row = SettingRow::new(tr("appearance.studio_meta_name"))
        .control(TextField::new(&st.meta_name_edit).width(200.0).build(
            ui,
            theme,
            "studio-meta-name",
            |e| Message::Studio(StudioMessage::Meta(StudioMetaEdit::Name(e))),
            Some(Message::Studio(StudioMessage::ApplySource)),
            None,
        )?)
        .build(ui, theme)?;
    let author_row = SettingRow::new(tr("appearance.studio_meta_author"))
        .control(TextField::new(&st.meta_author_edit).width(200.0).build(
            ui,
            theme,
            "studio-meta-author",
            |e| Message::Studio(StudioMessage::Meta(StudioMetaEdit::Author(e))),
            Some(Message::Studio(StudioMessage::ApplySource)),
            None,
        )?)
        .build(ui, theme)?;
    let license_row = SettingRow::new(tr("appearance.studio_meta_license"))
        .control(TextField::new(&st.meta_license_edit).width(200.0).build(
            ui,
            theme,
            "studio-meta-license",
            |e| Message::Studio(StudioMessage::Meta(StudioMetaEdit::License(e))),
            Some(Message::Studio(StudioMessage::ApplySource)),
            None,
        )?)
        .build(ui, theme)?;
    let app_labels = [
        tr("appearance.studio_app_adaptive"),
        tr("appearance.studio_app_light"),
        tr("appearance.studio_app_dark"),
    ];
    let app_row = SettingRow::new(tr("appearance.studio_meta_appearance"))
        .control(
            Segmented::new(
                &app_labels,
                StudioAppearance::ALL
                    .iter()
                    .position(|a| *a == model.meta.appearance)
                    .unwrap_or(0),
            )
            .build(ui, theme, "studio-meta-app", |i| {
                Message::Studio(StudioMessage::Meta(StudioMetaEdit::Appearance(
                    StudioAppearance::ALL[i],
                )))
            })?,
        )
        .build(ui, theme)?;

    // 2. Material 窗口材质
    let mat_idx = match model.material {
        StudioMaterial::Opaque => 0,
        StudioMaterial::Glass { .. } => 1,
        StudioMaterial::Image { .. } => 2,
    };
    let mut mat_rows = vec![
        SettingRow::new(tr("appearance.studio_material_kind"))
            .control(
                Segmented::new(
                    &StudioMaterialKind::ALL
                        .iter()
                        .map(|k| k.label())
                        .collect::<Vec<_>>(),
                    mat_idx,
                )
                .build(ui, theme, "studio-mat-kind", |i| {
                    Message::Studio(StudioMessage::SetMaterialKind(StudioMaterialKind::ALL[i]))
                })?,
            )
            .build(ui, theme)?,
    ];
    match &model.material {
        StudioMaterial::Glass { .. } => {
            let surface = st.active_surface_color();
            if !glass_alpha_ok(surface) {
                mat_rows.push(
                    SettingRow::new(tr("appearance.studio_glass_gate_row"))
                        .control(Button::new(tr("appearance.studio_calibrate_glass")).build(
                            ui,
                            theme,
                            "studio-mat-calibrate",
                            Message::Studio(StudioMessage::CalibrateGlass),
                        )?)
                        .build(ui, theme)?,
                );
            }
        }
        StudioMaterial::Image { path, nine_slice } => {
            mat_rows.push(
                SettingRow::new(tr("appearance.studio_image_asset"))
                    .info(path)
                    .control(Button::new(tr("appearance.studio_import_image")).build(
                        ui,
                        theme,
                        "studio-import-image",
                        Message::Studio(StudioMessage::ImportAssetImage),
                    )?)
                    .build(ui, theme)?,
            );
            mat_rows.push(
                SettingRow::new(tr("appearance.studio_nine_slice"))
                    .control(Switch::new(*nine_slice).build(
                        ui,
                        theme,
                        "studio-nine-slice",
                        Message::Studio(StudioMessage::ToggleNineSlice),
                    )?)
                    .build(ui, theme)?,
            );
        }
        StudioMaterial::Opaque => {}
    }

    // 3. Text 字体与排版
    let mut text_rows = vec![
        SettingRow::new(tr("appearance.studio_font_family"))
            .control(
                TextField::new(&st.family_edit)
                    .placeholder("Segoe UI, Microsoft YaHei")
                    .width(240.0)
                    .build(
                        ui,
                        theme,
                        "studio-font-family",
                        |e| Message::Studio(StudioMessage::Text(StudioTextEdit::FamilyText(e))),
                        Some(Message::Studio(StudioMessage::Text(
                            StudioTextEdit::CommitFamily,
                        ))),
                        None,
                    )?,
            )
            .build(ui, theme)?,
        SettingRow::new(tr("appearance.studio_bundled_font"))
            .info(&model.text.bundled_fonts.join(", "))
            .control(Button::new(tr("appearance.studio_import_font")).build(
                ui,
                theme,
                "studio-import-font",
                Message::Studio(StudioMessage::ImportBundledFont),
            )?)
            .build(ui, theme)?,
        slider_row(
            ui,
            page,
            tr("appearance.studio_gamma_light"),
            "studio-gamma-l",
            model.text.gamma_light,
            0.5,
            2.2,
            0.05,
            |v| Message::Studio(StudioMessage::Text(StudioTextEdit::GammaLight(v))),
        )?,
        slider_row(
            ui,
            page,
            tr("appearance.studio_gamma_dark"),
            "studio-gamma-d",
            model.text.gamma_dark,
            0.5,
            2.2,
            0.05,
            |v| Message::Studio(StudioMessage::Text(StudioTextEdit::GammaDark(v))),
        )?,
        SettingRow::new(tr("appearance.studio_hl_bold"))
            .control(Switch::new(model.text.hl_bold).build(
                ui,
                theme,
                "studio-hl-bold",
                Message::Studio(StudioMessage::Text(StudioTextEdit::HlBold(
                    !model.text.hl_bold,
                ))),
            )?)
            .build(ui, theme)?,
        slider_row(
            ui,
            page,
            tr("appearance.studio_hl_stroke"),
            "studio-hl-stroke",
            model.text.hl_stroke_width,
            0.0,
            1.5,
            0.05,
            |v| Message::Studio(StudioMessage::Text(StudioTextEdit::HlStrokeWidth(v))),
        )?,
        slider_row(
            ui,
            page,
            tr("appearance.studio_hl_glow"),
            "studio-hl-glow",
            model.text.hl_glow_blur,
            0.0,
            6.0,
            0.2,
            |v| Message::Studio(StudioMessage::Text(StudioTextEdit::HlGlowBlur(v))),
        )?,
    ];

    for name in ["candidate", "preedit", "index", "annotation"] {
        if let Some(style) = model.text.styles.get(name) {
            let n1 = name.to_owned();
            let n2 = name.to_owned();
            let n3 = name.to_owned();
            text_rows.push(slider_row(
                ui,
                page,
                &format!("{name} size"),
                &format!("studio-sz-{name}"),
                style.size,
                8.0,
                40.0,
                0.5,
                move |v| {
                    Message::Studio(StudioMessage::Text(StudioTextEdit::StyleSize(
                        n1.clone(),
                        v,
                    )))
                },
            )?);
            text_rows.push(slider_row(
                ui,
                page,
                &format!("{name} line_height"),
                &format!("studio-lh-{name}"),
                style.line_height,
                10.0,
                56.0,
                0.5,
                move |v| {
                    Message::Studio(StudioMessage::Text(StudioTextEdit::StyleLineHeight(
                        n2.clone(),
                        v,
                    )))
                },
            )?);
            text_rows.push(slider_row(
                ui,
                page,
                &format!("{name} weight"),
                &format!("studio-wt-{name}"),
                style.weight as f32,
                100.0,
                900.0,
                100.0,
                move |v| {
                    Message::Studio(StudioMessage::Text(StudioTextEdit::StyleWeight(
                        n3.clone(),
                        v as u16,
                    )))
                },
            )?);
        }
    }

    Ok(vec![
        section_title(ui, theme, tr("appearance.studio_section_meta"))?,
        group(
            ui,
            theme,
            &[id_row, name_row, author_row, license_row, app_row],
        )?,
        section_title(ui, theme, tr("appearance.studio_section_material"))?,
        group(ui, theme, &mat_rows)?,
        section_title(ui, theme, tr("appearance.studio_section_text"))?,
        group(ui, theme, &text_rows)?,
    ])
}

#[allow(clippy::too_many_arguments)]
fn slider_row(
    ui: &mut Ui<Message>,
    page: &Page,
    label: &str,
    key: &str,
    val: f32,
    min: f32,
    max: f32,
    step: f32,
    on_change: impl Fn(f32) -> Message + 'static,
) -> Result<NodeId, RenderError> {
    let text = format!("{val:.2}");
    let control = Slider::new(val, min, max).step(step).label(&text).build(
        ui,
        &page.theme,
        key,
        on_change,
    )?;
    SettingRow::new(label)
        .control(control)
        .build(ui, &page.theme)
}
