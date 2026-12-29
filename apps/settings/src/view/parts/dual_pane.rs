//! 澄青双栏内部卡片布局辅助组件（对齐 `YiIME-澄青-全模块预览.html` `.cols`）。
//!
//! 宽屏下（`content_width >= 880pt`）按 `1.06fr : 1fr`、间距 `21pt` 并排展示
//! 「左设置卡 + 右实时预览 / 摘要卡」；窄屏自动堆叠为单栏。
//! 右栏只渲染真实运行状态与配置字段，不放静态虚构示例数据。

use bamboo_slip::taffy::{
    AlignItems, Dimension, FlexDirection, FlexWrap, JustifyContent, LengthPercentage,
    LengthPercentageAuto, NodeId, Rect, Size, Style,
};
use bamboo_slip::{BoxPaint, Effect, EffectKind, Fill, Look, RenderError, Ui, Visual, paragraph};

use crate::message::Message;
use crate::view::Page;

/// 低于该内容区宽度（点）时，双栏自动堆叠为单栏（对应 HTML `@media(max-width:1150px)`）。
pub const STACK_BREAKPOINT: f32 = 880.0;

/// 当前页面是否适合渲染双栏（仅 Fluent 宽屏并排，其余环境或窄屏保持单栏）。
pub fn is_dual(page: &Page) -> bool {
    page.theme.look == Look::Fluent && page.content_width >= page.px(STACK_BREAKPOINT)
}

/// 将若干卡片节点竖排组合，保持一致的 `16pt` 间距。
pub fn stacked_col(
    ui: &mut Ui<Message>,
    page: &Page,
    children: &[NodeId],
) -> Result<NodeId, RenderError> {
    ui.scene().node(
        Style {
            flex_direction: FlexDirection::Column,
            gap: page.gap(16.0),
            size: Size {
                width: Dimension::percent(1.0),
                height: Dimension::auto(),
            },
            ..Style::default()
        },
        Visual::Group,
        children,
    )
}

/// 双栏容器：左栏 `flex_grow: 1.06`，右栏 `flex_grow: 1.0`，间距 `21pt`。
/// 窄屏或非 Fluent 外观自动竖排堆叠；若只需要普通单栏数组，可用 `mount_dual`。
pub fn dual_pane(
    ui: &mut Ui<Message>,
    page: &Page,
    left: NodeId,
    right: NodeId,
) -> Result<NodeId, RenderError> {
    if !is_dual(page) {
        return stacked_col(ui, page, &[left, right]);
    }
    let left_wrap = ui.scene().node(
        Style {
            flex_grow: 1.06,
            flex_basis: Dimension::length(0.0),
            min_size: Size {
                width: LengthPercentageAuto::length(0.0),
                height: LengthPercentageAuto::auto(),
            },
            flex_direction: FlexDirection::Column,
            gap: page.gap(16.0),
            ..Style::default()
        },
        Visual::Group,
        &[left],
    )?;
    let right_wrap = ui.scene().node(
        Style {
            flex_grow: 1.0,
            flex_basis: Dimension::length(0.0),
            min_size: Size {
                width: LengthPercentageAuto::length(0.0),
                height: LengthPercentageAuto::auto(),
            },
            flex_direction: FlexDirection::Column,
            gap: page.gap(16.0),
            ..Style::default()
        },
        Visual::Group,
        &[right],
    )?;
    ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::FLEX_START,
            gap: page.gap(21.0),
            size: Size {
                width: Dimension::percent(1.0),
                height: Dimension::auto(),
            },
            ..Style::default()
        },
        Visual::Group,
        &[left_wrap, right_wrap],
    )
}

