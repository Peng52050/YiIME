//! 澄青参考页 1:1 双栏实现：`32-window` 设置窗口、`33-themes` 候选主题、`34-layout` 布局与展开。
//!
//! 所有控件 100% 绑定真实 `config.general` 字段或真实 `Message` 动作，零假开关。

use bamboo_slip::taffy::{
    AlignItems, Dimension, FlexDirection, JustifyContent, LengthPercentage, LengthPercentageAuto,
    NodeId, Rect, Size, Style,
};
use bamboo_slip::{
    BoxPaint, Button, Color, Fill, RenderError, Segmented, Slider, Stepper, Ui, Visual,
};
use yiime_platform::{
    Appearance, LayoutMode, PanelDensity, PreeditMode, SettingsBackdrop, SettingsTint,
    appearance_label, layout_mode_label, preedit_mode_label,
};

use super::themes;
use crate::i18n::{tr, tr_args};
use crate::message::Message;
use crate::page_id::PageId;
use crate::view::Page;
use crate::view::cq::icons::CqIcon;
use crate::view::cq::ui::{
    cq_badge, cq_card_icon, cq_cols, cq_row, cq_swatch_strip, cq_tip_banner, cq_well,
};
use crate::view::cq::{action_link, labeled_switch};
use crate::view::parts::controls::choice;

fn hex_of(c: Color) -> String {
    format!("#{:02X}{:02X}{:02X}", c.r, c.g, c.b)
}

fn mode_icon(page: &Page) -> CqIcon {
    if page.settings.effective_dark() {
        CqIcon::Moon
    } else {
        CqIcon::Sun
    }
}

