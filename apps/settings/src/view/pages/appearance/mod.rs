//! 「外观」页：预览卡，外观（外观、主题），排布（排布、拼音显示位置），文字（渲染引擎、字体、两个字号、候选字粗细），动效。

mod color_tweaks;
mod cq_views;
pub mod studio;
mod themes;

use bamboo_slip::taffy::NodeId;
use bamboo_slip::{
    Branch, Button, Checkbox, Look, RenderError, SettingRow, Stepper, Ui, group, section_title,
};
use yiime_platform::{
    Appearance, CandidateRenderer, LayoutMode, PreeditMode, appearance_label, layout_mode_label,
    preedit_mode_label,
};

use crate::i18n::{tr, tr_args};
use crate::message::{Message, Popup, SizeKind};
use crate::support::Feature;
use crate::view::Page;
use crate::view::parts::actions::with_notice;
use crate::view::parts::branch::{branch, check_row, nested};
use crate::view::parts::controls::{choice, percent_slider, pick, select, toggle, toggle_info};

pub fn appearance(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    const TAB_LABELS: [&str; 5] = [
        "设置窗口",
        "候选主题",
        "布局与展开",
        "字体与材质",
        "主题工坊",
    ];
    let theme = &page.theme;
    let general = &page.settings.config.general;
    let tab = page
        .settings
        .page_tabs
        .get(&crate::page_id::PageId::Appearance)
        .copied()
        .unwrap_or(0)
        .min(TAB_LABELS.len() - 1);
    let tab_bar = if theme.look == Look::Fluent {
        Some(crate::view::content::underline_tabs(
            ui,
            page,
            "appearance-tab",
            &TAB_LABELS,
            tab,
            |idx| Message::PageTab(crate::page_id::PageId::Appearance, idx),
        )?)
    } else {
        None
    };
    // 建搜索索引时（`Page::expand_all`）把各 Tab 的行都建出来。
    let show_all = theme.look != Look::Fluent || page.expand_all;
    let mut out = Vec::new();
    if let Some(bar) = tab_bar {
        out.push(bar);
    }
    if !show_all && tab == 0 {
        out.extend(cq_views::window_tab(ui, page)?);
        return Ok(out);
    }
    if show_all || tab == 0 {
        out.push(themes::preview(ui, page)?);
        out.extend(settings_window_card(ui, page)?);
    }

    let appearance = choice(
        ui,
        page,
        "appearance",
        &Appearance::ALL,
        general.appearance(),
        appearance_label,
        |value| Message::set("general", "appearance", value.key()),
    )?;
    let appearance = SettingRow::new(tr("appearance.appearance"))
        .control(appearance)
        .build(ui, theme)?;
    let adaptive_backdrop = toggle_info(
        ui,
        page,
        tr("appearance.adaptive_backdrop"),
        Some(tr("appearance.adaptive_backdrop_info")),
        ("general", "adaptive_backdrop"),
        general.adaptive_backdrop,
        general.appearance() != Appearance::System,
    )?;
    let reset_btn = Button::new(tr("appearance.reset_theme_defaults_btn")).build(
        ui,
        theme,
        "reset-theme-defaults",
        Message::ResetThemeDefaults,
    )?;
    let reset_theme_defaults = SettingRow::new(tr("appearance.reset_theme_defaults"))
        .detail(tr("appearance.reset_theme_defaults_info"))
        .control(reset_btn)
        .build(ui, theme)?;
    let current_theme_name = page
        .settings
        .themes
        .themes()
        .iter()
        .find(|t| t.id() == general.theme_id())
        .map(|theme| themes::theme_name(theme).to_owned())
        .unwrap_or_else(|| general.theme_id().to_owned());
    let theme_count = page.settings.themes.themes().len();
    let import_theme = Button::new(tr("appearance.import_theme")).build(
        ui,
        theme,
        "import-theme",
        Message::ImportTheme,
    )?;
    let count = theme_count.to_string();
    let current = tr_args(
        "appearance.theme_current",
        &[("name", &current_theme_name), ("count", &count)],
    );
    let help = format!("{current} {}", tr("appearance.theme_import_help"));
    let themes_head = with_notice(
        ui,
        page,
        SettingRow::new(tr("appearance.theme"))
            .detail(&help)
            .stacked()
            .control(import_theme),
        "themes",
    )?;
    let themes_branch = branch(ui, page, "appearance-themes", themes_head, |ui| {
        let cards = themes::cards(ui, page)?;
        Ok(vec![cards])
    })?;
    let mut top_branches = vec![Branch::leaf(appearance), Branch::leaf(adaptive_backdrop)];
    let mut system_pair_rows = Vec::new();
    if general.appearance() == Appearance::System {
        let mut theme_ids: Vec<String> = vec![String::new()];
        let mut theme_labels: Vec<String> = vec![tr("common.follow_theme").to_owned()];
        for t in page.settings.themes.themes() {
            theme_ids.push(t.id().to_owned());
            theme_labels.push(themes::theme_name(t).to_owned());
        }
        let label_refs: Vec<&str> = theme_labels.iter().map(String::as_str).collect();
        let light_idx = theme_ids
            .iter()
            .position(|id| id == general.theme_light.trim())
            .unwrap_or(0);
        let light_ids = theme_ids.clone();
        let light_pick = pick(
            ui,
            page,
            "theme-light-pair",
            (&label_refs, light_idx),
            false,
            move |index| Message::set("general", "theme_light", light_ids[index].clone()),
        )?;
        let light_row = SettingRow::new(tr("appearance.theme_light"))
            .info(tr("appearance.theme_pair_info"))
            .control(light_pick)
            .build(ui, theme)?;
        if show_all || tab != 1 {
            top_branches.push(Branch::leaf(light_row));
        } else {
            system_pair_rows.push(light_row);
        }
        let dark_idx = theme_ids
            .iter()
            .position(|id| id == general.theme_dark.trim())
            .unwrap_or(0);
        let dark_ids = theme_ids;
        let dark_pick = pick(
            ui,
            page,
            "theme-dark-pair",
            (&label_refs, dark_idx),
            false,
            move |index| Message::set("general", "theme_dark", dark_ids[index].clone()),
        )?;
        let dark_row = SettingRow::new(tr("appearance.theme_dark"))
            .info(tr("appearance.theme_pair_info"))
            .control(dark_pick)
            .build(ui, theme)?;
        if show_all || tab != 1 {
            top_branches.push(Branch::leaf(dark_row));
        } else {
            system_pair_rows.push(dark_row);
        }
    }
    top_branches.push(Branch::leaf(reset_theme_defaults));
    top_branches.push(themes_branch);
    if !show_all && tab == 1 {
        let cards = themes::cards(ui, page)?;
        out.extend(cq_views::themes_tab(ui, page, cards)?);
        if !system_pair_rows.is_empty() {
            out.push(group(ui, theme, &system_pair_rows)?);
        }
        out.extend(color_tweaks::render(ui, page)?);
        return Ok(out);
    }
    if show_all || tab == 1 {
        out.push(section_title(ui, theme, tr("appearance.appearance"))?);
        out.push(nested(ui, page, top_branches)?);
        out.extend(color_tweaks::render(ui, page)?);
    }

    let layout = choice(
        ui,
        page,
        "layout",
        &LayoutMode::ALL,
        general.layout,
        layout_mode_label,
        |value| Message::set("general", "layout", value.key()),
    )?;
    // 竹青照旧把勾选挂在控件下面；系统设置外观是这一行的从属项，一项一行
    let layout_row = SettingRow::new(tr("appearance.layout")).control(layout);
    let any = Feature::HorizontalGrid.here()
        || Feature::VerticalReverseAbove.here()
        || Feature::GridPageKeys.here();
    let layout = if theme.look == Look::Plain || !any {
        let row = layout_checks(ui, page)?
            .into_iter()
            .fold(layout_row, |row, check| row.below(check));
        Branch::leaf(row.build(ui, theme)?)
    } else {
        let head = layout_row.build(ui, theme)?;
        branch(ui, page, "layout", head, |ui| {
            layout_checks(ui, page)?
                .into_iter()
                .map(|check| check_row(ui, page, check))
                .collect()
        })?
    };
    let preedit = choice(
        ui,
        page,
        "preedit",
        &PreeditMode::ALL,
        general.preedit,
        preedit_mode_label,
        |value| Message::set("general", "preedit", value.key()),
    )?;
    let preedit = SettingRow::new(tr("appearance.preedit"))
        .info(tr("appearance.preedit_info"))
        .control(preedit)
        .build(ui, theme)?;
    if show_all || tab == 2 {
        if !show_all {
            out.extend(cq_views::layout_tab(
                ui,
                page,
                general.renderer == CandidateRenderer::Yima,
            )?);
            return Ok(out);
        }
        out.push(section_title(ui, theme, tr("appearance.layout"))?);
        out.push(nested(ui, page, vec![layout, Branch::leaf(preedit)])?);
    }

    let own = general.renderer == CandidateRenderer::Yima;
    let high_contrast = themes::high_contrast(general.theme_id());
    let mut glass_rows = Vec::new();
    if Feature::GlassBackdrop.here() {
        glass_rows.push(toggle_info(
            ui,
            page,
            tr("appearance.glass_backdrop"),
            Some(tr("appearance.glass_backdrop_info")),
            ("general", "glass_backdrop"),
            general.glass_backdrop && !high_contrast,
            !own || high_contrast,
        )?);
    }
    if Feature::GlassOpacity.here() {
        glass_rows.push(percent_slider(
            ui,
            page,
            (tr("appearance.glass_opacity"), ("general", "glass_opacity")),
            general.glass_opacity_ratio(),
            (20.0, 95.0),
            !own || !general.glass_backdrop || high_contrast,
        )?);
        let native_pct = page
            .settings
            .theme(general.theme_id())
            .theme_surface_opacity_pct()
            .clamp(40, 100);
        let custom_pct = general.panel_opacity_pct();
        let shown_pct = custom_pct.unwrap_or(native_pct);
        let panel_label = format!("{shown_pct}%");
        let panel_slider = bamboo_slip::Slider::new(f32::from(shown_pct), 40.0, 100.0)
            .step(1.0)
            .label(&panel_label)
            .disabled(!own || high_contrast)
            .build(ui, &page.theme, "panel_opacity", |value| {
                Message::set("general", "panel_opacity", value.round() as i64)
            })?;
        let reset_panel = Button::new(tr("common.follow_theme"))
            .disabled(!own || high_contrast || custom_pct.is_none())
            .build(
                ui,
                &page.theme,
                "reset-panel-opacity",
                Message::set("general", "panel_opacity", 0_i64),
            )?;
        glass_rows.push(
            SettingRow::new(tr("appearance.panel_opacity"))
                .info(tr("appearance.panel_opacity_info"))
                .control(panel_slider)
                .below(reset_panel)
                .build(ui, theme)?,
        );
    }
    if Feature::CompactPanel.here() && (show_all || tab == 2) {
        let density_labels = [
            tr("appearance.density_comfortable"),
            tr("appearance.density_compact"),
            tr("appearance.density_ultra_compact"),
        ];
        let density_idx = match general.panel_density() {
            yiime_platform::PanelDensity::Comfortable => 0,
            yiime_platform::PanelDensity::Compact => 1,
            yiime_platform::PanelDensity::UltraCompact => 2,
        };
        let density_ctrl = bamboo_slip::Segmented::new(&density_labels, density_idx)
            .disabled(!own)
            .build(ui, theme, "panel-density", |index| {
                let key = match index {
                    0 => "comfortable",
                    2 => "ultra_compact",
                    _ => "compact",
                };
                Message::set("general", "panel_density", key.to_owned())
            })?;
        glass_rows.push(
            SettingRow::new(tr("appearance.panel_density"))
                .info(tr("appearance.compact_panel_info"))
                .control(density_ctrl)
                .build(ui, theme)?,
        );
        glass_rows.push(toggle_info(
            ui,
            page,
            tr("appearance.horizontal_candidate_first"),
            Some(tr("appearance.horizontal_candidate_first_info")),
            ("general", "horizontal_candidate_first"),
            general.horizontal_candidate_first,
            !own,
        )?);
        let radius = general.corner_radius.min(32);
        let radius_label = if radius == 0 {
            tr("common.follow_theme").to_owned()
        } else {
            format!("{radius} pt")
        };
        let radius_ctrl = Stepper::new(&radius_label)
            .limits(radius > 0, radius < 32)
            .disabled(!own)
            .build(
                ui,
                theme,
                "corner-radius",
                Message::set(
                    "general",
                    "corner_radius",
                    i64::from(radius.saturating_sub(2)),
                ),
                Message::set("general", "corner_radius", i64::from((radius + 2).min(32))),
            )?;
        glass_rows.push(
            SettingRow::new(tr("appearance.corner_radius"))
                .info(tr("appearance.corner_radius_info"))
                .control(radius_ctrl)
                .build(ui, theme)?,
        );
    }
    if (show_all || tab == 2 || tab == 3) && !glass_rows.is_empty() {
        out.push(section_title(ui, theme, tr("appearance.section_glass"))?);
        out.push(group(ui, theme, &glass_rows)?);
    }
    if !show_all && tab == 2 {
        out.push(crate::view::cq::tip_footer(
            ui,
            page,
            "候选面板透明度与圆角可按皮肤默认或自定义百分比独立调节。",
        )?);
        return Ok(out);
    }

    let renderer = choice(
        ui,
        page,
        "renderer",
        &CandidateRenderer::ALL,
        general.renderer,
        CandidateRenderer::label,
        |value| Message::set("general", "renderer", value.key()),
    )?;
    let renderer = SettingRow::new(tr("appearance.renderer"))
        .control(renderer)
        .build(ui, theme)?;
    // 字体与字号只对逸码渲染器生效
    let active_font = page.settings.config.active_font();
    let font_name = if active_font.is_empty() {
        tr("common.follow_theme")
    } else {
        active_font
    };
    let font = select(ui, page, Popup::Font, (font_name, &[]), 180.0, !own)?;
    let font = SettingRow::new(tr("appearance.font"))
        .control(font)
        .build(ui, theme)?;
    let candidate = size(ui, page, SizeKind::Candidate, own)?;
    let preset_17 = Button::new(tr("appearance.size_preset_compact"))
        .disabled(!own)
        .build(
            ui,
            theme,
            "size-preset-17",
            Message::set("general", "candidate_font_size", 17.0),
        )?;
    let preset_19 = Button::new(tr("appearance.size_preset_normal"))
        .disabled(!own)
        .build(
            ui,
            theme,
            "size-preset-19",
            Message::set("general", "candidate_font_size", 19.0),
        )?;
    let preset_22 = Button::new(tr("appearance.size_preset_large"))
        .disabled(!own)
        .build(
            ui,
            theme,
            "size-preset-22",
            Message::set("general", "candidate_font_size", 22.0),
        )?;
    let preset_bar = ui.scene().node(
        bamboo_slip::taffy::Style {
            flex_direction: bamboo_slip::taffy::FlexDirection::Row,
            gap: page.gap(8.0),
            ..bamboo_slip::taffy::Style::default()
        },
        bamboo_slip::Visual::Group,
        &[preset_17, preset_19, preset_22],
    )?;
    let candidate = SettingRow::new(tr("appearance.candidate_size"))
        .control(candidate)
        .below(preset_bar)
        .build(ui, theme)?;
    let annotation = size(ui, page, SizeKind::Annotation, own)?;
    let customized = general.candidate_font_size.get().is_some()
        || general.annotation_font_size.get().is_some()
        || general.candidate_font_weight().is_some();
    let reset = Button::new(tr("appearance.reset_sizes"))
        .disabled(!own || !customized)
        .build(ui, theme, "reset-sizes", Message::ResetSizes)?;
    let annotation = SettingRow::new(tr("appearance.annotation_size"))
        .control(annotation)
        .below(reset)
        .build(ui, theme)?;
    let mut rows = vec![renderer, font, candidate];
    if Feature::CandidateFontWeight.here() {
        let value = page.settings.weight();
        let weight = Stepper::new(&value.to_string())
            .limits(value > 100, value < 900)
            .disabled(!own)
            .build(
                ui,
                theme,
                "candidate-weight",
                Message::Weight(-1),
                Message::Weight(1),
            )?;
        rows.push(
            SettingRow::new(tr("appearance.candidate_weight"))
                .info(tr("appearance.candidate_weight_info"))
                .control(weight)
                .build(ui, theme)?,
        );
    }
    rows.push(annotation);
    if Feature::CandidateDiffHighlight.here() {
        rows.push(toggle_info(
            ui,
            page,
            tr("appearance.diff_highlight"),
            Some(tr("appearance.diff_highlight_info")),
            ("general", "candidate_diff_highlight"),
            general.candidate_diff_highlight,
            !own,
        )?);
    }
    let font_preview = crate::view::cq::font_stage_preview(
        ui,
        page,
        page.settings.size(SizeKind::Candidate),
        page.settings.size(SizeKind::Annotation),
        page.settings.weight(),
        font_name,
    )?;
    if show_all || tab == 3 {
        out.push(section_title(ui, theme, tr("appearance.section_text"))?);
        out.push(font_preview);
        out.push(group(ui, theme, &rows)?);
        out.push(crate::view::cq::tip_footer(
            ui,
            page,
            "候选透明度独立于设置窗口。字体缺失时给出回退名称。",
        )?);
    }

    let animations = toggle(
        ui,
        page,
        tr("appearance.animations"),
        ("general", "animations"),
        general.animations,
    )?;
    let mode_bubble = toggle_info(
        ui,
        page,
        tr("appearance.transient_mode_bubble"),
        Some(tr("appearance.transient_mode_bubble_info")),
        ("status_bar", "transient_mode_bubble"),
        page.settings.config.status_bar.transient_mode_bubble,
        false,
    )?;
    if show_all || tab == 3 {
        out.push(section_title(ui, theme, tr("appearance.section_motion"))?);
        out.push(group(ui, theme, &[animations, mode_bubble])?);
    }
    if !show_all && tab == 3 {
        return Ok(out);
    }
    if show_all {
        out.extend(color_tweaks::render(ui, page)?);
    }
    if show_all || tab == 4 {
        out.extend(studio::render(ui, page)?);
    }
    Ok(out)
}

