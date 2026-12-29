//! `WCA.7`: 5 大类参数化实时矢量示意图原语（无静态 base64，全部实时读取主题与配置）。

use bamboo_slip::taffy::{
    AlignItems, Dimension, FlexDirection, JustifyContent, LengthPercentage, NodeId, Rect, Size,
    Style,
};
use bamboo_slip::{BoxPaint, Fill, RenderError, Ui, Visual};

use crate::message::Message;
use crate::view::Page;

/// 横向指标条形图（用于方案健康、词库占比与延迟分段可视化）。
#[allow(dead_code)]
pub fn metric_bar_chart(
    ui: &mut Ui<Message>,
    page: &Page,
    items: &[(&str, f32)],
) -> Result<NodeId, RenderError> {
    let colors = &page.theme.colors;
    let max_val = items
        .iter()
        .map(|(_, v)| v.max(0.0))
        .fold(0.0f32, f32::max)
        .max(1.0);
    let mut rows = Vec::with_capacity(items.len());
    for &(label, val) in items {
        let ratio = (val.max(0.0) / max_val).clamp(0.04, 1.0);
        let lbl = ui.scene().node(
            Style {
                size: Size {
                    width: Dimension::length(page.px(88.0)),
                    height: Dimension::auto(),
                },
                ..Style::default()
            },
            Visual::Text {
                text: label.to_owned(),
                style: page.theme.text(12.0, 500, colors.secondary),
            },
            &[],
        )?;
        let fill = ui.scene().node(
            Style {
                size: Size {
                    width: Dimension::percent(ratio),
                    height: Dimension::length(page.px(8.0)),
                },
                ..Style::default()
            },
            Visual::solid(colors.accent, page.px(4.0)),
            &[],
        )?;
        let track = ui.scene().node(
            Style {
                flex_grow: 1.0,
                size: Size {
                    width: Dimension::auto(),
                    height: Dimension::length(page.px(8.0)),
                },
                ..Style::default()
            },
            Visual::Box(BoxPaint {
                fill: Some(Fill::Solid(colors.well)),
                border: None,
                radius: page.px(4.0),
            }),
            &[fill],
        )?;
        let readout = ui.scene().node(
            Style {
                size: Size {
                    width: Dimension::length(page.px(44.0)),
                    height: Dimension::auto(),
                },
                justify_content: JustifyContent::FLEX_END,
                ..Style::default()
            },
            Visual::Text {
                text: format!("{val:.0}"),
                style: page.theme.text(11.5, 600, colors.text),
            },
            &[],
        )?;
        rows.push(ui.scene().node(
            Style {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::CENTER,
                gap: page.gap(8.0),
                size: Size {
                    width: Dimension::percent(1.0),
                    height: Dimension::auto(),
                },
                ..Style::default()
            },
            Visual::Group,
            &[lbl, track, readout],
        )?);
    }
    ui.scene().node(
        Style {
            flex_direction: FlexDirection::Column,
            gap: page.gap(7.0),
            padding: Rect {
                left: LengthPercentage::length(page.px(14.0)),
                right: LengthPercentage::length(page.px(14.0)),
                top: LengthPercentage::length(page.px(12.0)),
                bottom: LengthPercentage::length(page.px(12.0)),
            },
            size: Size {
                width: Dimension::percent(1.0),
                height: Dimension::auto(),
            },
            ..Style::default()
        },
        Visual::Box(BoxPaint {
            fill: Some(Fill::Solid(colors.well)),
            border: Some((page.px(1.0).max(1.0), colors.line)),
            radius: page.px(10.0),
        }),
        &rows,
    )
}

/// WCAG 对比度实时仪表卡（外观与玻璃态页面联动）。
#[allow(dead_code)]
pub fn contrast_meter(
    ui: &mut Ui<Message>,
    page: &Page,
    ratio: f32,
) -> Result<NodeId, RenderError> {
    let tok = super::CqTokens::of(page);
    let colors = &page.theme.colors;
    let ok = ratio >= 4.5;
    let (badge_bg, badge_fg, verdict) = if ok {
        (colors.chip, colors.chip_text, "达标 AA")
    } else {
        (tok.warning_surface, tok.warning, "偏低")
    };
    let label = ui.scene().node(
        Style::default(),
        Visual::Text {
            text: format!("正文对比度 {ratio:.1}:1"),
            style: page.theme.text(12.5, 600, colors.text),
        },
        &[],
    )?;
    let badge_txt = ui.scene().node(
        Style::default(),
        Visual::Text {
            text: verdict.to_owned(),
            style: page.theme.text(11.5, 650, badge_fg),
        },
        &[],
    )?;
    let badge = ui.scene().node(
        Style {
            padding: Rect {
                left: LengthPercentage::length(page.px(8.0)),
                right: LengthPercentage::length(page.px(8.0)),
                top: LengthPercentage::length(page.px(2.0)),
                bottom: LengthPercentage::length(page.px(2.0)),
            },
            ..Style::default()
        },
        Visual::Box(BoxPaint {
            fill: Some(Fill::Solid(badge_bg)),
            border: None,
            radius: page.px(6.0),
        }),
        &[badge_txt],
    )?;
    let top = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            justify_content: JustifyContent::SPACE_BETWEEN,
            size: Size {
                width: Dimension::percent(1.0),
                height: Dimension::auto(),
            },
            ..Style::default()
        },
        Visual::Group,
        &[label, badge],
    )?;
    let pct = (ratio / 12.0).clamp(0.08, 1.0);
    let fill_color = if ok { colors.accent } else { tok.warning };
    let bar_fill = ui.scene().node(
        Style {
            size: Size {
                width: Dimension::percent(pct),
                height: Dimension::length(page.px(6.0)),
            },
            ..Style::default()
        },
        Visual::solid(fill_color, page.px(3.0)),
        &[],
    )?;
    let bar_track = ui.scene().node(
        Style {
            size: Size {
                width: Dimension::percent(1.0),
                height: Dimension::length(page.px(6.0)),
            },
            ..Style::default()
        },
        Visual::Box(BoxPaint {
            fill: Some(Fill::Solid(colors.surface)),
            border: None,
            radius: page.px(3.0),
        }),
        &[bar_fill],
    )?;
    super::stage_box(ui, page, &[top, bar_track])
}