/// `32-window` 设置窗口：左卡「窗口配色」 + 右卡「澄青 · 双模式」4 色卡条与实算 WCAG。
pub(super) fn window_tab(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let general = &page.settings.config.general;
    let colors = &theme.colors;
    let dark = page.settings.effective_dark();

    let mode_raw = general.settings_appearance.trim().to_ascii_lowercase();
    let mode_val = match mode_raw.as_str() {
        "light" => "light",
        "dark" => "dark",
        _ => "system",
    };
    let mode_ctrl = choice(
        ui,
        page,
        "cq-settings-appearance",
        &["system", "light", "dark"],
        mode_val,
        |v| match v {
            "light" => tr("appearance.window_mode_light"),
            "dark" => tr("appearance.window_mode_dark"),
            _ => tr("appearance.window_mode_system"),
        },
        |v| Message::set("general", "settings_appearance", v),
    )?;

    let backdrop_labels = [
        tr("appearance.backdrop_acrylic"),
        tr("appearance.backdrop_mica"),
        tr("appearance.backdrop_translucent"),
        tr("appearance.backdrop_solid"),
    ];
    let backdrop_idx = SettingsBackdrop::ALL
        .iter()
        .position(|&m| m == general.settings_backdrop)
        .unwrap_or(0);
    let backdrop_ctrl = Segmented::new(&backdrop_labels, backdrop_idx).build(
        ui,
        theme,
        "cq-settings-backdrop",
        |idx| {
            let mode = SettingsBackdrop::ALL.get(idx).copied().unwrap_or_default();
            Message::set("general", "settings_backdrop", mode.key())
        },
    )?;

    let opacity_pct = general.settings_opacity_for(dark).clamp(35, 100);
    let opacity_label = format!("{opacity_pct}%");
    let is_solid = general.settings_backdrop == SettingsBackdrop::Solid;
    let opacity_ctrl = Slider::new(f32::from(opacity_pct), 35.0, 100.0)
        .step(1.0)
        .label(&opacity_label)
        .disabled(is_solid)
        .build(ui, theme, "cq-settings-opacity", |v| {
            Message::set("general", "settings_opacity", v.round() as i64)
        })?;

    let tint_ctrl = choice(
        ui,
        page,
        "cq-settings-tint",
        &SettingsTint::ALL,
        general.settings_tint,
        |t| match t {
            SettingsTint::JadeGlass => tr("appearance.tint_jade_glass"),
            SettingsTint::SystemAccent => tr("appearance.tint_system_accent"),
        },
        |t| Message::set("general", "settings_tint", t.key()),
    )?;

    let theme_badge = cq_badge(ui, page, "澄青", false)?;
    let reset_link = action_link(
        ui,
        page,
        "cq-reset-window",
        tr("appearance.window_reset_btn"),
        Message::ResetSettingsWindow,
    )?;

    let left_rows = [
        cq_row(
            ui,
            page,
            "设置主题",
            Some("保留系统样式与澄青"),
            theme_badge,
            false,
            false,
        )?,
        cq_row(
            ui,
            page,
            "颜色模式",
            Some("跟随系统、浅色或深色"),
            mode_ctrl,
            false,
            false,
        )?,
        cq_row(
            ui,
            page,
            "窗口材质",
            Some("亚克力、云母、纯透琉璃或实色"),
            backdrop_ctrl,
            false,
            false,
        )?,
        cq_row(
            ui,
            page,
            "窗口不透明度",
            Some("四层光学景深，文字锁定 100%"),
            opacity_ctrl,
            false,
            false,
        )?,
        cq_row(
            ui,
            page,
            "主题色调",
            Some("竹青翡翠玻璃或跟随系统强调色"),
            tint_ctrl,
            false,
            false,
        )?,
        cq_row(
            ui,
            page,
            "恢复默认",
            Some("只恢复窗口配色与材质"),
            reset_link,
            false,
            true,
        )?,
    ];
    let left_card = cq_card_icon(ui, page, "窗口配色", CqIcon::Sliders, &left_rows)?;

    let win_hex = hex_of(page.palette.window);
    let card_hex = hex_of(colors.surface);
    let text_hex = hex_of(colors.text);
    let accent_hex = hex_of(colors.accent);
    let swatches = cq_swatch_strip(
        ui,
        page,
        &[
            ("页面", page.palette.window, &win_hex),
            ("卡片", colors.surface, &card_hex),
            ("正文", colors.text, &text_hex),
            ("主色", colors.accent, &accent_hex),
        ],
    )?;
    let well = cq_well(ui, page, &[swatches])?;

    let cr = crate::view::palette::contrast_ratio(colors.text, colors.surface);
    let cr_badge = cq_badge(
        ui,
        page,
        &format!("对比度 {cr:.1}:1{}", if cr >= 4.5 { " · 达标" } else { "" }),
        cr < 4.5,
    )?;
    let mat_text = ui.scene().node(
        Style::default(),
        Visual::Text {
            text: backdrop_labels[backdrop_idx].to_owned(),
            style: theme.text(13.0, 550, colors.secondary),
        },
        &[],
    )?;
    let preview_link = action_link(
        ui,
        page,
        "cq-view-candidates",
        "查看候选",
        Message::PageTab(PageId::Appearance, 1),
    )?;
    let right_title = if dark {
        "澄青 · 深色模式"
    } else {
        "澄青 · 浅色模式"
    };
    let right_rows = [
        well,
        cq_row(ui, page, "正文与卡片", None, cr_badge, true, false)?,
        cq_row(
            ui,
            page,
            "窗口材质",
            Some("独立于候选框"),
            mat_text,
            true,
            false,
        )?,
        cq_row(
            ui,
            page,
            "预览模式",
            Some("不改变当前输入状态"),
            preview_link,
            true,
            true,
        )?,
    ];
    let right_card = cq_card_icon(ui, page, right_title, mode_icon(page), &right_rows)?;

    Ok(vec![
        cq_cols(ui, page, left_card, right_card)?,
        cq_tip_banner(
            ui,
            page,
            "更换配色后保留未保存的编辑、滚动位置和键盘焦点。",
            false,
        )?,
    ])
}

