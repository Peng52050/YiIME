//! 「输入 → 定长类」三码 / 四码 / 五码定长与按码表满码规则（零顶功噪音，`WBC.10`）。

use bamboo_slip::taffy::NodeId;
use bamboo_slip::{Branch, Button, RenderError, SettingRow, Ui, section_title};
use yiime_core::{CodeInputMode, EmptyCodeAction};
use yiime_platform::{KeyHintMode, Scheme, code_schemes};

use crate::i18n::{tr, tr_args};
use crate::message::{InputTab, Message, Popup};
use crate::support::Feature;
use crate::view::Page;
use crate::view::parts::branch::{branch, nested};
use crate::view::parts::controls::{percent_slider, pick, select, switch};
use crate::view::parts::menus::code_options;

pub(super) fn render(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let general = &page.settings.config.general;
    let mut rows = Vec::new();
    if Feature::Schemes.here() {
        rows.push(code(ui, page)?);
    }
    let roots = general.code().as_deref() == Some(code_schemes::WUBI86);
    if roots && Feature::KeyHint.here() {
        rows.push(key_hint(ui, page)?);
    }
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    Ok(vec![
        section_title(ui, theme, tr("input.tab_fixed"))?,
        nested(ui, page, rows)?,
    ])
}

fn code(ui: &mut Ui<Message>, page: &Page) -> Result<Branch, RenderError> {
    let config = &page.settings.config;
    let general = &config.general;
    let schemes = &page.settings.library.code_schemes;
    let code = general.code();
    let current = match &code {
        None => tr("common.off").to_owned(),
        Some(id) => schemes.iter().find(|entry| entry.id == *id).map_or_else(
            || tr_args("input.missing", &[("id", &id)]),
            |entry| entry.label.clone(),
        ),
    };
    let options = code_options(page);
    let names: Vec<&str> = options.iter().map(|(label, _)| label.as_str()).collect();
    let control = select(ui, page, Popup::Code, (&current, &names), 220.0, false)?;
    let head = SettingRow::new(tr("input.code"))
        .info(tr("input.code_info"))
        .control(control)
        .build(ui, &page.theme)?;
    let entry = code.as_ref().and_then(|id| {
        let rules = config.code_rules(id);
        schemes
            .iter()
            .find(|entry| entry.id == *id)
            .map(|entry| entry.clone().with_rules(rules))
    });
    let Some(entry) = entry else {
        return Ok(Branch::leaf(head));
    };
    let (auto_key, top_key, auto_on, top_on) = if general.scheme() == Scheme::Off {
        ("auto_commit", "top", entry.auto_commit, entry.top)
    } else {
        (
            "mixed_auto_commit",
            "mixed_top",
            entry.mixed_auto_commit,
            entry.mixed_top,
        )
    };
    branch(ui, page, "fixed-code", head, |ui| {
        let mode_labels = [
            tr("input.code_mode_auto"),
            tr("input.code_mode_fixed3"),
            tr("input.code_mode_fixed4"),
            tr("input.code_mode_fixed5"),
        ];
        let mode_sel = match entry.input_mode {
            CodeInputMode::Fixed3 => 1,
            CodeInputMode::Fixed4 => 2,
            CodeInputMode::Fixed5 => 3,
            _ => 0,
        };
        let mode_ctrl = pick(
            ui,
            page,
            "fixed-code-mode",
            (&mode_labels, mode_sel),
            false,
            |idx| {
                let v = match idx {
                    1 => "fixed_3",
                    2 => "fixed_4",
                    3 => "fixed_5",
                    _ => "auto",
                };
                Message::SetCodeRuleStr("mode", v)
            },
        )?;
        let jump_ding = Button::new(tr("input.jump_to_ding")).build(
            ui,
            &page.theme,
            "fixed-jump-ding",
            Message::InputTab(InputTab::Ding),
        )?;
        let mut children = vec![
            SettingRow::new(tr("input.code_mode_title"))
                .info(tr("input.code_mode_info"))
                .control(mode_ctrl)
                .build(ui, &page.theme)?,
            code_rule(ui, page, auto_key, auto_on)?,
            code_rule(ui, page, top_key, top_on)?,
        ];
        children.extend(single_code_rows(ui, page, &entry)?);
        if general.scheme() == Scheme::Off {
            let empty_labels = [
                tr("input.empty_action_keep"),
                tr("input.empty_action_clear"),
                tr("input.empty_action_block"),
                tr("input.empty_action_commit_prev"),
            ];
            let empty_sel = match entry.empty_action {
                EmptyCodeAction::Clear => 1,
                EmptyCodeAction::Block => 2,
                EmptyCodeAction::CommitPrev => 3,
                EmptyCodeAction::Keep => 0,
            };
            let empty_ctrl = pick(
                ui,
                page,
                "fixed-code-empty-action",
                (&empty_labels, empty_sel),
                false,
                |idx| {
                    let v = match idx {
                        1 => "clear",
                        2 => "block",
                        3 => "commit_prev",
                        _ => "keep",
                    };
                    Message::SetCodeRuleStr("empty_action", v)
                },
            )?;
            children.push(
                SettingRow::new(tr("input.empty_action_title"))
                    .info(tr("input.empty_action_info"))
                    .control(empty_ctrl)
                    .build(ui, &page.theme)?,
            );
            if entry.empty_action == EmptyCodeAction::Keep {
                children.push(code_rule(ui, page, "clear_on_empty", entry.clear_on_empty)?);
            }
            if matches!(
                entry.input_mode,
                CodeInputMode::Fixed3 | CodeInputMode::Fixed4 | CodeInputMode::Fixed5
            ) {
                children.push(code_rule(
                    ui,
                    page,
                    "fixed_closed_loop_top",
                    entry.fixed_closed_loop_top,
                )?);
            }
        }
        children.push(code_rule(ui, page, "show_code", entry.show_code)?);
        children.push(
            SettingRow::new(tr("input.tab_ding"))
                .control(jump_ding)
                .build(ui, &page.theme)?,
        );
        Ok(children)
    })
}