/// 澄青右栏实时预览 / 摘要卡片（`surface` 底色、`1px` 细边、`13pt` 圆角）。
pub fn side_card(
    ui: &mut Ui<Message>,
    page: &Page,
    title: &str,
    badge: Option<&str>,
    body: &[NodeId],
) -> Result<NodeId, RenderError> {
    let colors = &page.theme.colors;
    let title_node = ui.scene().node(
        Style::default(),
        Visual::Text {
            text: title.to_owned(),
            style: page.theme.text(16.0, 650, colors.text),
        },
        &[],
    )?;
    let mut header_children = vec![title_node];
    if let Some(badge_text) = badge {
        header_children.push(badge_pill(ui, page, badge_text, true)?);
    }
    let header = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            justify_content: JustifyContent::SPACE_BETWEEN,
            flex_wrap: FlexWrap::Wrap,
            gap: page.gap(8.0),
            size: Size {
                width: Dimension::percent(1.0),
                height: Dimension::auto(),
            },
            ..Style::default()
        },
        Visual::Group,
        &header_children,
    )?;
    let divider = ui.scene().node(
        Style {
            size: Size {
                width: Dimension::percent(1.0),
                height: Dimension::length(page.px(1.0).max(1.0)),
            },
            ..Style::default()
        },
        Visual::solid(colors.line, 0.0),
        &[],
    )?;
    let mut children = Vec::with_capacity(body.len() + 2);
    children.push(header);
    children.push(divider);
    children.extend_from_slice(body);
    let card = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Column,
            gap: page.gap(12.0),
            padding: Rect {
                left: LengthPercentage::length(page.px(22.0)),
                right: LengthPercentage::length(page.px(22.0)),
                top: LengthPercentage::length(page.px(20.0)),
                bottom: LengthPercentage::length(page.px(18.0)),
            },
            size: Size {
                width: Dimension::percent(1.0),
                height: Dimension::auto(),
            },
            ..Style::default()
        },
        Visual::Box(BoxPaint {
            fill: Some(Fill::Solid(colors.surface)),
            border: Some((page.px(1.0).max(1.0), colors.line)),
            radius: page.px(13.0),
        }),
        &children,
    )?;
    let shadow_color = crate::view::cq::CqTokens::of(page).shadow;
    ui.scene().set_effects(
        card,
        vec![Effect {
            kind: EffectKind::DropShadow,
            x: 0.0,
            y: page.px(3.0),
            blur: page.px(9.0),
            spread: 0.0,
            color: shadow_color,
        }],
    );
    Ok(card)
}

/// 澄青翡翠浅底徽章（`chip` / `chip_text`）或中性胶囊（`well` / `secondary`）。
pub fn badge_pill(
    ui: &mut Ui<Message>,
    page: &Page,
    text: &str,
    accent: bool,
) -> Result<NodeId, RenderError> {
    let colors = &page.theme.colors;
    let (bg, fg) = if accent {
        (colors.chip, colors.chip_text)
    } else {
        (colors.well, colors.secondary)
    };
    let label = ui.scene().node(
        Style::default(),
        Visual::Text {
            text: text.to_owned(),
            style: page.theme.text(12.0, 600, fg),
        },
        &[],
    )?;
    ui.scene().node(
        Style {
            padding: Rect {
                left: LengthPercentage::length(page.px(9.0)),
                right: LengthPercentage::length(page.px(9.0)),
                top: LengthPercentage::length(page.px(3.0)),
                bottom: LengthPercentage::length(page.px(3.0)),
            },
            align_items: AlignItems::CENTER,
            justify_content: JustifyContent::CENTER,
            ..Style::default()
        },
        Visual::Box(BoxPaint {
            fill: Some(Fill::Solid(bg)),
            border: None,
            radius: page.px(999.0),
        }),
        &[label],
    )
}

