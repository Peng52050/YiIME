//! 「生词本」页：顶上切「时间线 / 词表」（记过几门语言时还能切语言），末尾导出与清空。
//! 时间线照「今天遇到了哪些词」排（大数字、记忆色带、按天的一条条），词表按词管理。

mod parts;
mod timeline;
mod words;

use bamboo_slip::taffy::NodeId;
use bamboo_slip::{
    Button, Look, RenderError, Segmented, SettingRow, Ui, group, paragraph, section_title,
};

use crate::i18n::tr;
use crate::message::Message;
use crate::stats::language_name;
use crate::view::Page;
use crate::view::parts::actions::with_notice;
use crate::view::parts::controls::dropdown;
use crate::view::parts::dual_pane::{badge_wrap, finish_dual, note_box, side_card, status_row};
use crate::view::parts::views::view_switch;
use crate::vocabulary::{Format, View, Vocabulary};
use parts::row;

pub fn vocabulary(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let empty;
    let book = match &page.settings.vocabulary {
        Some(book) => book,
        None => match Vocabulary::empty(&page.settings.config.general) {
            Some(book) => {
                empty = book;
                &empty
            }
            None => {
                let note = paragraph(ui, theme, tr("vocabulary.off"), None)?;
                return Ok(vec![note]);
            }
        },
    };
    let mut out = vec![switches(ui, page, book)?];
    out.extend(vocabulary_for_view(ui, page, book.view)?);
    out.extend(manage(ui, page, book)?);

    let summary = book.summary();
    let view_label = book.view.label();
    let lang_label = book.language_name();
    let vocab_body = vec![
        status_row(ui, page, "当前语言", lang_label, true)?,
        status_row(ui, page, "当前视图", view_label, false)?,
        status_row(
            ui,
            page,
            "已记录词数",
            &format!("{} 词", summary.seen),
            summary.seen > 0,
        )?,
        status_row(
            ui,
            page,
            "已熟悉词数",
            &format!("{} 词", summary.familiar),
            false,
        )?,
        status_row(
            ui,
            page,
            "已上屏词数",
            &format!("{} 词", summary.committed),
            false,
        )?,
        status_row(
            ui,
            page,
            "语言总数",
            &format!("{} 种", book.languages.len()),
            false,
        )?,
        badge_wrap(
            ui,
            page,
            &[(
                if summary.seen > 0 {
                    "生词本有记录"
                } else {
                    "暂无生词记录"
                },
                summary.seen > 0,
            )],
        )?,
        note_box(
            ui,
            page,
            "所有计数直接读取本地生词本真实记录；可在左侧切换时间线/词表或导出数据。",
        )?,
    ];
    let right = vec![side_card(
        ui,
        page,
        "生词本概览",
        Some(lang_label),
        &vocab_body,
    )?];
    finish_dual(ui, page, out, right)
}

pub(crate) fn vocabulary_for_view(
    ui: &mut Ui<Message>,
    page: &Page,
    view: View,
) -> Result<Vec<NodeId>, RenderError> {
    let empty;
    let book = match &page.settings.vocabulary {
        Some(book) => book,
        None => match Vocabulary::empty(&page.settings.config.general) {
            Some(book) => {
                empty = book;
                &empty
            }
            None => return Ok(Vec::new()),
        },
    };
    let key = ui.key(match view {
        View::Timeline => "vocab-timeline",
        View::Words => "vocab-words",
    });
    ui.region(key, |ui| match view {
        View::Timeline => timeline::timeline(ui, page, book),
        View::Words => words::words(ui, page, book),
    })
}

/// 顶上一行：视图，记过几门语言时再加语言（竹青是分段控件，另两种外观是下拉框）。
fn switches(ui: &mut Ui<Message>, page: &Page, book: &Vocabulary) -> Result<NodeId, RenderError> {
    let language = if book.languages.len() > 1 {
        let names: Vec<&str> = book.languages.iter().map(|l| language_name(*l)).collect();
        let languages = book.languages.clone();
        let current = languages
            .iter()
            .position(|l| *l == book.language)
            .unwrap_or(0);
        let on_pick = move |index: usize| Message::VocabularyLanguage(languages[index]);
        Some(if page.theme.look == Look::Plain {
            Segmented::new(&names, current).build(
                ui,
                &page.theme,
                "vocabulary-language",
                on_pick,
            )?
        } else {
            dropdown(
                ui,
                page,
                "vocabulary-language",
                (&names, current),
                false,
                on_pick,
            )?
        })
    } else {
        None
    };
    view_switch(
        ui,
        page,
        "vocabulary-view",
        (
            &View::ALL.map(View::label),
            View::ALL.iter().position(|v| *v == book.view).unwrap_or(0),
        ),
        language,
        |index| Message::VocabularyView(View::ALL[index]),
    )
}

/// 导出与清空。
fn manage(
    ui: &mut Ui<Message>,
    page: &Page,
    book: &Vocabulary,
) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let mut out = vec![section_title(ui, theme, tr("vocabulary.section_export"))?];
    let mut buttons = Vec::new();
    for format in Format::ALL {
        buttons.push(Button::new(format.label()).build(
            ui,
            theme,
            ("vocabulary-export", format.label()),
            Message::VocabularyExport(format),
        )?);
    }
    let buttons = row(ui, page, 8.0, &buttons)?;
    let mut clear = Button::new(if book.confirm_clear {
        tr("vocabulary.clear_confirm")
    } else {
        tr("vocabulary.clear")
    });
    if book.confirm_clear {
        clear = clear.primary();
    }
    let clear = clear.build(ui, theme, "vocabulary-clear", Message::VocabularyClear)?;
    let export_yaml_btn = Button::new(tr("vocabulary.export_sys_yaml")).build(
        ui,
        theme,
        "export-system-words-yaml",
        Message::ExportSystemWords { yaml: true },
    )?;
    let export_tsv_btn = Button::new(tr("vocabulary.export_sys_tsv")).build(
        ui,
        theme,
        "export-system-words-tsv",
        Message::ExportSystemWords { yaml: false },
    )?;
    let sys_export_buttons = row(ui, page, 8.0, &[export_yaml_btn, export_tsv_btn])?;
    let rows = vec![
        with_notice(
            ui,
            page,
            SettingRow::new(tr("vocabulary.export")).control(buttons),
            "vocabulary-export",
        )?,
        with_notice(
            ui,
            page,
            SettingRow::new(tr("vocabulary.export_sys_title"))
                .info(tr("vocabulary.export_sys_info"))
                .control(sys_export_buttons),
            "system_words_export",
        )?,
        with_notice(
            ui,
            page,
            SettingRow::new(tr("vocabulary.clear_book"))
                .info(tr("vocabulary.clear_book_info"))
                .control(clear),
            "vocabulary",
        )?,
    ];
    out.push(group(ui, theme, &rows)?);
    Ok(out)
}
