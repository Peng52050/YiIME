//! 候选窗预览卡与主题卡片：都由 yiime-render 真画，跟着外观、排布、字号变。

use std::sync::Arc;

use bamboo_slip::taffy::{
    Dimension, FlexDirection, FlexWrap, JustifyContent, LengthPercentage, LengthPercentageAuto,
    NodeId, Size, Style,
};
use bamboo_slip::{
    BoxPaint, Button, Easing, Fill, Interact, RenderError, ScrollArea, Segmented, SettingRow,
    TextField, Ui, Visual,
};
use yiime_platform::LayoutMode;
use yiime_render::{Pixmap, Theme};

use crate::i18n::{tr, tr_args};

use crate::message::{FieldId, Message, SizeKind, ThemeFilter, ThemeViewMode};
use crate::view::Page;

const THEME_CARD_PAGE_SIZE: usize = 16;
const THEME_LIST_PAGE_SIZE: usize = 60;
const THEME_SEARCH_WIDTH: f32 = 160.0;

fn flex_group(
    ui: &mut Ui<Message>,
    page: &Page,
    direction: FlexDirection,
    gap: f32,
    children: &[NodeId],
) -> Result<NodeId, RenderError> {
    ui.scene().node(
        Style {
            flex_direction: direction,
            align_items: bamboo_slip::taffy::AlignItems::CENTER,
            gap: page.gap(gap),
            ..Style::default()
        },
        Visual::Group,
        children,
    )
}

/// 主题卡片最窄多大（点）：一排放得下几张就放几张，再一起拉宽把这一排铺满，高与缩略图跟着等比放大。
const TILE: (f32, f32) = (144.0, 76.0);

/// 卡片之间的间距（点）。
const TILE_GAP: f32 = 12.0;

/// 卡片所在分组左右的内边距（点），见 `bamboo_slip::group`。
const GROUP_PADDING: f32 = 16.0;

const TILE_PADDING: f32 = 8.0;

/// 预览卡的高度（点），候选窗等比缩进去、上下留边。
const PREVIEW_HEIGHT: f32 = 200.0;

const PREVIEW_PADDING: f32 = 12.0;

pub(super) fn theme_name(theme: &Theme) -> &str {
    match theme.id() {
        "bocchi" => tr("appearance.theme_bocchi"),
        "dafeiyu" => tr("appearance.theme_dafeiyu"),
        "glass" => tr("appearance.theme_glass"),
        "high-contrast-light" => tr("appearance.high_contrast_light"),
        "high-contrast-dark" => tr("appearance.high_contrast_dark"),
        "liquid-highlight" => tr("appearance.theme_liquid_highlight"),
        "miku" => tr("appearance.theme_miku"),
        "sakura" => tr("appearance.theme_sakura"),
        "shuishan-glass" => tr("appearance.theme_shuishan_glass"),
        "slate" => tr("appearance.theme_slate"),
        "sujian" => tr("appearance.theme_sujian"),
        "system-blue" => tr("appearance.theme_system_blue"),
        "wechat" => tr("appearance.theme_wechat"),
        "yiime-jade" => tr("appearance.theme_yiime_jade"),
        "yima" => tr("appearance.theme_yima"),
        "zhiyi" => tr("appearance.theme_zhiyi"),
        _ => theme.name(),
    }
}

pub(super) fn high_contrast(id: &str) -> bool {
    matches!(id, "high-contrast-light" | "high-contrast-dark")
}

