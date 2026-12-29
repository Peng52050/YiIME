//! 右边的内容区，按外观排：竹青整页可滚；macOS 顶上浮着一条工具栏（前后箭头加页名），下面居中一栏从它底下滚过；
//! Windows 内容区顶上是 28 点的页标题，跟着整页一起滚。

use std::sync::Arc;

use bamboo_slip::taffy::{
    AlignItems, Dimension, FlexDirection, FlexWrap, JustifyContent, LengthPercentage,
    LengthPercentageAuto, NodeId, Position, Rect, Size, Style,
};
use bamboo_slip::{
    BoxPaint, Fill, Interact, Look, RenderError, ScrollArea, TITLEBAR, Ui, Visual, paragraph,
};

use super::Page;
use super::icons::Glyph;
use crate::i18n::tr_args;
use crate::message::Message;

/// macOS 工具栏的高度与下沿渐隐的高度（点）。
const TOOLBAR: f32 = 52.0;

const TOOLBAR_FADE: f32 = 14.0;

/// 64 样本环缓冲记录设置页渲染耗时并计算实时 P95（`WBD.17`）。
fn record_page_render_ms(elapsed_ms: f64) -> (f64, usize) {
    use std::cell::RefCell;
    const CAP: usize = 64;
    thread_local! {
        static SAMPLES: RefCell<(Vec<f64>, usize)> = RefCell::new((Vec::with_capacity(CAP), 0));
    }
    SAMPLES.with(|cell| {
        let (buf, cursor) = &mut *cell.borrow_mut();
        if buf.len() < CAP {
            buf.push(elapsed_ms);
        } else {
            buf[*cursor % CAP] = elapsed_ms;
        }
        *cursor = cursor.wrapping_add(1);
        let mut sorted = buf.clone();
        sorted.sort_by(f64::total_cmp);
        let idx = (sorted.len() * 95).div_ceil(100).saturating_sub(1);
        (sorted.get(idx).copied().unwrap_or(elapsed_ms), sorted.len())
    })
}

/// 内容区左右的边距（点）。
pub fn padding(look: Look) -> f32 {
    match look {
        Look::Plain => 22.0,
        Look::Mac => 16.0,
        Look::Fluent => 36.0,
    }
}

/// 按当前窗口宽度（点）弹性收敛边距，兼顾宽屏呼吸感与 `640–830pt` 窄窗可用性。
pub fn padding_for(look: Look, window_w: f32) -> f32 {
    if look == Look::Fluent && window_w < 900.0 {
        18.0
    } else {
        padding(look)
    }
}

/// 内容一栏最宽多少点：对齐澄青 `layout.json` `full_width_cap = 1480`（扣除侧栏 `226pt`）。
pub fn max_width(look: Look) -> Option<f32> {
    match look {
        Look::Plain => None,
        Look::Mac => Some(620.0),
        Look::Fluent => Some(1254.0),
    }
}

/// 澄青顶部面包屑分组名。
fn owner_group_label(page: crate::page_id::PageId) -> &'static str {
    let owner = page.sidebar_owner();
    for (title_key, members) in crate::page_id::PageId::SIDEBAR_GROUPS {
        if members.contains(&owner) {
            return crate::i18n::tr(title_key);
        }
    }
    crate::i18n::tr("page.about")
}