/// `33-themes` 候选主题：左卡「主题库」 + 右卡「<主题> · 当前预览」（真实 `yiime-render` 预览）。
pub(super) fn themes_tab(
    ui: &mut Ui<Message>,
    page: &Page,
    cards_grid: NodeId,
) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let general = &page.settings.config.general;
    let theme_id = general.theme_id();
    let current_name = page
        .settings
        .themes
        .themes()
        .iter()
        .find(|t| t.id() == theme_id)
        .map(|t| themes::theme_name(t).to_owned())
        .unwrap_or_else(|| theme_id.to_owned());
    let count = page.settings.themes.themes().len();

    let import_btn = Button::new(tr("appearance.import_theme")).build(
        ui,
        theme,
        "cq-import-theme",
        Message::ImportTheme,
    )?;
    let used_badge = cq_badge(ui, page, "已选用", false)?;
    let app_ctrl = choice(
        ui,
        page,
        "cq-cand-appearance",
        &Appearance::ALL,
        general.appearance(),
        appearance_label,
        |v| Message::set("general", "appearance", v.key()),
    )?;
    let adaptive_on = general.adaptive_backdrop;
    let adaptive_ctrl = labeled_switch(
        ui,
        page,
        "cq-adaptive-backdrop",
        adaptive_on,
        Message::set("general", "adaptive_backdrop", !adaptive_on),
    )?;
    let tweaks_link = action_link(
        ui,
        page,
        "cq-open-studio",
        "打开编辑器",
        Message::PageTab(PageId::Appearance, 4),
    )?;

    let count_str = count.to_string();
    let count_hint = tr_args(
        "appearance.theme_current",
        &[("name", &current_name), ("count", &count_str)],
    );
    let left_rows = [
        cq_row(
            ui,
            page,
            "导入主题包",
            Some("支持 ZIP / QJT"),
            import_btn,
            false,
            false,
        )?,
        cq_row(
            ui,
            page,
            &current_name,
            Some(&format!("浅深双态 · {theme_id}")),
            used_badge,
            false,
            false,
        )?,
        cq_row(
            ui,
            page,
            "候选颜色模式",
            Some(&count_hint),
            app_ctrl,
            false,
            false,
        )?,
        cq_row(
            ui,
            page,
            "按宿主背景切换",
            Some("仅跟随系统外观时生效"),
            adaptive_ctrl,
            false,
            false,
        )?,
        cq_row(
            ui,
            page,
            "配色微调与工坊",
            Some("双态变量与材质定制"),
            tweaks_link,
            false,
            true,
        )?,
    ];
    let left_card = cq_card_icon(ui, page, "主题库", CqIcon::Sliders, &left_rows)?;

    let preview_node = themes::preview(ui, page)?;
    let well = cq_well(ui, page, &[preview_node])?;
    let active_badge = cq_badge(ui, page, "已生效", false)?;
    let studio_link = action_link(
        ui,
        page,
        "cq-open-editor",
        "打开编辑器",
        Message::PageTab(PageId::Appearance, 4),
    )?;
    let reset_link = action_link(
        ui,
        page,
        "cq-reset-theme",
        "恢复默认",
        Message::ResetThemeDefaults,
    )?;
    let right_rows = [
        well,
        cq_row(ui, page, "应用到候选", None, active_badge, true, false)?,
        cq_row(
            ui,
            page,
            "主题自定义",
            Some("几何、材质与关联面板"),
            studio_link,
            true,
            false,
        )?,
        cq_row(ui, page, "恢复主题默认设置", None, reset_link, true, true)?,
    ];
    let right_card = cq_card_icon(
        ui,
        page,
        &format!("{current_name} · 当前预览"),
        mode_icon(page),
        &right_rows,
    )?;

    Ok(vec![
        cq_cols(ui, page, left_card, right_card)?,
        cards_grid,
        cq_tip_banner(
            ui,
            page,
            "仅预览时不改当前主题。导入前校验文件、名称和资源。",
            false,
        )?,
    ])
}