/// 预览卡：优先显示正在对比预览的主题，否则显示当前已生效主题。
pub fn preview(ui: &mut Ui<Message>, page: &Page) -> Result<NodeId, RenderError> {
    let settings = page.settings;
    let general = &settings.config.general;
    let active_id = general.theme_id();
    let preview_id = settings.theme_preview_id.as_deref().unwrap_or(active_id);
    let theme = settings.theme(preview_id);
    let fit = (
        page.content_width - page.px(PREVIEW_PADDING * 2.0),
        page.px(PREVIEW_HEIGHT - PREVIEW_PADDING * 2.0),
    );
    let image = settings.previews.borrow_mut().fitted(
        &theme,
        settings.candidate_dark(),
        general.layout == LayoutMode::Horizontal,
        general.preedit.in_window(),
        5,
        page.scale,
        [
            settings.size(SizeKind::Candidate),
            settings.size(SizeKind::Annotation),
        ],
        fit,
    );
    let mut children = Vec::new();
    if let Some(pixmap) = image {
        children.push(picture(ui, pixmap)?);
    }
    let colors = &page.theme.colors;
    let preview_box = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            justify_content: JustifyContent::CENTER,
            size: Size {
                width: Dimension::auto(),
                height: Dimension::length(page.px(PREVIEW_HEIGHT)),
            },
            flex_shrink: 0.0,
            align_items: bamboo_slip::taffy::AlignItems::CENTER,
            ..Style::default()
        },
        Visual::Box(BoxPaint {
            fill: Some(if high_contrast(preview_id) {
                Fill::Solid(page.palette.tile)
            } else {
                Fill::Linear {
                    angle: 120.0,
                    stops: vec![(page.palette.hero[0], 0.0), (page.palette.hero[1], 0.8)],
                }
            }),
            border: Some((page.px(1.0), colors.line)),
            radius: page.px(14.0),
        }),
        &children,
    )?;
    let blind_note = (general.preedit == yiime_platform::PreeditMode::Blind).then(|| {
        bamboo_slip::paragraph(
            ui,
            &page.theme,
            "当前为「盲打」模式：实际输入时不弹出候选窗，此处仅预览主题样式。",
            Some(page.theme.colors.secondary),
        )
    });
    if preview_id == active_id {
        if let Some(note) = blind_note {
            return ui.scene().node(
                Style {
                    flex_direction: FlexDirection::Column,
                    gap: page.gap(6.0),
                    ..Style::default()
                },
                Visual::Group,
                &[preview_box, note?],
            );
        }
        return Ok(preview_box);
    }
    let preview_name = theme_name(&theme);
    let apply_btn = Button::new(tr("appearance.apply_theme")).build(
        ui,
        &page.theme,
        "appearance-preview-apply",
        Message::set("general", "theme", preview_id.to_owned()),
    )?;
    let restore_btn = Button::new(tr("appearance.restore_current")).build(
        ui,
        &page.theme,
        "appearance-preview-restore",
        Message::ThemePreview(active_id.to_owned()),
    )?;
    let controls = flex_group(ui, page, FlexDirection::Row, 8.0, &[apply_btn, restore_btn])?;
    let banner = SettingRow::new(&tr_args(
        "appearance.previewing_theme",
        &[("name", &preview_name)],
    ))
    .control(controls)
    .build(ui, &page.theme)?;
    ui.scene().node(
        Style {
            flex_direction: FlexDirection::Column,
            gap: page.gap(8.0),
            ..Style::default()
        },
        Visual::Group,
        &[preview_box, banner],
    )
}