/// 澄青 `.modes` 三态外观切换胶囊（跟随系统 / 浅色 / 深色），与候选框完全解耦。
fn appearance_pills(ui: &mut Ui<Message>, page: &Page) -> Result<NodeId, RenderError> {
    let raw = page
        .settings
        .config
        .general
        .settings_appearance
        .trim()
        .to_ascii_lowercase();
    let current = match raw.as_str() {
        "light" => "light",
        "dark" => "dark",
        _ => "system",
    };
    let colors = &page.theme.colors;
    let mut btns = Vec::with_capacity(3);
    for (val, label) in [("system", "跟随"), ("light", "浅色"), ("dark", "深色")] {
        let active = current == val;
        let key = ui.key(("settings-appearance-pill", val));
        let st = ui.state(key);
        let fill = if active {
            Some(Fill::Solid(colors.surface))
        } else if st.hovered {
            Some(Fill::Solid(colors.hover))
        } else {
            None
        };
        let fg = if active || st.hovered {
            colors.accent
        } else {
            colors.secondary
        };
        let txt = ui.scene().node(
            Style::default(),
            Visual::Text {
                text: label.to_owned(),
                style: page.theme.text(13.0, if active { 650 } else { 500 }, fg),
            },
            &[],
        )?;
        let btn = ui.scene().node(
            Style {
                padding: Rect {
                    left: LengthPercentage::length(page.px(11.0)),
                    right: LengthPercentage::length(page.px(11.0)),
                    top: LengthPercentage::length(page.px(4.0)),
                    bottom: LengthPercentage::length(page.px(4.0)),
                },
                justify_content: JustifyContent::CENTER,
                align_items: AlignItems::CENTER,
                ..Style::default()
            },
            Visual::Box(BoxPaint {
                fill,
                border: None,
                radius: page.px(6.0),
            }),
            &[txt],
        )?;
        ui.interact(
            btn,
            key,
            Interact::new().on_click(Message::set("general", "settings_appearance", val)),
        );
        btns.push(btn);
    }
    ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            gap: page.gap(3.0),
            padding: Rect {
                left: LengthPercentage::length(page.px(3.0)),
                right: LengthPercentage::length(page.px(3.0)),
                top: LengthPercentage::length(page.px(3.0)),
                bottom: LengthPercentage::length(page.px(3.0)),
            },
            ..Style::default()
        },
        Visual::Box(BoxPaint {
            fill: Some(Fill::Solid(colors.well)),
            border: Some((page.px(1.0).max(1.0), colors.line)),
            radius: page.px(9.0),
        }),
        &btns,
    )
}

/// 澄青主区顶部面包屑栏（`.bar`）：窄窗折叠侧栏入口 + 分组 / 当前页 + 独立外观胶囊。
fn chengqing_topbar(
    ui: &mut Ui<Message>,
    page: &Page,
    compact_nav: bool,
) -> Result<NodeId, RenderError> {
    let colors = &page.theme.colors;
    let mut left_items = Vec::new();
    if compact_nav {
        let menu_btn = bamboo_slip::Button::new(if page.settings.nav_drawer_open {
            "收起"
        } else {
            "导航"
        })
        .build(
            ui,
            &page.theme,
            "toggle-nav-drawer",
            Message::ToggleNavDrawer,
        )?;
        left_items.push(menu_btn);
    }
    let owner_label = owner_group_label(page.settings.page);
    let current_label = page.settings.page.label();
    left_items.push(ui.scene().node(
        Style::default(),
        Visual::Text {
            text: owner_label.to_owned(),
            style: page.theme.text(13.5, 500, colors.secondary),
        },
        &[],
    )?);
    if owner_label != current_label {
        left_items.push(ui.scene().node(
            Style::default(),
            Visual::Text {
                text: "/".to_owned(),
                style: page.theme.text(13.5, 400, colors.secondary),
            },
            &[],
        )?);
        left_items.push(ui.scene().node(
            Style::default(),
            Visual::Text {
                text: current_label.to_owned(),
                style: page.theme.text(13.5, 600, colors.text),
            },
            &[],
        )?);
    }
    let crumb = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            gap: page.gap(8.0),
            ..Style::default()
        },
        Visual::Group,
        &left_items,
    )?;
    let modes = appearance_pills(ui, page)?;
    let bar = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            justify_content: JustifyContent::SPACE_BETWEEN,
            flex_wrap: FlexWrap::Wrap,
            gap: page.gap(12.0),
            padding: Rect {
                left: LengthPercentage::length(0.0),
                right: LengthPercentage::length(0.0),
                top: LengthPercentage::length(page.px(12.0)),
                bottom: LengthPercentage::length(page.px(12.0)),
            },
            ..Style::default()
        },
        Visual::Group,
        &[crumb, modes],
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
            size: Size {
                width: Dimension::percent(1.0),
                height: Dimension::auto(),
            },
            ..Style::default()
        },
        Visual::Group,
        &[bar, line],
    )
}

