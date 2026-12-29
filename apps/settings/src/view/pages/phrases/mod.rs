//! 「自定义短语」页：每条一行（开关、输入码、权重、内容的开头、编辑），列表上面是新增与导入导出；macOS 另有「也用系统的文本替换」。
//! 新增、编辑在对话框里改，保存时整张表校验。

mod symbols_shortcodes;

use bamboo_slip::taffy::{
    AlignItems, Dimension, FlexDirection, JustifyContent, LengthPercentage, LengthPercentageAuto,
    NodeId, Rect, Size, Style,
};
use bamboo_slip::{
    Button, Checkbox, RenderError, SettingRow, TextField, Ui, Visual, dialog, group, paragraph,
    section_title,
};

use crate::i18n::{tr, tr_args};
use crate::message::{FieldId, Message};
use crate::support::Feature;
use crate::view::Page;
use crate::view::parts::actions::with_notice;
use crate::view::parts::controls::toggle_info;
use crate::view::parts::dual_pane::{badge_wrap, finish_dual, note_box, side_card, status_row};
use crate::view::parts::lists::with_actions;

/// 内容在列表里最多显示几个字。
const PREVIEW: usize = 24;

/// 对话框宽度（点）。
const DIALOG_WIDTH: f32 = 440.0;

pub fn phrases(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let config = &page.settings.config;
    let mut out = Vec::new();

    let (current, pages, visible) = page.settings.visible_phrases();
    let mut rows = Vec::with_capacity(visible.len());
    for index in visible {
        rows.push(phrase_row(ui, page, index, &config.custom_phrases[index])?);
    }
    let add =
        Button::new(tr("phrases.add")).build(ui, theme, "add-phrase", Message::OpenPhrase(None))?;
    let mut actions = vec![with_notice(
        ui,
        page,
        SettingRow::new(tr("phrases.new_phrase"))
            .detail(tr("phrases.new_phrase_info"))
            .info(tr("phrases.new_phrase_info"))
            .control(add),
        "phrases",
    )?];
    let import = Button::new(tr("phrases.import")).build(
        ui,
        theme,
        "import-phrases",
        Message::ImportPhrases,
    )?;
    let export = Button::new(tr("phrases.export")).build(
        ui,
        theme,
        "export-phrases",
        Message::ExportPhrases,
    )?;
    let clear = crate::view::parts::actions::clear_button(
        ui,
        page,
        crate::message::ClearTarget::CustomPhrases,
    )?;
    let buttons = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            flex_wrap: bamboo_slip::taffy::FlexWrap::Wrap,
            gap: page.gap(8.0),
            ..Style::default()
        },
        Visual::Group,
        &[import, export, clear],
    )?;
    actions.push(with_notice(
        ui,
        page,
        SettingRow::new(tr("phrases.transfer"))
            .detail(tr("phrases.transfer_info"))
            .info(tr("phrases.transfer_info"))
            .stacked()
            .control(buttons),
        "phrases-transfer",
    )?);
    if pages > 1 {
        let previous = Button::new(tr("vocabulary.previous"))
            .disabled(current == 0)
            .build(
                ui,
                theme,
                "phrase-prev",
                Message::PhrasePage(current.saturating_sub(1)),
            )?;
        let next = Button::new(tr("vocabulary.next"))
            .disabled(current + 1 == pages)
            .build(ui, theme, "phrase-next", Message::PhrasePage(current + 1))?;
        let nav = ui.scene().node(
            Style {
                flex_direction: FlexDirection::Row,
                gap: page.gap(8.0),
                ..Style::default()
            },
            Visual::Group,
            &[previous, next],
        )?;
        actions.push(
            SettingRow::new(&tr_args(
                "vocabulary.page",
                &[("current", &(current + 1)), ("total", &pages)],
            ))
            .control(nav)
            .build(ui, theme)?,
        );
    }
    let (sub_tab, sub_bar) = crate::view::content::page_subtabs(
        ui,
        page,
        crate::page_id::PageId::Phrases,
        "phrases-tab",
        &["自定义短语", "符号与简码"],
    )?;
    let show_all = sub_bar.is_none();
    let rows = with_actions(rows, actions);
    if show_all || sub_tab == 0 {
        out.push(section_title(ui, theme, tr("phrases.section_phrases"))?);
        out.push(paragraph(
            ui,
            theme,
            tr("dictionaries.priority_hint"),
            Some(theme.colors.secondary),
        )?);
        out.push(group(ui, theme, &rows)?);
    }

    if Feature::SystemTextReplacements.here() && (show_all || sub_tab == 0) {
        let replacements = toggle_info(
            ui,
            page,
            tr("phrases.system_replacements"),
            Some(tr("phrases.system_replacements_info")),
            ("general", "system_text_replacements"),
            config.general.system_text_replacements,
            false,
        )?;
        out.push(section_title(ui, theme, tr("phrases.section_system"))?);
        out.push(group(ui, theme, &[replacements])?);
    }

    if show_all || sub_tab == 1 {
        out.extend(symbols_shortcodes::render(ui, page)?);
    }

    if page.settings.phrase.is_some() {
        editor(ui, page)?;
    }

    let total_phrases = config.custom_phrases.len();
    let enabled_phrases = config.custom_phrases.iter().filter(|p| p.enabled).count();
    let scoped_phrases = config
        .custom_phrases
        .iter()
        .filter(|p| p.scheme.as_deref().is_some_and(|s| !s.is_empty()))
        .count();
    let current_scope = config.shortcode_scope();
    let sym_on = config.general.symbol_guide_key().is_some();
    let (global_sym, scheme_sym, merged_sym) = page
        .settings
        .semicolon_status
        .as_ref()
        .map_or((0, 0, 0), |s| {
            (s.global_count, s.scheme_count, s.merged_count)
        });
    let guide_count = page
        .settings
        .symbol_guide_status
        .as_ref()
        .map_or(0, |s| s.entry_count);
    let summary_body = vec![
        status_row(
            ui,
            page,
            "自定义短语",
            &format!("{enabled_phrases} / {total_phrases} 启用"),
            enabled_phrases > 0,
        )?,
        status_row(
            ui,
            page,
            "方案专属短语",
            &format!("{scoped_phrases} 条"),
            false,
        )?,
        status_row(ui, page, "当前作用域", &current_scope, false)?,
        status_row(
            ui,
            page,
            "符号引导",
            if sym_on { "开" } else { "关" },
            sym_on,
        )?,
        status_row(
            ui,
            page,
            "分号符号表",
            &format!("全局 {global_sym} · 方案 {scheme_sym} · 生效 {merged_sym}"),
            false,
        )?,
        status_row(
            ui,
            page,
            "符号引导条目",
            &format!("{guide_count} 条"),
            false,
        )?,
        badge_wrap(
            ui,
            page,
            &[
                (
                    if total_phrases == 0 {
                        "暂无短语"
                    } else {
                        "短语已加载"
                    },
                    total_phrases > 0,
                ),
                (
                    if pages > 1 {
                        "多页列表"
                    } else {
                        "单页列表"
                    },
                    false,
                ),
            ],
        )?,
        note_box(
            ui,
            page,
            "优先级：方案专属短语 / 符号表会覆盖全局 public 默认项。点击「新增」或条目「编辑」在对话框中维护编码与权重。",
        )?,
    ];
    let right = vec![side_card(
        ui,
        page,
        "短语与符号概览",
        Some("实时状态"),
        &summary_body,
    )?];
    let dual = finish_dual(ui, page, out, right)?;
    if let Some(bar) = sub_bar {
        let tip = crate::view::cq::tip_footer(
            ui,
            page,
            "方案专属短语 / 符号 / 简码会覆盖全局 public 默认项；切换方案时自动同步加载。",
        )?;
        let mut res = Vec::with_capacity(dual.len() + 2);
        res.push(bar);
        res.extend(dual);
        res.push(tip);
        Ok(res)
    } else {
        Ok(dual)
    }
}