/// 主题浏览区：支持「预览卡片 / 名称清单」显示模式切换、关键词检索、浅/深筛选与分页。
pub fn cards(ui: &mut Ui<Message>, page: &Page) -> Result<NodeId, RenderError> {
    let settings = page.settings;
    let current = settings.config.general.theme_id().to_owned();
    let preview_id = settings
        .theme_preview_id
        .as_deref()
        .unwrap_or(current.as_str())
        .to_owned();
    let colors = page.theme.colors;
    let query = settings
        .fields
        .get(&FieldId::ThemeSearch)
        .map(|edit| edit.text().trim().to_lowercase())
        .unwrap_or_default();
    let filtered: Vec<&Theme> = settings
        .themes
        .themes()
        .iter()
        .filter(|listed| {
            let mode_ok = match settings.theme_filter {
                ThemeFilter::All => true,
                ThemeFilter::Light => matches!(listed.appearance_locked(), None | Some(false)),
                ThemeFilter::Dark => matches!(listed.appearance_locked(), None | Some(true)),
            };
            if !mode_ok {
                return false;
            }
            if query.is_empty() {
                return true;
            }
            listed.id().to_lowercase().contains(&query)
                || theme_name(listed).to_lowercase().contains(&query)
                || listed.author().to_lowercase().contains(&query)
        })
        .collect();
    let page_size = match settings.theme_view_mode {
        ThemeViewMode::Cards => THEME_CARD_PAGE_SIZE,
        ThemeViewMode::List => THEME_LIST_PAGE_SIZE,
    };
    let pages = filtered.len().max(1).div_ceil(page_size);
    let current_page = settings.theme_page.min(pages - 1);

    let mut sections = Vec::new();
    let view_switch = Segmented::new(
        &ThemeViewMode::ALL.map(ThemeViewMode::label),
        ThemeViewMode::ALL
            .iter()
            .position(|m| *m == settings.theme_view_mode)
            .unwrap_or(0),
    )
    .build(ui, &page.theme, "appearance-theme-view-mode", |index| {
        Message::ThemeViewMode(ThemeViewMode::ALL[index])
    })?;
    let filter_bar = Segmented::new(
        &ThemeFilter::ALL.map(ThemeFilter::label),
        ThemeFilter::ALL
            .iter()
            .position(|f| *f == settings.theme_filter)
            .unwrap_or(0),
    )
    .build(ui, &page.theme, "appearance-theme-filter", |index| {
        Message::ThemeFilter(ThemeFilter::ALL[index])
    })?;
    let mut bar_items = vec![view_switch, filter_bar];
    if let Some(edit) = settings.fields.get(&FieldId::ThemeSearch) {
        let id = FieldId::ThemeSearch;
        let search = TextField::new(edit)
            .placeholder(tr("appearance.search_placeholder"))
            .width(THEME_SEARCH_WIDTH)
            .build(
                ui,
                &page.theme,
                ("field", id),
                move |edit| Message::Edit(id, edit),
                None,
                Some(Message::Cancel(id)),
            )?;
        bar_items.push(search);
    }
    sections.push(flex_group(ui, page, FlexDirection::Row, 10.0, &bar_items)?);

    let page_items: Vec<&Theme> = filtered
        .iter()
        .copied()
        .skip(current_page * page_size)
        .take(page_size)
        .collect();

    if page_items.is_empty() {
        sections.push(SettingRow::new(tr("appearance.no_match")).build(ui, &page.theme)?);
    } else if settings.theme_view_mode == ThemeViewMode::List {
        let mut rows = Vec::with_capacity(page_items.len());
        for listed in &page_items {
            rows.push(theme_list_row(
                ui,
                page,
                listed,
                listed.id() == current,
                listed.id() == preview_id,
            )?);
        }
        let list = ui.scene().node(
            Style {
                flex_direction: FlexDirection::Column,
                gap: page.gap(6.0),
                ..Style::default()
            },
            Visual::Group,
            &rows,
        )?;
        let content = if rows.len() > 7 {
            ScrollArea::new(Style {
                size: Size {
                    width: Dimension::auto(),
                    height: Dimension::length(page.px(300.0)),
                },
                flex_shrink: 0.0,
                ..Style::default()
            })
            .build(ui, &page.theme, "appearance-themes-list-scroll", list)?
        } else {
            list
        };
        sections.push(content);
    } else {
        let (width, height) = tile_size(page);
        let zoom = width / page.px(TILE.0);
        let mut cards = Vec::with_capacity(page_items.len());
        let mut raster_budget: usize = 3;
        let mut needs_more = false;
        for listed in &page_items {
            let id = listed.id().to_owned();
            let theme = settings.theme(&id);
            let key = ui.scope("themes", |ui| ui.key(&id));
            let state = ui.state(key);
            let selected = id == current;
            let fit = (
                width - page.px(TILE_PADDING * 2.0),
                height - page.px(TILE_PADDING * 2.0),
            );
            let image = {
                let mut previews = settings.previews.borrow_mut();
                if let Some(cached) = previews.peek_fitted(
                    &theme,
                    settings.candidate_dark(),
                    true,
                    true,
                    3,
                    page.scale * 0.5 * zoom,
                    [0.0, 0.0],
                    fit,
                ) {
                    Some(cached)
                } else if raster_budget > 0 {
                    raster_budget -= 1;
                    previews.fitted(
                        &theme,
                        settings.candidate_dark(),
                        true,
                        true,
                        3,
                        page.scale * 0.5 * zoom,
                        [0.0, 0.0],
                        fit,
                    )
                } else {
                    needs_more = true;
                    None
                }
            };
            let mut tile_children = Vec::new();
            if let Some(pixmap) = image {
                tile_children.push(picture(ui, pixmap)?);
            } else {
                // 未光栅化卡片先以 4 色几何色板瞬时占位，消除翻页掉帧
                let swatch = theme.swatch_colors(settings.candidate_dark());
                let bar = |ui: &mut Ui<Message>, w: f32, h: f32, c: bamboo_slip::Color, r: f32| {
                    ui.scene().node(
                        Style {
                            size: Size {
                                width: Dimension::length(w),
                                height: Dimension::length(h),
                            },
                            ..Style::default()
                        },
                        Visual::solid(c, r),
                        &[],
                    )
                };
                let pill_w = (fit.0 * 0.42).max(20.0);
                let pill_h = (fit.1 * 0.28).max(8.0);
                let bar_w = (fit.0 * 0.72).max(28.0);
                let bar_h = (fit.1 * 0.16).max(5.0);
                let accent_dot = bar(ui, pill_h, pill_h, swatch[2], pill_h * 0.5)?;
                let pill = bar(ui, pill_w, pill_h, swatch[1], page.px(4.0))?;
                let top_row = ui.scene().node(
                    Style {
                        flex_direction: FlexDirection::Row,
                        gap: page.gap(6.0),
                        align_items: bamboo_slip::taffy::AlignItems::CENTER,
                        ..Style::default()
                    },
                    Visual::Group,
                    &[accent_dot, pill],
                )?;
                let line = bar(ui, bar_w, bar_h, swatch[3], page.px(3.0))?;
                let card_bg = ui.scene().node(
                    Style {
                        flex_direction: FlexDirection::Column,
                        justify_content: JustifyContent::CENTER,
                        gap: page.gap(6.0),
                        size: Size {
                            width: Dimension::length(fit.0),
                            height: Dimension::length(fit.1),
                        },
                        padding: bamboo_slip::taffy::Rect {
                            left: LengthPercentage::length(page.px(10.0)),
                            right: LengthPercentage::length(page.px(10.0)),
                            top: LengthPercentage::length(page.px(6.0)),
                            bottom: LengthPercentage::length(page.px(6.0)),
                        },
                        ..Style::default()
                    },
                    Visual::solid(swatch[0], page.px(7.0)),
                    &[top_row, line],
                )?;
                tile_children.push(card_bg);
            }
            let border = if state.focused {
                (page.px(3.0), colors.text)
            } else if selected {
                (page.px(2.0), colors.accent)
            } else if state.hovered {
                (page.px(1.0), colors.secondary)
            } else {
                (page.px(1.0), colors.line)
            };
            let tile = ui.scene().node(
                Style {
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::CENTER,
                    align_items: bamboo_slip::taffy::AlignItems::CENTER,
                    size: Size {
                        width: Dimension::length(width),
                        height: Dimension::length(height),
                    },
                    ..Style::default()
                },
                Visual::Box(BoxPaint {
                    fill: Some(Fill::Solid(page.palette.tile)),
                    border: Some(border),
                    radius: page.px(12.0),
                }),
                &tile_children,
            )?;
            let (weight, color) = if selected {
                (600, colors.selected_text)
            } else {
                (400, colors.text)
            };
            let badge = appearance_badge(listed);
            let card_label = format!("{} [{}]", theme_name(listed), badge);
            let name = ui.scene().node(
                Style {
                    max_size: Size {
                        width: LengthPercentageAuto::length(width),
                        height: LengthPercentageAuto::auto(),
                    },
                    ..Style::default()
                },
                Visual::Text {
                    text: card_label,
                    style: page.theme.text(page.theme.small, weight, color),
                },
                &[],
            )?;
            let card = ui.scene().node(
                Style {
                    flex_direction: FlexDirection::Column,
                    align_items: bamboo_slip::taffy::AlignItems::CENTER,
                    gap: page.gap(6.0),
                    ..Style::default()
                },
                Visual::Group,
                &[tile, name],
            )?;
            ui.transition(tile, key, page.theme.hover, Easing::Ease);
            ui.interact(
                card,
                key,
                Interact::new()
                    .on_click(Message::set("general", "theme", id))
                    .focusable(),
            );
            cards.push(card);
        }
        if needs_more {
            settings.wake_repaint();
        }
        let grid = ui.scene().node(
            Style {
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                gap: page.gap(TILE_GAP),
                ..Style::default()
            },
            Visual::Group,
            &cards,
        )?;
        let content = if cards.len() > 6 {
            ScrollArea::new(Style {
                size: Size {
                    width: Dimension::auto(),
                    height: Dimension::length(page.px(280.0)),
                },
                flex_shrink: 0.0,
                ..Style::default()
            })
            .build(ui, &page.theme, "appearance-themes-scroll", grid)?
        } else {
            grid
        };
        sections.push(content);
    }

    if pages > 1 {
        let previous = Button::new(tr("vocabulary.previous"))
            .disabled(current_page == 0)
            .build(
                ui,
                &page.theme,
                "appearance-themes-previous",
                Message::ThemePage(current_page.saturating_sub(1)),
            )?;
        let next = Button::new(tr("vocabulary.next"))
            .disabled(current_page + 1 >= pages)
            .build(
                ui,
                &page.theme,
                "appearance-themes-next",
                Message::ThemePage(current_page + 1),
            )?;
        let buttons = flex_group(ui, page, FlexDirection::Row, 8.0, &[previous, next])?;
        sections.push(
            SettingRow::new(&tr_args(
                "vocabulary.page",
                &[("current", &(current_page + 1)), ("total", &pages)],
            ))
            .control(buttons)
            .build(ui, &page.theme)?,
        );
    }

    ui.scene().node(
        Style {
            flex_direction: FlexDirection::Column,
            gap: page.gap(10.0),
            ..Style::default()
        },
        Visual::Group,
        &sections,
    )
}

