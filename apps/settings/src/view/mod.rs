//! 视图：竹青侧栏（logo、搜索、线性图标的导航、竹节标记）+ 右边当前页的设置项，整页可滚。
//! 哪页放哪些项见 docs/design/settings.md。

mod content;
pub(crate) mod cq;
mod help;
pub mod icons;
pub mod look;
mod page;
pub(crate) mod pages;
pub mod palette;
mod parts;
pub mod previews;
mod sidebar;
mod titlebar;

pub use page::Page;

use bamboo_slip::FontSpec;
use bamboo_slip::taffy::{Dimension, FlexDirection, LengthPercentageAuto, NodeId, Size, Style};
use bamboo_slip::{
    Interact, Interaction, KeyCode, Look, RenderError, Ui, Visual, WidgetColors, WidgetTheme,
};

use crate::i18n::tr;
use crate::message::Message;
use crate::page_id::PageId;
use crate::search::Entry;
use crate::settings::Settings;
use palette::palette_with;

/// 照系统设置的两套用系统的字号；竹青那套比引擎缺省大一档：13 点的正文在设置里读着吃力。
fn widget_theme(look: Look, colors: WidgetColors, scale: f32) -> WidgetTheme {
    match look {
        Look::Mac => WidgetTheme::mac(colors, scale),
        Look::Fluent => WidgetTheme::fluent(colors, scale),
        Look::Plain => WidgetTheme {
            font: FontSpec::new(15.0, 21.0),
            small: 12.5,
            control_height: 28.0,
            ..WidgetTheme::new(colors, scale)
        },
    }
}

pub fn view(
    ui: &mut Ui<Message>,
    settings: &Settings,
    scale: f32,
    (width, height): (u32, u32),
) -> Result<NodeId, RenderError> {
    let look = look::current();
    let general = &settings.config.general;
    let dark = settings.effective_dark();
    let backdrop_mode = bamboo_slip::BackdropMode::parse(general.settings_backdrop.key());
    let opacity_pct = general.settings_opacity_for(dark);
    let tint = crate::view::palette::GlassTint::parse(general.settings_tint.key());
    let palette = palette_with(look, dark, backdrop_mode, opacity_pct, tint);
    let window_w = width as f32 / scale;
    let show_sidebar = !(look == Look::Fluent && window_w < 831.0) || settings.nav_drawer_open;
    let page = Page {
        settings,
        theme: widget_theme(look, palette.widgets, scale),
        palette: &palette,
        scale,
        content_width: content_width_for(look, window_w, show_sidebar) * scale,
        window: (width as f32, height as f32),
        expand_all: false,
    };
    let current = settings.page;
    match look {
        Look::Plain => ui.info_links(tr("common.info_hint"), move |title| {
            crate::docs::link(current, title).map(Message::OpenDoc)
        }),
        Look::Mac | Look::Fluent => {
            let hint = if look == Look::Mac {
                tr("common.learn_more")
            } else {
                tr("common.learn_more_details")
            };
            ui.info_links(hint, move |title| {
                crate::docs::inline_link(current, title).map(Message::OpenDoc)
            });
        }
    }
    ui.row_icons(move |title| icons::row_icon(current, title));
    let content = content::content(ui, &page)?;
    let (direction, mut children) = if look == Look::Fluent {
        let bar = titlebar::titlebar(ui, &page)?;
        let body_children: Vec<NodeId> = if show_sidebar {
            vec![sidebar::sidebar(ui, &page)?, content]
        } else {
            vec![content]
        };
        let body = ui.scene().node(
            Style {
                flex_grow: 1.0,
                flex_direction: FlexDirection::Row,
                size: Size {
                    width: Dimension::percent(1.0),
                    height: Dimension::auto(),
                },
                min_size: Size {
                    width: LengthPercentageAuto::auto(),
                    height: LengthPercentageAuto::length(0.0),
                },
                ..Style::default()
            },
            Visual::Group,
            &body_children,
        )?;
        (FlexDirection::Column, vec![bar, body])
    } else {
        let sidebar = sidebar::sidebar(ui, &page)?;
        (FlexDirection::Row, vec![sidebar, content])
    };
    if let Some(popup) = settings.menu
        && let Some(menu) = parts::menus::menu(ui, &page, popup, (width as f32, height as f32))?
    {
        children.push(menu);
    }
    if look == Look::Fluent
        && let Some(motif) = cq::motifs::backdrop_motif(ui, &page)?
    {
        children.insert(0, motif);
    }
    let root = ui.scene().node(
        Style {
            size: Size {
                width: Dimension::length(width as f32),
                height: Dimension::length(height as f32),
            },
            flex_direction: direction,
            ..Style::default()
        },
        Visual::solid(palette.window, 0.0),
        &children,
    )?;
    let key = ui.key("root");
    let menu_open = settings.menu.is_some();
    let dialog_open = settings.phrase.is_some();
    ui.interact(
        root,
        key,
        Interact::new().on_key(move |press| {
            if menu_open && press.key == KeyCode::Escape {
                return Some(Message::CloseMenu);
            }
            if dialog_open && press.key == KeyCode::Escape {
                return Some(Message::ClosePhrase);
            }
            let close = press.key == KeyCode::Escape
                || (press.modifiers.command && press.key == KeyCode::Character("w".to_owned()));
            close.then_some(Message::Quit)
        }),
    );
    Ok(root)
}

/// 页名结果或无控件的导航定位到页首，而不是复用上次离开该页的滚动位置。
pub(crate) fn page_start_key(page: PageId) -> bamboo_slip::Key {
    bamboo_slip::Key::ROOT.child(("page-start", page))
}

