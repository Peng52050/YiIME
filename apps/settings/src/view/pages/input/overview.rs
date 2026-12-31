//! 「输入」页顶部唯一的『当前生效方案工作台』（`WBY.1`）。
//!
//! 收敛原概览页与音码页中重复的「当前方案」标题与重复操作按钮，提供：
//! - 统一主方案与生效子模式徽章（如 `形·42顶` / `形·三顶定` / `形·4码定长`）
//! - 明确的「音形混输」总开关与 `ShapePrimary` 三档对称混输策略
//! - 唯一的一组「打开方案目录」与「确定并重载」操作按钮
//! - 动态读取 `scheme_health` 快照（绝不硬编码样例状态）

use bamboo_slip::taffy::{AlignItems, FlexDirection, FlexWrap, JustifyContent, NodeId, Style};
use bamboo_slip::{BoxPaint, Button, Fill, RenderError, SettingRow, Ui, Visual, group};
use yiime_core::CodeInputMode;
use yiime_platform::{PrimarySchemeId, Scheme, ShapeMixTier};

use crate::i18n::{tr, tr_args};
use crate::message::Message;
use crate::view::Page;
use crate::view::parts::actions::with_notice;
use crate::view::parts::controls::{pick, switch};
use crate::view::parts::menus::scheme_options;

/// 根据形码方案 ID 与当前输入模式生成「活跃单一规则」展示徽章。
/// 列表中可展示多模式（如 `形·42顶/三顶定`），此处与切换提示仅突出当前生效的一种。
pub(crate) fn active_code_mode_badge(code_id: &str, mode: CodeInputMode) -> &'static str {
    if mode != CodeInputMode::Auto {
        return match mode {
            CodeInputMode::Fixed3 => "形·3码定长",
            CodeInputMode::Fixed4 => "形·4码定长",
            CodeInputMode::Fixed5 => "形·5码定长",
            CodeInputMode::DingSet => "形·顶功",
            CodeInputMode::DingSparse => "形·稀疏顶",
            CodeInputMode::DingNoPattern => "形·无格顶",
            CodeInputMode::Auto => "形码",
        };
    }
    if code_id == "yima_yi" {
        return "形·42顶";
    }
    if code_id == "yima_yi_fixed3" {
        return "形·三顶定";
    }
    if code_id == "yima" || code_id == "yima_v20" {
        return "形·2码顶";
    }
    if code_id == "yima_easy" {
        return "形·42顶";
    }
    if code_id == "yima_easy_fixed3" {
        return "形·3码定长";
    }
    if code_id == "wubi86" || code_id == "wubi98" {
        return "形·4码定长";
    }
    "形码"
}

