//! 「关于」页：版本与链接，更新，许可，数据来源，隐私。

use std::sync::Arc;

use bamboo_slip::taffy::{
    AlignItems, Dimension, FlexDirection, LengthPercentage, NodeId, Rect, Size, Style,
};
use bamboo_slip::{
    BoxPaint, Button, Fill, FontSpec, FontWeight, Look, RenderError, SettingRow, TextStyle, Ui,
    Visual, group, paragraph, section_title,
};
use yiime_platform::UpdateChannel;

use crate::i18n::{tr, tr_args};
use crate::jobs::update_check::version_label;
use crate::message::Message;
use crate::system::action::Action;
use crate::view::Page;
use crate::view::parts::actions::with_notice;
use crate::view::parts::controls::{choice, toggle_info};
use crate::view::parts::dual_pane::{badge_wrap, finish_dual, note_box, side_card, status_row};

/// 「引用与致谢」精简清单：(控件 id, 标题键, 说明键, 按钮键, 跳转动作)。
const ACKNOWLEDGEMENTS: [(&str, &str, &str, &str, Action); 4] = [
    (
        "about-qingjian",
        "about.qingjian_title",
        "about.qingjian_text",
        "about.qingjian_repo",
        Action::OpenQingjian,
    ),
    (
        "about-zhiyi",
        "about.zhiyi_title",
        "about.zhiyi_text",
        "about.zhiyi_repo",
        Action::OpenZhiyi,
    ),
    (
        "about-msime",
        "about.msime_title",
        "about.msime_text",
        "about.msime_repo",
        Action::OpenMsime,
    ),
    (
        "about-trellis",
        "about.trellis_title",
        "about.trellis_text",
        "about.trellis_repo",
        Action::OpenTrellis,
    ),
];

/// 随包数据的来源与许可（与旧设置程序「关于」页一致）：（标题, 正文）的文案键。
const SOURCES: [(&str, &str); 9] = [
    ("about.source_dictionary", "about.source_dictionary_text"),
    ("about.source_lm", "about.source_lm_text"),
    ("about.source_glossary", "about.source_glossary_text"),
    ("about.source_emoji", "about.source_emoji_text"),
    ("about.source_english", "about.source_english_text"),
    ("about.source_levels", "about.source_levels_text"),
    ("about.source_wubi", "about.source_wubi_text"),
    ("about.source_chaizi", "about.source_chaizi_text"),
    ("about.source_stroke", "about.source_stroke_text"),
];

