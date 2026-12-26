//! JSONC 源码直编校验、复制、新建/克隆/导入导出页签（`WBJ.7`）。

use bamboo_slip::taffy::{AlignItems, FlexDirection, FlexWrap, NodeId, Style};
use bamboo_slip::{
    Button, Color, RenderError, SettingRow, TextField, Ui, Visual, group, section_title,
};

use crate::i18n::{tr, tr_args};
use crate::message::Message;
use crate::message::studio::StudioMessage;
use crate::view::Page;

pub(super) fn render(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let st = &page.settings.studio;

    let mut nodes = vec![section_title(
        ui,
        theme,
        tr("appearance.studio_section_source"),
    )?];

    let source_box = TextField::new(&st.source_edit)
        .placeholder("{ \"schema\": 1, ... }")
        .width(560.0)
        .rows(12)
        .max_rows(22)
        .build(
            ui,
            theme,
            "studio-source-edit",
            |e| Message::Studio(StudioMessage::EditSource(e)),
            None,
            None,
        )?;
    let apply_btn = Button::new(tr("appearance.studio_apply_source")).build(
        ui,
        theme,
        "studio-apply-source",
        Message::Studio(StudioMessage::ApplySource),
    )?;
    let copy_btn = Button::new(tr("appearance.studio_copy_source")).build(
        ui,
        theme,
        "studio-copy-source",
        Message::Studio(StudioMessage::CopySource),
    )?;

    let mut src_rows = vec![
        SettingRow::new(tr("appearance.studio_source_label"))
            .stacked()
            .control(source_box)
            .build(ui, theme)?,
        SettingRow::new(tr("appearance.studio_source_actions"))
            .control(ui.scene().node(
                Style {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    align_items: AlignItems::CENTER,
                    gap: page.gap(8.0),
                    ..Style::default()
                },
                Visual::Group,
                &[apply_btn, copy_btn],
            )?)
            .build(ui, theme)?,
    ];

    if let Some(err) = &st.source_error {
        let msg = tr_args(
            "appearance.studio_source_err",
            &[
                ("line", &err.line.to_string()),
                ("col", &err.column.to_string()),
                ("msg", &err.message),
            ],
        );
        src_rows.push(
            SettingRow::new(&msg)
                .control(super::small_text(
                    ui,
                    theme,
                    "!",
                    Color::rgb(0xC6, 0x28, 0x28),
                )?)
                .build(ui, theme)?,
        );
    }

    nodes.push(group(ui, theme, &src_rows)?);

    // 生命周期与导入导出操作区
    let create_btn = Button::new(tr("appearance.studio_create_blank")).build(
        ui,
        theme,
        "studio-create-blank",
        Message::Studio(StudioMessage::CreateBlank),
    )?;
    let clone_btn = Button::new(tr("appearance.studio_clone_current")).build(
        ui,
        theme,
        "studio-clone-current",
        Message::Studio(StudioMessage::CloneCurrent),
    )?;
    let export_json_btn = Button::new(tr("appearance.studio_export_json")).build(
        ui,
        theme,
        "studio-export-json",
        Message::Studio(StudioMessage::ExportJson),
    )?;
    let export_zip_btn = Button::new(tr("appearance.studio_export_zip")).build(
        ui,
        theme,
        "studio-export-zip",
        Message::Studio(StudioMessage::ExportZip),
    )?;
    let batch_import_btn = Button::new(tr("appearance.studio_batch_import")).build(
        ui,
        theme,
        "studio-batch-import",
        Message::Studio(StudioMessage::BatchImport),
    )?;

    let life_bar = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            align_items: AlignItems::CENTER,
            gap: page.gap(8.0),
            ..Style::default()
        },
        Visual::Group,
        &[
            create_btn,
            clone_btn,
            export_json_btn,
            export_zip_btn,
            batch_import_btn,
        ],
    )?;

    nodes.push(section_title(
        ui,
        theme,
        tr("appearance.studio_section_lifecycle"),
    )?);
    nodes.push(group(
        ui,
        theme,
        &[SettingRow::new(tr("appearance.studio_lifecycle_info"))
            .stacked()
            .control(life_bar)
            .build(ui, theme)?],
    )?);

    Ok(nodes)
}