/// 搜索索引：离屏把每页建一遍，收各页登记的可搜索项（key 与真建时一致），再加上页名本身。
pub fn index(settings: &Settings) -> Vec<Entry> {
    let interaction = Interaction::new();
    let look = look::current();
    let general = &settings.config.general;
    let backdrop_mode = bamboo_slip::BackdropMode::parse(general.settings_backdrop.key());
    let opacity_pct = general.settings_opacity_for(false);
    let tint = crate::view::palette::GlassTint::parse(general.settings_tint.key());
    let palette = palette_with(look, false, backdrop_mode, opacity_pct, tint);
    let page = Page {
        settings,
        theme: widget_theme(look, palette.widgets, 1.0),
        palette: &palette,
        scale: 1.0,
        content_width: content_width(look, look::window_size(look).0),
        window: look::window_size(look),
        expand_all: true,
    };
    let mut entries = Vec::new();
    for id in PageId::ALL.into_iter().filter(|id| id.shown()) {
        entries.push(Entry {
            page: id,
            key: None,
            title: id.label().to_owned(),
            detail: None,
            keywords: cq::routes::routes_for_page(id)
                .map(|r| r.title.to_owned())
                .chain(
                    cq::routes::SEMANTIC_ROUTES
                        .iter()
                        .filter(|r| r.page == id)
                        .map(|r| r.id.to_owned()),
                )
                .collect(),
            regions: Vec::new(),
        });
        let mut ui = Ui::new(&interaction);
        if let Err(error) = page_children(&mut ui, &page, id) {
            tracing::warn!(%error, page = id.label(), "建搜索索引时这页建失败");
        }
        entries.extend(ui.take_searchables().into_iter().map(|item| Entry {
            page: id,
            key: Some(item.key),
            title: item.title,
            detail: item.detail,
            keywords: item.keywords,
            regions: item.regions,
        }));
        if id == PageId::Dictionaries {
            let alt = match settings.dict_shelf {
                crate::jobs::dict_index::Shelf::Dictionaries => {
                    crate::jobs::dict_index::Shelf::Glossaries
                }
                crate::jobs::dict_index::Shelf::Glossaries => {
                    crate::jobs::dict_index::Shelf::Dictionaries
                }
            };
            let mut alt_ui = Ui::new(&interaction);
            let _ = pages::dictionaries::downloads_for_shelf(&mut alt_ui, &page, alt);
            entries.extend(alt_ui.take_searchables().into_iter().map(|item| Entry {
                page: id,
                key: Some(item.key),
                title: item.title,
                detail: item.detail,
                keywords: item.keywords,
                regions: item.regions,
            }));
        } else if id == PageId::Vocabulary {
            let current_view = settings
                .vocabulary
                .as_ref()
                .map_or(crate::vocabulary::View::Timeline, |v| v.view);
            let alt = match current_view {
                crate::vocabulary::View::Timeline => crate::vocabulary::View::Words,
                crate::vocabulary::View::Words => crate::vocabulary::View::Timeline,
            };
            let mut alt_ui = Ui::new(&interaction);
            let _ = pages::vocabulary::vocabulary_for_view(&mut alt_ui, &page, alt);
            entries.extend(alt_ui.take_searchables().into_iter().map(|item| Entry {
                page: id,
                key: Some(item.key),
                title: item.title,
                detail: item.detail,
                keywords: item.keywords,
                regions: item.regions,
            }));
        } else if id == PageId::Input {
            for tab in crate::message::InputTab::ALL {
                if tab == settings.input_tab {
                    continue;
                }
                let mut alt_ui = Ui::new(&interaction);
                let _ = pages::input::input_for_tab(&mut alt_ui, &page, tab);
                entries.extend(alt_ui.take_searchables().into_iter().map(|item| Entry {
                    page: id,
                    key: Some(item.key),
                    title: item.title,
                    detail: item.detail,
                    keywords: item.keywords,
                    regions: item.regions,
                }));
            }
        }
    }
    entries
}

fn page_children(
    ui: &mut Ui<Message>,
    page: &Page,
    id: PageId,
) -> Result<Vec<NodeId>, RenderError> {
    Ok(match id {
        PageId::Input => pages::input::input(ui, page)?,
        PageId::Candidates => pages::candidates::candidates(ui, page)?,
        PageId::Language => pages::language::language(ui, page)?,
        PageId::Appearance => pages::appearance::appearance(ui, page)?,
        PageId::Shortcuts => pages::shortcuts::shortcuts(ui, page)?,
        PageId::Phrases => pages::phrases::phrases(ui, page)?,
        PageId::Dictionaries => pages::dictionaries::dictionaries(ui, page)?,
        PageId::Model => pages::model::model(ui, page)?,
        PageId::Cloud => pages::cloud::cloud(ui, page)?,
        PageId::Stats => pages::stats::stats(ui, page)?,
        PageId::Vocabulary => pages::vocabulary::vocabulary(ui, page)?,
        PageId::Advanced => pages::advanced::advanced(ui, page)?,
        PageId::Experimental => pages::experimental::experimental(ui, page)?,
        PageId::About => pages::about::about(ui, page)?,
    })
}

/// 右边内容一栏扣掉左右边距后的宽度（点），`window` 是窗口宽（点）。
fn content_width(look: Look, window: f32) -> f32 {
    content_width_for(look, window, true)
}

fn content_width_for(look: Look, window: f32, show_sidebar: bool) -> f32 {
    let nav = if show_sidebar {
        sidebar::width(look)
    } else {
        0.0
    };
    let pad = content::padding_for(look, window);
    let width = (window - nav - pad * 2.0).max(280.0);
    content::max_width(look).map_or(width, |max| width.min(max))
}