/// 澄青 `.hero` 页头区：30pt 粗体主标题 + 翡翠浅底分组徽章。
fn chengqing_hero(ui: &mut Ui<Message>, page: &Page) -> Result<NodeId, RenderError> {
    let colors = &page.theme.colors;
    let title = text(
        ui,
        page,
        page.settings.page.sidebar_owner().sidebar_label(),
        30.0,
        700,
    )?;
    let kicker_txt = ui.scene().node(
        Style::default(),
        Visual::Text {
            text: owner_group_label(page.settings.page).to_owned(),
            style: page.theme.text(12.5, 650, colors.chip_text),
        },
        &[],
    )?;
    let kicker = ui.scene().node(
        Style {
            padding: Rect {
                left: LengthPercentage::length(page.px(10.0)),
                right: LengthPercentage::length(page.px(10.0)),
                top: LengthPercentage::length(page.px(4.0)),
                bottom: LengthPercentage::length(page.px(4.0)),
            },
            align_items: AlignItems::CENTER,
            justify_content: JustifyContent::CENTER,
            ..Style::default()
        },
        Visual::Box(BoxPaint {
            fill: Some(Fill::Solid(colors.chip)),
            border: None,
            radius: page.px(6.0),
        }),
        &[kicker_txt],
    )?;
    ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            flex_wrap: FlexWrap::Wrap,
            gap: page.gap(12.0),
            padding: Rect {
                left: LengthPercentage::length(0.0),
                right: LengthPercentage::length(0.0),
                top: LengthPercentage::length(page.px(18.0)),
                bottom: LengthPercentage::length(page.px(10.0)),
            },
            ..Style::default()
        },
        Visual::Group,
        &[title, kicker],
    )
}

/// 澄青长页通用下划线子 Tab：非 Fluent 外观返回 `(0, None)` 保持原有全量展示。
pub(crate) fn page_subtabs(
    ui: &mut Ui<Message>,
    page: &Page,
    page_id: crate::page_id::PageId,
    scope: &'static str,
    labels: &[&str],
) -> Result<(usize, Option<NodeId>), RenderError> {
    // 建搜索索引时（`Page::expand_all`）各子 Tab 的行都要建出来：收着的从属项也得搜得到。
    if page.theme.look != Look::Fluent || page.expand_all {
        return Ok((0, None));
    }
    let selected = page
        .settings
        .page_tabs
        .get(&page_id)
        .copied()
        .unwrap_or(0)
        .min(labels.len().saturating_sub(1));
    let bar = underline_tabs(ui, page, scope, labels, selected, move |idx| {
        Message::PageTab(page_id, idx)
    })?;
    Ok((selected, Some(bar)))
}