/// 键位提示（双拼键位、五笔字根图）：什么时候弹出、键盘大小、窗口透明度（关着时后两项不能调）。
pub(super) fn key_hint(ui: &mut Ui<Message>, page: &Page) -> Result<Branch, RenderError> {
    let theme = &page.theme;
    let general = &page.settings.config.general;
    let names: Vec<&str> = KeyHintMode::ALL.iter().map(|mode| mode.label()).collect();
    let control = select(
        ui,
        page,
        Popup::KeyHint,
        (general.key_hint.label(), &names),
        120.0,
        false,
    )?;
    let mode = SettingRow::new(tr("input.key_hint"))
        .info(tr("input.key_hint_info"))
        .control(control)
        .build(ui, theme)?;
    let off = general.key_hint == KeyHintMode::Off;
    branch(ui, page, "key-hint", mode, |ui| {
        let size = percent_slider(
            ui,
            page,
            (tr("input.key_hint_size"), ("general", "key_hint_size")),
            general.key_hint_size(),
            (60.0, 150.0),
            off,
        )?;
        let opacity = percent_slider(
            ui,
            page,
            (
                tr("input.key_hint_opacity"),
                ("general", "key_hint_opacity"),
            ),
            general.key_hint_opacity(),
            (30.0, 100.0),
            off,
        )?;
        Ok(vec![size, opacity])
    })
}

pub(super) fn code_rule(
    ui: &mut Ui<Message>,
    page: &Page,
    key: &'static str,
    on: bool,
) -> Result<NodeId, RenderError> {
    let switch = switch(page, on).build(
        ui,
        &page.theme,
        ("fixed-code", key),
        Message::SetCodeRule(key, !on),
    )?;
    let (title, info) = match key {
        "mixed_auto_commit" => (
            "input.mixed_auto_commit",
            Some("input.mixed_auto_commit_info"),
        ),
        "mixed_top" => ("input.mixed_top", Some("input.mixed_top_info")),
        "clear_on_empty" => ("input.clear_on_empty", Some("input.clear_on_empty_info")),
        "fixed_closed_loop_top" => (
            "input.fixed_closed_loop_top",
            Some("input.fixed_closed_loop_top_info"),
        ),
        "show_code" => ("input.show_code", Some("input.show_code_info")),
        "auto_commit" => ("input.auto_commit", None),
        _ => ("input.top", None),
    };
    let mut row = SettingRow::new(tr(title)).control(switch);
    if let Some(info) = info {
        row = row.info(tr(info));
    }
    row.build(ui, &page.theme)
}

fn single_code_rows(
    ui: &mut Ui<Message>,
    page: &Page,
    entry: &code_schemes::CodeSchemeEntry,
) -> Result<Vec<NodeId>, RenderError> {
    use crate::settings::SingleCodesAction;
    use code_schemes::SingleTable;
    let mut rows = Vec::new();
    for variant in [SingleTable::Primary, SingleTable::Fixed3] {
        if !variant.available(entry) {
            continue;
        }
        let label = match (entry.id.as_str(), variant) {
            ("yima_yi", SingleTable::Primary) => tr("single_codes.grand_42"),
            ("yima_yi_fixed3", SingleTable::Primary) => tr("single_codes.grand_fixed3"),
            (_, SingleTable::Fixed3) => tr("single_codes.grand_fixed3"),
            _ => tr("single_codes.title"),
        };
        let status = if variant.override_path(entry).is_some() {
            tr("single_codes.custom")
        } else {
            tr("single_codes.factory")
        };
        let details = format!("{status} {}", tr("single_codes.help"));
        for (index, (action, key)) in [
            (SingleCodesAction::Replace, "single_codes.replace"),
            (SingleCodesAction::Export, "single_codes.export"),
            (SingleCodesAction::Restore, "single_codes.restore"),
        ]
        .into_iter()
        .enumerate()
        {
            let key_id = format!("single-codes-{variant:?}-{index}");
            let button = Button::new(tr(key)).build(
                ui,
                &page.theme,
                &key_id,
                Message::ManageSingleCodes(entry.id.clone(), variant, action),
            )?;
            let mut row = SettingRow::new(if index == 0 { label } else { tr(key) }).control(button);
            if index == 0 {
                row = row.detail(&details).stacked();
            }
            rows.push(row.build(ui, &page.theme)?);
        }
    }
    if !rows.is_empty() {
        rows.push(crate::view::parts::actions::with_notice(
            ui,
            page,
            SettingRow::new(tr("single_codes.current")),
            "single_codes",
        )?);
    }
    Ok(rows)
}