fn phrase_row(
    ui: &mut Ui<Message>,
    page: &Page,
    index: usize,
    phrase: &yiime_core::CustomPhrase,
) -> Result<NodeId, RenderError> {
    let theme = &page.theme;
    let toggle = Checkbox::new(phrase.enabled, &phrase.code).build(
        ui,
        theme,
        ("phrase-on", index),
        Message::TogglePhrase(index),
    )?;
    let weight = small(
        ui,
        page,
        &tr_args("phrases.weight_value", &[("weight", &phrase.weight)]),
    )?;
    let scope_note = phrase
        .scheme
        .as_deref()
        .filter(|s| !s.is_empty())
        .map(|s| small(ui, page, &format!("[{s}]")))
        .transpose()?;
    let mut lead_items = vec![toggle, weight];
    lead_items.extend(scope_note);
    let leading = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            gap: page.gap(12.0),
            flex_shrink: 0.0,
            ..Style::default()
        },
        Visual::Group,
        &lead_items,
    )?;
    let preview = small(ui, page, &preview(&phrase.text))?;
    let edit = Button::new(tr("phrases.edit")).build(
        ui,
        theme,
        ("phrase-edit", index),
        Message::OpenPhrase(Some(index)),
    )?;
    let trailing = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            gap: page.gap(12.0),
            ..Style::default()
        },
        Visual::Group,
        &[preview, edit],
    )?;
    let space = LengthPercentage::length(page.px(10.0));
    ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            justify_content: JustifyContent::SPACE_BETWEEN,
            gap: page.gap(16.0),
            min_size: Size {
                width: LengthPercentageAuto::auto(),
                height: LengthPercentageAuto::length(page.px(theme.control_height + 20.0)),
            },
            padding: Rect {
                top: space,
                bottom: space,
                left: LengthPercentage::length(0.0),
                right: LengthPercentage::length(0.0),
            },
            ..Style::default()
        },
        Visual::Group,
        &[leading, trailing],
    )
}

