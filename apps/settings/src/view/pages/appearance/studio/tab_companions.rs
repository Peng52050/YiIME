//! 配套子窗口全定义页签（`WBJ.6`）：悬浮状态条 `status`、符号面板 `panel`、软键盘 `keyboard` 与右键菜单 `menu`。

use bamboo_slip::taffy::NodeId;
use bamboo_slip::{RenderError, SettingRow, Slider, Ui, group, section_title};

use crate::i18n::tr;
use crate::message::Message;
use crate::message::studio::{StudioCompanionEdit, StudioMessage};
use crate::view::Page;

pub(super) fn render(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let Some(model) = &page.settings.studio.model else {
        return Ok(Vec::new());
    };
    let c = &model.companions;

    let status_rows = vec![
        slider_row(
            ui,
            page,
            tr("appearance.studio_st_pad"),
            "sc-sp",
            c.status.padding,
            2.0,
            20.0,
            0.5,
            |v| {
                Message::Studio(StudioMessage::Companion(
                    StudioCompanionEdit::StatusPadding(v),
                ))
            },
        )?,
        slider_row(
            ui,
            page,
            tr("appearance.studio_st_radius"),
            "sc-sr",
            c.status.radius,
            0.0,
            20.0,
            0.5,
            |v| {
                Message::Studio(StudioMessage::Companion(StudioCompanionEdit::StatusRadius(
                    v,
                )))
            },
        )?,
        slider_row(
            ui,
            page,
            tr("appearance.studio_st_sep"),
            "sc-ss",
            c.status.separator_width,
            0.0,
            4.0,
            0.5,
            |v| {
                Message::Studio(StudioMessage::Companion(
                    StudioCompanionEdit::StatusSeparatorWidth(v),
                ))
            },
        )?,
        slider_row(
            ui,
            page,
            tr("appearance.studio_st_gear"),
            "sc-sg",
            c.status.gear_size,
            10.0,
            24.0,
            0.5,
            |v| {
                Message::Studio(StudioMessage::Companion(
                    StudioCompanionEdit::StatusGearSize(v),
                ))
            },
        )?,
    ];

    let panel_rows = vec![
        slider_row(
            ui,
            page,
            tr("appearance.studio_pn_pad"),
            "sc-pp",
            c.panel.padding,
            2.0,
            24.0,
            0.5,
            |v| {
                Message::Studio(StudioMessage::Companion(StudioCompanionEdit::PanelPadding(
                    v,
                )))
            },
        )?,
        slider_row(
            ui,
            page,
            tr("appearance.studio_pn_radius"),
            "sc-pr",
            c.panel.radius,
            0.0,
            24.0,
            0.5,
            |v| {
                Message::Studio(StudioMessage::Companion(StudioCompanionEdit::PanelRadius(
                    v,
                )))
            },
        )?,
        slider_row(
            ui,
            page,
            tr("appearance.studio_pn_cell"),
            "sc-pc",
            c.panel.cell,
            32.0,
            72.0,
            1.0,
            |v| Message::Studio(StudioMessage::Companion(StudioCompanionEdit::PanelCell(v))),
        )?,
        slider_row(
            ui,
            page,
            tr("appearance.studio_pn_gap"),
            "sc-pg",
            c.panel.cell_gap,
            0.0,
            10.0,
            0.5,
            |v| {
                Message::Studio(StudioMessage::Companion(StudioCompanionEdit::PanelCellGap(
                    v,
                )))
            },
        )?,
        slider_row(
            ui,
            page,
            tr("appearance.studio_pn_cell_r"),
            "sc-pcr",
            c.panel.cell_radius,
            0.0,
            16.0,
            0.5,
            |v| {
                Message::Studio(StudioMessage::Companion(
                    StudioCompanionEdit::PanelCellRadius(v),
                ))
            },
        )?,
        slider_row(
            ui,
            page,
            tr("appearance.studio_pn_pill_x"),
            "sc-ppx",
            c.panel.pill_padding_x,
            4.0,
            20.0,
            0.5,
            |v| {
                Message::Studio(StudioMessage::Companion(
                    StudioCompanionEdit::PanelPillPadX(v),
                ))
            },
        )?,
        slider_row(
            ui,
            page,
            tr("appearance.studio_pn_pill_y"),
            "sc-ppy",
            c.panel.pill_padding_y,
            1.0,
            12.0,
            0.5,
            |v| {
                Message::Studio(StudioMessage::Companion(
                    StudioCompanionEdit::PanelPillPadY(v),
                ))
            },
        )?,
    ];

    let kb_rows = vec![
        slider_row(
            ui,
            page,
            tr("appearance.studio_kb_kw"),
            "sc-kw",
            c.keyboard.key_width,
            28.0,
            72.0,
            1.0,
            |v| Message::Studio(StudioMessage::Companion(StudioCompanionEdit::KbKeyWidth(v))),
        )?,
        slider_row(
            ui,
            page,
            tr("appearance.studio_kb_kh"),
            "sc-kh",
            c.keyboard.key_height,
            30.0,
            76.0,
            1.0,
            |v| {
                Message::Studio(StudioMessage::Companion(StudioCompanionEdit::KbKeyHeight(
                    v,
                )))
            },
        )?,
        slider_row(
            ui,
            page,
            tr("appearance.studio_kb_rw"),
            "sc-rw",
            c.keyboard.root_key_width,
            40.0,
            96.0,
            1.0,
            |v| {
                Message::Studio(StudioMessage::Companion(
                    StudioCompanionEdit::KbRootKeyWidth(v),
                ))
            },
        )?,
        slider_row(
            ui,
            page,
            tr("appearance.studio_kb_rh"),
            "sc-rh",
            c.keyboard.root_key_height,
            40.0,
            96.0,
            1.0,
            |v| {
                Message::Studio(StudioMessage::Companion(
                    StudioCompanionEdit::KbRootKeyHeight(v),
                ))
            },
        )?,
        slider_row(
            ui,
            page,
            tr("appearance.studio_kb_gap"),
            "sc-kg",
            c.keyboard.gap,
            1.0,
            12.0,
            0.5,
            |v| Message::Studio(StudioMessage::Companion(StudioCompanionEdit::KbGap(v))),
        )?,
        slider_row(
            ui,
            page,
            tr("appearance.studio_kb_pad"),
            "sc-kp",
            c.keyboard.padding,
            2.0,
            20.0,
            0.5,
            |v| Message::Studio(StudioMessage::Companion(StudioCompanionEdit::KbPadding(v))),
        )?,
        slider_row(
            ui,
            page,
            tr("appearance.studio_kb_r"),
            "sc-kr",
            c.keyboard.radius,
            0.0,
            24.0,
            0.5,
            |v| Message::Studio(StudioMessage::Companion(StudioCompanionEdit::KbRadius(v))),
        )?,
        slider_row(
            ui,
            page,
            tr("appearance.studio_kb_key_r"),
            "sc-kkr",
            c.keyboard.key_radius,
            0.0,
            16.0,
            0.5,
            |v| {
                Message::Studio(StudioMessage::Companion(StudioCompanionEdit::KbKeyRadius(
                    v,
                )))
            },
        )?,
    ];

    let menu_rows = vec![
        slider_row(
            ui,
            page,
            tr("appearance.studio_mn_bw"),
            "sc-mbw",
            c.menu.border_width,
            0.0,
            4.0,
            0.5,
            |v| {
                Message::Studio(StudioMessage::Companion(
                    StudioCompanionEdit::MenuBorderWidth(v),
                ))
            },
        )?,
        slider_row(
            ui,
            page,
            tr("appearance.studio_mn_r"),
            "sc-mr",
            c.menu.radius,
            0.0,
            20.0,
            0.5,
            |v| Message::Studio(StudioMessage::Companion(StudioCompanionEdit::MenuRadius(v))),
        )?,
    ];

    Ok(vec![
        section_title(ui, theme, tr("appearance.studio_section_status"))?,
        group(ui, theme, &status_rows)?,
        section_title(ui, theme, tr("appearance.studio_section_panel"))?,
        group(ui, theme, &panel_rows)?,
        section_title(ui, theme, tr("appearance.studio_section_keyboard"))?,
        group(ui, theme, &kb_rows)?,
        section_title(ui, theme, tr("appearance.studio_section_menu"))?,
        group(ui, theme, &menu_rows)?,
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
