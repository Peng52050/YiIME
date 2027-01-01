//! 澄青全模块 HTML 1:1 布局原语（`Wave CD` / `Chengqing Native Engine v3`）。
//!
//! 严格对齐 `layout.json` 与 `settings-theme.json`：
//! - `.hero`: `30pt` 标题 + `.modes` 分区胶囊 + 右侧 `.primary` 主按钮
//! - `.cols`: `1.06fr : 1fr`（`gap 21pt`），窗口 `< 1151pt` 自动垂直堆叠
//! - `.card`: `radius 13pt`，`pad 22/24/14`，卡头 `19pt` Bold + 右侧 `20pt` 强调色图标
//! - `.item`: 左卡 `min-h 76pt` / 右卡 `min-h 64pt`，末行去底线
//! - `.switch`: 内嵌 `开`/`关` 文本胶囊，视觉 `28pt`，外包 `>= 36pt` 点击命中区
//! - `.tip`: 底部通栏信息/警告横幅，带前导线性图标

use bamboo_slip::taffy::{
    AlignItems, Dimension, FlexDirection, FlexWrap, JustifyContent, LengthPercentage,
    LengthPercentageAuto, NodeId, Rect, Size, Style,
};
use bamboo_slip::{
    BoxPaint, Color, Effect, EffectKind, Fill, Interact, RenderError, Ui, Visual, paragraph,
};

use crate::message::Message;
use crate::view::Page;
use crate::view::cq::CqTokens;
use crate::view::cq::icons::{CqIcon, cq_icon};

/// 澄青双栏阈值（逻辑像素）：`< 1151pt` 自动叠放为单栏。
pub const TWO_PANE_MIN_WIDTH: f32 = 1151.0;

/// 单行 `.hero` 页头：左侧 `30pt` 标题 + `.modes` 分区胶囊，右侧可选主操作按钮。
#[allow(dead_code)]
pub fn cq_hero(
    ui: &mut Ui<Message>,
    page: &Page,
    title: &str,
    modes: Option<NodeId>,
    cta: Option<NodeId>,
) -> Result<NodeId, RenderError> {
    let tok = CqTokens::of(page);
    let title_node = ui.scene().node(
        Style {
            flex_shrink: 0.0,
            ..Style::default()
        },
        Visual::Text {
            text: title.to_owned(),
            style: page.theme.text(28.0, 700, tok.heading),
        },
        &[],
    )?;
    let mut left_children = vec![title_node];
    if let Some(m) = modes {
        left_children.push(m);
    }
    let left = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            align_items: AlignItems::CENTER,
            gap: page.gap(14.0),
            min_size: Size {
                width: LengthPercentageAuto::length(0.0),
                height: LengthPercentageAuto::auto(),
            },
            ..Style::default()
        },
        Visual::Group,
        &left_children,
    )?;
    let mut children = vec![left];
    if let Some(btn) = cta {
        children.push(btn);
    }
    ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            align_items: AlignItems::CENTER,
            justify_content: JustifyContent::SPACE_BETWEEN,
            gap: page.gap(12.0),
            padding: Rect {
                left: LengthPercentage::length(0.0),
                right: LengthPercentage::length(0.0),
                top: LengthPercentage::length(page.px(18.0)),
                bottom: LengthPercentage::length(page.px(14.0)),
            },
            size: Size {
                width: Dimension::percent(1.0),
                height: Dimension::auto(),
            },
            ..Style::default()
        },
        Visual::Group,
        &children,
    )
}

