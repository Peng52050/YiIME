//! 窗口、候选行、高亮胶囊与首选指示条几何全定义页签（`WBJ.5`）。

use bamboo_slip::taffy::NodeId;
use bamboo_slip::{RenderError, Segmented, SettingRow, Slider, Switch, Ui, group, section_title};
use yiime_render::IndicatorPos;

use crate::i18n::tr;
use crate::message::Message;
use crate::message::studio::{StudioGeometryEdit, StudioMessage};
use crate::view::Page;

pub(super) fn render(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let Some(model) = &page.settings.studio.model else {
        return Ok(Vec::new());
    };
    let g = &model.geometry;

    let win_rows = vec![
        slider_row(
            ui,
            page,
            tr("appearance.studio_pad_top"),
            "sg-pt",
            g.window_padding[0],
            0.0,
            28.0,
            0.5,
            |v| Message::Studio(StudioMessage::Geometry(StudioGeometryEdit::WindowPad(0, v))),
        )?,
        slider_row(
            ui,
            page,
            tr("appearance.studio_pad_right"),
            "sg-pr",
            g.window_padding[1],
            0.0,
            28.0,
            0.5,
            |v| Message::Studio(StudioMessage::Geometry(StudioGeometryEdit::WindowPad(1, v))),
        )?,
        slider_row(
            ui,
            page,
            tr("appearance.studio_pad_bottom"),
            "sg-pb",
            g.window_padding[2],
            0.0,
            28.0,
            0.5,
            |v| Message::Studio(StudioMessage::Geometry(StudioGeometryEdit::WindowPad(2, v))),
        )?,
        slider_row(
            ui,
            page,
            tr("appearance.studio_pad_left"),
            "sg-pl",
            g.window_padding[3],
            0.0,
            28.0,
            0.5,
            |v| Message::Studio(StudioMessage::Geometry(StudioGeometryEdit::WindowPad(3, v))),
        )?,
        slider_row(
            ui,
            page,
            tr("appearance.studio_win_radius"),
            "sg-wr",
            g.window_radius,
            0.0,
            24.0,
            0.5,
            |v| Message::Studio(StudioMessage::Geometry(StudioGeometryEdit::WindowRadius(v))),
        )?,
        slider_row(
            ui,
            page,
            tr("appearance.studio_win_border"),
            "sg-wb",
            g.window_border_width,
            0.0,
            4.0,
            0.5,
            |v| {
                Message::Studio(StudioMessage::Geometry(
                    StudioGeometryEdit::WindowBorderWidth(v),
                ))
            },
        )?,
        slider_row(
            ui,
            page,
            tr("appearance.studio_shadow_blur"),
            "sg-sb",
            g.shadow_blur,
            0.0,
            24.0,
            0.5,
            |v| Message::Studio(StudioMessage::Geometry(StudioGeometryEdit::ShadowBlur(v))),
        )?,
        slider_row(
            ui,
            page,
            tr("appearance.studio_shadow_y"),
            "sg-sy",
            g.shadow_y,
            0.0,
            16.0,
            0.5,
            |v| Message::Studio(StudioMessage::Geometry(StudioGeometryEdit::ShadowY(v))),
        )?,
        SettingRow::new(tr("appearance.studio_rim_light"))
            .control(Switch::new(g.rim_light).build(
                ui,
                theme,
                "sg-rim",
                Message::Studio(StudioMessage::Geometry(StudioGeometryEdit::RimLight(
                    !g.rim_light,
                ))),
            )?)
            .build(ui, theme)?,
        SettingRow::new(tr("appearance.studio_squeeze_hl"))
            .control(Switch::new(g.squeeze_highlight).build(
                ui,
                theme,
                "sg-squeeze",
                Message::Studio(StudioMessage::Geometry(
                    StudioGeometryEdit::SqueezeHighlight(!g.squeeze_highlight),
                )),
            )?)
            .build(ui, theme)?,
        SettingRow::new(tr("appearance.studio_cells_vertical"))
            .control(Switch::new(g.cells_vertical).build(
                ui,
                theme,
                "sg-cells-v",
                Message::Studio(StudioMessage::Geometry(StudioGeometryEdit::CellsVertical(
                    !g.cells_vertical,
                ))),
            )?)
            .build(ui, theme)?,
    ];

    let hl_rows = vec![
        slider_row(
            ui,
            page,
            tr("appearance.studio_row_height"),
            "sg-rh",
            g.row_height,
            20.0,
            56.0,
            0.5,
            |v| Message::Studio(StudioMessage::Geometry(StudioGeometryEdit::RowHeight(v))),
        )?,
        slider_row(
            ui,
            page,
            tr("appearance.studio_item_gap"),
            "sg-ig",
            g.item_gap,
            0.0,
            20.0,
            0.5,
            |v| Message::Studio(StudioMessage::Geometry(StudioGeometryEdit::ItemGap(v))),
        )?,
        slider_row(
            ui,
            page,
            tr("appearance.studio_hl_radius"),
            "sg-hr",
            g.hl_radius,
            0.0,
            20.0,
            0.5,
            |v| Message::Studio(StudioMessage::Geometry(StudioGeometryEdit::HlRadius(v))),
        )?,
        slider_row(
            ui,
            page,
            tr("appearance.studio_hl_angle"),
            "sg-ha",
            g.hl_gradient_angle,
            0.0,
            355.0,
            5.0,
            |v| {
                Message::Studio(StudioMessage::Geometry(
                    StudioGeometryEdit::HlGradientAngle(v),
                ))
            },
        )?,
        slider_row(
            ui,
            page,
            tr("appearance.studio_hl_border"),
            "sg-hb",
            g.hl_border_width,
            0.0,
            4.0,
            0.25,
            |v| {
                Message::Studio(StudioMessage::Geometry(StudioGeometryEdit::HlBorderWidth(
                    v,
                )))
            },
        )?,
        slider_row(
            ui,
            page,
            tr("appearance.studio_hl_capsule_glow"),
            "sg-hg",
            g.hl_glow_blur,
            0.0,
            12.0,
            0.5,
            |v| Message::Studio(StudioMessage::Geometry(StudioGeometryEdit::HlGlowBlur(v))),
        )?,
    ];

    let pos_labels = [
        tr("appearance.studio_ind_left"),
        tr("appearance.studio_ind_right"),
        tr("appearance.studio_ind_bottom"),
    ];
    let ind_rows = vec![
        SettingRow::new(tr("appearance.studio_ind_enable"))
            .control(Switch::new(g.hl_indicator_enabled).build(
                ui,
                theme,
                "sg-ind-on",
                Message::Studio(StudioMessage::Geometry(
                    StudioGeometryEdit::HlIndicatorEnabled(!g.hl_indicator_enabled),
                )),
            )?)
            .build(ui, theme)?,
        SettingRow::new(tr("appearance.studio_ind_pos"))
            .control(
                Segmented::new(
                    &pos_labels,
                    IndicatorPos::ALL
                        .iter()
                        .position(|p| *p == g.hl_indicator_position)
                        .unwrap_or(0),
                )
                .build(ui, theme, "sg-ind-pos", |i| {
                    Message::Studio(StudioMessage::Geometry(StudioGeometryEdit::HlIndicatorPos(
                        IndicatorPos::ALL[i],
                    )))
                })?,
            )
            .build(ui, theme)?,
        slider_row(
            ui,
            page,
            tr("appearance.studio_ind_thick"),
            "sg-ind-t",
            g.hl_indicator_thickness,
            1.5,
            6.0,
            0.5,
            |v| {
                Message::Studio(StudioMessage::Geometry(
                    StudioGeometryEdit::HlIndicatorThickness(v),
                ))
            },
        )?,
        slider_row(
            ui,
            page,
            tr("appearance.studio_ind_inset"),
            "sg-ind-i",
            g.hl_indicator_inset,
            0.0,
            12.0,
            0.5,
            |v| {
                Message::Studio(StudioMessage::Geometry(
                    StudioGeometryEdit::HlIndicatorInset(v),
                ))
            },
        )?,
        slider_row(
            ui,
            page,
            tr("appearance.studio_ind_radius"),
            "sg-ind-r",
            g.hl_indicator_radius,
            0.0,
            6.0,
            0.25,
            |v| {
                Message::Studio(StudioMessage::Geometry(
                    StudioGeometryEdit::HlIndicatorRadius(v),
                ))
            },
        )?,
    ];

    Ok(vec![
        section_title(ui, theme, tr("appearance.studio_section_window_geom"))?,
        group(ui, theme, &win_rows)?,
        section_title(ui, theme, tr("appearance.studio_section_capsule"))?,
        group(ui, theme, &hl_rows)?,
        section_title(ui, theme, tr("appearance.studio_section_indicator"))?,
        group(ui, theme, &ind_rows)?,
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
    let text = format!("{val:.1}");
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
