//! 真引擎多态预览舞台（`WBJ.3`）：候选窗（横/竖/单行条）｜状态条｜符号面板｜软键盘四视图、
//! 三桌面底板、浅深双态同屏、原版对照、交互点选 1–5 候选、5 组样例、全角色校样条与实时对比度/毛玻璃门禁。

use std::sync::Arc;

use bamboo_slip::taffy::{
    AlignItems, Dimension, FlexDirection, FlexWrap, JustifyContent, NodeId, Rect, Size, Style,
};
use bamboo_slip::{
    BoxPaint, Button, Color, Cursor, Fill, Interact, RenderError, Segmented, Ui, Visual,
};
use yiime_render::{Pixmap, Theme, WCAG_AA_CONTRAST, format_hex_color, glass_alpha_ok};

use crate::i18n::{tr, tr_args};
use crate::message::Message;
use crate::message::studio::{StudioBackdrop, StudioMessage, StudioPreviewView};
use crate::view::Page;

pub(super) fn render(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let st = &page.settings.studio;
    let Some(model) = &st.model else {
        return Ok(Vec::new());
    };

    // 顶部视图与底板工具栏
    let view_seg = Segmented::new(
        &StudioPreviewView::ALL
            .iter()
            .map(|v| v.label())
            .collect::<Vec<_>>(),
        StudioPreviewView::ALL
            .iter()
            .position(|v| *v == st.preview_view)
            .unwrap_or(0),
    )
    .build(ui, theme, "studio-view-seg", |i| {
        Message::Studio(StudioMessage::SelectView(StudioPreviewView::ALL[i]))
    })?;

    let bg_seg = Segmented::new(
        &StudioBackdrop::ALL
            .iter()
            .map(|v| v.label())
            .collect::<Vec<_>>(),
        StudioBackdrop::ALL
            .iter()
            .position(|v| *v == st.backdrop)
            .unwrap_or(0),
    )
    .build(ui, theme, "studio-bg-seg", |i| {
        Message::Studio(StudioMessage::SelectBackdrop(StudioBackdrop::ALL[i]))
    })?;

    let split_btn = Button::new(tr("appearance.studio_split_ld")).build(
        ui,
        theme,
        "studio-split-ld",
        Message::Studio(StudioMessage::ToggleSplit),
    )?;
    let cmp_btn = Button::new(tr("appearance.studio_compare_orig")).build(
        ui,
        theme,
        "studio-compare-orig",
        Message::Studio(StudioMessage::ToggleCompareOriginal),
    )?;

    let toolbar = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            align_items: AlignItems::CENTER,
            gap: page.gap(8.0),
            ..Style::default()
        },
        Visual::Group,
        &[view_seg, bg_seg, split_btn, cmp_btn],
    )?;

    // 渲染底板 + 预览图（单窗 / 浅深双态 / 对照原版）
    let mut panes = Vec::new();
    let active_dark = st.editing_dark();
    if st.compare_original
        && let Some(base) = &st.baseline
        && let Ok(orig_theme) = base.compile_theme(active_dark)
    {
        panes.push(render_pane(
            ui,
            page,
            &orig_theme,
            tr("appearance.studio_orig_label"),
            "orig",
        )?);
    }

    if st.split_light_dark {
        if let Ok(light_t) = model.compile_theme(false) {
            panes.push(render_pane(
                ui,
                page,
                &light_t,
                tr("appearance.studio_palette_light"),
                "split-l",
            )?);
        }
        if let Ok(dark_t) = model.compile_theme(true) {
            panes.push(render_pane(
                ui,
                page,
                &dark_t,
                tr("appearance.studio_palette_dark"),
                "split-d",
            )?);
        }
    } else if let Ok(edited_t) = model.compile_theme(active_dark) {
        panes.push(render_pane(
            ui,
            page,
            &edited_t,
            tr("appearance.studio_edited_label"),
            "edited",
        )?);
    }

    let bg_fill = match st.backdrop {
        StudioBackdrop::Mountain => Fill::Linear {
            angle: 165.0,
            stops: vec![
                (Color::rgb(0x2D, 0x35, 0x4E), 0.0),
                (Color::rgb(0x52, 0x62, 0x7A), 0.52),
                (Color::rgb(0x88, 0x78, 0x72), 1.0),
            ],
        },
        StudioBackdrop::White => Fill::Solid(Color::rgb(255, 255, 255)),
        StudioBackdrop::Black => Fill::Solid(Color::rgb(12, 12, 14)),
    };

    let stage_box = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            justify_content: JustifyContent::CENTER,
            align_items: AlignItems::CENTER,
            gap: page.gap(12.0),
            padding: Rect::length(page.px(14.0)),
            size: Size {
                width: Dimension::auto(),
                height: Dimension::auto(),
            },
            ..Style::default()
        },
        Visual::Box(BoxPaint {
            fill: Some(bg_fill),
            border: Some((1.0, theme.colors.line)),
            radius: page.px(10.0),
        }),
        &panes,
    )?;

    // 5 组测试语料 + 1–5 高亮候选交互按钮
    let mut ctrl_children = Vec::new();
    let sample_labels = [
        tr("appearance.studio_sample_0"),
        tr("appearance.studio_sample_1"),
        tr("appearance.studio_sample_2"),
        tr("appearance.studio_sample_3"),
        tr("appearance.studio_sample_4"),
    ];
    ctrl_children.push(Segmented::new(&sample_labels, st.sample_index % 5).build(
        ui,
        theme,
        "studio-sample-seg",
        |i| Message::Studio(StudioMessage::SelectSample(i)),
    )?);
    let cand_labels = ["1", "2", "3", "4", "5"];
    ctrl_children.push(
        Segmented::new(&cand_labels, st.selected_candidate.min(4)).build(
            ui,
            theme,
            "studio-cand-seg",
            |i| Message::Studio(StudioMessage::SelectCandidate(i)),
        )?,
    );
    let controls_row = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            align_items: AlignItems::CENTER,
            gap: page.gap(8.0),
            ..Style::default()
        },
        Visual::Group,
        &ctrl_children,
    )?;

    // 全角色校样条 + 129 点对比度仪与毛玻璃门禁徽章
    let proof_row = render_proof_strip(ui, page, model, active_dark)?;

    let mut badge_children = Vec::new();
    if let Some(report) = st.active_contrast_report() {
        let ratio = format!("{:.2}", report.worst);
        let text = if report.passes_aa {
            tr_args("appearance.studio_contrast_ok", &[("ratio", &ratio)])
        } else {
            tr_args("appearance.studio_contrast_warn", &[("ratio", &ratio)])
        };
        let badge_color = if report.passes_aa {
            Color::rgb(0x1E, 0x7E, 0x34)
        } else {
            Color::rgb(0xC6, 0x51, 0x00)
        };
        badge_children.push(super::small_text(ui, theme, &text, badge_color)?);
        if report.worst < WCAG_AA_CONTRAST {
            badge_children.push(Button::new(tr("appearance.studio_autofix_contrast")).build(
                ui,
                theme,
                "studio-autofix-contrast",
                Message::Studio(StudioMessage::AutoFixContrast),
            )?);
        }
    }

    let surface = st.active_surface_color();
    let alpha_ok = glass_alpha_ok(surface);
    let alpha_text = if alpha_ok {
        tr_args(
            "appearance.studio_glass_ok",
            &[("alpha", &surface.a.to_string())],
        )
    } else {
        tr_args(
            "appearance.studio_glass_warn",
            &[("alpha", &surface.a.to_string())],
        )
    };
    badge_children.push(super::small_text(
        ui,
        theme,
        &alpha_text,
        if alpha_ok {
            Color::rgb(0x1E, 0x7E, 0x34)
        } else {
            Color::rgb(0xC6, 0x51, 0x00)
        },
    )?);
    if !alpha_ok {
        badge_children.push(Button::new(tr("appearance.studio_calibrate_glass")).build(
            ui,
            theme,
            "studio-calibrate-glass",
            Message::Studio(StudioMessage::CalibrateGlass),
        )?);
    }

    let status_bar = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            align_items: AlignItems::CENTER,
            gap: page.gap(10.0),
            ..Style::default()
        },
        Visual::Group,
        &badge_children,
    )?;

    Ok(vec![
        toolbar,
        stage_box,
        controls_row,
        proof_row,
        status_bar,
    ])
}