/// `WBZ.3`「设置窗口界面」控制卡：四档玻璃态材质、35%–100% 实时防抖滑块、恢复默认、主题色调。
fn settings_window_card(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    use yiime_platform::{SettingsBackdrop, SettingsTint};
    let theme = &page.theme;
    let general = &page.settings.config.general;

    let mode_ctrl = choice(
        ui,
        page,
        "settings-backdrop-mode",
        &SettingsBackdrop::ALL,
        general.settings_backdrop,
        |m| match m {
            SettingsBackdrop::Acrylic => tr("appearance.backdrop_acrylic"),
            SettingsBackdrop::Mica => tr("appearance.backdrop_mica"),
            SettingsBackdrop::Translucent => tr("appearance.backdrop_translucent"),
            SettingsBackdrop::Solid => tr("appearance.backdrop_solid"),
        },
        |m| Message::set("general", "settings_backdrop", m.key()),
    )?;
    let requested = bamboo_slip::BackdropMode::parse(general.settings_backdrop.key());
    let effective = requested.resolve_effective();
    let mode_info = if effective != requested {
        tr("appearance.backdrop_fallback_solid")
    } else {
        tr("appearance.backdrop_info")
    };
    let mode_row = SettingRow::new(tr("appearance.backdrop_mode"))
        .info(mode_info)
        .control(mode_ctrl)
        .build(ui, theme)?;

    let opacity_pct = general.settings_opacity_for(page.settings.system_dark);
    let opacity_text = format!("{opacity_pct}%");
    let opacity_slider = bamboo_slip::Slider::new(
        f32::from(opacity_pct),
        f32::from(crate::view::palette::OPACITY_MIN_PCT),
        f32::from(crate::view::palette::OPACITY_MAX_PCT),
    )
    .step(1.0)
    .label(&opacity_text)
    .disabled(effective == bamboo_slip::BackdropMode::Solid)
    .build(ui, theme, "settings_opacity", |value| {
        Message::set("general", "settings_opacity", value.round() as i64)
    })?;
    let reset_btn = Button::new(tr("appearance.window_reset_btn")).build(
        ui,
        theme,
        "reset-settings-window",
        Message::ResetSettingsWindow,
    )?;
    let opacity_row = SettingRow::new(tr("appearance.settings_opacity"))
        .info(tr("appearance.settings_opacity_info"))
        .control(opacity_slider)
        .below(reset_btn)
        .build(ui, theme)?;

    let tint_ctrl = choice(
        ui,
        page,
        "settings-tint",
        &SettingsTint::ALL,
        general.settings_tint,
        |t| match t {
            SettingsTint::JadeGlass => tr("appearance.tint_jade_glass"),
            SettingsTint::SystemAccent => tr("appearance.tint_system_accent"),
        },
        |t| Message::set("general", "settings_tint", t.key()),
    )?;
    let tint_row = with_notice(
        ui,
        page,
        SettingRow::new(tr("appearance.settings_tint"))
            .info(tr("appearance.settings_tint_info"))
            .control(tint_ctrl),
        "settings_window",
    )?;

    Ok(vec![
        section_title(ui, theme, tr("appearance.section_settings_window"))?,
        group(ui, theme, &[mode_row, opacity_row, tint_row])?,
    ])
}

