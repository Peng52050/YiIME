//! Windows 11 设置的左侧导航：各页一行（Fluent 彩色图标），选中项左边一段强调色竖条；
//! 底部分隔线下是界面语言与「关于」。搜索框与标题栏在 [`super::super::titlebar`]。

use bamboo_slip::taffy::{
    AlignItems, Dimension, FlexDirection, JustifyContent, LengthPercentage, LengthPercentageAuto,
    NodeId, Rect, Size, Style,
};
use bamboo_slip::{BoxPaint, Color, Fill, RenderError, Ui, Visual};

use super::{language, logo, navigation};
use crate::message::Message;
use crate::page_id::PageId;
use crate::view::Page;

/// 导航宽度（点）：对齐澄青 `layout.json` 226pt 规范。
pub const WIDTH: f32 = 226.0;

/// 导航左右的内边距（点）：照 Win11 设置，选中块离窗口左边 16 点，右边留 4 点，再加内容区的边距到正文卡片约 28 点。
const SIDE: (f32, f32) = (16.0, 4.0);

/// 澄青侧栏顶部品牌区：34×34 翡翠渐变圆角徽标 + `YiIME` 主标与副标。
fn brand_header(ui: &mut Ui<Message>, page: &Page) -> Result<NodeId, RenderError> {
    let accent = page.theme.colors.accent;
    let icon = logo(ui, page, 24.0, 24.0)?;
    let badge = ui.scene().node(
        Style {
            size: Size {
                width: Dimension::length(page.px(34.0)),
                height: Dimension::length(page.px(34.0)),
            },
            flex_shrink: 0.0,
            justify_content: JustifyContent::CENTER,
            align_items: AlignItems::CENTER,
            ..Style::default()
        },
        Visual::Box(BoxPaint {
            fill: Some(Fill::Linear {
                angle: 140.0,
                stops: vec![
                    (Color::rgb(0x2F, 0xA8, 0x97), 0.0),
                    (accent, 0.52),
                    (Color::rgb(0x0B, 0x4A, 0x44), 1.0),
                ],
            }),
            border: None,
            radius: page.px(11.0),
        }),
        &[icon],
    )?;
    let title = ui.scene().node(
        Style::default(),
        Visual::Text {
            text: "YiIME".to_owned(),
            style: page.theme.text(20.0, 700, accent),
        },
        &[],
    )?;
    let sub = ui.scene().node(
        Style::default(),
        Visual::Text {
            text: crate::i18n::tr("common.app_name").to_owned(),
            style: page.theme.text(12.0, 500, page.theme.colors.secondary),
        },
        &[],
    )?;
    let labels = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Column,
            gap: page.gap(1.0),
            ..Style::default()
        },
        Visual::Group,
        &[title, sub],
    )?;
    ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            gap: page.gap(10.0),
            padding: Rect {
                left: LengthPercentage::length(page.px(6.0)),
                right: LengthPercentage::length(page.px(6.0)),
                top: LengthPercentage::length(page.px(8.0)),
                bottom: LengthPercentage::length(page.px(10.0)),
            },
            ..Style::default()
        },
        Visual::Group,
        &[badge, labels],
    )
}

pub fn sidebar(ui: &mut Ui<Message>, page: &Page) -> Result<NodeId, RenderError> {
    let brand = brand_header(ui, page)?;
    let mut items = Vec::new();
    for (title, pages) in PageId::SIDEBAR_GROUPS {
        let visible: Vec<PageId> = pages.iter().copied().filter(|id| id.shown()).collect();
        if visible.is_empty() {
            continue;
        }
        items.push(super::group_header(ui, page, title)?);
        items.extend(navigation(ui, page, &visible)?);
    }
    let list = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Column,
            gap: page.gap(2.0),
            flex_grow: 1.0,
            ..Style::default()
        },
        Visual::Group,
        &items,
    )?;
    let line = ui.scene().node(
        Style {
            size: Size {
                width: Dimension::auto(),
                height: Dimension::length(page.px(1.0)),
            },
            margin: Rect {
                left: LengthPercentageAuto::length(page.px(4.0)),
                right: LengthPercentageAuto::length(page.px(4.0)),
                top: LengthPercentageAuto::length(page.px(4.0)),
                bottom: LengthPercentageAuto::length(page.px(4.0)),
            },
            ..Style::default()
        },
        Visual::solid(page.theme.colors.line, 0.0),
        &[],
    )?;
    let language = language(ui, page)?;
    let mut bottom = vec![line, language];
    bottom.extend(navigation(ui, page, &[PageId::About])?);
    let seal = crate::view::cq::motifs::jade_seal(ui, page, 32.0)?;
    let seal_ver = ui.scene().node(
        Style::default(),
        Visual::Text {
            text: format!("v{}", env!("CARGO_PKG_VERSION")),
            style: page.theme.text(11.0, 500, page.theme.colors.secondary),
        },
        &[],
    )?;
    let seal_row = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            gap: page.gap(8.0),
            padding: Rect {
                left: LengthPercentage::length(page.px(6.0)),
                right: LengthPercentage::length(page.px(6.0)),
                top: LengthPercentage::length(page.px(6.0)),
                bottom: LengthPercentage::length(0.0),
            },
            ..Style::default()
        },
        Visual::Group,
        &[seal, seal_ver],
    )?;
    let mut bottom = bottom;
    bottom.push(seal_row);
    let bottom = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Column,
            gap: page.gap(4.0),
            ..Style::default()
        },
        Visual::Group,
        &bottom,
    )?;
    let inner = ui.scene().node(
        Style {
            flex_grow: 1.0,
            flex_direction: FlexDirection::Column,
            padding: Rect {
                left: LengthPercentage::length(page.px(SIDE.0)),
                right: LengthPercentage::length(page.px(SIDE.1 + 8.0)),
                top: LengthPercentage::length(page.px(6.0)),
                bottom: LengthPercentage::length(page.px(12.0)),
            },
            ..Style::default()
        },
        Visual::solid(page.palette.sidebar, 0.0),
        &[brand, list, bottom],
    )?;
    let right_border = ui.scene().node(
        Style {
            size: Size {
                width: Dimension::length(page.px(1.0).max(1.0)),
                height: Dimension::auto(),
            },
            flex_shrink: 0.0,
            ..Style::default()
        },
        Visual::solid(page.theme.colors.line, 0.0),
        &[],
    )?;
    ui.scene().node(
        Style {
            size: Size {
                width: Dimension::length(page.px(WIDTH)),
                height: Dimension::auto(),
            },
            flex_shrink: 0.0,
            flex_direction: FlexDirection::Row,
            ..Style::default()
        },
        Visual::Group,
        &[inner, right_border],
    )
}

/// 澄青单色线性 SVG 导航图标（选中态强调色，未选态次要色）。
pub fn icon(
    ui: &mut Ui<Message>,
    page: &Page,
    id: PageId,
    selected: bool,
) -> Result<NodeId, RenderError> {
    let tint = if selected {
        page.theme.colors.accent
    } else {
        page.theme.colors.secondary
    };
    crate::view::cq::icons::cq_icon(
        ui,
        page,
        crate::view::cq::icons::CqIcon::for_page(id),
        18.0,
        tint,
    )
}