/// 右栏键值状态行：左标签，右实时值或徽章，底端带 `1px` 分隔线。
pub fn status_row(
    ui: &mut Ui<Message>,
    page: &Page,
    label: &str,
    value: &str,
    accent_badge: bool,
) -> Result<NodeId, RenderError> {
    let colors = &page.theme.colors;
    let left = ui.scene().node(
        Style {
            flex_shrink: 1.0,
            min_size: Size {
                width: LengthPercentageAuto::length(0.0),
                height: LengthPercentageAuto::auto(),
            },
            ..Style::default()
        },
        Visual::Text {
            text: label.to_owned(),
            style: page.theme.text(13.0, 500, colors.secondary),
        },
        &[],
    )?;
    let right = if accent_badge {
        badge_pill(ui, page, value, true)?
    } else {
        ui.scene().node(
            Style {
                flex_shrink: 1.0,
                ..Style::default()
            },
            Visual::Text {
                text: value.to_owned(),
                style: page.theme.text(13.0, 600, colors.text),
            },
            &[],
        )?
    };
    let row = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            justify_content: JustifyContent::SPACE_BETWEEN,
            flex_wrap: FlexWrap::Wrap,
            gap: page.gap(10.0),
            size: Size {
                width: Dimension::percent(1.0),
                height: Dimension::auto(),
            },
            ..Style::default()
        },
        Visual::Group,
        &[left, right],
    )?;
    let line = ui.scene().node(
        Style {
            size: Size {
                width: Dimension::percent(1.0),
                height: Dimension::length(page.px(1.0).max(1.0)),
            },
            ..Style::default()
        },
        Visual::solid(colors.line, 0.0),
        &[],
    )?;
    ui.scene().node(
        Style {
            flex_direction: FlexDirection::Column,
            gap: page.gap(8.0),
            size: Size {
                width: Dimension::percent(1.0),
                height: Dimension::auto(),
            },
            ..Style::default()
        },
        Visual::Group,
        &[row, line],
    )
}

/// 右栏提示说明框（软翡翠底色，自动换行防溢出）。
pub fn note_box(ui: &mut Ui<Message>, page: &Page, text: &str) -> Result<NodeId, RenderError> {
    let colors = &page.theme.colors;
    let body = paragraph(ui, &page.theme, text, Some(colors.chip_text))?;
    ui.scene().node(
        Style {
            padding: Rect {
                left: LengthPercentage::length(page.px(13.0)),
                right: LengthPercentage::length(page.px(13.0)),
                top: LengthPercentage::length(page.px(10.0)),
                bottom: LengthPercentage::length(page.px(10.0)),
            },
            size: Size {
                width: Dimension::percent(1.0),
                height: Dimension::auto(),
            },
            min_size: Size {
                width: LengthPercentageAuto::length(0.0),
                height: LengthPercentageAuto::auto(),
            },
            ..Style::default()
        },
        Visual::Box(BoxPaint {
            fill: Some(Fill::Solid(colors.chip)),
            border: None,
            radius: page.px(9.0),
        }),
        &[body],
    )
}

/// 右栏徽章行（换行排列）。
pub fn badge_wrap(
    ui: &mut Ui<Message>,
    page: &Page,
    items: &[(&str, bool)],
) -> Result<NodeId, RenderError> {
    let mut pills = Vec::with_capacity(items.len());
    for (label, accent) in items {
        pills.push(badge_pill(ui, page, label, *accent)?);
    }
    ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            gap: page.gap(7.0),
            size: Size {
                width: Dimension::percent(1.0),
                height: Dimension::auto(),
            },
            ..Style::default()
        },
        Visual::Group,
        &pills,
    )
}

/// 在 `Look::Fluent` 下按双栏返回单个组合节点；其它外观保持原有单栏节点序列。
pub fn finish_dual(
    ui: &mut Ui<Message>,
    page: &Page,
    left_nodes: Vec<NodeId>,
    right_nodes: Vec<NodeId>,
) -> Result<Vec<NodeId>, RenderError> {
    if page.theme.look != Look::Fluent {
        return Ok(left_nodes);
    }
    let left = stacked_col(ui, page, &left_nodes)?;
    let right = stacked_col(ui, page, &right_nodes)?;
    Ok(vec![dual_pane(ui, page, left, right)?])
}