pub fn about(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let update = &page.settings.config.update;
    let mut out = vec![header(ui, page)?];

    let channel = choice(
        ui,
        page,
        "update-channel",
        &UpdateChannel::ALL,
        update.channel,
        UpdateChannel::label,
        |value| Message::set("update", "channel", value.key()),
    )?;
    let running = page.settings.update.running();
    let check = Button::new(if running {
        tr("about.checking")
    } else {
        tr("about.check_now")
    })
    .disabled(running)
    .build(ui, theme, "check-update", Message::CheckUpdate)?;
    let mut rows = vec![
        toggle_info(
            ui,
            page,
            tr("about.auto_check"),
            Some(tr("about.auto_check_info")),
            ("update", "check"),
            update.check,
            false,
        )?,
        SettingRow::new(tr("about.channel"))
            .info(tr("about.channel_info"))
            .control(channel)
            .build(ui, theme)?,
        with_notice(
            ui,
            page,
            SettingRow::new(tr("about.check_update")).control(check),
            "update",
        )?,
    ];
    if let Some(found) = page.settings.update.available(update) {
        let title = tr_args("about.new_version", &[("version", &found.version)]);
        let download = Button::new(tr("about.download")).primary().build(
            ui,
            theme,
            "download",
            Message::Run(Action::OpenDownload),
        )?;
        // 竹青把更新日志前几条另起一行；两种原生外观照系统设置，前三条写在这一行标题下面当说明
        let native = theme.look != Look::Plain;
        let notes = found
            .notes
            .iter()
            .take(if native { 3 } else { 6 })
            .map(|line| plain_note(line))
            .collect::<Vec<_>>()
            .join("\n");
        let row = SettingRow::new(&title).control(download);
        if native {
            let row = if notes.is_empty() {
                row
            } else {
                row.detail(&notes)
            };
            rows.push(row.build(ui, theme)?);
        } else {
            rows.push(row.build(ui, theme)?);
            if !notes.is_empty() {
                rows.push(note(ui, page, None, &notes)?);
            }
        }
    }
    out.push(section_title(ui, theme, tr("about.section_update"))?);
    out.push(group(ui, theme, &rows)?);

    out.push(section_title(ui, theme, tr("about.section_license"))?);
    let license = note(ui, page, None, tr("about.license"))?;
    out.push(group(ui, theme, &[license])?);

    out.push(section_title(
        ui,
        theme,
        tr("about.section_acknowledgements"),
    )?);
    let acks_open = page.settings.acks_open;
    let acks_toggle = Button::new(if acks_open {
        tr("about.collapse")
    } else {
        tr("about.expand")
    })
    .build(ui, theme, "acks-toggle", Message::ToggleAcks)?;
    let mut ack_rows = vec![
        SettingRow::new(tr("about.acknowledgements_summary"))
            .control(acks_toggle)
            .build(ui, theme)?,
    ];
    if acks_open {
        for (id, title, detail, btn, action) in ACKNOWLEDGEMENTS {
            let button = Button::new(tr(btn)).build(ui, theme, id, Message::Run(action))?;
            ack_rows.push(
                SettingRow::new(tr(title))
                    .detail(tr(detail))
                    .control(button)
                    .build(ui, theme)?,
            );
        }
        let b_skins = Button::new("skins").build(
            ui,
            theme,
            "msime-skins",
            Message::OpenLink("https://github.com/metasequoiaime/msime-skins".into()),
        )?;
        let b_dicts = Button::new("dicts").build(
            ui,
            theme,
            "msime-dicts",
            Message::OpenLink("https://github.com/metasequoiaime/msime-dictionary".into()),
        )?;
        let b_plugins = Button::new("plugins").build(
            ui,
            theme,
            "msime-plugins",
            Message::OpenLink("https://github.com/metasequoiaime/msime-plugins".into()),
        )?;
        let b_cloud = Button::new("cloud").build(
            ui,
            theme,
            "msime-cloud",
            Message::OpenLink("https://github.com/metasequoiaime/msime-cloud".into()),
        )?;
        let msime_links = ui.scene().node(
            Style {
                flex_direction: FlexDirection::Row,
                gap: page.gap(6.0),
                ..Style::default()
            },
            Visual::Group,
            &[b_skins, b_dicts, b_plugins, b_cloud],
        )?;
        ack_rows.push(
            SettingRow::new("MSIME Repos")
                .control(msime_links)
                .build(ui, theme)?,
        );
    }
    out.push(group(ui, theme, &ack_rows)?);

    let open = page.settings.sources_open;
    let toggle_button = Button::new(if open {
        tr("about.collapse")
    } else {
        tr("about.expand")
    })
    .build(ui, theme, "sources", Message::ToggleSources)?;
    let mut rows = vec![
        SettingRow::new(tr("about.sources"))
            .control(toggle_button)
            .build(ui, theme)?,
    ];
    if open {
        for (title, text) in SOURCES {
            rows.push(note(ui, page, Some(tr(title)), tr(text))?);
        }
    }
    out.push(section_title(ui, theme, tr("about.section_sources"))?);
    out.push(group(ui, theme, &rows)?);

    out.push(section_title(ui, theme, tr("about.section_privacy"))?);
    let privacy = note(ui, page, None, tr("about.privacy"))?;
    out.push(group(ui, theme, &[privacy])?);

    let ver = version_label();
    let available_label = page
        .settings
        .update
        .available(update)
        .map_or("当前未发现新版".to_owned(), |f| {
            format!("发现 v{}", f.version)
        });
    let has_update = page.settings.update.available(update).is_some();
    let theme_name = page.settings.config.general.theme.clone();
    let appearance_label = match page
        .settings
        .config
        .general
        .settings_appearance
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "light" => "浅色",
        "dark" => "深色",
        _ => "跟随系统",
    };
    let about_body = vec![
        status_row(ui, page, "当前版本", &format!("v{ver}"), true)?,
        status_row(ui, page, tr("about.channel"), update.channel.label(), false)?,
        status_row(ui, page, "更新状态", &available_label, has_update)?,
        status_row(
            ui,
            page,
            tr("about.auto_check"),
            if update.check { "开" } else { "关" },
            update.check,
        )?,
        status_row(ui, page, "候选框主题", &theme_name, false)?,
        status_row(ui, page, "设置窗外观", appearance_label, false)?,
        badge_wrap(
            ui,
            page,
            &[
                (if cfg!(windows) { "Windows" } else { "Other OS" }, false),
                (
                    if yiime_platform::dirs::portable_root().is_some() {
                        "便携模式"
                    } else {
                        "标准目录"
                    },
                    yiime_platform::dirs::portable_root().is_some(),
                ),
            ],
        )?,
        note_box(
            ui,
            page,
            "设置窗外观与候选框主题完全解耦；本地数据与隐私说明见左侧各分组。",
        )?,
    ];
    let right = vec![side_card(
        ui,
        page,
        "版本与环境摘要",
        Some(&format!("v{ver}")),
        &about_body,
    )?];
    finish_dual(ui, page, out, right)
}

