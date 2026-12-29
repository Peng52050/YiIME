//! 澄青内联线性 SVG 图标库（25 枚，对齐 `YiIME-澄青-全模块预览.html` 与 `飞羽 v2 · 飞白三羽`）。
//!
//! 全部线性图标统一 `viewBox="0 0 24 24"`、`stroke-width="1.7"`、`round` 端点与转角，
//! 由 `bamboo_slip::SvgImage` 按单色蒙版着色，适配浅/深色及系统高对比度。

use std::sync::{Arc, OnceLock};

use bamboo_slip::taffy::{Dimension, NodeId, Size, Style};
use bamboo_slip::{Color, Icon, RenderError, SvgImage, Ui, Visual};

use crate::message::Message;
use crate::page_id::PageId;
use crate::view::Page;

/// 澄青 25 枚线性 SVG 图标枚举。
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CqIcon {
    Search,
    Input,
    Candidates,
    Shortcuts,
    Dictionaries,
    Phrases,
    Appearance,
    Smart,
    Data,
    Info,
    Globe,
    ChevronDown,
    ChevronRight,
    ArrowRight,
    Sliders,
    Sun,
    Moon,
    Warning,
    File,
    Refresh,
    Book,
    Trash,
    Monitor,
    Lock,
    Wifi,
}

impl CqIcon {
    pub const ALL: [Self; 25] = [
        Self::Search,
        Self::Input,
        Self::Candidates,
        Self::Shortcuts,
        Self::Dictionaries,
        Self::Phrases,
        Self::Appearance,
        Self::Smart,
        Self::Data,
        Self::Info,
        Self::Globe,
        Self::ChevronDown,
        Self::ChevronRight,
        Self::ArrowRight,
        Self::Sliders,
        Self::Sun,
        Self::Moon,
        Self::Warning,
        Self::File,
        Self::Refresh,
        Self::Book,
        Self::Trash,
        Self::Monitor,
        Self::Lock,
        Self::Wifi,
    ];

