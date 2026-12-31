//! 方案 A：原创中国风 + 书法 + 青花瓷轻量矢量背景点缀（零 PNG、零版权风险、双态自适应）。
//!
//! 装饰层默认 `follow_theme`（跟随当前候选主题自动切换青花瓷/南竹/荷花韵/荷·江南/澄青素雅），
//! 浅色 7%–10%、深色 5%–8% 低对比边缘留白，高对比度模式下自动完全隐藏。

use std::sync::{Arc, OnceLock};

use bamboo_slip::taffy::{
    AlignItems, Dimension, FlexDirection, JustifyContent, LengthPercentage, LengthPercentageAuto,
    NodeId, Position, Rect, Size, Style,
};
use bamboo_slip::{
    Color, FontSpec, FontWeight, Icon, RenderError, SvgImage, TextStyle, Ui, Visual,
};

use crate::message::Message;
use crate::view::Page;

/// 背景点缀主题风格。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MotifKind {
    Porcelain,
    Bamboo,
    LotusJiangnan,
    LotusRhyme,
    JadePlain,
}

impl MotifKind {
    /// 根据当前候选主题 ID 解析默认点缀风格（高对比度返回 `None` 彻底隐藏）。
    pub fn for_theme_id(theme_id: &str) -> Option<Self> {
        let id = theme_id.trim().to_ascii_lowercase();
        if id.starts_with("high-contrast") {
            return None;
        }
        Some(match id.as_str() {
            "porcelain" | "ink-night" => Self::Porcelain,
            "bamboo" | "amber" => Self::Bamboo,
            "lotus-jiangnan" | "gilded" => Self::LotusJiangnan,
            "lotus-rhyme" | "cinnabar" | "orchid" => Self::LotusRhyme,
            "yiime-jade" | "yima" | "zhiyi" => Self::JadePlain,
            _ => Self::JadePlain,
        })
    }

    fn svg_mask(self) -> Option<Arc<dyn Icon>> {
        static CACHE: OnceLock<[Arc<SvgImage>; 4]> = OnceLock::new();
        let masks = CACHE.get_or_init(|| {
            let parse = |raw: &str| -> Arc<SvgImage> {
                let normalized = raw.replace("currentColor", "black");
                Arc::new(SvgImage::parse(normalized.as_bytes()).expect("motif SVG must be valid"))
            };
            [
                parse(include_str!("../../../assets/motifs/porcelain.svg")),
                parse(include_str!("../../../assets/motifs/bamboo.svg")),
                parse(include_str!("../../../assets/motifs/lotus-jiangnan.svg")),
                parse(include_str!("../../../assets/motifs/lotus-rhyme.svg")),
            ]
        });
        match self {
            Self::Porcelain => Some(masks[0].clone()),
            Self::Bamboo => Some(masks[1].clone()),
            Self::LotusJiangnan => Some(masks[2].clone()),
            Self::LotusRhyme => Some(masks[3].clone()),
            Self::JadePlain => None,
        }
    }

    fn font_index(self) -> usize {
        match self {
            Self::Porcelain => 0,
            Self::Bamboo => 1,
            Self::LotusJiangnan => 2,
            Self::LotusRhyme => 3,
            Self::JadePlain => 4,
        }
    }

    fn watermark_glyph(self) -> &'static str {
        // 按用户约定统一显示「逸」字，并通过各主题专属书法字体与主题强调色体现区分。
        "逸"
    }

    fn accent_tint(page: &Page, dark: bool) -> Color {
        let accent = page.theme.colors.accent;
        let alpha = if dark { 24 } else { 28 };
        Color::rgba(accent.r, accent.g, accent.b, alpha)
    }
}

/// 侧栏底部极简「逸」字朱文方印（`18–20pt` 低饱和朱砂品牌点睛）。
pub fn jade_seal(ui: &mut Ui<Message>, page: &Page, size_pt: f32) -> Result<NodeId, RenderError> {
    static SEAL: OnceLock<Arc<SvgImage>> = OnceLock::new();
    let icon = SEAL
        .get_or_init(|| {
            let normalized =
                include_str!("../../../assets/motifs/jade-seal.svg").replace("#b83a32", "black");
            Arc::new(SvgImage::parse(normalized.as_bytes()).expect("jade-seal SVG must be valid"))
        })
        .clone();
    let dark = page.settings.effective_dark();
    let sz = page.px(size_pt);
    let tint = if dark {
        Color::rgba(0xd4, 0x6b, 0x62, 215)
    } else {
        Color::rgba(0xb8, 0x3a, 0x32, 225)
    };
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
            icon,
            size: sz,
            color: tint,
        },
        &[],
    )
}

/// 渲染窗口右下角零交互国风纹样与淡墨书法水印底层节点；高对比度模式返回 `None`。
pub fn backdrop_motif(ui: &mut Ui<Message>, page: &Page) -> Result<Option<NodeId>, RenderError> {
    let theme_id = page.settings.config.general.theme_id();
    let Some(kind) = MotifKind::for_theme_id(theme_id) else {
        return Ok(None);
    };
    let dark = page.settings.effective_dark();
    let tint = MotifKind::accent_tint(page, dark);
    let mut children = Vec::with_capacity(2);
    // 淡墨「逸」字水印：统一文字、跟随当前主题强调色、按主题切换书法字体
    let glyph_color = Color::rgba(tint.r, tint.g, tint.b, if dark { 20 } else { 24 });
    let glyph_font = FontSpec {
        weight: FontWeight(400),
        family: page.settings.motif_fonts[kind.font_index()],
        ..FontSpec::new(132.0, 144.0)
    };
    let glyph = ui.scene().node(
        Style {
            position: Position::Absolute,
            inset: Rect {
                left: LengthPercentageAuto::auto(),
                top: LengthPercentageAuto::auto(),
                right: LengthPercentageAuto::length(page.px(44.0)),
                bottom: LengthPercentageAuto::length(page.px(32.0)),
            },
            ..Style::default()
        },
        Visual::Text {
            text: kind.watermark_glyph().to_owned(),
            style: TextStyle::new(glyph_font.scaled(page.scale), 132.0, glyph_color, 1.0),
        },
        &[],
    )?;
    children.push(glyph);
    if let Some(icon) = kind.svg_mask() {
        let sz = page.px(220.0);
        let ornament = ui.scene().node(
            Style {
                position: Position::Absolute,
                inset: Rect {
                    left: LengthPercentageAuto::auto(),
                    top: LengthPercentageAuto::auto(),
                    right: LengthPercentageAuto::length(0.0),
                    bottom: LengthPercentageAuto::length(0.0),
                },
                size: Size {
                    width: Dimension::length(sz),
                    height: Dimension::length(sz),
                },
                ..Style::default()
            },
            Visual::Icon {
                icon,
                size: sz,
                color: tint,
            },
            &[],
        )?;
        children.push(ornament);
    }
    let layer = ui.scene().node(
        Style {
            position: Position::Absolute,
            inset: Rect {
                left: LengthPercentageAuto::length(0.0),
                top: LengthPercentageAuto::length(0.0),
                right: LengthPercentageAuto::length(0.0),
                bottom: LengthPercentageAuto::length(0.0),
            },
            flex_direction: FlexDirection::Row,
            justify_content: JustifyContent::END,
            align_items: AlignItems::END,
            padding: Rect {
                left: LengthPercentage::length(0.0),
                top: LengthPercentage::length(0.0),
                right: LengthPercentage::length(0.0),
                bottom: LengthPercentage::length(0.0),
            },
            ..Style::default()
        },
        Visual::Group,
        &children,
    )?;
    Ok(Some(layer))
}