fn size(
    ui: &mut Ui<Message>,
    page: &Page,
    kind: SizeKind,
    enabled: bool,
) -> Result<NodeId, RenderError> {
    let value = page.settings.size(kind);
    let text = format!("{} pt", trim(value));
    let local = match kind {
        SizeKind::Candidate => "candidate-size",
        SizeKind::Annotation => "annotation-size",
    };
    Stepper::new(&text)
        .limits(value > 6.0, value < 72.0)
        .disabled(!enabled)
        .build(
            ui,
            &page.theme,
            local,
            Message::Size(kind, -1),
            Message::Size(kind, 1),
        )
}

/// 整数不带小数点，其余留一位。
fn trim(value: f32) -> String {
    if value.fract() == 0.0 {
        format!("{value:.0}")
    } else {
        format!("{value:.1}")
    }
}

/// 排布的几个勾选：横排展开成多行、竖排倒着排、翻页键也展开，按平台有哪几个。
fn layout_checks(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let general = &page.settings.config.general;
    let mut checks = Vec::new();
    if Feature::HorizontalGrid.here() {
        let grid = Checkbox::new(general.horizontal_grid, tr("appearance.horizontal_grid"))
            .disabled(general.layout != LayoutMode::Horizontal)
            .build(
                ui,
                theme,
                "grid",
                Message::set("general", "horizontal_grid", !general.horizontal_grid),
            )?;
        checks.push(grid);
        let vgrid = Checkbox::new(general.vertical_grid, tr("appearance.vertical_grid"))
            .disabled(general.layout != LayoutMode::Vertical)
            .build(
                ui,
                theme,
                "vertical-grid",
                Message::set("general", "vertical_grid", !general.vertical_grid),
            )?;
        checks.push(vgrid);
    }
    if Feature::VerticalReverseAbove.here() {
        let reverse = Checkbox::new(
            general.vertical_reverse_above,
            tr("appearance.reverse_above"),
        )
        .disabled(general.layout != LayoutMode::Vertical)
        .build(
            ui,
            theme,
            "reverse-above",
            Message::set(
                "general",
                "vertical_reverse_above",
                !general.vertical_reverse_above,
            ),
        )?;
        checks.push(reverse);
    }
    if Feature::GridPageKeys.here() {
        let paging = Checkbox::new(general.grid_page_keys, tr("appearance.grid_page_keys")).build(
            ui,
            theme,
            "grid-page-keys",
            Message::set("general", "grid_page_keys", !general.grid_page_keys),
        )?;
        checks.push(paging);
        let tab_grid = Checkbox::new(general.tab_grid, tr("appearance.tab_grid")).build(
            ui,
            theme,
            "tab-grid",
            Message::set("general", "tab_grid", !general.tab_grid),
        )?;
        checks.push(tab_grid);
    }
    Ok(checks)
}