/// `.modes` 二级分区胶囊切换槽（例如 `[切换与管理 | 输入规则]`）。
#[allow(dead_code)]
pub fn cq_modes_pill(
    ui: &mut Ui<Message>,
    page: &Page,
    key_prefix: &'static str,
    items: &[(&str, bool, Message)],
) -> Result<NodeId, RenderError> {
    let colors = &page.theme.colors;
    let mut kids = Vec::with_capacity(items.len());
    for (idx, (label, active, msg)) in items.iter().enumerate() {
        let fg = if *active {
            colors.text
        } else {
            colors.secondary
        };
        let txt = ui.scene().node(
            Style::default(),
            Visual::Text {
                text: (*label).to_owned(),
                style: page.theme.text(13.0, if *active { 650 } else { 500 }, fg),
            },
            &[],
        )?;
        let paint = if *active {
            Visual::Box(BoxPaint {
                fill: Some(Fill::Solid(colors.surface)),
                border: Some((page.px(1.0).max(1.0), colors.line)),
                radius: page.px(6.0),
            })
        } else {
            Visual::Group
        };
        let pill = ui.scene().node(
            Style {
                align_items: AlignItems::CENTER,
                justify_content: JustifyContent::CENTER,
                min_size: Size {
                    width: LengthPercentageAuto::auto(),
                    height: LengthPercentageAuto::length(page.px(28.0)),
                },
                padding: Rect {
                    left: LengthPercentage::length(page.px(12.0)),
                    right: LengthPercentage::length(page.px(12.0)),
                    top: LengthPercentage::length(page.px(4.0)),
                    bottom: LengthPercentage::length(page.px(4.0)),
                },
                ..Style::default()
            },
            paint,
            &[txt],
        )?;
        ui.interact(
            pill,
            ui.key(("cq-mode", key_prefix, idx)),
            Interact::new().on_click(msg.clone()),
        );
        kids.push(pill);
    }
    ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            gap: page.gap(2.0),
            padding: Rect {
                left: LengthPercentage::length(page.px(4.0)),
                right: LengthPercentage::length(page.px(4.0)),
                top: LengthPercentage::length(page.px(4.0)),
                bottom: LengthPercentage::length(page.px(4.0)),
            },
            ..Style::default()
        },
        Visual::Box(BoxPaint {
            fill: Some(Fill::Solid(colors.well)),
            border: Some((page.px(1.0).max(1.0), colors.line)),
            radius: page.px(10.0),
        }),
        &kids,
    )
}

/// Hero 右侧实心主操作按钮（如 `管理方案 →`、`应用外观 →`）。
#[allow(dead_code)]
pub fn cq_primary_btn(
    ui: &mut Ui<Message>,
    page: &Page,
    key_id: &'static str,
    label: &str,
    msg: Message,
) -> Result<NodeId, RenderError> {
    let colors = &page.theme.colors;
    let txt = ui.scene().node(
        Style::default(),
        Visual::Text {
            text: label.to_owned(),
            style: page.theme.text(13.5, 650, colors.on_accent),
        },
        &[],
    )?;
    let arrow = cq_icon(ui, page, CqIcon::ArrowRight, 14.0, colors.on_accent)?;
    let btn = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            gap: page.gap(6.0),
            min_size: Size {
                width: LengthPercentageAuto::auto(),
                height: LengthPercentageAuto::length(page.px(36.0)),
            },
            padding: Rect {
                left: LengthPercentage::length(page.px(18.0)),
                right: LengthPercentage::length(page.px(16.0)),
                top: LengthPercentage::length(page.px(8.0)),
                bottom: LengthPercentage::length(page.px(8.0)),
            },
            ..Style::default()
        },
        Visual::Box(BoxPaint {
            fill: Some(Fill::Solid(colors.accent)),
            border: None,
            radius: page.px(9.0),
        }),
        &[txt, arrow],
    )?;
    ui.interact(
        btn,
        ui.key(("cq-cta", key_id)),
        Interact::new().on_click(msg),
    );
    Ok(btn)
}

