//! 设置程序的配色：控件颜色与窗口、侧栏、预览卡的底色。竹青（[`LIGHT`] / [`DARK`]）只给 [`Look::Plain`]；
//! 照系统设置画的两套跟随系统强调色，竹青只留在 logo 与图标上。
//!
//! 四层光学景深（`S = opacity_pct ∈ [35, 100]`，默认深色 `76%` / 浅色 `84%`）：
//! - 文字、图标与徽章锁定 `α = 255`；
//! - `L1 侧栏`：`clamp(S - 12, 22, 100)%`；
//! - `L0 主画布`：`S%`；
//! - `L2 卡片 / 磁贴`：`clamp(S + 11, 48, 100)%`；
//! - `L3 弹窗 / 下拉`：`max(S + 18, 94)%`。
//!
//! 在 `S ∈ [35, 55]` 低透明度区间自动加强卡片描边并按 WCAG 2.1 最坏背景验算抬升卡片底衬不透明度，
//! 确保正文对比度 `CR >= 4.5:1`。

pub use bamboo_slip::BackdropMode;
use bamboo_slip::{Accent, Color, Look, WidgetColors};

/// 透明度滑块允许区间（%）。
pub const OPACITY_MIN_PCT: u8 = 35;
pub const OPACITY_MAX_PCT: u8 = 100;
/// 深浅色默认窗口不透明度（%）。
pub const DEFAULT_OPACITY_DARK_PCT: u8 = 76;
pub const DEFAULT_OPACITY_LIGHT_PCT: u8 = 84;
/// 正文最低 WCAG AA 对比度。
pub const MIN_BODY_CONTRAST: f32 = 4.5;

/// 深浅色对应的默认不透明度（%）。
pub const fn default_opacity_pct(dark: bool) -> u8 {
    if dark {
        DEFAULT_OPACITY_DARK_PCT
    } else {
        DEFAULT_OPACITY_LIGHT_PCT
    }
}

/// 设置窗口玻璃色调：竹青翡翠玻璃（默认）或跟随系统强调色。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GlassTint {
    #[default]
    JadeGlass,
    SystemAccent,
}

impl GlassTint {
    #[cfg_attr(not(test), allow(dead_code))]
    pub const ALL: [Self; 2] = [Self::JadeGlass, Self::SystemAccent];

    #[cfg_attr(not(test), allow(dead_code))]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::JadeGlass => "jade_glass",
            Self::SystemAccent => "system_accent",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "system_accent" | "system" | "accent" => Self::SystemAccent,
            _ => Self::JadeGlass,
        }
    }
}

/// 四层光学景深百分比（均为 `0..=100`），文字/图标/徽章锁定 `α = 255`。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpticalDepth {
    pub base_pct: u8,
    pub sidebar_pct: u8,
    pub window_pct: u8,
    pub card_pct: u8,
    pub popup_pct: u8,
    pub text_alpha: u8,
}

impl OpticalDepth {
    pub fn from_opacity_pct(opacity_pct: u8) -> Self {
        let s = opacity_pct.clamp(OPACITY_MIN_PCT, OPACITY_MAX_PCT);
        Self {
            base_pct: s,
            sidebar_pct: s.saturating_sub(12).clamp(22, 100),
            window_pct: s,
            card_pct: s.saturating_add(11).clamp(48, 100),
            popup_pct: s.saturating_add(18).clamp(94, 100),
            text_alpha: 255,
        }
    }

    pub const fn sidebar_alpha(self) -> u8 {
        pct_to_alpha(self.sidebar_pct)
    }

    pub const fn window_alpha(self) -> u8 {
        pct_to_alpha(self.window_pct)
    }

    pub const fn card_alpha(self) -> u8 {
        pct_to_alpha(self.card_pct)
    }

    pub const fn popup_alpha(self) -> u8 {
        pct_to_alpha(self.popup_pct)
    }
}

pub const fn pct_to_alpha(pct: u8) -> u8 {
    let clamped = if pct > 100 { 100 } else { pct };
    ((clamped as u32 * 255 + 50) / 100) as u8
}