fn render_pane(
    ui: &mut Ui<Message>,
    page: &Page,
    preview_theme: &Theme,
    caption: &str,
    id: &str,
) -> Result<NodeId, RenderError> {
    let st = &page.settings.studio;
    let img = page.settings.previews.borrow_mut().render_studio(
        preview_theme,
        st.preview_view,
        st.sample_index,
        st.selected_candidate,
        page.scale,
    );
    let mut children = Vec::new();
    let cap_node = super::small_text(ui, &page.theme, caption, Color::rgba(255, 255, 255, 220))?;
    children.push(cap_node);
    if let Some(pm) = img {
        children.push(picture(ui, pm, id)?);
    }
    ui.scene().node(
        Style {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::CENTER,
            gap: page.gap(4.0),
            ..Style::default()
        },
        Visual::Group,
        &children,
    )
}

fn picture(ui: &mut Ui<Message>, pixmap: Arc<Pixmap>, id: &str) -> Result<NodeId, RenderError> {
    let (w, h) = (pixmap.width() as f32, pixmap.height() as f32);
    let key = ui.key(("studio-img", id));
    let node = ui.scene().node(
        Style {
            size: Size {
                width: Dimension::length(w),
                height: Dimension::length(h),
            },
            flex_shrink: 0.0,
            ..Style::default()
        },
        Visual::Box(BoxPaint {
            fill: Some(Fill::Image {
                pixmap,
                slice: None,
                pixels_per_px: 1.0,
            }),
            border: None,
            radius: 0.0,
        }),
        &[],
    )?;
    ui.interact(node, key, Interact::new().cursor(Cursor::Default));
    Ok(node)
}