/// 响应式双栏固定预览骨架（`WCL.5`）：宽屏下左栏独立滚动（`Interact::scrolls`）、右栏固定预览；窄屏自动堆叠。
#[allow(dead_code)]
pub fn sticky_split_pane(
    ui: &mut Ui<Message>,
    page: &Page,
    scroll_key: &'static str,
    left: NodeId,
    right: NodeId,
) -> Result<NodeId, RenderError> {
    let wide = (page.window.0 / page.scale.max(0.1)) >= TWO_PANE_MIN_WIDTH;
    if !wide {
        return cq_cols(ui, page, left, right);
    }
    let left_viewport = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Column,
            flex_grow: 1.06,
            flex_shrink: 1.0,
            flex_basis: Dimension::length(0.0),
            min_size: Size {
                width: LengthPercentageAuto::length(0.0),
                height: LengthPercentageAuto::length(0.0),
            },
            overflow: bamboo_slip::taffy::Point {
                x: bamboo_slip::taffy::Overflow::Clip,
                y: bamboo_slip::taffy::Overflow::Scroll,
            },
            ..Style::default()
        },
        Visual::Group,
        &[left],
    )?;
    let vkey = ui.key(("sticky-split", scroll_key));
    ui.interact(left_viewport, vkey, Interact::new().scrolls(left));
    let right_pane = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Column,
            flex_grow: 1.0,
            flex_shrink: 1.0,
            flex_basis: Dimension::length(0.0),
            min_size: Size {
                width: LengthPercentageAuto::length(0.0),
                height: LengthPercentageAuto::auto(),
            },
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
        &[left_viewport, right_pane],
    )
}

/// 响应式 `.cols` 双栏容器：`1.06fr : 1fr`（`gap 21pt`），窗口 `< 1151pt` 自动堆叠。
#[allow(dead_code)]
pub fn cq_cols(
    ui: &mut Ui<Message>,
    page: &Page,
    left: NodeId,
    right: NodeId,
) -> Result<NodeId, RenderError> {
    let wide = (page.window.0 / page.scale.max(0.1)) >= TWO_PANE_MIN_WIDTH;
    let wrap = |ui: &mut Ui<Message>, child: NodeId, grow: f32| -> Result<NodeId, RenderError> {
        ui.scene().node(
            Style {
                flex_direction: FlexDirection::Column,
                flex_grow: if wide { grow } else { 0.0 },
                flex_shrink: 1.0,
                flex_basis: if wide {
                    Dimension::length(0.0)
                } else {
                    Dimension::auto()
                },
                min_size: Size {
                    width: LengthPercentageAuto::length(0.0),
                    height: LengthPercentageAuto::auto(),
                },
                size: Size {
                    width: if wide {
                        Dimension::auto()
                    } else {
                        Dimension::percent(1.0)
                    },
                    height: Dimension::auto(),
                },
                ..Style::default()
            },
            Visual::Group,
            &[child],
        )
    };
    let l = wrap(ui, left, 1.06)?;
    let r = wrap(ui, right, 1.0)?;
    ui.scene().node(
        Style {
            flex_direction: if wide {
                FlexDirection::Row
            } else {
                FlexDirection::Column
            },
            align_items: if wide {
                AlignItems::FLEX_START
            } else {
                AlignItems::STRETCH
            },
            gap: page.gap(21.0),
            size: Size {
                width: Dimension::percent(1.0),
                height: Dimension::auto(),
            },
            ..Style::default()
        },
        Visual::Group,
        &[l, r],
    )
}

/// 带右上方线性图标的澄青标准圆角卡片（`border-radius: 13pt`）。
#[allow(dead_code)]
pub fn cq_card_icon(
    ui: &mut Ui<Message>,
    page: &Page,
    title: &str,
    icon: CqIcon,
    rows: &[NodeId],
) -> Result<NodeId, RenderError> {
    let tok = CqTokens::of(page);
    let colors = &page.theme.colors;
    let heading = ui.scene().node(
        Style::default(),
        Visual::Text {
            text: title.to_owned(),
            style: page.theme.text(18.0, 700, tok.heading),
        },
        &[],
    )?;
    let glyph = cq_icon(ui, page, icon, 19.0, colors.accent)?;
    let header = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            justify_content: JustifyContent::SPACE_BETWEEN,
            padding: Rect {
                left: LengthPercentage::length(0.0),
                right: LengthPercentage::length(0.0),
                top: LengthPercentage::length(0.0),
                bottom: LengthPercentage::length(page.px(6.0)),
            },
            size: Size {
                width: Dimension::percent(1.0),
                height: Dimension::auto(),
            },
            ..Style::default()
        },
        Visual::Group,
        &[heading, glyph],
    )?;
    let mut kids = Vec::with_capacity(rows.len() + 1);
    kids.push(header);
    kids.extend_from_slice(rows);
    let card = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Column,
            padding: Rect {
                left: LengthPercentage::length(page.px(24.0)),
                right: LengthPercentage::length(page.px(24.0)),
                top: LengthPercentage::length(page.px(20.0)),
                bottom: LengthPercentage::length(page.px(12.0)),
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
        &kids,
    )?;
    ui.scene().set_effects(
        card,
        vec![Effect {
            kind: EffectKind::DropShadow,
            x: 0.0,
            y: page.px(3.0),
            blur: page.px(9.0),
            spread: 0.0,
            color: tok.shadow,
        }],
    );
    Ok(card)
}

