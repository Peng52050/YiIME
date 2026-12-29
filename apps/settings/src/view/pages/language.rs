//! 「中英文」页：英文模式（开关、切换键、默认英文与按应用记住、英文候选、Shift + 字母），标点与中西文空格，悬浮状态条。

use bamboo_slip::taffy::{FlexDirection, NodeId, Style};
use bamboo_slip::{
    Branch, Button, Checkbox, RenderError, SettingRow, TextField, Ui, Visual, group, section_title,
};
use yiime_platform::language_queue::{HantVariant, InputLanguage};
use yiime_platform::{
    BadgeStyle, DEFAULT_ENGLISH_CANDIDATES_ON, PopupIconStyle, ShiftLetter, StatusModeIcon,
    SwitchKey, ThirdInputMethod, ToastPosition,
};

use crate::i18n::tr;
use crate::message::{FieldId, Message, Popup};
use crate::support::{Feature, Platform};
use crate::view::Page;
use crate::view::parts::actions::with_notice;
use crate::view::parts::branch::{branch, nested};
use crate::view::parts::controls::{choice, percent_slider, select, switch, toggle, toggle_info};
use crate::view::parts::dual_pane::{badge_wrap, finish_dual, note_box, side_card, status_row};
use crate::view::parts::menus::third_input_label;

/// 全角 / 半角两档，配置里是布尔。
const WIDTHS: [bool; 2] = [true, false];

/// 「保持半角的符号」输入框的宽度（点）：放得下十来个符号。
const SYMBOLS_WIDTH: f32 = 120.0;