/// 澄青 `.tabs` 通用下划线子标签栏：透明底、`24pt` 间距、选中项 `3px` 翡翠底线。
pub(crate) fn underline_tabs(
    ui: &mut Ui<Message>,
    page: &Page,
    scope: &'static str,
    labels: &[&str],
    selected: usize,
    on_select: impl Fn(usize) -> Message,
) -> Result<NodeId, RenderError> {
    let colors = &page.theme.colors;
    let mut tab_nodes = Vec::with_capacity(labels.len());
    for (idx, &label) in labels.iter().enumerate() {
        let active = idx == selected;
        let key = ui.key((scope, idx));
        let st = ui.state(key);
        let fg = if active || st.hovered {
            colors.accent
        } else {
            colors.secondary
        };
        let txt = ui.scene().node(
            Style::default(),
            Visual::Text {
                text: label.to_owned(),
                style: page.theme.text(15.0, if active { 650 } else { 500 }, fg),
            },
            &[],
        )?;
        let underline = ui.scene().node(
            Style {
                size: Size {
                    width: Dimension::percent(1.0),
                    height: Dimension::length(page.px(3.0).max(2.0)),
                },
                ..Style::default()
            },
            if active {
                Visual::solid(colors.accent, page.px(1.5))
            } else {
                Visual::Group
            },
            &[],
        )?;
        let node = ui.scene().node(
            Style {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::CENTER,
                gap: page.gap(8.0),
                padding: Rect {
                    left: LengthPercentage::length(page.px(2.0)),
                    right: LengthPercentage::length(page.px(2.0)),
                    top: LengthPercentage::length(page.px(4.0)),
                    bottom: LengthPercentage::length(0.0),
                },
                ..Style::default()
            },
            Visual::Group,
            &[txt, underline],
        )?;
        ui.interact(node, key, Interact::new().on_click(on_select(idx)));
        tab_nodes.push(node);
    }
    let row = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            gap: page.gap(24.0),
            ..Style::default()
        },
        Visual::Group,
        &tab_nodes,
    )?;
    let rule = ui.scene().node(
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
            margin: Rect {
                left: LengthPercentageAuto::length(0.0),
                right: LengthPercentageAuto::length(0.0),
                top: LengthPercentageAuto::length(0.0),
                bottom: LengthPercentageAuto::length(page.px(10.0)),
            },
            ..Style::default()
        },
        Visual::Group,
        &[row, rule],
    )
}

