//! 「输入」页顶部常驻「当前方案」总览卡（`WBC.10`）。

use bamboo_slip::taffy::{AlignItems, FlexDirection, FlexWrap, NodeId, Style};
use bamboo_slip::{Button, RenderError, SettingRow, Ui, Visual, group};
use yiime_core::CodeInputMode;
use yiime_platform::Scheme;

use crate::i18n::{tr, tr_args};
use crate::message::Message;
use crate::view::Page;
use crate::view::parts::controls::switch;
use crate::view::parts::menus::scheme_options;

pub(super) fn render(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let config = &page.settings.config;
    let general = &config.general;
    let scheme = general.scheme();
    let code_id = general.code();

    let phonetic_label = if scheme == Scheme::Off {
        None
    } else {
        let opts = scheme_options(page);
        let target = general.custom_shuangpin();
        let label = match target {
            Some(id) => opts.iter().find(|(_, k)| *k == id).map_or_else(
                || tr_args("input.missing", &[("id", &id)]),
                |(l, _)| l.clone(),
            ),
            None => opts
                .iter()
                .find(|(_, k)| *k == scheme.key())
                .map_or_else(|| scheme.label().to_owned(), |(l, _)| l.clone()),
        };
        Some(label)
    };

    let (code_label, code_mode) = match &code_id {
        None => (None, CodeInputMode::Auto),
        Some(id) => {
            let entry = page
                .settings
                .library
                .code_schemes
                .iter()
                .find(|e| e.id == *id)
                .map(|e| e.clone().with_rules(config.code_rules(id)));
            match entry {
                Some(e) => (Some(e.label), e.input_mode),
                None => (
                    Some(tr_args("input.missing", &[("id", &id)])),
                    CodeInputMode::Auto,
                ),
            }
        }
    };

    let category = match (&phonetic_label, &code_label) {
        (Some(_), Some(_)) => tr("input.overview_mixed"),
        (None, Some(_)) if code_mode.is_ding_family() => tr("input.tab_ding"),
        (None, Some(_)) => tr("input.tab_fixed"),
        _ => tr("input.tab_phonetic"),
    };

    let mut summary = match (phonetic_label, code_label) {
        (Some(p), Some(c)) => format!("{p} + {c}"),
        (Some(p), None) => p,
        (None, Some(c)) => c,
        (None, None) => tr("common.off").to_owned(),
    };
    summary.push_str(&format!("  ·  {category}"));
    if let Some(report) = &page.settings.scheme_health {
        summary.push_str(&format!("  ·  词库 {} 份", report.dict_files.len()));
    }
    let extra_keys = if code_id.is_some() {
        page.settings
            .library
            .code_schemes
            .iter()
            .find(|e| code_id.as_deref() == Some(e.id.as_str()))
            .map(|e| {
                let rules = config.code_rules(&e.id);
                let mut seen = Vec::new();
                for ch in rules
                    .ding_major_keys
                    .as_deref()
                    .unwrap_or("")
                    .chars()
                    .chain(rules.ding_minor_keys.as_deref().unwrap_or("").chars())
                {
                    if !ch.is_ascii_alphabetic() && ch.is_ascii_graphic() && !seen.contains(&ch) {
                        seen.push(ch);
                    }
                }
                seen.len().min(yiime_core::MAX_EXTRA_CODE_KEYS)
            })
            .unwrap_or(0)
    } else {
        0
    };
    let used_keys = 26 + extra_keys;
    let punct_tag = if general.punct_commits {
        match general.punct_commit_policy() {
            yiime_core::PunctCommitPolicy::SmartCommit => "L5 智能顶字",
            yiime_core::PunctCommitPolicy::AlwaysCommit => "L5 始终顶字",
            yiime_core::PunctCommitPolicy::RawFallback => "L5 原样直输",
        }
    } else {
        "L5 原样直输"
    };
    summary.push_str(&format!(
        "  ·  已用键位 {used_keys}/{}（26+{extra_keys}/{}）  ·  {punct_tag}",
        yiime_core::MAX_ENCODING_KEYS,
        yiime_core::MAX_EXTRA_CODE_KEYS
    ));

    let mixed_on = general.mixed_enabled;
    let mixed_toggle = switch(page, mixed_on).build(
        ui,
        theme,
        "overview-mixed-toggle",
        Message::set("general", "mixed_enabled", !mixed_on),
    )?;
    let open_btn = Button::new(tr("dictionaries.scheme_open")).build(
        ui,
        theme,
        "overview-open-schemes-dir",
        Message::OpenSchemesDir,
    )?;
    let reload_btn = Button::new(tr("input.scheme_reload")).build(
        ui,
        theme,
        "overview-reload-schemes",
        Message::ApplyAndReloadSchemes,
    )?;
    let controls = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            align_items: AlignItems::CENTER,
            gap: page.gap(8.0),
            ..Style::default()
        },
        Visual::Group,
        &[mixed_toggle, open_btn, reload_btn],
    )?;

    let row = SettingRow::new(&format!("{}：{}", tr("input.overview_title"), summary))
        .info(tr("input.overview_mixed_info"))
        .control(controls)
        .build(ui, theme)?;
    Ok(vec![group(ui, theme, &[row])?])
}