pub(super) fn render(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let config = &page.settings.config;
    let general = &config.general;
    let scheme = general.scheme();
    let code_id = general.code();
    let primary = PrimarySchemeId::from_axes(general.scheme.as_str(), general.code.as_str());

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

    let badge_text = match (&phonetic_label, &code_label, &code_id) {
        (Some(_), Some(_), Some(id)) if general.mixed_enabled => {
            format!("混输 · {}", active_code_mode_badge(id, code_mode))
        }
        (Some(_), Some(_), _) => tr("input.overview_mixed").to_owned(),
        (None, Some(_), Some(id)) => active_code_mode_badge(id, code_mode).to_owned(),
        _ => tr("input.tab_phonetic").to_owned(),
    };

    let mut summary = match (&phonetic_label, &code_label) {
        (Some(p), Some(c)) => format!("{p} + {c}"),
        (Some(p), None) => p.clone(),
        (None, Some(c)) => c.clone(),
        (None, None) => tr("common.off").to_owned(),
    };
    if let Some(report) = &page.settings.scheme_health {
        summary.push_str(&format!(
            "  ·  {} {}",
            tr("input.overview_dicts_label"),
            report.dict_files.len()
        ));
    }

    let badge_text_node = ui.scene().node(
        Style::default(),
        Visual::Text {
            text: badge_text,
            style: theme.text(theme.small, 600, theme.colors.chip_text),
        },
        &[],
    )?;
    let badge_node = ui.scene().node(
        Style {
            padding: bamboo_slip::taffy::Rect {
                left: bamboo_slip::taffy::LengthPercentage::length(page.px(8.0)),
                right: bamboo_slip::taffy::LengthPercentage::length(page.px(8.0)),
                top: bamboo_slip::taffy::LengthPercentage::length(page.px(2.0)),
                bottom: bamboo_slip::taffy::LengthPercentage::length(page.px(2.0)),
            },
            ..Style::default()
        },
        Visual::Box(BoxPaint {
            fill: Some(Fill::Solid(theme.colors.chip)),
            border: None,
            radius: page.px(6.0),
        }),
        &[badge_text_node],
    )?;

    let extra_keys = if let Some(id) = code_id.as_deref() {
        let rules = config.code_rules(id);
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
    } else {
        0
    };
    let used_keys = 26 + extra_keys;
    let punct_tag = if general.punct_commits {
        match general.punct_commit_policy() {
            yiime_core::PunctCommitPolicy::SmartCommit => tr("input.overview_punct_smart"),
            yiime_core::PunctCommitPolicy::AlwaysCommit => tr("input.overview_punct_always"),
            yiime_core::PunctCommitPolicy::RawFallback => tr("input.overview_punct_raw"),
        }
    } else {
        tr("input.overview_punct_raw")
    };
    let detail_line = format!(
        "{summary}  ·  {} {used_keys}/{}  ·  {punct_tag}",
        tr("input.overview_keys_label"),
        yiime_core::MAX_ENCODING_KEYS,
    );

    let open_btn = Button::new(tr("dictionaries.scheme_open")).build(
        ui,
        theme,
        "overview-open-schemes-dir",
        Message::OpenSchemesDir,
    )?;
    let reload_btn = Button::new(tr("input.scheme_reload")).primary().build(
        ui,
        theme,
        "overview-reload-schemes",
        Message::ApplyAndReloadSchemes,
    )?;
    let actions = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            align_items: AlignItems::CENTER,
            gap: page.gap(8.0),
            ..Style::default()
        },
        Visual::Group,
        &[badge_node, open_btn, reload_btn],
    )?;

    let header_title = format!(
        "{}：{}",
        tr("input.overview_workbench_title"),
        primary.canonical_key()
    );
    let mut rows = vec![with_notice(
        ui,
        page,
        SettingRow::new(&header_title)
            .detail(&detail_line)
            .info(tr("input.overview_mixed_info"))
            .control(actions),
        "schemes_reload",
    )?];

    // 奕码双模直切子模式（列表显示双模式，工作台仅高亮当前生效的一种）
    if code_id.as_deref() == Some("yima_yi") {
        let sub_labels = [tr("input.submode_ding42"), tr("input.submode_fixed3")];
        let sub_idx = if code_mode == CodeInputMode::Fixed3 {
            1
        } else {
            0
        };
        let sub_ctrl = pick(
            ui,
            page,
            "overview-submode",
            (&sub_labels, sub_idx),
            false,
            |idx| Message::SetSchemeSubMode(if idx == 1 { "fixed_3" } else { "ding_set" }),
        )?;
        rows.push(
            SettingRow::new(tr("input.overview_submode_title"))
                .info(tr("input.overview_submode_info"))
                .control(sub_ctrl)
                .build(ui, theme)?,
        );
    }

    // 明确带标签的音形混输总开关 + ShapePrimary 三档对称混输策略
    let mixed_on = general.mixed_enabled;
    let mixed_toggle = switch(page, mixed_on).build(
        ui,
        theme,
        "overview-mixed-toggle",
        Message::set("general", "mixed_enabled", !mixed_on),
    )?;
    let mix_labels: Vec<&str> = ShapeMixTier::ALL
        .iter()
        .map(|t| match t {
            ShapeMixTier::Auto => tr("input.mix_tier_auto"),
            ShapeMixTier::Off => tr("common.off"),
            ShapeMixTier::Wubi => tr("input.mix_tier_wubi"),
            ShapeMixTier::YimaDing => tr("input.mix_tier_ding"),
            ShapeMixTier::CoEvolving => tr("input.mix_tier_coevolving"),
        })
        .collect();
    let mix_idx = ShapeMixTier::ALL
        .iter()
        .position(|t| *t == general.shape_mix_tier)
        .unwrap_or(0);
    let mix_ctrl = pick(
        ui,
        page,
        "overview-shape-mix-tier",
        (&mix_labels, mix_idx),
        !mixed_on,
        |idx| Message::set("general", "shape_mix_tier", ShapeMixTier::ALL[idx].key()),
    )?;
    let mix_row_ctrl = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            align_items: AlignItems::CENTER,
            justify_content: JustifyContent::FLEX_END,
            gap: page.gap(8.0),
            ..Style::default()
        },
        Visual::Group,
        &[mix_ctrl, mixed_toggle],
    )?;
    rows.push(
        SettingRow::new(tr("input.overview_mixed_label"))
            .info(tr("input.overview_mixed_tier_info"))
            .control(mix_row_ctrl)
            .build(ui, theme)?,
    );

    Ok(vec![group(ui, theme, &rows)?])
}
