//! 竹青外观的侧栏：logo 与「逸码」、搜索框、各页的导航项（当前页左边叠一段竹节），最下面是界面语言。

use std::sync::Arc;

use bamboo_slip::taffy::{
    Dimension, FlexDirection, JustifyContent, LengthPercentage, LengthPercentageAuto, NodeId,
    Position, Rect, Size, Style,
};
use bamboo_slip::{
    BoxPaint, Fill, FontSpec, FontWeight, NavItem, RenderError, TITLEBAR, TextStyle, Ui, Visual,
};

use super::{language, results, search_field};
use crate::i18n::tr;
use crate::message::Message;
use crate::page_id::PageId;
use crate::view::Page;

/// 侧栏宽度（点）：对齐澄青 `layout.json` 规范。
pub const WIDTH: f32 = 226.0;

pub fn sidebar(ui: &mut Ui<Message>, page: &Page) -> Result<NodeId, RenderError> {
    let brand = brand(ui, page)?;
    let search = search_field(ui, page)?;
    let items = if page.settings.search.active() {
        results(ui, page)?
    } else {
        navigation(ui, page)?
    };
    let list = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Column,
            gap: page.gap(1.0),
            margin: Rect {
                top: LengthPercentageAuto::length(page.px(12.0)),
                ..Rect::zero()
            },
            ..Style::default()
        },
        Visual::Group,
        &items,
    )?;
    let spacer = ui.scene().node(
        Style {
            flex_grow: 1.0,
            ..Style::default()
        },
        Visual::Group,
        &[],
    )?;
    let language = language(ui, page)?;
    let (vertical, horizontal) = (page.px(16.0), page.px(14.0));
    ui.scene().node(
        Style {
            size: Size {
                width: Dimension::length(page.px(WIDTH)),
                height: Dimension::auto(),
            },
            flex_shrink: 0.0,
            flex_direction: FlexDirection::Column,
            gap: page.gap(14.0),
            padding: Rect {
                left: LengthPercentage::length(horizontal),
                right: LengthPercentage::length(horizontal),
                top: LengthPercentage::length(page.px(TITLEBAR + 8.0)),
                bottom: LengthPercentage::length(vertical),
            },
            ..Style::default()
        },
        Visual::solid(page.palette.sidebar, 0.0),
        &[brand, search, list, spacer, language],
    )
}

/// 各页的导航项（按 4 分组 + 底部关于），当前页（或其所属父组）左边叠竹节。
fn navigation(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let owner = page.settings.page.sidebar_owner();
    ui.scope("nav", |ui| -> Result<Vec<NodeId>, RenderError> {
        let mut items = Vec::new();
        for (title, pages) in PageId::SIDEBAR_GROUPS {
            let visible: Vec<PageId> = pages.iter().copied().filter(|id| id.shown()).collect();
            if visible.is_empty() {
                continue;
            }
            items.push(super::group_header(ui, page, title)?);
            for id in visible {
                let selected = id == owner;
                let mut item = NavItem::new(id.sidebar_label())
                    .icon(Arc::new(id.glyph()))
                    .selected(selected);
                if selected {
                    item = item.accessory(joint(ui, page)?);
                }
                items.push(item.build(ui, theme, id, Message::Page(id))?);
            }
        }
        let selected = PageId::About == owner;
        let mut about = NavItem::new(PageId::About.label())
            .icon(Arc::new(PageId::About.glyph()))
            .selected(selected);
        if selected {
            about = about.accessory(joint(ui, page)?);
        }
        items.push(about.build(ui, theme, PageId::About, Message::Page(PageId::About))?);
        Ok(items)
    })
}

/// logo 加宋体的「逸码」。
fn brand(ui: &mut Ui<Message>, page: &Page) -> Result<NodeId, RenderError> {
    let mut children = Vec::new();
    if let Some(logo) = page.settings.active_logo() {
        let height = page.px(24.0);
        let (width, natural) = logo.size();
        children.push(ui.scene().node(
            Style {
                size: Size {
                    width: Dimension::length(height * width / natural),
                    height: Dimension::length(height),
                },
                ..Style::default()
            },
            Visual::Box(BoxPaint {
                fill: Some(Fill::Svg {
                    image: Arc::clone(logo),
                    slice: None,
                    px_per_unit: height / natural,
                }),
                border: None,
                radius: 0.0,
            }),
            &[],
        )?);
    }
    let font = FontSpec {
        weight: FontWeight(700),
        family: page.settings.serif,
        ..FontSpec::new(19.0, 26.0)
    };
    children.push(ui.scene().node(
        Style::default(),
        Visual::Text {
            text: tr("common.app_name").to_owned(),
            style: TextStyle::new(font.scaled(page.scale), 19.0, page.theme.colors.text, 1.0),
        },
        &[],
    )?);
    ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: bamboo_slip::taffy::AlignItems::CENTER,
            gap: page.gap(8.0),
            padding: Rect {
                left: LengthPercentage::length(page.px(6.0)),
                ..Rect::zero()
            },
            ..Style::default()
        },
        Visual::Group,
        &children,
    )
}

/// 当前页的竹节：选中项左边一段中间断开的竖线。
fn joint(ui: &mut Ui<Message>, page: &Page) -> Result<NodeId, RenderError> {
    let (thick, length) = (page.px(3.0), page.px(16.0));
    let part = length * 0.42;
    let mut pieces = Vec::new();
    for top in [0.0, length - part] {
        pieces.push(ui.scene().node(
            Style {
                position: Position::Absolute,
                size: Size {
                    width: Dimension::length(thick),
                    height: Dimension::length(part),
                },
                inset: Rect {
                    left: LengthPercentageAuto::length(0.0),
                    top: LengthPercentageAuto::length(top),
                    right: LengthPercentageAuto::auto(),
                    bottom: LengthPercentageAuto::auto(),
                },
                ..Style::default()
            },
            Visual::solid(page.theme.colors.accent, thick / 2.0),
            &[],
        )?);
    }
    let column = ui.scene().node(
        Style {
            size: Size {
                width: Dimension::length(thick),
                height: Dimension::length(length),
            },
            ..Style::default()
        },
        Visual::Group,
        &pieces,
    )?;
    ui.scene().node(
        Style {
            position: Position::Absolute,
            flex_direction: FlexDirection::Column,
            justify_content: JustifyContent::CENTER,
            inset: Rect {
                left: LengthPercentageAuto::length(-page.px(9.0)),
                top: LengthPercentageAuto::length(0.0),
                right: LengthPercentageAuto::auto(),
                bottom: LengthPercentageAuto::length(0.0),
            },
            ..Style::default()
        },
        Visual::Group,
        &[column],
    )
}