pub fn content(ui: &mut Ui<Message>, page: &Page) -> Result<NodeId, RenderError> {
    let look = page.theme.look;
    let start = ui.scene().node(
        Style {
            position: Position::Absolute,
            size: Size {
                width: Dimension::length(1.0),
                height: Dimension::length(1.0),
            },
            inset: Rect {
                left: LengthPercentageAuto::length(0.0),
                top: LengthPercentageAuto::length(0.0),
                ..Rect::auto()
            },
            ..Style::default()
        },
        Visual::Group,
        &[],
    )?;
    ui.interact(
        start,
        super::page_start_key(page.settings.page),
        Interact::new(),
    );
    let mut children = vec![start];
    let window_w = page.window.0 / page.scale;
    if look == Look::Fluent {
        children.push(chengqing_topbar(ui, page, window_w < 831.0)?);
        children.push(chengqing_hero(ui, page)?);
    }
    let tabs: Vec<_> = page
        .settings
        .page
        .tab_group()
        .iter()
        .copied()
        .filter(|id| id.shown())
        .collect();
    if tabs.len() >= 2 {
        let labels: Vec<&str> = tabs.iter().map(|id| id.label()).collect();
        let selected = tabs
            .iter()
            .position(|&id| id == page.settings.page)
            .unwrap_or(0);
        if look == Look::Fluent {
            children.push(underline_tabs(
                ui,
                page,
                "page-tab",
                &labels,
                selected,
                |idx| Message::Page(tabs[idx]),
            )?);
        } else {
            let mut tab_nodes = Vec::with_capacity(tabs.len());
            for tab in tabs {
                let mut builder = bamboo_slip::Button::new(tab.label());
                if tab == page.settings.page {
                    builder = builder.primary();
                }
                let btn = builder.build(ui, &page.theme, ("page-tab", tab), Message::Page(tab))?;
                tab_nodes.push(btn);
            }
            let bar = ui.scene().node(
                Style {
                    flex_direction: FlexDirection::Row,
                    gap: page.gap(8.0),
                    padding: Rect {
                        top: LengthPercentage::length(page.px(2.0)),
                        bottom: LengthPercentage::length(page.px(4.0)),
                        left: LengthPercentage::length(0.0),
                        right: LengthPercentage::length(0.0),
                    },
                    ..Style::default()
                },
                Visual::Group,
                &tab_nodes,
            )?;
            children.push(bar);
        }
    }
    // 配置文件读不了时每页顶上都说一声：界面这时是缺省值，不是文件里写的
    if let Some(error) = &page.settings.config_error {
        let text = tr_args("common.config_error", &[("error", error)]);
        children.push(paragraph(ui, &page.theme, &text, None)?);
    }
    // 启动/切换时发现词库、方案或符号源文件比二进制缓存更新，提示一键重新部署
    if !page.settings.dirty_deploy.is_empty() {
        let items = page.settings.dirty_deploy.join(", ");
        let msg = tr_args("common.deploy_pending", &[("items", &items)]);
        let btn = bamboo_slip::Button::new(crate::i18n::tr("common.deploy_now")).build(
            ui,
            &page.theme,
            "deploy-all-binaries",
            Message::DeployAllBinaries,
        )?;
        let row = bamboo_slip::SettingRow::new(&msg)
            .stacked()
            .control(btn)
            .build(ui, &page.theme)?;
        children.push(row);
    }
    if let Some(("deploy", text)) = &page.settings.notice {
        children.push(paragraph(ui, &page.theme, text, None)?);
    }
    // 已移除全局顶部“缺少可选扩展资产”告警横幅：可选扩展资产统一归口在「词库管理」与「智能模型」页内按需勾选下载。
    let render_started = std::time::Instant::now();
    children.extend(super::page_children(ui, page, page.settings.page)?);
    let elapsed_ms = render_started.elapsed().as_secs_f64() * 1000.0;
    let (p95_ms, samples) = record_page_render_ms(elapsed_ms);
    tracing::debug!(
        page = ?page.settings.page,
        elapsed_ms,
        p95_ms,
        samples,
        "settings page rendered"
    );
    children.extend(super::help::help(ui, page)?);
    let pad = padding_for(look, window_w);
    let side = LengthPercentage::length(page.px(pad));
    let top = match look {
        Look::Plain => TITLEBAR + 12.0,
        Look::Mac => TOOLBAR + 4.0,
        Look::Fluent => 0.0,
    };
    let column = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Column,
            gap: page.gap(if look == Look::Fluent { 10.0 } else { 6.0 }),
            size: Size {
                width: Dimension::percent(1.0),
                height: Dimension::auto(),
            },
            max_size: Size {
                width: max_width(look).map_or(LengthPercentageAuto::auto(), |width| {
                    LengthPercentageAuto::length(page.px(width + pad * 2.0))
                }),
                height: LengthPercentageAuto::auto(),
            },
            padding: Rect {
                left: side,
                right: side,
                top: LengthPercentage::length(page.px(top)),
                bottom: LengthPercentage::length(page.px(24.0)),
            },
            ..Style::default()
        },
        Visual::Group,
        &children,
    )?;
    let column = if look == Look::Mac {
        ui.scene().node(
            Style {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::CENTER,
                ..Style::default()
            },
            Visual::Group,
            &[column],
        )?
    } else {
        column
    };
    // 每页各记各的滚动位置
    let mut scroll = ScrollArea::new(Style {
        flex_grow: 1.0,
        ..Style::default()
    });
    if look == Look::Mac {
        scroll = scroll.obscured_top(TOOLBAR);
    }
    let scroll = scroll.build(ui, &page.theme, ("content", page.settings.page), column)?;
    if look != Look::Mac {
        return Ok(scroll);
    }
    // 系统设置的工具栏浮在内容上：往下滚时内容从它底下穿过，下沿渐隐，不是一刀切齐
    let toolbar = toolbar(ui, page)?;
    ui.scene().node(
        Style {
            flex_grow: 1.0,
            flex_direction: FlexDirection::Column,
            min_size: Size {
                width: LengthPercentageAuto::length(0.0),
                height: LengthPercentageAuto::auto(),
            },
            ..Style::default()
        },
        Visual::Group,
        &[scroll, toolbar],
    )
}

