//! 原生「主题自定义（Theme Studio）」入口（`WBJ.3`–`WBJ.7`，纯 Rust `bamboo-slip` + `yiime-render`）。

pub mod history;
mod stage;
mod tab_colors;
mod tab_companions;
mod tab_geometry;
mod tab_material_text;
mod tab_source;

use bamboo_slip::taffy::{AlignItems, FlexDirection, FlexWrap, NodeId, Style};
use bamboo_slip::{
    Button, Color, RenderError, Segmented, SettingRow, Ui, Visual, group, section_title,
};

use crate::i18n::tr;
use crate::message::Message;
use crate::message::studio::{StudioMessage, StudioTab};
use crate::view::Page;

pub(super) fn small_text(
    ui: &mut Ui<Message>,
    theme: &bamboo_slip::WidgetTheme,
    text: &str,
    color: Color,
) -> Result<NodeId, RenderError> {
    ui.scene().node(
        Style::default(),
        Visual::Text {
            text: text.to_owned(),
            style: theme.text(theme.small, 400, color),
        },
        &[],
    )
}

pub(super) fn render(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let st = &page.settings.studio;

    let toggle_label = if st.open {
        tr("appearance.studio_close")
    } else {
        tr("appearance.studio_open")
    };
    let open_btn = Button::new(toggle_label).build(
        ui,
        theme,
        "studio-toggle-open",
        Message::Studio(StudioMessage::ToggleOpen),
    )?;
    let entry_row = SettingRow::new(tr("appearance.studio_title"))
        .detail(tr("appearance.studio_subtitle"))
        .control(open_btn)
        .build(ui, theme)?;

    let mut out = vec![
        section_title(ui, theme, tr("appearance.studio_title"))?,
        group(ui, theme, &[entry_row])?,
    ];
    if !st.open {
        return Ok(out);
    }

    // 顶部操作工具栏（Undo / Redo / 重载当前主题 / 恢复默认 / 保存覆写 / 另存为新主题）
    let undo_btn = Button::new(tr("appearance.studio_undo"))
        .disabled(!st.history.can_undo())
        .build(
            ui,
            theme,
            "studio-undo",
            Message::Studio(StudioMessage::Undo),
        )?;
    let redo_btn = Button::new(tr("appearance.studio_redo"))
        .disabled(!st.history.can_redo())
        .build(
            ui,
            theme,
            "studio-redo",
            Message::Studio(StudioMessage::Redo),
        )?;
    let reload_btn = Button::new(tr("appearance.studio_reload_active")).build(
        ui,
        theme,
        "studio-reload-active",
        Message::Studio(StudioMessage::LoadFromActive),
    )?;
    let reset_btn = Button::new(tr("appearance.studio_reset_all")).build(
        ui,
        theme,
        "studio-reset-all",
        Message::Studio(StudioMessage::ResetAll),
    )?;
    let save_ov_btn = Button::new(tr("appearance.studio_save_override")).build(
        ui,
        theme,
        "studio-save-override",
        Message::Studio(StudioMessage::SaveOverride),
    )?;
    let save_new_btn = Button::new(tr("appearance.studio_save_as_new")).build(
        ui,
        theme,
        "studio-save-as-new",
        Message::Studio(StudioMessage::SaveAsNew),
    )?;

    let mut actions = vec![
        undo_btn,
        redo_btn,
        reload_btn,
        reset_btn,
        save_ov_btn,
        save_new_btn,
    ];
    if st.dirty {
        actions.push(small_text(ui, theme, "●", Color::rgb(0xF5, 0x82, 0x20))?);
    }
    if let Some(msg) = &st.status_msg {
        actions.push(small_text(ui, theme, msg, theme.colors.secondary)?);
    }

    out.push(ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            align_items: AlignItems::CENTER,
            gap: page.gap(8.0),
            ..Style::default()
        },
        Visual::Group,
        &actions,
    )?);

    // 真引擎多态预览舞台
    out.extend(stage::render(ui, page)?);

    // 5 大编辑页签（含色彩、材质/元数据/字体、窗口/高亮几何、配套子窗口、源码/导入导出）
    let tab_seg = Segmented::new(
        &StudioTab::ALL.iter().map(|t| t.label()).collect::<Vec<_>>(),
        StudioTab::ALL
            .iter()
            .position(|t| *t == st.tab)
            .unwrap_or(0),
    )
    .build(ui, theme, "studio-tab-seg", |i| {
        Message::Studio(StudioMessage::SelectTab(StudioTab::ALL[i]))
    })?;
    out.push(tab_seg);

    match st.tab {
        StudioTab::Colors => out.extend(tab_colors::render(ui, page)?),
        StudioTab::MaterialText => out.extend(tab_material_text::render(ui, page)?),
        StudioTab::Geometry => out.extend(tab_geometry::render(ui, page)?),
        StudioTab::Companions => out.extend(tab_companions::render(ui, page)?),
        StudioTab::Source => out.extend(tab_source::render(ui, page)?),
    }

    Ok(out)
}