fn appearance_badge(theme: &Theme) -> &'static str {
    match theme.appearance_locked() {
        Some(false) => tr("appearance.badge_light"),
        Some(true) => tr("appearance.badge_dark"),
        None => tr("appearance.badge_dual"),
    }
}

fn theme_list_row(
    ui: &mut Ui<Message>,
    page: &Page,
    listed: &Theme,
    is_current: bool,
    is_previewing: bool,
) -> Result<NodeId, RenderError> {
    let id = listed.id().to_owned();
    let badge = appearance_badge(listed);
    let author = listed.author().trim();
    let title = format!("{}  [{}]", theme_name(listed), badge);
    let detail = if author.is_empty() {
        id.clone()
    } else {
        format!("{id} · {author}")
    };
    let apply_btn = if is_current {
        Button::new(tr("appearance.active_badge"))
            .disabled(true)
            .build(
                ui,
                &page.theme,
                ("appearance-theme-apply", listed.id()),
                Message::set("general", "theme", id.clone()),
            )?
    } else {
        let label = if is_previewing {
            tr("appearance.apply_theme")
        } else {
            tr("appearance.use_theme")
        };
        Button::new(label).build(
            ui,
            &page.theme,
            ("appearance-theme-apply", listed.id()),
            Message::set("general", "theme", id.clone()),
        )?
    };
    let colors = page.theme.colors;
    let key = ui.scope("theme-list", |ui| ui.key(listed.id()));
    let state = ui.state(key);
    let border = if is_previewing || is_current {
        (page.px(1.5), colors.accent)
    } else if state.hovered {
        (page.px(1.0), colors.secondary)
    } else {
        (page.px(1.0), colors.line)
    };
    let title_node = ui.scene().node(
        Style::default(),
        Visual::Text {
            text: title,
            style: page.theme.text(
                page.theme.small,
                if is_current || is_previewing {
                    600
                } else {
                    400
                },
                if is_current {
                    colors.selected_text
                } else {
                    colors.text
                },
            ),
        },
        &[],
    )?;
    let detail_node = ui.scene().node(
        Style::default(),
        Visual::Text {
            text: detail,
            style: page.theme.text(page.theme.small, 400, colors.secondary),
        },
        &[],
    )?;
    let left = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Column,
            gap: page.gap(2.0),
            flex_grow: 1.0,
            ..Style::default()
        },
        Visual::Group,
        &[title_node, detail_node],
    )?;
    let status_tag = if is_previewing && !is_current {
        Some(ui.scene().node(
            Style::default(),
            Visual::Text {
                text: tr("appearance.preview_badge").to_owned(),
                style: page.theme.text(page.theme.small, 600, colors.accent),
            },
            &[],
        )?)
    } else {
        None
    };
    let mut children = vec![left];
    if let Some(tag) = status_tag {
        children.push(tag);
    }
    children.push(apply_btn);
    let row = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: bamboo_slip::taffy::AlignItems::CENTER,
            gap: page.gap(10.0),
            padding: bamboo_slip::taffy::Rect {
                left: LengthPercentage::length(page.px(10.0)),
                right: LengthPercentage::length(page.px(10.0)),
                top: LengthPercentage::length(page.px(7.0)),
                bottom: LengthPercentage::length(page.px(7.0)),
            },
            ..Style::default()
        },
        Visual::Box(BoxPaint {
            fill: Some(Fill::Solid(page.palette.tile)),
            border: Some(border),
            radius: page.px(8.0),
        }),
        &children,
    )?;
    ui.transition(row, key, page.theme.hover, Easing::Ease);
    ui.interact(
        row,
        key,
        Interact::new()
            .on_click(Message::ThemePreview(id))
            .focusable(),
    );
    Ok(row)
}

/// 主题卡片的宽高（像素）：按分组里能用的宽度算一排放几张，再均分这一排。
fn tile_size(page: &Page) -> (f32, f32) {
    let available = page.content_width - page.px(GROUP_PADDING * 2.0);
    let (min, gap) = (page.px(TILE.0), page.px(TILE_GAP));
    let columns = ((available + gap) / (min + gap)).floor().max(1.0);
    let width = ((available - gap * (columns - 1.0)) / columns).max(min);
    (width, width * TILE.1 / TILE.0)
}

/// 一张位图按原像素贴（已按要放的地方画好大小）。
fn picture(ui: &mut Ui<Message>, pixmap: Arc<Pixmap>) -> Result<NodeId, RenderError> {
    ui.scene().node(
        Style {
            size: Size {
                width: Dimension::length(pixmap.width() as f32),
                height: Dimension::length(pixmap.height() as f32),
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
    )
}
