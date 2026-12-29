//! 「剪贴板与实验」页：逸码剪贴板（总开关没开时下面几项灰掉）。

use bamboo_slip::taffy::NodeId;
use bamboo_slip::{
    Button, Look, RenderError, SettingRow, Ui, group, paragraph, section_title, toolbar,
};
use yiime_platform::{CLIPBOARD_HISTORY_LIMITS, ClipboardEdge};

use crate::i18n::tr;
use crate::message::Message;
use crate::shortcut::Shortcut;
use crate::support::Feature;
use crate::system::action::Action;
use crate::view::Page;
use crate::view::pages::shortcuts::recorder;
use crate::view::parts::actions::with_notice;
use crate::view::parts::controls::{pick, switch, toggle_info};
use crate::view::parts::dual_pane::{badge_wrap, finish_dual, note_box, side_card, status_row};
use crate::view::parts::lists::with_actions;

pub fn experimental(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let mut out = Vec::new();
    if Feature::Clipboard.here() {
        out.push(section_title(ui, theme, tr("experimental.clipboard"))?);
        out.extend(clipboard(ui, page)?);
    }
    out.extend(super::wave_bw::render(ui, page)?);

    let clip = &page.settings.config.clipboard;
    let wb = &page.settings.config.wave_bw;
    let exp_body = vec![
        status_row(
            ui,
            page,
            tr("experimental.clipboard_enabled"),
            if clip.enabled { "开" } else { "关" },
            clip.enabled,
        )?,
        status_row(
            ui,
            page,
            tr("experimental.clipboard_edge"),
            edge_label(clip.edge),
            false,
        )?,
        status_row(
            ui,
            page,
            tr("experimental.clipboard_limit"),
            &format!("{} 条", clip.history_limit),
            false,
        )?,
        status_row(
            ui,
            page,
            tr("experimental.clipboard_excluded"),
            &format!("{} 个程序", clip.excluded_apps.len()),
            false,
        )?,
        status_row(
            ui,
            page,
            "长输入音节阈值",
            &format!("{} 音节", wb.long_input_syllables),
            false,
        )?,
        status_row(
            ui,
            page,
            "展示整句数量",
            &format!("{} 条", wb.shown_sentences),
            false,
        )?,
        status_row(
            ui,
            page,
            "注释字重",
            &wb.annotation_font_weight.to_string(),
            false,
        )?,
        badge_wrap(
            ui,
            page,
            &[
                (
                    if clip.paused {
                        "剪贴板已暂停"
                    } else {
                        "剪贴板监听中"
                    },
                    clip.enabled && !clip.paused,
                ),
                (
                    if clip.sync_enabled {
                        "云同步：开"
                    } else {
                        "云同步：关"
                    },
                    clip.sync_enabled,
                ),
            ],
        )?,
        note_box(
            ui,
            page,
            "此栏汇总剪贴板监听状态与 Wave BW 增量参数，调整左侧任意项后立即刷新。",
        )?,
    ];
    let right = vec![side_card(
        ui,
        page,
        "剪贴板与实验摘要",
        Some(if clip.enabled {
            "已启用"
        } else {
            "未启用"
        }),
        &exp_body,
    )?];
    finish_dual(ui, page, out, right)
}

fn edge_label(edge: ClipboardEdge) -> &'static str {
    match edge {
        ClipboardEdge::Top => tr("experimental.edge_top"),
        ClipboardEdge::Bottom => tr("experimental.edge_bottom"),
        ClipboardEdge::Left => tr("experimental.edge_left"),
        ClipboardEdge::Right => tr("experimental.edge_right"),
    }
}