    pub const fn path_data(self) -> &'static str {
        match self {
            Self::Search => "M10 3a7 7 0 1 0 .01 0 M15 15l6 6",
            Self::Input => "M2 5h20v14H2z M5 9h1m3 0h1m3 0h1m3 0h1M5 12h1m3 0h1m3 0h1m3 0h1M8 16h8",
            Self::Candidates => "M3 4h18v13H9l-5 4v-4H3z M7 9h10M7 13h5",
            Self::Shortcuts => {
                "M14 9h3a3 3 0 1 0-3-3v12a3 3 0 1 0 3-3H6a3 3 0 1 0 3 3V6a3 3 0 1 0-3 3h8"
            }
            Self::Dictionaries => "M3 4h7v16H3z M14 5l4-1 4 15-4 1z M6 8h1m-1 8h1",
            Self::Phrases => "M14 3H4v18h16v-9 M10 11l9-9 3 3-9 9-4 1z",
            Self::Appearance => {
                "M12 2a10 10 0 1 0 0 20c5 0-2-7 4-7h2c7 0 4-13-6-13 M7 10h.7m2.3-4h.7M15 7h.7M18 11h.7"
            }
            Self::Smart => "M10 3q0 8 8 9-8 1-8 9-1-8-8-9 7-1 8-9z M19 2v6m-3-3h6M20 17v4m-2-2h4",
            Self::Data => "M4 6C4 1 20 1 20 6S4 11 4 6v12c0 5 16 5 16 0V6 M4 12c0 5 16 5 16 0",
            Self::Info => "M12 2a10 10 0 1 0 .01 0 M12 11v6m0-10v.5",
            Self::Globe => "M12 2a10 10 0 1 0 .01 0M2 12h20M12 2c-6 4-6 16 0 20 6-4 6-16 0-20z",
            Self::ChevronDown => "M6 9l6 6 6-6",
            Self::ChevronRight => "M9 5l7 7-7 7",
            Self::ArrowRight => "M4 12h16M14 6l6 6-6 6",
            Self::Sliders => {
                "M3 6h5m4 0h9M3 18h10m4 0h4M3 12h12m4 0h2 M8 4v4h4V4zM15 10v4h4v-4zM13 16v4h4v-4z"
            }
            Self::Sun => {
                "M12 6a6 6 0 1 0 .01 0M12 1v2m0 18v2M1 12h2m18 0h2M4 4l2 2m12 12 2 2M4 20l2-2M18 6l2-2"
            }
            Self::Moon => "M20 15A9 9 0 1 1 9 3a10 10 0 0 0 11 12z",
            Self::Warning => "M12 3 2 21h20L12 3z M12 9v5m0 3v.2",
            Self::File => "M6 2h8l5 5v15H6zM14 2v6h5M9 12h7m-7 4h5",
            Self::Refresh => "M3 9a9 9 0 0 1 16-3l2 3m0-6v6h-6M21 15a9 9 0 0 1-16 3l-2-3m0 6v-6h6",
            Self::Book => "M12 6q-5-4-10-2v15q5-2 10 2 5-4 10-2V4q-5-2-10 2v15",
            Self::Trash => "M3 6h18M9 6V3h6v3M5 6l1 15h12l1-15M10 10v7m4-7v7",
            Self::Monitor => "M3 4h18v13H3zM12 17v4m-5 0h10",
            Self::Lock => "M5 10h14v11H5zM8 10V7a4 4 0 0 1 8 0v3M12 14v3",
            Self::Wifi => "M3 8q9-8 18 0M6 12q6-6 12 0M9 16q3-3 6 0M12 20v.1",
        }
    }

    pub const fn index(self) -> usize {
        self as usize
    }

    /// 侧栏主入口对应的澄青线性图标。
    pub const fn for_page(page: PageId) -> Self {
        match page.sidebar_owner() {
            PageId::Input => Self::Input,
            PageId::Candidates => Self::Candidates,
            PageId::Shortcuts => Self::Shortcuts,
            PageId::Dictionaries => Self::Dictionaries,
            PageId::Phrases => Self::Phrases,
            PageId::Appearance => Self::Appearance,
            PageId::Model => Self::Smart,
            PageId::Advanced => Self::Data,
            PageId::About => Self::Info,
            PageId::Language => Self::Candidates,
            PageId::Cloud | PageId::Experimental => Self::Smart,
            PageId::Stats | PageId::Vocabulary => Self::Data,
        }
    }
}

fn build_svg(path: &str) -> String {
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="{path}"/></svg>"#
    )
}

fn cache() -> &'static [Arc<SvgImage>] {
    static ICONS: OnceLock<Vec<Arc<SvgImage>>> = OnceLock::new();
    ICONS.get_or_init(|| {
        CqIcon::ALL
            .iter()
            .map(|icon| {
                let svg = build_svg(icon.path_data());
                Arc::new(SvgImage::parse(svg.as_bytes()).expect("cq icon SVG is valid"))
            })
            .collect()
    })
}

/// 返回可着色的 `bamboo_slip::Icon` 实现。
pub fn icon_mask(icon: CqIcon) -> Arc<dyn Icon> {
    cache()[icon.index()].clone()
}

/// 渲染指定逻辑尺寸与颜色的澄青线性 SVG 图标节点。
pub fn cq_icon(
    ui: &mut Ui<Message>,
    page: &Page,
    icon: CqIcon,
    size_pt: f32,
    tint: Color,
) -> Result<NodeId, RenderError> {
    let sz = page.px(size_pt);
    ui.scene().node(
        Style {
            size: Size {
                width: Dimension::length(sz),
                height: Dimension::length(sz),
            },
            flex_shrink: 0.0,
            ..Style::default()
        },
        Visual::Icon {
            icon: icon_mask(icon),
            size: sz,
            color: tint,
        },
        &[],
    )
}

/// 「飞羽 v2 · 飞白三羽」品牌 SVG 字节（浅色/深色）。
#[allow(dead_code)]
pub fn brand_feather_svg(dark: bool) -> &'static [u8] {
    if dark {
        include_bytes!("../../../assets/logo-dark.svg")
    } else {
        include_bytes!("../../../assets/logo.svg")
    }
}