/// logo、「逸码」、版本，右边官网与 GitHub。
fn header(ui: &mut Ui<Message>, page: &Page) -> Result<NodeId, RenderError> {
    let theme = &page.theme;
    let mut brand = Vec::new();
    if let Some(logo) = page.settings.active_logo() {
        let height = page.px(44.0);
        let (width, natural) = logo.size();
        brand.push(ui.scene().node(
            Style {
                size: Size {
                    width: Dimension::length(height * width / natural),
                    height: Dimension::length(height),
                },
                ..Style::default()
            },
            Visual::Box(BoxPaint {
                fill: Some(Fill::Svg {
                    image: Arc::clone(logo),
                    slice: None,
                    px_per_unit: height / natural,
                }),
                border: None,
                radius: 0.0,
            }),
            &[],
        )?);
    }
    let font = FontSpec {
        weight: FontWeight(700),
        family: page.settings.serif,
        ..FontSpec::new(22.0, 30.0)
    };
    let name = ui.scene().node(
        Style::default(),
        Visual::Text {
            text: tr("common.app_name").to_owned(),
            style: TextStyle::new(font.scaled(page.scale), 22.0, theme.colors.text, 1.0),
        },
        &[],
    )?;
    let version = ui.scene().node(
        Style::default(),
        Visual::Text {
            text: tr_args("about.version", &[("version", &version_label())]),
            style: theme.text(theme.small, 400, theme.colors.secondary),
        },
        &[],
    )?;
    let titles = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Column,
            gap: page.gap(2.0),
            ..Style::default()
        },
        Visual::Group,
        &[name, version],
    )?;
    brand.push(titles);
    let brand = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            gap: page.gap(14.0),
            flex_grow: 1.0,
            ..Style::default()
        },
        Visual::Group,
        &brand,
    )?;
    let github = Button::new(tr("about.github")).build(
        ui,
        theme,
        "about-github",
        Message::Run(Action::OpenRepository),
    )?;
    ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            padding: Rect {
                left: LengthPercentage::length(page.px(4.0)),
                right: LengthPercentage::length(page.px(4.0)),
                top: LengthPercentage::length(page.px(4.0)),
                bottom: LengthPercentage::length(page.px(8.0)),
            },
            ..Style::default()
        },
        Visual::Group,
        &[brand, github],
    )
}

/// 卡片里的一段文字，可带一个小标题。
fn note(
    ui: &mut Ui<Message>,
    page: &Page,
    title: Option<&str>,
    text: &str,
) -> Result<NodeId, RenderError> {
    let theme = &page.theme;
    let mut children = Vec::new();
    if let Some(title) = title {
        children.push(ui.scene().node(
            Style::default(),
            Visual::Text {
                text: title.to_owned(),
                style: theme.text(theme.font.size, 500, theme.colors.text),
            },
            &[],
        )?);
    }
    children.push(paragraph(ui, theme, text, None)?);
    let space = LengthPercentage::length(page.px(12.0));
    ui.scene().node(
        Style {
            flex_direction: FlexDirection::Column,
            gap: page.gap(4.0),
            padding: Rect {
                top: space,
                bottom: space,
                left: LengthPercentage::length(0.0),
                right: LengthPercentage::length(0.0),
            },
            ..Style::default()
        },
        Visual::Group,
        &children,
    )
}

/// 更新日志的一条是官网与 GitHub 用的行内 Markdown，这里只能画纯文字：去掉加粗和反引号，链接只留文字。
fn plain_note(markdown: &str) -> String {
    let mut text = String::with_capacity(markdown.len());
    let mut rest = markdown;
    while let Some(c) = rest.chars().next() {
        if let Some(after) = rest.strip_prefix("**") {
            rest = after;
            continue;
        }
        if c == '`' {
            rest = &rest[1..];
            continue;
        }
        if c == '['
            && let Some(close) = rest.find(']')
            && rest[close..].starts_with("](")
            && let Some(end) = rest[close..].find(')')
        {
            text.push_str(&rest[1..close]);
            rest = &rest[close + end + 1..];
            continue;
        }
        text.push(c);
        rest = &rest[c.len_utf8()..];
    }
    text
}

#[cfg(test)]
mod tests {
    use super::plain_note;

    /// 加粗、反引号、链接的记号去掉，文字与 `#123` 这类编号原样留下；反引号里的 `*` 不当加粗。
    #[test]
    fn notes_are_shown_without_markdown_marks() {
        assert_eq!(
            plain_note("**安全更新**：输入法只认自己这一端（#699）"),
            "安全更新：输入法只认自己这一端（#699）"
        );
        assert_eq!(
            plain_note("`[apps] english_candidates_off` 里 `*` 结尾的条目"),
            "[apps] english_candidates_off 里 * 结尾的条目"
        );
        assert_eq!(
            plain_note("投稿到 [YiIME-themes](https://github.com/Peng52050/YiIME) 仓库"),
            "投稿到 YiIME-themes 仓库"
        );
        assert_eq!(
            plain_note("`[apps]` 和 [说明](https://example.com)"),
            "[apps] 和 说明"
        );
    }
}
