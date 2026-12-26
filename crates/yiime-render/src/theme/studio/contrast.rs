//! 129 点渐变黑白双桌面 WCAG 2.1 对比度仪、自动修复与毛玻璃 Alpha 校准（`WBJ.1`）。

use bamboo_slip::Color;

use super::super::overrides::{GLASS_ALPHA_MAX, WCAG_AA_CONTRAST};

/// 渐变采样点总数：沿 `hl_bg_top -> hl_bg_bottom` 均匀采样 `0..=128` 共 129 个停靠点。
pub const GRADIENT_SAMPLE_STEPS: usize = 129;

/// 推荐的毛玻璃底色 Alpha（通过 `<= 236` 智能材质门禁）。
pub const GLASS_ALPHA_RECOMMENDED_LIGHT: u8 = 0xDC; // 220 (~86%)
pub const GLASS_ALPHA_RECOMMENDED_DARK: u8 = 0xD8; // 216 (~85%)

/// 129 点渐变最坏桌面合成对比度报告。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GradientContrastReport {
    /// 纯黑桌面下最坏对比度。
    pub min_on_black: f32,
    /// 纯白桌面下最坏对比度。
    pub min_on_white: f32,
    /// 黑白双桌面综合最低对比度。
    pub worst: f32,
    /// 达到最低对比度时的渐变插值位置（0.0..=1.0）。
    pub worst_stop: f32,
    /// 达到最低对比度时的合成底色。
    pub worst_bg: Color,
    /// 是否达到 WCAG AA（`>= 4.5`）。
    pub passes_aa: bool,
}

fn srgb_luminance(c: Color) -> f32 {
    let lin = |u: u8| {
        let s = f32::from(u) / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)
}

fn contrast_ratio(c1: Color, c2: Color) -> f32 {
    let l1 = srgb_luminance(c1);
    let l2 = srgb_luminance(c2);
    let (hi, lo) = if l1 > l2 { (l1, l2) } else { (l2, l1) };
    (hi + 0.05) / (lo + 0.05)
}