/// 澄青卡片行（左卡 `min_h = 72pt`，右卡 `min_h = 60pt`，末行去底线）。
#[allow(dead_code)]
pub fn cq_row(
    ui: &mut Ui<Message>,
    page: &Page,
    title: &str,
    hint: Option<&str>,
    control: NodeId,
    compact: bool,
    is_last: bool,
) -> Result<NodeId, RenderError> {
    let colors = &page.theme.colors;
    let title_node = ui.scene().node(
        Style::default(),
        Visual::Text {
            text: title.to_owned(),
            style: page.theme.text(14.5, 620, colors.text),
        },
        &[],
    )?;
    let mut text_kids = vec![title_node];
    if let Some(sub) = hint.filter(|s| !s.is_empty()) {
        text_kids.push(paragraph(ui, &page.theme, sub, Some(colors.secondary))?);
    }
    let left = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Column,
            flex_grow: 1.0,
            flex_shrink: 1.0,
            gap: page.gap(3.0),
            min_size: Size {
                width: LengthPercentageAuto::length(0.0),
                height: LengthPercentageAuto::auto(),
            },
            ..Style::default()
        },
        Visual::Group,
        &text_kids,
    )?;
    let row = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            justify_content: JustifyContent::SPACE_BETWEEN,
            gap: page.gap(14.0),
            min_size: Size {
                width: LengthPercentageAuto::percent(1.0),
                height: LengthPercentageAuto::length(page.px(if compact { 58.0 } else { 70.0 })),
            },
            padding: Rect {
                left: LengthPercentage::length(0.0),
                right: LengthPercentage::length(0.0),
                top: LengthPercentage::length(page.px(if compact { 9.0 } else { 11.0 })),
                bottom: LengthPercentage::length(page.px(if compact { 9.0 } else { 11.0 })),
            },
            ..Style::default()
        },
        Visual::Group,
        &[left, control],
    )?;
    if is_last {
        return Ok(row);
    }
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
    ui.scene().node(
        Style {
            flex_direction: FlexDirection::Column,
            size: Size {
                width: Dimension::percent(1.0),
                height: Dimension::auto(),
            },
            ..Style::default()
        },
        Visual::Group,
        &[row, divider],
    )
}