fn grid_sample_cell(
    ui: &mut Ui<Message>,
    page: &Page,
    text: &str,
    active: bool,
    grow: f32,
) -> Result<NodeId, RenderError> {
    let colors = &page.theme.colors;
    let (bg, fg, border) = if active {
        (colors.accent, colors.on_accent, colors.accent)
    } else {
        (colors.surface, colors.text, colors.line)
    };
    let label = ui.scene().node(
        Style::default(),
        Visual::Text {
            text: text.to_owned(),
            style: page.theme.text(12.5, if active { 650 } else { 500 }, fg),
        },
        &[],
    )?;
    ui.scene().node(
        Style {
            flex_grow: grow,
            flex_basis: Dimension::length(0.0),
            align_items: AlignItems::CENTER,
            justify_content: JustifyContent::CENTER,
            min_size: Size {
                width: LengthPercentageAuto::length(0.0),
                height: LengthPercentageAuto::length(page.px(30.0)),
            },
            padding: Rect {
                left: LengthPercentage::length(page.px(8.0)),
                right: LengthPercentage::length(page.px(8.0)),
                top: LengthPercentage::length(page.px(4.0)),
                bottom: LengthPercentage::length(page.px(4.0)),
            },
            ..Style::default()
        },
        Visual::Box(BoxPaint {
            fill: Some(Fill::Solid(bg)),
            border: Some((page.px(1.0).max(1.0), border)),
            radius: page.px(7.0),
        }),
        &[label],
    )
}