pub fn language(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let config = &page.settings.config;
    let general = &config.general;
    let (sub_tab, sub_bar) = crate::view::content::page_subtabs(
        ui,
        page,
        crate::page_id::PageId::Language,
        "language-tab",
        &["语言与中英切换", "标点与配对", "状态条与切换提示"],
    )?;
    let show_all = sub_bar.is_none();
    let mut out = Vec::new();

    if show_all || sub_tab == 0 {
        out.push(section_title(ui, theme, tr("language.section_queue"))?);
        let queue_rows = language_queue_rows(ui, page)?;
        out.push(group(ui, theme, &queue_rows)?);
    }

    let english_mode = toggle_info(
        ui,
        page,
        tr("language.english_mode"),
        Some(tr("language.english_mode_info")),
        ("general", "english_mode"),
        general.english_mode,
        false,
    )?;
    let mut rows = vec![branch(ui, page, "english-mode", english_mode, |ui| {
        english_mode_children(ui, page)
    })?];
    let third = general.double_shift_input;
    let third_names: Vec<&str> = ThirdInputMethod::ALL
        .iter()
        .map(|method| third_input_label(*method))
        .collect();
    let third_input = select(
        ui,
        page,
        Popup::ThirdInput,
        (third_input_label(third), &third_names),
        140.0,
        false,
    )?;
    rows.push(Branch::leaf(
        SettingRow::new(tr("language.double_shift_input"))
            .control(third_input)
            .build(ui, theme)?,
    ));
    let shift = choice(
        ui,
        page,
        "shift-letter",
        &ShiftLetter::ALL,
        general.shift_letter,
        ShiftLetter::label,
        |value| Message::set("general", "shift_letter", value.key()),
    )?;
    rows.push(Branch::leaf(
        SettingRow::new(tr("language.shift_letter"))
            .info(tr("language.shift_letter_info"))
            .control(shift)
            .build(ui, theme)?,
    ));
    if show_all || sub_tab == 0 {
        out.push(section_title(ui, theme, tr("language.section_english"))?);
        out.push(nested(ui, page, rows)?);
    }

    let windows_symbols = Platform::CURRENT == Platform::Windows;
    if show_all || sub_tab == 1 {
        out.push(section_title(
            ui,
            theme,
            tr(if windows_symbols {
                "language.symbols_combined"
            } else {
                "language.section_punctuation"
            }),
        )?);
        if windows_symbols {
            out.push(section_title(ui, theme, tr("language.symbols_direct"))?);
        }
    }

    let chinese = choice(
        ui,
        page,
        "full-width",
        &WIDTHS,
        general.full_width_punctuation,
        width_label,
        |value| Message::set("general", "full_width_punctuation", value),
    )?;
    let mut rows = vec![Branch::leaf(
        SettingRow::new(tr("language.chinese_punctuation"))
            .control(chinese)
            .build(ui, theme)?,
    )];
    if Feature::EnglishPunctuation.here() {
        let english = choice(
            ui,
            page,
            "english-full-width",
            &[false, true],
            general.english_full_width_punctuation,
            width_label,
            |value| Message::set("general", "english_full_width_punctuation", value),
        )?;
        rows.push(Branch::leaf(
            SettingRow::new(tr("language.english_punctuation"))
                .control(english)
                .build(ui, theme)?,
        ));
    }
    rows.push(Branch::leaf(half_width_symbols(ui, page)?));
    if Feature::EnglishPunctAfterAlnum.here() {
        rows.push(Branch::leaf(toggle_info(
            ui,
            page,
            tr("language.english_punct_after_alnum"),
            Some(tr("language.english_punct_after_alnum_info")),
            ("general", "english_punct_after_alnum"),
            general.english_punct_after_alnum,
            false,
        )?));
    }
    rows.push(Branch::leaf(toggle_info(
        ui,
        page,
        tr("language.punct_commits"),
        Some(tr("language.punct_commits_info")),
        ("general", "punct_commits"),
        general.punct_commits,
        false,
    )?));
    if Feature::PairPunctuation.here() {
        let pair = toggle_info(
            ui,
            page,
            tr("language.pair_punctuation"),
            Some(tr("language.pair_punctuation_info")),
            ("general", "pair_punctuation"),
            general.pair_punctuation,
            false,
        )?;
        rows.push(branch(ui, page, "pair", pair, |ui| {
            let mut sub = vec![toggle_info(
                ui,
                page,
                tr("language.english_pair_punctuation"),
                Some(tr("language.english_pair_punctuation_info")),
                ("general", "english_pair_punctuation"),
                general.english_pair_punctuation,
                !general.pair_punctuation,
            )?];
            for (fid, title, info, ph) in [
                (
                    FieldId::PairDisabled,
                    tr("language.pair_disabled"),
                    tr("language.pair_disabled_info"),
                    "( [",
                ),
                (
                    FieldId::PairCustom,
                    tr("language.pair_custom"),
                    tr("language.pair_custom_info"),
                    "《|》 「|」",
                ),
            ] {
                if let Some(edit) = page.settings.fields.get(&fid) {
                    let input = TextField::new(edit).placeholder(ph).width(180.0).build(
                        ui,
                        theme,
                        ("field", fid),
                        move |edit| Message::Edit(fid, edit),
                        Some(Message::Commit(fid)),
                        Some(Message::Cancel(fid)),
                    )?;
                    sub.push(
                        SettingRow::new(title)
                            .info(info)
                            .control(input)
                            .build(ui, theme)?,
                    );
                }
            }
            Ok(sub)
        })?);
        for row in punctuation_editor(ui, page, windows_symbols)? {
            rows.push(Branch::leaf(row));
        }
    }
    if Feature::AutoSpace.here() {
        rows.push(Branch::leaf(toggle_info(
            ui,
            page,
            tr("language.auto_space"),
            Some(tr("language.auto_space_info")),
            ("general", "auto_space"),
            general.auto_space,
            false,
        )?));
    }
    if show_all || sub_tab == 1 {
        out.push(nested(ui, page, rows)?);
    }

    if Feature::StatusBar.here() {
        let status = toggle(
            ui,
            page,
            tr("language.status_bar"),
            ("status_bar", "enabled"),
            config.status_bar.enabled,
        )?;
        let rows = vec![branch(ui, page, "status-bar", status, |ui| {
            let badge_style = choice(
                ui,
                page,
                "status-badge-style",
                &[BadgeStyle::Combined, BadgeStyle::Minimal],
                config.status_bar.badge_style,
                |s| match s {
                    BadgeStyle::Combined => tr("language.badge_combined"),
                    BadgeStyle::Minimal => tr("language.badge_minimal"),
                },
                |value| {
                    let key = match value {
                        BadgeStyle::Combined => "combined",
                        BadgeStyle::Minimal => "minimal",
                    };
                    Message::set("status_bar", "badge_style", key)
                },
            )?;
            Ok(vec![
                percent_slider(
                    ui,
                    page,
                    (tr("language.status_bar_size"), ("status_bar", "size")),
                    config.status_bar.size(),
                    (60.0, 150.0),
                    !config.status_bar.enabled,
                )?,
                SettingRow::new(tr("language.badge_style"))
                    .control(badge_style)
                    .build(ui, theme)?,
                {
                    let mode_icon = choice(
                        ui,
                        page,
                        "status-mode-icon",
                        &StatusModeIcon::ALL,
                        config.status_bar.mode_icon,
                        |m| match m {
                            StatusModeIcon::Off => tr("language.mode_icon_off"),
                            StatusModeIcon::Tint => tr("language.mode_icon_tint"),
                            StatusModeIcon::Original => tr("language.mode_icon_original"),
                        },
                        |value| Message::set("status_bar", "mode_icon", value.key()),
                    )?;
                    SettingRow::new(tr("language.mode_icon"))
                        .info(tr("language.mode_icon_info"))
                        .control(mode_icon)
                        .build(ui, theme)?
                },
            ])
        })?];
        let taskbar_badge_row = toggle_info(
            ui,
            page,
            tr("language.taskbar_scheme_badge"),
            Some(tr("language.taskbar_scheme_badge_info")),
            ("status_bar", "taskbar_scheme_badge"),
            config.status_bar.taskbar_scheme_badge,
            false,
        )?;
        let tray_row = toggle_info(
            ui,
            page,
            tr("language.tray_icon"),
            Some(tr("language.tray_icon_info")),
            ("status_bar", "tray_icon"),
            config.status_bar.tray_icon,
            false,
        )?;
        if show_all || sub_tab == 2 {
            out.push(section_title(ui, theme, tr("language.section_status_bar"))?);
            let mut status_rows = rows;
            status_rows.push(Branch::leaf(taskbar_badge_row));
            status_rows.push(Branch::leaf(tray_row));
            out.push(nested(ui, page, status_rows)?);
            out.extend(transient_popup_card(ui, page)?);
        }
    }
    if Feature::MenubarIndicator.here() && (show_all || sub_tab == 2) {
        let indicator = toggle_info(
            ui,
            page,
            tr("language.menubar_indicator"),
            Some(tr("language.menubar_indicator_info")),
            ("general", "menubar_indicator"),
            general.menubar_indicator,
            false,
        )?;
        out.push(section_title(ui, theme, tr("language.section_menubar"))?);
        out.push(group(ui, theme, &[indicator])?);
    }

    let tp = &config.transient_popup;
    let active_scheme_label = config
        .general
        .code()
        .and_then(|id| {
            page.settings
                .library
                .code_schemes
                .iter()
                .find(|e| e.id == id)
                .map(|e| e.label.clone())
        })
        .unwrap_or_else(|| config.general.scheme().label().to_owned());
    let pos_label = match tp.toast_position {
        ToastPosition::Cursor => tr("language.popup_pos_cursor"),
        ToastPosition::Caret => tr("language.popup_pos_caret"),
    };
    let icon_style_label = match tp.icon_style {
        PopupIconStyle::Original => tr("language.popup_style_original"),
        PopupIconStyle::ThemeTint => tr("language.popup_style_tint"),
        PopupIconStyle::ThemeText => tr("language.popup_style_text"),
    };
    let preview_state = match page.settings.popup_preview.map(|(k, _)| k) {
        Some(crate::message::PopupPreviewKind::Icon) => "正在预览中英文图标",
        Some(crate::message::PopupPreviewKind::Scheme) => "正在预览方案提示",
        None => "空闲（点击左侧预览触发）",
    };
    let lang_body = vec![
        crate::view::cq::toast_pill(
            ui,
            page,
            &format!("[中] {active_scheme_label}"),
            if config.general.code().is_some() {
                "形码 / 混输"
            } else {
                "音码"
            },
        )?,
        status_row(ui, page, "当前方案", &active_scheme_label, true)?,
        status_row(
            ui,
            page,
            tr("language.english_mode"),
            if general.english_mode { "开" } else { "关" },
            general.english_mode,
        )?,
        status_row(
            ui,
            page,
            tr("language.chinese_punctuation"),
            width_label(general.full_width_punctuation),
            false,
        )?,
        status_row(
            ui,
            page,
            tr("language.status_bar"),
            if config.status_bar.enabled {
                "开"
            } else {
                "关"
            },
            config.status_bar.enabled,
        )?,
        status_row(ui, page, tr("language.popup_position"), pos_label, false)?,
        status_row(
            ui,
            page,
            tr("language.popup_icon_style"),
            icon_style_label,
            false,
        )?,
        status_row(ui, page, "当前提示预览", preview_state, false)?,
        badge_wrap(
            ui,
            page,
            &[
                (
                    if tp.show_mode_icon {
                        "中英图标：开"
                    } else {
                        "中英图标：关"
                    },
                    tp.show_mode_icon,
                ),
                (
                    if tp.show_scheme_toast {
                        "方案提示：开"
                    } else {
                        "方案提示：关"
                    },
                    tp.show_scheme_toast,
                ),
                (
                    if tp.reduce_motion {
                        "减少动画：开"
                    } else {
                        "减少动画：关"
                    },
                    tp.reduce_motion,
                ),
            ],
        )?,
        note_box(
            ui,
            page,
            "关闭常驻悬浮状态条时，中英文与方案切换提示仍可独立显示；预览操作不会改变真实输入状态。",
        )?,
    ];
    let right = vec![side_card(
        ui,
        page,
        "切换提示与语言概览",
        Some(if config.status_bar.enabled {
            "状态条开"
        } else {
            "独立提示"
        }),
        &lang_body,
    )?];
    let dual = finish_dual(ui, page, out, right)?;
    if let Some(bar) = sub_bar {
        let tip = crate::view::cq::tip_footer(
            ui,
            page,
            "关闭悬浮状态条后，中/英图标与方案切换胶囊仍通过独立瞬态弹窗正常显示。",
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

fn input_lang_label(lang: InputLanguage) -> &'static str {
    match lang {
        InputLanguage::ZhHans => tr("language.queue_zh_hans"),
        InputLanguage::En => tr("language.queue_en"),
        InputLanguage::ZhHant => tr("language.queue_zh_hant"),
        InputLanguage::Yue => tr("language.queue_yue"),
        InputLanguage::Vi => tr("language.queue_vi"),
    }
}

/// 有序多语言轮换队列：启用顺序决定轻按 `Shift` 的轮换顺序，至少保留 1 项。
fn language_queue_rows(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let queue = &page.settings.config.general.language_queue;
    let enabled = &queue.enabled;
    let mut ordered: Vec<(InputLanguage, Option<usize>)> = enabled
        .iter()
        .enumerate()
        .map(|(idx, &lang)| (lang, Some(idx)))
        .collect();
    for lang in InputLanguage::ALL {
        if !enabled.contains(&lang) {
            ordered.push((lang, None));
        }
    }
    let mut rows = Vec::with_capacity(ordered.len() + 1);
    for (lang, pos) in ordered {
        let is_on = pos.is_some();
        let mut next_enabled: Vec<String> = enabled.iter().map(|l| l.key().to_owned()).collect();
        if is_on {
            next_enabled.retain(|k| k != lang.key());
        } else {
            next_enabled.push(lang.key().to_owned());
        }
        let toggle_btn = Button::new(tr(if is_on {
            "scheme_favorites.btn_enabled"
        } else {
            "scheme_favorites.btn_enable"
        }))
        .disabled(is_on && enabled.len() <= 1)
        .build(
            ui,
            theme,
            ("lang-queue-toggle", lang.key().to_owned()),
            Message::SetList("general.language_queue", "enabled", next_enabled),
        )?;
        let mut controls = Vec::with_capacity(3);
        if let Some(idx) = pos {
            let mut up_vec = enabled.clone();
            if idx > 0 {
                up_vec.swap(idx - 1, idx);
            }
            let up_btn = Button::new("↑").disabled(idx == 0).build(
                ui,
                theme,
                ("lang-queue-up", lang.key().to_owned()),
                Message::SetList(
                    "general.language_queue",
                    "enabled",
                    up_vec.iter().map(|l| l.key().to_owned()).collect(),
                ),
            )?;
            let mut down_vec = enabled.clone();
            if idx + 1 < down_vec.len() {
                down_vec.swap(idx, idx + 1);
            }
            let down_btn = Button::new("↓").disabled(idx + 1 >= enabled.len()).build(
                ui,
                theme,
                ("lang-queue-down", lang.key().to_owned()),
                Message::SetList(
                    "general.language_queue",
                    "enabled",
                    down_vec.iter().map(|l| l.key().to_owned()).collect(),
                ),
            )?;
            controls.push(up_btn);
            controls.push(down_btn);
        }
        controls.push(toggle_btn);
        let row_ctrl = ui.scene().node(
            Style {
                flex_direction: FlexDirection::Row,
                gap: page.gap(6.0),
                ..Style::default()
            },
            Visual::Group,
            &controls,
        )?;
        let detail = if let Some(idx) = pos {
            format!("#{} · {}", idx + 1, lang.default_badge())
        } else {
            lang.default_badge().to_owned()
        };
        rows.push(
            SettingRow::new(input_lang_label(lang))
                .detail(&detail)
                .control(row_ctrl)
                .build(ui, theme)?,
        );
    }
    let hant_variant = choice(
        ui,
        page,
        "lang-queue-hant-variant",
        &[HantVariant::Taiwan, HantVariant::HongKong],
        queue.hant_variant,
        |v| match v {
            HantVariant::Taiwan => tr("language.hant_taiwan"),
            HantVariant::HongKong => tr("language.hant_hongkong"),
        },
        |value| {
            let key = match value {
                HantVariant::Taiwan => "taiwan",
                HantVariant::HongKong => "hongkong",
            };
            Message::set("general.language_queue", "hant_variant", key)
        },
    )?;
    rows.push(
        SettingRow::new(tr("language.hant_variant"))
            .info(tr("language.section_queue_info"))
            .control(hant_variant)
            .build(ui, theme)?,
    );
    Ok(rows)
}

fn punctuation_editor(
    ui: &mut Ui<Message>,
    page: &Page,
    combined: bool,
) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let open = Button::new(tr("language.rime_open")).build(
        ui,
        theme,
        "rime-punctuation-open",
        Message::OpenRimePunctuation,
    )?;
    let clear_rime = crate::view::parts::actions::clear_button(
        ui,
        page,
        crate::message::ClearTarget::RimePunctuation,
    )?;
    let rime_controls = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            gap: page.gap(8.0),
            ..Style::default()
        },
        Visual::Group,
        &[open, clear_rime],
    )?;
    let mut content = vec![
        bamboo_slip::paragraph(
            ui,
            theme,
            tr("language.symbols_priority_hint"),
            Some(theme.colors.accent),
        )?,
        with_notice(
            ui,
            page,
            SettingRow::new(tr("language.rime_heading"))
                .detail(tr("language.rime_info"))
                .stacked()
                .control(rime_controls),
            "rime-punctuation",
        )?,
    ];
    if let Some(edit) = &page.settings.rime_punctuation_editor {
        content.push(
            TextField::new(edit)
                .placeholder("full_shape:")
                .rows(6)
                .max_rows(12)
                .build(
                    ui,
                    theme,
                    "rime-punctuation-editor",
                    Message::EditRimePunctuation,
                    None,
                    Some(Message::CloseRimePunctuation),
                )?,
        );
        let mut buttons = Vec::new();
        if !combined {
            buttons.push(Button::new(tr("language.rime_choose")).build(
                ui,
                theme,
                "rime-punctuation-browse",
                Message::ChooseRimePunctuation,
            )?);
        }
        buttons.push(Button::new(tr("language.rime_save")).build(
            ui,
            theme,
            "rime-punctuation-save",
            Message::SaveRimePunctuation,
        )?);
        buttons.push(Button::new(tr("language.rime_close")).build(
            ui,
            theme,
            "rime-punctuation-close",
            Message::CloseRimePunctuation,
        )?);
        content.push(bamboo_slip::paragraph(
            ui,
            theme,
            tr(if combined {
                "language.symbols_paste_info"
            } else {
                "language.rime_choose_info"
            }),
            None,
        )?);
        content.push(bamboo_slip::toolbar(ui, theme, &buttons)?);
    }
    Ok(content)
}