/// 按直通 sRGB alpha-over 公式将前景叠到背景上。
pub fn composite_over(fg: Color, bg: Color) -> Color {
    let af = f32::from(fg.a) / 255.0;
    let ab = f32::from(bg.a) / 255.0;
    let out_a = af + ab * (1.0 - af);
    if out_a <= 0.0 {
        return Color::rgba(0, 0, 0, 0);
    }
    let blend = |f: u8, b: u8| {
        let fc = f32::from(f) / 255.0;
        let bc = f32::from(b) / 255.0;
        (((fc * af + bc * ab * (1.0 - af)) / out_a) * 255.0)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Color::rgba(
        blend(fg.r, bg.r),
        blend(fg.g, bg.g),
        blend(fg.b, bg.b),
        (out_a * 255.0).round().clamp(0.0, 255.0) as u8,
    )
}

fn srgb_to_linear(channel: u8) -> f32 {
    let c = f32::from(channel) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// WCAG 2.1 相对亮度（0.0..=1.0）。
pub fn relative_luminance(color: Color) -> f32 {
    0.2126 * srgb_to_linear(color.r)
        + 0.7152 * srgb_to_linear(color.g)
        + 0.0722 * srgb_to_linear(color.b)
}

/// WCAG 2.1 对比度（1.0..=21.0）。
pub fn contrast_ratio(fg: Color, bg: Color) -> f32 {
    let l1 = relative_luminance(fg);
    let l2 = relative_luminance(bg);
    let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (hi + 0.05) / (lo + 0.05)
}

/// 若 `surface` 叠在最坏背景 `worst_bg` 上与 `text` 的对比度不足 `min_ratio`，
/// 保持 RGB 不变，仅抬升 `surface.a` 至满足对比度的最小不透明度（最高 255）。
fn ensure_surface_contrast(text: Color, surface: Color, worst_bg: Color, min_ratio: f32) -> Color {
    if contrast_ratio(text, composite_over(surface, worst_bg)) >= min_ratio {
        return surface;
    }
    let mut lo = u16::from(surface.a);
    let mut hi = 255u16;
    while lo < hi {
        let mid = (lo + hi) / 2;
        let candidate = Color::rgba(surface.r, surface.g, surface.b, mid as u8);
        if contrast_ratio(text, composite_over(candidate, worst_bg)) >= min_ratio {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    Color::rgba(surface.r, surface.g, surface.b, lo as u8)
}

pub struct Palette {
    pub widgets: WidgetColors,

    pub window: Color,

    pub sidebar: Color,

    /// 窗口背后垫了系统材质：macOS 的侧栏面板挖掉底色透出毛玻璃（[`Self::sidebar`] 是盖在上面的一层薄色），
    /// Windows 的窗口底与侧栏按四层光学景深透出亚克力 / 云母 / 纯透琉璃。
    pub backdrop: bool,

    /// 预览卡的渐变底（左上 → 右下）。
    pub hero: [Color; 2],

    /// 主题卡片的底。
    pub tile: Color,
}

pub const LIGHT: Palette = Palette {
    widgets: WidgetColors {
        text: Color::rgb(0x17, 0x2F, 0x40),
        secondary: Color::rgb(0x4C, 0x63, 0x7B),
        accent: Color::rgb(0x12, 0x67, 0x5F),
        on_accent: Color::rgb(0xFF, 0xFF, 0xFF),
        well: Color::rgb(0xEB, 0xF0, 0xF4),
        well_hover: Color::rgb(0xE0, 0xEA, 0xF0),
        chip: Color::rgb(0xDE, 0xF4, 0xEF),
        chip_text: Color::rgb(0x12, 0x67, 0x5F),
        surface: Color::rgb(0xFF, 0xFF, 0xFF),
        popup: Color::rgb(0xFF, 0xFF, 0xFF),
        line: Color::rgb(0xD9, 0xE2, 0xEB),
        hover: Color::rgba(0x12, 0x67, 0x5F, 14),
        pressed: Color::rgba(0x12, 0x67, 0x5F, 28),
        selected: Color::rgba(0x12, 0x67, 0x5F, 24),
        selected_text: Color::rgb(0x12, 0x67, 0x5F),
        focus: Color::rgba(0x12, 0x67, 0x5F, 220),
        knob: Color::rgb(0xFF, 0xFF, 0xFF),
        button: Color::rgb(0xFF, 0xFF, 0xFF),
        shadow: Color::gray(0, 48),
    },
    window: Color::rgb(0xF3, 0xF6, 0xF9),
    sidebar: Color::rgb(0xEB, 0xF0, 0xF4),
    backdrop: false,
    hero: [Color::rgb(0xDE, 0xF4, 0xEF), Color::rgb(0xFF, 0xFF, 0xFF)],
    tile: Color::rgb(0xEB, 0xF0, 0xF4),
};

pub const DARK: Palette = Palette {
    widgets: WidgetColors {
        text: Color::rgb(0xE5, 0xEF, 0xF6),
        secondary: Color::rgb(0xAA, 0xBE, 0xD3),
        accent: Color::rgb(0x7C, 0xE4, 0xD1),
        // 澄青深色按钮使用深墨青前景：#0E1B2B 对 #7CE4D1 对比度 > 11:1。
        on_accent: Color::rgb(0x0E, 0x1B, 0x2B),
        well: Color::rgb(0x13, 0x23, 0x36),
        well_hover: Color::rgb(0x20, 0x38, 0x4E),
        chip: Color::rgb(0x15, 0x3F, 0x40),
        chip_text: Color::rgb(0x7C, 0xE4, 0xD1),
        surface: Color::rgb(0x19, 0x2C, 0x40),
        popup: Color::rgb(0x19, 0x2C, 0x40),
        line: Color::rgb(0x32, 0x4A, 0x61),
        hover: Color::rgb(0x20, 0x38, 0x4E),
        pressed: Color::rgb(0x25, 0x47, 0x5B),
        selected: Color::rgba(0x7C, 0xE4, 0xD1, 36),
        selected_text: Color::rgb(0x7C, 0xE4, 0xD1),
        focus: Color::rgba(0x7C, 0xE4, 0xD1, 210),
        knob: Color::rgb(0x19, 0x2C, 0x40),
        button: Color::rgb(0x19, 0x2C, 0x40),
        shadow: Color::gray(0, 110),
    },
    window: Color::rgb(0x0E, 0x1B, 0x2B),
    sidebar: Color::rgb(0x13, 0x23, 0x36),
    backdrop: false,
    hero: [Color::rgb(0x15, 0x3F, 0x40), Color::rgb(0x19, 0x2C, 0x40)],
    tile: Color::rgb(0x13, 0x23, 0x36),
};

/// 澄青翡翠玻璃强调色（对齐 `settings-theme.json` 与「飞羽 v2」Logo 色系）。
const JADE_ACCENT: Accent = Accent {
    on_light: Color::rgb(0x12, 0x67, 0x5F),
    on_dark: Color::rgb(0x7C, 0xE4, 0xD1),
};

/// 系统读不到强调色时：macOS 的 systemBlue。
const MAC_BLUE: Color = Color::rgb(0x00, 0x7A, 0xFF);

/// 这一帧的配色（兼容旧调用方）：Fluent 开启材质时默认亚克力 + 默认不透明度 + 跟随系统强调色。
#[allow(dead_code)]
pub fn palette(look: Look, dark: bool, backdrop: bool) -> Palette {
    let mode = if backdrop {
        BackdropMode::Acrylic
    } else {
        BackdropMode::Solid
    };
    palette_with(
        look,
        dark,
        mode,
        default_opacity_pct(dark),
        GlassTint::SystemAccent,
    )
}

/// 按四档材质、不透明度百分比（`35..=100`）与玻璃色调生成这一帧的配色。
pub fn palette_with(
    look: Look,
    dark: bool,
    backdrop_mode: BackdropMode,
    opacity_pct: u8,
    tint: GlassTint,
) -> Palette {
    let backdrop = backdrop_mode != BackdropMode::Solid;
    match look {
        Look::Plain if dark => DARK,
        Look::Plain => LIGHT,
        Look::Mac => {
            let accent = Accent::system().map_or(MAC_BLUE, |accent| {
                if dark {
                    accent.on_dark
                } else {
                    accent.on_light
                }
            });
            Palette {
                widgets: WidgetColors::mac(dark, accent),
                window: WidgetColors::mac_backdrop(dark),
                sidebar: match (backdrop, dark) {
                    (true, true) => Color::gray(255, 8),
                    (true, false) => Color::gray(255, 64),
                    (false, _) => WidgetColors::mac_sidebar(dark),
                },
                backdrop,
                hero: if dark {
                    [Color::rgb(0x2C, 0x2C, 0x30), Color::rgb(0x24, 0x24, 0x26)]
                } else {
                    [Color::rgb(0xEC, 0xEE, 0xF2), Color::rgb(0xFF, 0xFF, 0xFF)]
                },
                tile: if dark {
                    Color::gray(255, 10)
                } else {
                    Color::rgb(0xF4, 0xF4, 0xF6)
                },
            }
        }
        Look::Fluent => fluent_palette(dark, backdrop_mode, opacity_pct, tint),
    }
}

fn fluent_palette(
    dark: bool,
    backdrop_mode: BackdropMode,
    opacity_pct: u8,
    tint: GlassTint,
) -> Palette {
    let glass = backdrop_mode != BackdropMode::Solid;
    let depth = OpticalDepth::from_opacity_pct(opacity_pct);
    let accent = match tint {
        GlassTint::JadeGlass => JADE_ACCENT,
        GlassTint::SystemAccent => Accent::system().unwrap_or(Accent::FLUENT_BLUE),
    };
    let mut widgets = WidgetColors::fluent(dark, accent);

    // 锁定所有正文、辅助文字、强调色与徽章文字为 α = 255（100% 不透明）。
    widgets.text.a = 255;
    widgets.secondary.a = 255;
    widgets.accent.a = 255;
    widgets.on_accent.a = 255;
    widgets.chip_text.a = 255;
    widgets.selected_text.a = 255;

    if tint == GlassTint::JadeGlass && dark {
        widgets.text = Color::rgb(0xE5, 0xEF, 0xF6);
        widgets.secondary = Color::rgb(0xAA, 0xBE, 0xD3);
        widgets.accent = JADE_ACCENT.on_dark;
        widgets.on_accent = Color::rgb(0x0E, 0x1B, 0x2B);
        widgets.chip = Color::rgb(0x15, 0x3F, 0x40);
        widgets.chip_text = Color::rgb(0x7C, 0xE4, 0xD1);
        widgets.selected_text = Color::rgb(0x7C, 0xE4, 0xD1);
        widgets.selected = Color::rgba(0x7C, 0xE4, 0xD1, 42);
        widgets.focus = Color::rgba(0x7C, 0xE4, 0xD1, 210);
    } else if tint == GlassTint::JadeGlass {
        widgets.text = Color::rgb(0x17, 0x2F, 0x40);
        widgets.secondary = Color::rgb(0x4C, 0x63, 0x7B);
        widgets.accent = JADE_ACCENT.on_light;
        widgets.on_accent = Color::rgb(0xFF, 0xFF, 0xFF);
        widgets.chip = Color::rgb(0xDE, 0xF4, 0xEF);
        widgets.chip_text = Color::rgb(0x12, 0x67, 0x5F);
        widgets.selected_text = Color::rgb(0x12, 0x67, 0x5F);
        widgets.selected = Color::rgba(0x12, 0x67, 0x5F, 28);
        widgets.focus = Color::rgba(0x12, 0x67, 0x5F, 220);
    }

    let (win_rgb, side_rgb, card_rgb, popup_rgb, hero_a_rgb, hero_b_rgb) = match (tint, dark) {
        (GlassTint::JadeGlass, true) => (
            (0x0E, 0x1B, 0x2B),
            (0x13, 0x23, 0x36),
            (0x19, 0x2C, 0x40),
            (0x19, 0x2C, 0x40),
            (0x15, 0x3F, 0x40),
            (0x19, 0x2C, 0x40),
        ),
        (GlassTint::JadeGlass, false) => (
            (0xF3, 0xF6, 0xF9),
            (0xEB, 0xF0, 0xF4),
            (0xFF, 0xFF, 0xFF),
            (0xFF, 0xFF, 0xFF),
            (0xDE, 0xF4, 0xEF),
            (0xFF, 0xFF, 0xFF),
        ),
        (GlassTint::SystemAccent, true) => (
            (0x1C, 0x1F, 0x22),
            (0x15, 0x18, 0x1B),
            (0x24, 0x28, 0x2C),
            (0x2B, 0x2F, 0x34),
            (0x2F, 0x38, 0x42),
            (0x1F, 0x23, 0x29),
        ),
        (GlassTint::SystemAccent, false) => (
            (0xF3, 0xF5, 0xF8),
            (0xE9, 0xED, 0xF2),
            (0xFC, 0xFD, 0xFE),
            (0xFF, 0xFF, 0xFF),
            (0xE6, 0xEE, 0xF7),
            (0xFA, 0xFC, 0xFE),
        ),
    };

    let (win_a, side_a, mut card_a, popup_a) = if glass {
        (
            depth.window_alpha(),
            depth.sidebar_alpha(),
            depth.card_alpha(),
            depth.popup_alpha(),
        )
    } else {
        (255, 255, 255, 255)
    };

    let mut surface = Color::rgba(card_rgb.0, card_rgb.1, card_rgb.2, card_a);
    let low_opacity_boost = glass && depth.base_pct <= 55;
    if low_opacity_boost {
        // 最坏外部背景（深色透出纯白壁纸 / 浅色透出纯黑壁纸）下确保正文对比度 >= 4.5:1
        let worst_bg = if dark {
            Color::rgb(0xFF, 0xFF, 0xFF)
        } else {
            Color::rgb(0x00, 0x00, 0x00)
        };
        surface = ensure_surface_contrast(widgets.text, surface, worst_bg, MIN_BODY_CONTRAST);
        card_a = surface.a;
    }

    widgets.surface = surface;
    widgets.popup = Color::rgba(popup_rgb.0, popup_rgb.1, popup_rgb.2, popup_a);
    widgets.line = match (glass, low_opacity_boost, dark) {
        (true, true, true) => Color::gray(255, 68),
        (true, true, false) => Color::gray(0, 56),
        (true, false, true) => Color::gray(255, 36),
        (true, false, false) => Color::gray(0, 28),
        (false, _, true) => Color::gray(255, 24),
        (false, _, false) => Color::gray(0, 20),
    };
    widgets.shadow = Color::gray(0, if dark { 110 } else { 64 });

    let hero_bottom_a = if glass {
        card_a.saturating_sub(24).max(depth.window_alpha())
    } else {
        255
    };

    Palette {
        widgets,
        window: Color::rgba(win_rgb.0, win_rgb.1, win_rgb.2, win_a),
        sidebar: Color::rgba(side_rgb.0, side_rgb.1, side_rgb.2, side_a),
        backdrop: glass,
        hero: [
            Color::rgba(hero_a_rgb.0, hero_a_rgb.1, hero_a_rgb.2, card_a),
            Color::rgba(hero_b_rgb.0, hero_b_rgb.1, hero_b_rgb.2, hero_bottom_a),
        ],
        tile: Color::rgba(card_rgb.0, card_rgb.1, card_rgb.2, card_a),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn optical_depth_four_layer_formula_and_clamping() {
        // 下界 S=35（及越界输入 0 夹紧到 35）
        let min = OpticalDepth::from_opacity_pct(35);
        assert_eq!(OpticalDepth::from_opacity_pct(0), min);
        assert_eq!(min.base_pct, 35);
        assert_eq!(min.sidebar_pct, 23); // clamp(35 - 12, 22, 100)
        assert_eq!(min.window_pct, 35);
        assert_eq!(min.card_pct, 48); // clamp(35 + 11, 48, 100)
        assert_eq!(min.popup_pct, 94); // max(35 + 18, 94)
        assert_eq!(min.text_alpha, 255);

        // 深色默认 S=76
        let dark_def = OpticalDepth::from_opacity_pct(default_opacity_pct(true));
        assert_eq!(dark_def.base_pct, 76);
        assert_eq!(dark_def.sidebar_pct, 64);
        assert_eq!(dark_def.window_pct, 76);
        assert_eq!(dark_def.card_pct, 87);
        assert_eq!(dark_def.popup_pct, 94);
        assert_eq!(dark_def.text_alpha, 255);

        // 浅色默认 S=84
        let light_def = OpticalDepth::from_opacity_pct(default_opacity_pct(false));
        assert_eq!(light_def.base_pct, 84);
        assert_eq!(light_def.sidebar_pct, 72);
        assert_eq!(light_def.window_pct, 84);
        assert_eq!(light_def.card_pct, 95);
        assert_eq!(light_def.popup_pct, 100);
        assert_eq!(light_def.text_alpha, 255);

        // 上界 S=100（及越界输入 120 夹紧到 100）
        let max = OpticalDepth::from_opacity_pct(100);
        assert_eq!(OpticalDepth::from_opacity_pct(120), max);
        assert_eq!(max.sidebar_pct, 88);
        assert_eq!(max.window_pct, 100);
        assert_eq!(max.card_pct, 100);
        assert_eq!(max.popup_pct, 100);
        assert_eq!(max.text_alpha, 255);
    }

    #[test]
    fn wcag_contrast_math_matches_reference_values() {
        let black = Color::rgb(0, 0, 0);
        let white = Color::rgb(255, 255, 255);
        assert!((contrast_ratio(black, white) - 21.0).abs() < 0.01);
        assert!((contrast_ratio(white, white) - 1.0).abs() < 0.001);
        // 深色竹青 #0E170B 对 #6CA245 应高于 4.5:1
        assert!(contrast_ratio(DARK.widgets.on_accent, DARK.widgets.accent) >= 4.5);
        // 50% 白叠纯黑应得到接近中灰 #808080
        let blended = composite_over(Color::rgba(255, 255, 255, 128), black);
        assert!((i16::from(blended.r) - 128).abs() <= 1);
        assert_eq!(blended.a, 255);
    }

    #[test]
    fn low_opacity_range_enforces_wcag_aa_and_locks_text_alpha() {
        for tint in GlassTint::ALL {
            for dark in [false, true] {
                let worst_bg = if dark {
                    Color::rgb(0xFF, 0xFF, 0xFF)
                } else {
                    Color::rgb(0x00, 0x00, 0x00)
                };
                for s in 35..=55 {
                    let p = palette_with(Look::Fluent, dark, BackdropMode::Acrylic, s, tint);
                    assert!(p.backdrop);
                    assert_eq!(p.widgets.text.a, 255);
                    assert_eq!(p.widgets.secondary.a, 255);
                    assert_eq!(p.widgets.accent.a, 255);
                    assert_eq!(p.widgets.on_accent.a, 255);
                    assert_eq!(p.widgets.chip_text.a, 255);
                    let effective_card = composite_over(p.widgets.surface, worst_bg);
                    let cr = contrast_ratio(p.widgets.text, effective_card);
                    assert!(
                        cr >= MIN_BODY_CONTRAST,
                        "tint={tint:?} dark={dark} s={s}: cr={cr:.2} < {MIN_BODY_CONTRAST}"
                    );
                }
            }
        }
    }

    #[test]
    fn solid_mode_is_fully_opaque() {
        for tint in GlassTint::ALL {
            for dark in [false, true] {
                let p = palette_with(Look::Fluent, dark, BackdropMode::Solid, 35, tint);
                assert!(!p.backdrop);
                assert_eq!(p.window.a, 255);
                assert_eq!(p.sidebar.a, 255);
                assert_eq!(p.widgets.surface.a, 255);
                assert_eq!(p.widgets.popup.a, 255);
                assert_eq!(p.tile.a, 255);
            }
        }
    }

    #[test]
    fn glass_tint_roundtrip() {
        for tint in GlassTint::ALL {
            assert_eq!(GlassTint::parse(tint.as_str()), tint);
        }
        assert_eq!(GlassTint::parse("system"), GlassTint::SystemAccent);
        assert_eq!(GlassTint::parse("unknown"), GlassTint::JadeGlass);
    }
}