/// 澄青预览井（`.illustration`，`bg: well`，`radius: 10pt`）。
#[allow(dead_code)]
pub fn cq_well(
    ui: &mut Ui<Message>,
    page: &Page,
    children: &[NodeId],
) -> Result<NodeId, RenderError> {
    let colors = &page.theme.colors;
    ui.scene().node(
        Style {
            flex_direction: FlexDirection::Column,
            gap: page.gap(10.0),
            padding: Rect {
                left: LengthPercentage::length(page.px(18.0)),
                right: LengthPercentage::length(page.px(18.0)),
                top: LengthPercentage::length(page.px(16.0)),
                bottom: LengthPercentage::length(page.px(16.0)),
            },
            margin: Rect {
                left: LengthPercentageAuto::length(0.0),
                right: LengthPercentageAuto::length(0.0),
                top: LengthPercentageAuto::length(page.px(8.0)),
                bottom: LengthPercentageAuto::length(page.px(6.0)),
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
        children,
    )
}

/// 状态徽章（正常：薄荷翡翠；警告：琥珀）。
#[allow(dead_code)]
pub fn cq_badge(
    ui: &mut Ui<Message>,
    page: &Page,
    text: &str,
    warning: bool,
) -> Result<NodeId, RenderError> {
    let tok = CqTokens::of(page);
    let colors = &page.theme.colors;
    let (bg, fg) = if warning {
        (tok.warning_surface, tok.warning)
    } else {
        (colors.chip, colors.chip_text)
    };
    let label = ui.scene().node(
        Style::default(),
        Visual::Text {
            text: text.to_owned(),
            style: page.theme.text(12.0, 620, fg),
        },
        &[],
    )?;
    ui.scene().node(
        Style {
            align_items: AlignItems::CENTER,
            justify_content: JustifyContent::CENTER,
            min_size: Size {
                width: LengthPercentageAuto::auto(),
                height: LengthPercentageAuto::length(page.px(26.0)),
            },
            padding: Rect {
                left: LengthPercentage::length(page.px(10.0)),
                right: LengthPercentage::length(page.px(10.0)),
                top: LengthPercentage::length(page.px(3.0)),
                bottom: LengthPercentage::length(page.px(3.0)),
            },
            ..Style::default()
        },
        Visual::Box(BoxPaint {
            fill: Some(Fill::Solid(bg)),
            border: None,
            radius: page.px(6.0),
        }),
        &[label],
    )
}

/// 澄青色卡条（`32-window` 专用：页面 / 卡片 / 正文 / 主色）。
#[allow(dead_code)]
pub fn cq_swatch_strip(
    ui: &mut Ui<Message>,
    page: &Page,
    swatches: &[(&str, Color, &str)],
) -> Result<NodeId, RenderError> {
    let colors = &page.theme.colors;
    let mut cols = Vec::with_capacity(swatches.len());
    for (name, color, hex) in swatches {
        let chip = ui.scene().node(
            Style {
                size: Size {
                    width: Dimension::percent(1.0),
                    height: Dimension::length(page.px(48.0)),
                },
                ..Style::default()
            },
            Visual::Box(BoxPaint {
                fill: Some(Fill::Solid(*color)),
                border: Some((page.px(1.0).max(1.0), colors.line)),
                radius: page.px(8.0),
            }),
            &[],
        )?;
        let n = ui.scene().node(
            Style::default(),
            Visual::Text {
                text: (*name).to_owned(),
                style: page.theme.text(12.5, 650, colors.text),
            },
            &[],
        )?;
        let h = ui.scene().node(
            Style::default(),
            Visual::Text {
                text: (*hex).to_owned(),
                style: page.theme.text(11.0, 500, colors.secondary),
            },
            &[],
        )?;
        cols.push(ui.scene().node(
            Style {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::CENTER,
                flex_grow: 1.0,
                flex_basis: Dimension::length(0.0),
                gap: page.gap(4.0),
                ..Style::default()
            },
            Visual::Group,
            &[chip, n, h],
        )?);
    }
    ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            gap: page.gap(10.0),
            size: Size {
                width: Dimension::percent(1.0),
                height: Dimension::auto(),
            },
            ..Style::default()
        },
        Visual::Group,
        &cols,
    )
}

/// 底部通栏提示横幅（带前导 `Info`/`Warning` 图标，自动换行）。
#[allow(dead_code)]
pub fn cq_tip_banner(
    ui: &mut Ui<Message>,
    page: &Page,
    text: &str,
    warning: bool,
) -> Result<NodeId, RenderError> {
    let tok = CqTokens::of(page);
    let colors = &page.theme.colors;
    let (bg, fg, icon) = if warning {
        (tok.warning_surface, tok.warning, CqIcon::Warning)
    } else {
        (colors.chip, colors.chip_text, CqIcon::Info)
    };
    let glyph = cq_icon(ui, page, icon, 16.0, fg)?;
    let msg = paragraph(ui, &page.theme, text, Some(fg))?;
    ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            gap: page.gap(10.0),
            padding: Rect {
                left: LengthPercentage::length(page.px(18.0)),
                right: LengthPercentage::length(page.px(18.0)),
                top: LengthPercentage::length(page.px(13.0)),
                bottom: LengthPercentage::length(page.px(13.0)),
            },
            size: Size {
                width: Dimension::percent(1.0),
                height: Dimension::auto(),
            },
            ..Style::default()
        },
        Visual::Box(BoxPaint {
            fill: Some(Fill::Solid(bg)),
            border: None,
            radius: page.px(10.0),
        }),
        &[glyph, msg],
    )
}