/// 逸码剪贴板：设置一张卡片，后面跟「不记录这些程序」一节。
fn clipboard(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let config = &page.settings.config.clipboard;
    let on = config.enabled;
    let switch = switch(page, on).build(
        ui,
        theme,
        "clipboard-enabled",
        Message::set("clipboard", "enabled", !on),
    )?;
    let enabled = SettingRow::new(tr("experimental.clipboard_enabled"))
        .detail(tr("experimental.clipboard_description"))
        .control(switch)
        .build(ui, theme)?;
    let hotkey = recorder(
        ui,
        page,
        Shortcut::Clipboard,
        Some(tr("experimental.clipboard_hotkey_info")),
        !on,
    )?;
    let labels = ClipboardEdge::ALL.map(edge_label);
    let selected = ClipboardEdge::ALL
        .iter()
        .position(|edge| *edge == config.edge)
        .unwrap_or(0);
    let edges = pick(
        ui,
        page,
        "clipboard-edge",
        (&labels, selected),
        !on,
        |index| Message::set("clipboard", "edge", ClipboardEdge::ALL[index].key()),
    )?;
    let edge = SettingRow::new(tr("experimental.clipboard_edge"))
        .control(edges)
        .build(ui, theme)?;
    let limits: Vec<String> = CLIPBOARD_HISTORY_LIMITS
        .iter()
        .map(|limit| limit.to_string())
        .collect();
    let limit_labels: Vec<&str> = limits.iter().map(String::as_str).collect();
    let limit_index = CLIPBOARD_HISTORY_LIMITS
        .iter()
        .position(|limit| *limit == config.history_limit)
        .unwrap_or(2);
    let limit = pick(
        ui,
        page,
        "clipboard-limit",
        (&limit_labels, limit_index),
        !on,
        |index| {
            Message::set(
                "clipboard",
                "history_limit",
                i64::from(CLIPBOARD_HISTORY_LIMITS[index]),
            )
        },
    )?;
    let limit = SettingRow::new(tr("experimental.clipboard_limit"))
        .info(tr("experimental.clipboard_limit_info"))
        .control(limit)
        .build(ui, theme)?;
    let paused = toggle_info(
        ui,
        page,
        tr("experimental.clipboard_paused"),
        Some(tr("experimental.clipboard_paused_info")),
        ("clipboard", "paused"),
        config.paused,
        !on,
    )?;
    let sync = toggle_info(
        ui,
        page,
        tr("experimental.clipboard_sync"),
        Some(tr("experimental.clipboard_sync_info")),
        ("clipboard", "sync_enabled"),
        config.sync_enabled,
        !on,
    )?;
    let neon = toggle_info(
        ui,
        page,
        tr("experimental.clipboard_neon"),
        Some(tr("experimental.clipboard_neon_info")),
        ("clipboard", "sync_neon"),
        config.sync_neon,
        !on || !config.sync_enabled,
    )?;
    let mut rows = vec![enabled, hotkey, edge, limit, paused, sync, neon];
    // 总开关关着也能清：关掉之后想把留下的历史删了，是最常见的情况
    let armed = page.settings.armed == Some(Action::ClearClipboard);
    let mut clear = Button::new(if armed {
        tr("experimental.clipboard_clear_confirm")
    } else {
        tr("experimental.clipboard_clear")
    });
    if armed {
        clear = clear.primary();
    }
    let clear = clear.build(
        ui,
        theme,
        "clipboard-clear",
        Message::Run(Action::ClearClipboard),
    )?;
    rows.push(with_notice(
        ui,
        page,
        SettingRow::new(tr("experimental.clipboard_history")).control(clear),
        Action::ClearClipboard.slot(),
    )?);
    let mut out = vec![group(ui, theme, &rows)?];
    out.extend(excluded_apps(ui, page, on)?);
    Ok(out)
}

/// 不记录的程序：自成一节，标题下一行说明，再是加过的程序，一个一行带「移除」。
/// 竹青把「添加程序」放在说明右边；照系统设置画时它是列表最上面的一行（[`with_actions`]）。
fn excluded_apps(ui: &mut Ui<Message>, page: &Page, on: bool) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let config = &page.settings.config.clipboard;
    let mut out = vec![section_title(
        ui,
        theme,
        tr("experimental.clipboard_excluded"),
    )?];
    let note = paragraph(ui, theme, tr("experimental.clipboard_excluded_info"), None)?;
    let add = Button::new(tr("experimental.clipboard_add_app"))
        .disabled(!on)
        .build(ui, theme, "clipboard-add-app", Message::ExcludeClipboardApp)?;
    let mut rows = Vec::new();
    for app in &config.excluded_apps {
        let kept: Vec<String> = config
            .excluded_apps
            .iter()
            .filter(|other| *other != app)
            .cloned()
            .collect();
        let remove = Button::new(tr("experimental.clipboard_remove_app"))
            .disabled(!on)
            .build(
                ui,
                theme,
                ("clipboard-remove-app", app.as_str()),
                Message::SetList("clipboard", "excluded_apps", kept),
            )?;
        rows.push(SettingRow::new(app).control(remove).build(ui, theme)?);
    }
    if theme.look == Look::Plain {
        out.push(toolbar(ui, theme, &[note, add])?);
        if !rows.is_empty() {
            out.push(group(ui, theme, &rows)?);
        }
        return Ok(out);
    }
    out.push(note);
    let action = SettingRow::new(tr("experimental.clipboard_apps"))
        .control(add)
        .build(ui, theme)?;
    let rows = with_actions(rows, vec![action]);
    out.push(group(ui, theme, &rows)?);
    Ok(out)
}