/// `34-layout` 布局与展开：左卡「候选面板布局」 + 右卡「展开与翻页」3 行多列网格示意图。
pub(super) fn layout_tab(
    ui: &mut Ui<Message>,
    page: &Page,
    own: bool,
) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let general = &page.settings.config.general;
    let colors = &theme.colors;

    let layout_ctrl = choice(
        ui,
        page,
        "cq-layout-mode",
        &LayoutMode::ALL,
        general.layout,
        layout_mode_label,
        |v| Message::set("general", "layout", v.key()),
    )?;
    let preedit_ctrl = choice(
        ui,
        page,
        "cq-preedit-mode",
        &PreeditMode::ALL,
        general.preedit,
        preedit_mode_label,
        |v| Message::set("general", "preedit", v.key()),
    )?;
    let density_labels = [
        tr("appearance.density_comfortable"),
        tr("appearance.density_compact"),
        tr("appearance.density_ultra_compact"),
    ];
    let density_idx = match general.panel_density() {
        PanelDensity::Comfortable => 0,
        PanelDensity::Compact => 1,
        PanelDensity::UltraCompact => 2,
    };
    let density_ctrl = Segmented::new(&density_labels, density_idx)
        .disabled(!own)
        .build(ui, theme, "cq-panel-density", |idx| {
            let key = match idx {
                0 => "comfortable",
                2 => "ultra_compact",
                _ => "compact",
            };
            Message::set("general", "panel_density", key.to_owned())
        })?;
    let is_vertical = general.layout == LayoutMode::Vertical;
    let h_first = crate::view::cq::labeled_switch_disabled(
        ui,
        page,
        "cq-h-first",
        general.horizontal_candidate_first,
        !own || is_vertical,
        Message::set(
            "general",
            "horizontal_candidate_first",
            !general.horizontal_candidate_first,
        ),
    )?;
    let v_rev = crate::view::cq::labeled_switch_disabled(
        ui,
        page,
        "cq-v-rev",
        general.vertical_reverse_above,
        !is_vertical,
        Message::set(
            "general",
            "vertical_reverse_above",
            !general.vertical_reverse_above,
        ),
    )?;
    let v_grid = crate::view::cq::labeled_switch_disabled(
        ui,
        page,
        "cq-v-grid",
        general.vertical_grid,
        !is_vertical,
        Message::set("general", "vertical_grid", !general.vertical_grid),
    )?;

    let left_rows = [
        cq_row(ui, page, "排列方向", None, layout_ctrl, false, false)?,
        cq_row(ui, page, "键入字母", None, preedit_ctrl, false, false)?,
        cq_row(ui, page, "候选面板密度", None, density_ctrl, false, false)?,
        cq_row(ui, page, "横排左右键优先选字", None, h_first, false, false)?,
        cq_row(
            ui,
            page,
            "竖排在插入点上方时倒序",
            None,
            v_rev,
            false,
            false,
        )?,
        cq_row(ui, page, "竖排多行展开", None, v_grid, false, true)?,
    ];
    let left_card = cq_card_icon(ui, page, "候选面板布局", CqIcon::Sliders, &left_rows)?;

    let row_gap = page.gap(6.0);
    let make_row =
        |ui: &mut Ui<Message>, cells: &[(&str, bool, f32)]| -> Result<NodeId, RenderError> {
            let mut kids = Vec::with_capacity(cells.len());
            for (txt, active, grow) in cells {
                kids.push(grid_sample_cell(ui, page, txt, *active, *grow)?);
            }
            ui.scene().node(
                Style {
                    flex_direction: FlexDirection::Row,
                    gap: row_gap,
                    size: Size {
                        width: Dimension::percent(1.0),
                        height: Dimension::auto(),
                    },
                    ..Style::default()
                },
                Visual::Group,
                &kids,
            )
        };
    let r1 = make_row(
        ui,
        &[
            ("1 你", false, 1.0),
            ("2 拟", true, 1.0),
            ("3 逆", false, 1.0),
            ("4 尼", false, 1.0),
        ],
    )?;
    let r2 = make_row(
        ui,
        &[
            ("1 你们好", false, 1.8),
            ("2 泥", false, 1.0),
            ("3 腻", false, 1.0),
        ],
    )?;
    let r3 = make_row(
        ui,
        &[
            ("1 匿", false, 1.0),
            ("2 呢", false, 1.0),
            ("3 你好世界", false, 2.0),
        ],
    )?;
    let meta_left = ui.scene().node(
        Style::default(),
        Visual::Text {
            text: "当前行 1 · 节选".to_owned(),
            style: theme.text(12.0, 500, colors.secondary),
        },
        &[],
    )?;
    let meta_right = ui.scene().node(
        Style::default(),
        Visual::Text {
            text: "1 / 5".to_owned(),
            style: theme.text(12.0, 650, colors.accent),
        },
        &[],
    )?;
    let meta = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            justify_content: JustifyContent::SPACE_BETWEEN,
            align_items: AlignItems::CENTER,
            padding: Rect {
                left: LengthPercentage::length(page.px(2.0)),
                right: LengthPercentage::length(page.px(2.0)),
                top: LengthPercentage::length(page.px(2.0)),
                bottom: LengthPercentage::length(0.0),
            },
            ..Style::default()
        },
        Visual::Group,
        &[meta_left, meta_right],
    )?;
    let well = cq_well(ui, page, &[r1, r2, r3, meta])?;

    let h_grid = crate::view::cq::labeled_switch_disabled(
        ui,
        page,
        "cq-h-grid",
        general.horizontal_grid,
        is_vertical,
        Message::set("general", "horizontal_grid", !general.horizontal_grid),
    )?;
    let tab_grid = labeled_switch(
        ui,
        page,
        "cq-tab-grid",
        general.tab_grid,
        Message::set("general", "tab_grid", !general.tab_grid),
    )?;
    let pg_grid = labeled_switch(
        ui,
        page,
        "cq-pg-grid",
        general.grid_page_keys,
        Message::set("general", "grid_page_keys", !general.grid_page_keys),
    )?;
    let radius = general.corner_radius.min(32);
    let r_label = if radius == 0 {
        tr("common.follow_theme").to_owned()
    } else {
        format!("{radius} pt")
    };
    let radius_ctrl = Stepper::new(&r_label)
        .limits(radius > 0, radius < 32)
        .disabled(!own)
        .build(
            ui,
            theme,
            "cq-corner-radius",
            Message::set(
                "general",
                "corner_radius",
                i64::from(radius.saturating_sub(2)),
            ),
            Message::set("general", "corner_radius", i64::from((radius + 2).min(32))),
        )?;

    let right_rows = [
        well,
        cq_row(ui, page, "横排按 ↓ 展开", None, h_grid, true, false)?,
        cq_row(ui, page, "按 Tab 展开", None, tab_grid, true, false)?,
        cq_row(ui, page, "翻页键也可展开", None, pg_grid, true, false)?,
        cq_row(
            ui,
            page,
            "面板圆角",
            Some("0 为跟随主题"),
            radius_ctrl,
            true,
            true,
        )?,
    ];
    let right_card = cq_card_icon(ui, page, "展开与翻页", mode_icon(page), &right_rows)?;

    Ok(vec![
        cq_cols(ui, page, left_card, right_card)?,
        cq_tip_banner(
            ui,
            page,
            "候选面板密度、方向与展开设置实时生效；鼠标点击区域与绘制区域严格一致。",
            false,
        )?,
    ])
}