/// `05/05` 独立「鼠标旁切换提示」控制卡（`WBY.5`，与常驻悬浮状态条彻底解耦）。
fn transient_popup_card(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let config = &page.settings.config;
    let tp = &config.transient_popup;

    // 1. 悬浮状态条（仅管桌面常驻工具条）
    let floating_bar = toggle_info(
        ui,
        page,
        tr("language.popup_floating_bar"),
        Some(tr("language.popup_floating_bar_info")),
        ("status_bar", "enabled"),
        config.status_bar.enabled,
        false,
    )?;

    // 2. 中英文图标（0.8s）+ 无副作用预览图标
    let preview_icon_btn = Button::new(tr("language.popup_preview_icon_btn")).build(
        ui,
        theme,
        "popup-preview-icon",
        Message::PreviewPopupIcon,
    )?;
    let icon_sw = switch(page, tp.show_mode_icon).build(
        ui,
        theme,
        "popup-show-mode-icon",
        Message::set("transient_popup", "show_mode_icon", !tp.show_mode_icon),
    )?;
    let icon_ctrls = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: bamboo_slip::taffy::AlignItems::CENTER,
            gap: page.gap(8.0),
            ..Style::default()
        },
        Visual::Group,
        &[preview_icon_btn, icon_sw],
    )?;
    let mode_icon_row = SettingRow::new(tr("language.popup_mode_icon"))
        .info(tr("language.popup_mode_icon_info"))
        .control(icon_ctrls)
        .build(ui, theme)?;

    // 3. 方案名称与类型（1.8s）+ 无副作用预览方案
    let preview_scheme_btn = Button::new(tr("language.popup_preview_scheme_btn")).build(
        ui,
        theme,
        "popup-preview-scheme",
        Message::PreviewPopupScheme,
    )?;
    let scheme_sw = switch(page, tp.show_scheme_toast).build(
        ui,
        theme,
        "popup-show-scheme-toast",
        Message::set(
            "transient_popup",
            "show_scheme_toast",
            !tp.show_scheme_toast,
        ),
    )?;
    let scheme_ctrls = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: bamboo_slip::taffy::AlignItems::CENTER,
            gap: page.gap(8.0),
            ..Style::default()
        },
        Visual::Group,
        &[preview_scheme_btn, scheme_sw],
    )?;
    let scheme_toast_row = SettingRow::new(tr("language.popup_scheme_toast"))
        .info(tr("language.popup_scheme_toast_info"))
        .control(scheme_ctrls)
        .build(ui, theme)?;

    // 4. 提示位置（鼠标旁 / 输入光标旁）
    let pos_ctrl = choice(
        ui,
        page,
        "popup-toast-position",
        &ToastPosition::ALL,
        tp.toast_position,
        |p| match p {
            ToastPosition::Cursor => tr("language.popup_pos_cursor"),
            ToastPosition::Caret => tr("language.popup_pos_caret"),
        },
        |p| Message::set("transient_popup", "toast_position", p.key()),
    )?;
    let pos_row = SettingRow::new(tr("language.popup_position"))
        .control(pos_ctrl)
        .build(ui, theme)?;

    // 5. 图标样式（原始图标 / 随主题着色 / 主题文字）
    let style_ctrl = choice(
        ui,
        page,
        "popup-icon-style",
        &PopupIconStyle::ALL,
        tp.icon_style,
        |s| match s {
            PopupIconStyle::Original => tr("language.popup_style_original"),
            PopupIconStyle::ThemeTint => tr("language.popup_style_tint"),
            PopupIconStyle::ThemeText => tr("language.popup_style_text"),
        },
        |s| Message::set("transient_popup", "icon_style", s.key()),
    )?;
    let style_row = SettingRow::new(tr("language.popup_icon_style"))
        .control(style_ctrl)
        .build(ui, theme)?;

    // 6. 减少动画
    let reduce_motion_row = toggle_info(
        ui,
        page,
        tr("language.popup_reduce_motion"),
        Some(tr("language.popup_reduce_motion_info")),
        ("transient_popup", "reduce_motion"),
        tp.reduce_motion,
        false,
    )?;

    let mut rows = vec![
        floating_bar,
        mode_icon_row,
        scheme_toast_row,
        pos_row,
        style_row,
        reduce_motion_row,
    ];

    // 实时无副作用预览胶囊（关闭悬浮条或候选框隐藏时仍可即时查看，不改变真实输入态）
    let active_preview = page.settings.popup_preview.map(|(kind, _)| kind);
    if let Some(kind) = active_preview {
        let preview_text = match kind {
            crate::message::PopupPreviewKind::Icon => tr("language.popup_sample_icon").to_owned(),
            crate::message::PopupPreviewKind::Scheme => config
                .general
                .code()
                .and_then(|id| {
                    page.settings
                        .library
                        .code_schemes
                        .iter()
                        .find(|e| e.id == id)
                        .map(|e| {
                            (
                                id,
                                e.label.clone(),
                                e.clone().with_rules(config.code_rules(&e.id)).input_mode,
                            )
                        })
                })
                .map(|(id, label, mode)| {
                    format!(
                        "[{}] {}  {}",
                        tr("language.popup_sample_cn"),
                        label,
                        super::input::active_code_mode_badge(&id, mode)
                    )
                })
                .unwrap_or_else(|| {
                    let s = config.general.scheme();
                    format!(
                        "[{}] {}  {}",
                        tr("language.popup_sample_cn"),
                        s.label(),
                        tr("input.tab_phonetic")
                    )
                }),
        };
        let capsule_text = ui.scene().node(
            Style::default(),
            Visual::Text {
                text: preview_text,
                style: theme.text(theme.font.size, 600, theme.colors.chip_text),
            },
            &[],
        )?;
        let capsule = ui.scene().node(
            Style {
                padding: bamboo_slip::taffy::Rect {
                    left: bamboo_slip::taffy::LengthPercentage::length(page.px(12.0)),
                    right: bamboo_slip::taffy::LengthPercentage::length(page.px(12.0)),
                    top: bamboo_slip::taffy::LengthPercentage::length(page.px(6.0)),
                    bottom: bamboo_slip::taffy::LengthPercentage::length(page.px(6.0)),
                },
                ..Style::default()
            },
            Visual::Box(bamboo_slip::BoxPaint {
                fill: Some(bamboo_slip::Fill::Solid(theme.colors.chip)),
                border: Some((page.px(1.0), theme.colors.accent)),
                radius: page.px(999.0),
            }),
            &[capsule_text],
        )?;
        rows.push(with_notice(
            ui,
            page,
            SettingRow::new(tr("language.popup_preview_active"))
                .detail(tr("language.popup_preview_hint"))
                .control(capsule),
            "transient_popup",
        )?);
    } else {
        rows.push(with_notice(
            ui,
            page,
            SettingRow::new(tr("language.popup_preview_hint")),
            "transient_popup",
        )?);
    }

    Ok(vec![
        section_title(ui, theme, tr("language.section_transient_popup"))?,
        group(ui, theme, &rows)?,
    ])
}