/// macOS 的工具栏：前后箭头的胶囊加当前页名；不写应用名。
fn toolbar(ui: &mut Ui<Message>, page: &Page) -> Result<NodeId, RenderError> {
    let settings = page.settings;
    let back = arrow(
        ui,
        page,
        Glyph::Back,
        (!settings.back.is_empty()).then_some(Message::Back),
    )?;
    let forward = arrow(
        ui,
        page,
        Glyph::Forward,
        (!settings.forward.is_empty()).then_some(Message::Forward),
    )?;
    let colors = &page.theme.colors;
    let capsule = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            flex_shrink: 0.0,
            ..Style::default()
        },
        Visual::Box(BoxPaint {
            fill: Some(Fill::Solid(colors.button)),
            border: Some((page.px(0.5).max(1.0), colors.line)),
            radius: page.px(14.0),
        }),
        &[back, forward],
    )?;
    let title = text(ui, page, settings.page.label(), 15.0, 700)?;
    let window = page.palette.window;
    let (height, fade) = (page.px(TOOLBAR), page.px(TOOLBAR + TOOLBAR_FADE));
    ui.scene().node(
        Style {
            position: Position::Absolute,
            inset: Rect {
                left: LengthPercentageAuto::length(0.0),
                right: LengthPercentageAuto::length(0.0),
                top: LengthPercentageAuto::length(0.0),
                bottom: LengthPercentageAuto::auto(),
            },
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            gap: page.gap(10.0),
            size: Size {
                width: Dimension::auto(),
                height: Dimension::length(fade),
            },
            padding: Rect {
                left: LengthPercentage::length(page.px(16.0)),
                right: LengthPercentage::length(page.px(16.0)),
                top: LengthPercentage::length(0.0),
                bottom: LengthPercentage::length(fade - height),
            },
            ..Style::default()
        },
        Visual::Box(BoxPaint {
            fill: Some(Fill::Linear {
                angle: 180.0,
                stops: vec![
                    (window, 0.0),
                    (window, height / fade),
                    (window.transparent(), 1.0),
                ],
            }),
            border: None,
            radius: 0.0,
        }),
        &[capsule, title],
    )
}

/// 胶囊里的一个箭头；没得翻（`message` 为空）时变淡、点了没反应。
fn arrow(
    ui: &mut Ui<Message>,
    page: &Page,
    glyph: Glyph,
    message: Option<Message>,
) -> Result<NodeId, RenderError> {
    let secondary = page.theme.colors.secondary;
    let color = if message.is_some() {
        secondary
    } else {
        bamboo_slip::Color {
            a: secondary.a / 3,
            ..secondary
        }
    };
    let (side, size) = (page.px(28.0), page.px(14.0));
    let inset = LengthPercentageAuto::length((side - size) / 2.0);
    let icon = ui.scene().node(
        Style {
            size: Size {
                width: Dimension::length(size),
                height: Dimension::length(size),
            },
            margin: Rect {
                left: inset,
                top: inset,
                right: LengthPercentageAuto::length(0.0),
                bottom: LengthPercentageAuto::length(0.0),
            },
            ..Style::default()
        },
        Visual::Icon {
            icon: Arc::new(glyph),
            size,
            color,
        },
        &[],
    )?;
    let node = ui.scene().node(
        Style {
            size: Size {
                width: Dimension::length(side),
                height: Dimension::length(side),
            },
            ..Style::default()
        },
        Visual::Group,
        &[icon],
    )?;
    let key = ui.key(("toolbar", format!("{glyph:?}")));
    let interact = match message {
        Some(message) => Interact::new().on_click(message),
        None => Interact::new(),
    };
    ui.interact(node, key, interact);
    Ok(node)
}

fn text(
    ui: &mut Ui<Message>,
    page: &Page,
    text: &str,
    size: f32,
    weight: u16,
) -> Result<NodeId, RenderError> {
    ui.scene().node(
        Style::default(),
        Visual::Text {
            text: text.to_owned(),
            style: page.theme.text(size, weight, page.theme.colors.text),
        },
        &[],
    )
}