fn render_proof_strip(
    ui: &mut Ui<Message>,
    page: &Page,
    model: &yiime_render::ThemeStudioModel,
    dark: bool,
) -> Result<NodeId, RenderError> {
    let tokens = [
        ("faint", "1"),
        ("text", "Aa"),
        ("gloss", "gl"),
        ("fresh", "new"),
        ("cloud", "cld"),
        ("diff", "err"),
        ("hl_text", "HL"),
        ("hl_fresh", "HN"),
        ("hl_cloud", "HC"),
        ("hl_diff", "HE"),
        ("status_accent", "中"),
        ("key", "K"),
    ];
    let mut chips = Vec::new();
    for (name, sample) in tokens {
        let c = model.var_color(name, dark, Color::rgb(128, 128, 128));
        let label = format!("{sample} {name} {}", format_hex_color(c));
        let chip = ui.scene().node(
            Style {
                padding: Rect {
                    left: bamboo_slip::taffy::LengthPercentage::length(page.px(6.0)),
                    right: bamboo_slip::taffy::LengthPercentage::length(page.px(6.0)),
                    top: bamboo_slip::taffy::LengthPercentage::length(page.px(2.0)),
                    bottom: bamboo_slip::taffy::LengthPercentage::length(page.px(2.0)),
                },
                ..Style::default()
            },
            Visual::Box(BoxPaint {
                fill: Some(Fill::Solid(c)),
                border: Some((1.0, page.theme.colors.line)),
                radius: page.px(4.0),
            }),
            &[super::small_text(
                ui,
                &page.theme,
                &label,
                if luminance_fast(c) > 0.55 {
                    Color::rgb(20, 20, 20)
                } else {
                    Color::rgb(245, 245, 245)
                },
            )?],
        )?;
        chips.push(chip);
    }
    ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            gap: page.gap(6.0),
            ..Style::default()
        },
        Visual::Group,
        &chips,
    )
}

fn luminance_fast(c: Color) -> f32 {
    (0.2126 * f32::from(c.r) + 0.7152 * f32::from(c.g) + 0.0722 * f32::from(c.b)) / 255.0
}