/// 「英文模式」开关下面的细项：切换键、默认英文与按应用记、英文模式也给候选（下面挂「只在写字的应用里给」）。
fn english_mode_children(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let config = &page.settings.config;
    let general = &config.general;
    let mut rows = Vec::new();
    if Feature::SwitchKeys.here() {
        rows.push(switch_keys(ui, page)?);
    }
    let requires_shift = Platform::CURRENT.mode_policy_requires_shift();
    let mode_policy_disabled =
        !general.english_mode || (requires_shift && !config.shortcut.switch_mode.shift);
    if Feature::DefaultEnglish.here() {
        rows.push(toggle_info(
            ui,
            page,
            tr("language.default_english"),
            Some(if requires_shift {
                tr("language.default_english_info_shift")
            } else if Feature::RememberModePerApp.here() {
                tr("language.default_english_info")
            } else {
                tr("language.default_english_info_new_window")
            }),
            ("general", "default_english"),
            general.default_english,
            mode_policy_disabled,
        )?);
    }
    if Feature::RememberModePerApp.here() {
        rows.push(toggle_info(
            ui,
            page,
            tr("language.remember_per_app"),
            Some(if requires_shift {
                tr("language.remember_per_app_info_shift")
            } else {
                tr("language.remember_per_app_info")
            }),
            ("general", "remember_mode_per_app"),
            general.remember_mode_per_app,
            mode_policy_disabled,
        )?);
    }
    let only_in_apps = !config.apps.english_candidates_everywhere();
    let apps = if only_in_apps {
        vec!["*".to_owned()]
    } else {
        DEFAULT_ENGLISH_CANDIDATES_ON
            .iter()
            .map(|&app| app.to_owned())
            .collect()
    };
    let only = Checkbox::new(only_in_apps, tr("language.english_only_in_apps"))
        .disabled(!general.english_candidates)
        .build(
            ui,
            theme,
            "english-only-in-apps",
            Message::SetList("apps", "english_candidates_on", apps),
        )?;
    let switch = switch(page, general.english_candidates).build(
        ui,
        theme,
        "english-candidates",
        Message::set("general", "english_candidates", !general.english_candidates),
    )?;
    rows.push(
        SettingRow::new(tr("language.english_candidates"))
            .info(tr("language.english_candidates_info"))
            .control(switch)
            .below(only)
            .build(ui, theme)?,
    );
    Ok(rows)
}