/// 新增 / 编辑的对话框。
fn editor(ui: &mut Ui<Message>, page: &Page) -> Result<(), RenderError> {
    let theme = &page.theme;
    let Some(editor) = &page.settings.phrase else {
        return Ok(());
    };
    let fields = &page.settings.fields;
    let (Some(code), Some(weight), Some(text)) = (
        fields.get(&FieldId::PhraseCode),
        fields.get(&FieldId::PhraseWeight),
        fields.get(&FieldId::PhraseText),
    ) else {
        return Ok(());
    };
    let title = ui.scene().node(
        Style::default(),
        Visual::Text {
            text: if editor.index.is_some() {
                tr("phrases.edit_phrase")
            } else {
                tr("phrases.new_phrase")
            }
            .to_owned(),
            style: theme.text(theme.font.size + 2.0, 600, theme.colors.text),
        },
        &[],
    )?;
    let code = TextField::new(code)
        .placeholder(tr("phrases.code_placeholder"))
        .width(200.0)
        .build(
            ui,
            theme,
            "phrase-code",
            |edit| Message::Edit(FieldId::PhraseCode, edit),
            None,
            Some(Message::ClosePhrase),
        )?;
    let code = SettingRow::new(tr("phrases.code"))
        .control(code)
        .build(ui, theme)?;
    let weight = TextField::new(weight)
        .placeholder("1–999")
        .width(80.0)
        .build(
            ui,
            theme,
            "phrase-weight",
            |edit| Message::Edit(FieldId::PhraseWeight, edit),
            None,
            Some(Message::ClosePhrase),
        )?;
    let weight = SettingRow::new(tr("phrases.weight"))
        .info(tr("phrases.weight_info"))
        .control(weight)
        .build(ui, theme)?;
    let content = TextField::new(text)
        .placeholder(tr("phrases.text_placeholder_time"))
        .width(DIALOG_WIDTH - 40.0)
        .rows(4)
        .max_rows(12)
        .build(
            ui,
            theme,
            "phrase-text",
            |edit| Message::Edit(FieldId::PhraseText, edit),
            None,
            Some(Message::ClosePhrase),
        )?;
    let current_scope = page.settings.config.shortcode_scope();
    let scope_label = if let Some(s) = editor.scheme.as_deref().filter(|s| !s.is_empty()) {
        tr_args("common.scope_scheme", &[("name", &s)])
    } else {
        tr_args("common.scope_scheme", &[("name", &current_scope)])
    };
    let scope_check = Checkbox::new(editor.scheme.is_some(), &scope_label).build(
        ui,
        theme,
        "phrase-scope-scheme",
        Message::TogglePhraseScope,
    )?;
    let mut children = vec![title, code, weight, content, scope_check];
    if let Some(error) = &editor.error {
        children.push(paragraph(ui, theme, error, None)?);
    }
    let mut buttons = Vec::new();
    if editor.index.is_some() {
        let delete = Button::new(if editor.confirm_delete {
            tr("phrases.delete_confirm")
        } else {
            tr("phrases.delete")
        })
        .build(ui, theme, "phrase-delete", Message::DeletePhrase)?;
        buttons.push(delete);
    }
    let spacer = ui.scene().node(
        Style {
            flex_grow: 1.0,
            size: Size {
                width: Dimension::auto(),
                height: Dimension::auto(),
            },
            ..Style::default()
        },
        Visual::Group,
        &[],
    )?;
    buttons.push(spacer);
    buttons.push(Button::new(tr("phrases.cancel")).build(
        ui,
        theme,
        "phrase-cancel",
        Message::ClosePhrase,
    )?);
    buttons.push(Button::new(tr("phrases.save")).primary().build(
        ui,
        theme,
        "phrase-save",
        Message::SavePhrase,
    )?);
    children.push(ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            gap: page.gap(8.0),
            margin: Rect {
                top: LengthPercentageAuto::length(page.px(4.0)),
                ..Rect::zero()
            },
            ..Style::default()
        },
        Visual::Group,
        &buttons,
    )?);
    dialog(ui, theme, "phrase-dialog", DIALOG_WIDTH, &children)
}

fn small(ui: &mut Ui<Message>, page: &Page, text: &str) -> Result<NodeId, RenderError> {
    let theme = &page.theme;
    ui.scene().node(
        Style::default(),
        Visual::Text {
            text: text.to_owned(),
            style: theme.text(theme.small, 400, theme.colors.secondary),
        },
        &[],
    )
}

/// 列表里的内容：只取第一行，太长截断。
fn preview(text: &str) -> String {
    let first = text.lines().next().unwrap_or_default();
    let more = text.contains('\n') || first.chars().count() > PREVIEW;
    let mut shown: String = first.chars().take(PREVIEW).collect();
    if more {
        shown.push('…');
    }
    shown
}