fn composite_over(fg: Color, bg: Color) -> Color {
    let a = f32::from(fg.a) / 255.0;
    let blend = |f: u8, b: u8| {
        (f32::from(f) * a + f32::from(b) * (1.0 - a))
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Color::rgb(blend(fg.r, bg.r), blend(fg.g, bg.g), blend(fg.b, bg.b))
}

fn lerp_color(a: Color, b: Color, t: f32) -> Color {
    let mix = |x: u8, y: u8| {
        (f32::from(x) + (f32::from(y) - f32::from(x)) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Color::rgba(mix(a.r, b.r), mix(a.g, b.g), mix(a.b, b.b), mix(a.a, b.a))
}

/// 在纯黑与纯白双桌面底板上先合成 `surface`，再沿 `hl_top -> hl_bottom` 采样 129 个渐变点计算最低对比度。
pub fn gradient_worst_case_contrast(
    fg: Color,
    surface: Color,
    hl_top: Color,
    hl_bottom: Color,
) -> GradientContrastReport {
    let base_black = composite_over(surface, Color::rgb(0, 0, 0));
    let base_white = composite_over(surface, Color::rgb(255, 255, 255));

    let mut min_on_black = f32::MAX;
    let mut min_on_white = f32::MAX;
    let mut worst = f32::MAX;
    let mut worst_stop = 0.0;
    let mut worst_bg = base_white;

    let denom = (GRADIENT_SAMPLE_STEPS - 1) as f32;
    for i in 0..GRADIENT_SAMPLE_STEPS {
        let t = i as f32 / denom;
        let stop = lerp_color(hl_top, hl_bottom, t);
        let bg_b = composite_over(stop, base_black);
        let bg_w = composite_over(stop, base_white);

        let fg_b = composite_over(fg, bg_b);
        let fg_w = composite_over(fg, bg_w);
        let rb = contrast_ratio(fg_b, bg_b);
        let rw = contrast_ratio(fg_w, bg_w);

        if rb < min_on_black {
            min_on_black = rb;
        }
        if rw < min_on_white {
            min_on_white = rw;
        }
        if rb < worst {
            worst = rb;
            worst_stop = t;
            worst_bg = bg_b;
        }
        if rw < worst {
            worst = rw;
            worst_stop = t;
            worst_bg = bg_w;
        }
    }

    GradientContrastReport {
        min_on_black,
        min_on_white,
        worst,
        worst_stop,
        worst_bg,
        passes_aa: worst >= WCAG_AA_CONTRAST,
    }
}

/// 自动修复高亮文字对比度：分别朝纯白提亮与朝纯黑加深迭代，选择变动幅度更小且满足 `>= target` 的颜色。
pub fn auto_fix_contrast(
    fg: Color,
    surface: Color,
    hl_top: Color,
    hl_bottom: Color,
    target: f32,
) -> Color {
    let initial = gradient_worst_case_contrast(fg, surface, hl_top, hl_bottom);
    if initial.worst >= target {
        return fg;
    }

    let search = |goal: Color| -> (Color, f32, bool) {
        let mut best = Color::rgba(goal.r, goal.g, goal.b, 255);
        let mut best_ratio = gradient_worst_case_contrast(best, surface, hl_top, hl_bottom).worst;
        if best_ratio < target {
            return (best, 1.0, false);
        }
        let mut lo = 0.0f32;
        let mut hi = 1.0f32;
        for _ in 0..16 {
            let mid = (lo + hi) * 0.5;
            let cand = lerp_color(
                Color::rgba(fg.r, fg.g, fg.b, 255),
                Color::rgba(goal.r, goal.g, goal.b, 255),
                mid,
            );
            let r = gradient_worst_case_contrast(cand, surface, hl_top, hl_bottom).worst;
            if r >= target {
                best = cand;
                best_ratio = r;
                hi = mid;
            } else {
                lo = mid;
            }
        }
        let _ = best_ratio;
        (best, hi, true)
    };

    let (lighter, dist_l, ok_l) = search(Color::rgb(255, 255, 255));
    let (darker, dist_d, ok_d) = search(Color::rgb(0, 0, 0));

    match (ok_l, ok_d) {
        (true, true) => {
            if dist_l <= dist_d {
                lighter
            } else {
                darker
            }
        }
        (true, false) => lighter,
        (false, true) => darker,
        (false, false) => {
            let rl = gradient_worst_case_contrast(lighter, surface, hl_top, hl_bottom).worst;
            let rd = gradient_worst_case_contrast(darker, surface, hl_top, hl_bottom).worst;
            if rl >= rd { lighter } else { darker }
        }
    }
}

/// 校准毛玻璃底色 Alpha 至智能材质门禁安全透光度（深色 `0xD8` / 浅色 `0xDC`，均 `<= 236`）。
pub fn calibrate_glass_alpha(surface: Color, dark: bool) -> Color {
    if surface.a <= GLASS_ALPHA_MAX {
        return surface;
    }
    let alpha = if dark {
        GLASS_ALPHA_RECOMMENDED_DARK
    } else {
        GLASS_ALPHA_RECOMMENDED_LIGHT
    };
    Color::rgba(surface.r, surface.g, surface.b, alpha)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gradient_contrast_samples_worst_stop_and_auto_fixes() {
        let fg = Color::rgb(120, 120, 120);
        let surface = Color::rgba(255, 255, 255, 255);
        let top = Color::rgb(230, 230, 230);
        let bottom = Color::rgb(180, 180, 180);

        let report = gradient_worst_case_contrast(fg, surface, top, bottom);
        assert!(!report.passes_aa);
        assert!(report.worst < WCAG_AA_CONTRAST);

        let fixed = auto_fix_contrast(fg, surface, top, bottom, WCAG_AA_CONTRAST);
        let after = gradient_worst_case_contrast(fixed, surface, top, bottom);
        assert!(
            after.worst >= WCAG_AA_CONTRAST,
            "expected >= 4.5, got {}",
            after.worst
        );
    }

    #[test]
    fn calibrate_glass_alpha_respects_gate() {
        let opaque = Color::rgb(250, 250, 252);
        let light = calibrate_glass_alpha(opaque, false);
        let dark = calibrate_glass_alpha(opaque, true);
        assert!(light.a <= GLASS_ALPHA_MAX);
        assert!(dark.a <= GLASS_ALPHA_MAX);
        assert_eq!(light.a, GLASS_ALPHA_RECOMMENDED_LIGHT);
        assert_eq!(dark.a, GLASS_ALPHA_RECOMMENDED_DARK);

        let already = Color::rgba(20, 20, 24, 180);
        assert_eq!(calibrate_glass_alpha(already, true).a, 180);
    }
}