fn width_label(full: bool) -> &'static str {
    if full {
        tr("language.full_width")
    } else {
        tr("language.half_width")
    }
}

/// 中英切换键可以多选，一个都不勾就只剩按钮能切；最后一个是 Windows 自己的 Ctrl + Space，改的是系统设置。
/// macOS 只有单击 Shift 一项，勾上后 Caps Lock 只管大小写。
fn switch_keys(ui: &mut Ui<Message>, page: &Page) -> Result<NodeId, RenderError> {
    let keys = page.settings.config.shortcut.switch_mode;
    let combos = Feature::SwitchKeyCombos.here();
    let mut boxes = Vec::new();
    for key in SwitchKey::ALL {
        if !combos && key != SwitchKey::Shift {
            continue;
        }
        let on = keys.contains(key);
        let values = keys
            .with(key, !on)
            .config_values()
            .into_iter()
            .map(str::to_owned)
            .collect();
        boxes.push(Checkbox::new(on, key.label()).build(
            ui,
            &page.theme,
            ("switch-key", key.key()),
            Message::SetList("shortcut", "switch_mode", values),
        )?);
    }
    if Feature::SystemCtrlSpace.here() {
        let system = page.settings.ctrl_space;
        boxes.push(
            Checkbox::new(system, tr("language.system_ctrl_space")).build(
                ui,
                &page.theme,
                "switch-key-system",
                Message::SystemCtrlSpace(!system),
            )?,
        );
    }
    let column = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Column,
            align_items: bamboo_slip::taffy::AlignItems::FLEX_START,
            gap: page.gap(8.0),
            ..Style::default()
        },
        Visual::Group,
        &boxes,
    )?;
    with_notice(
        ui,
        page,
        // 能多选时不写说明（自明）；只有 Caps Lock 一项时说清它管什么
        if combos {
            SettingRow::new(tr("language.switch_keys"))
        } else {
            SettingRow::new(tr("language.switch_keys")).info(tr("language.switch_keys_caps"))
        }
        .control(column),
        "switch-keys",
    )
}

/// 中文标点开着也保持半角的符号（#893）：几个符号连写，失焦或回车存。
fn half_width_symbols(ui: &mut Ui<Message>, page: &Page) -> Result<NodeId, RenderError> {
    let id = FieldId::HalfWidthSymbols;
    let row = SettingRow::new(tr("language.half_width_symbols"))
        .info(tr("language.half_width_symbols_info"));
    let Some(edit) = page.settings.fields.get(&id) else {
        return row.build(ui, &page.theme);
    };
    let input = TextField::new(edit)
        .placeholder("`")
        .width(SYMBOLS_WIDTH)
        .build(
            ui,
            &page.theme,
            ("field", id),
            move |edit| Message::Edit(id, edit),
            Some(Message::Commit(id)),
            Some(Message::Cancel(id)),
        )?;
    row.control(input).build(ui, &page.theme)
}
