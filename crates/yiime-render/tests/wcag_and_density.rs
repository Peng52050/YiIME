//! 全量 16 套内置主题 WCAG 对比度（含 4 套展示主题与 129 点渐变）、inline 底部分页与极紧凑密度回归测试。

use bamboo_slip::{Color, FontLibrary};
use yiime_render::{
    DensityPreset, Frame, GRADIENT_SAMPLE_STEPS, HitTarget, Layout, Renderer, Row, Theme,
    ThemeColorOverrides, ThemeLibrary, gradient_worst_case_contrast,
};

fn composite_over(fg: Color, bg: (f32, f32, f32)) -> (f32, f32, f32) {
    let a = f32::from(fg.a) / 255.0;
    (
        f32::from(fg.r) / 255.0 * a + bg.0 * (1.0 - a),
        f32::from(fg.g) / 255.0 * a + bg.1 * (1.0 - a),
        f32::from(fg.b) / 255.0 * a + bg.2 * (1.0 - a),
    )
}

fn rel_lum(c: (f32, f32, f32)) -> f32 {
    let lin = |v: f32| {
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c.0) + 0.7152 * lin(c.1) + 0.0722 * lin(c.2)
}

fn contrast_ratio(a: (f32, f32, f32), b: (f32, f32, f32)) -> f32 {
    let (l1, l2) = (rel_lum(a), rel_lum(b));
    (l1.max(l2) + 0.05) / (l1.min(l2) + 0.05)
}

#[test]
fn showcase_themes_inline_bottom_pager_keeps_first_candidate_at_top() {
    let mut r = Renderer::new(FontLibrary::system("zh-CN").unwrap());
    let single = Frame {
        rows: vec![Row::plain(1, "键入"), Row::plain(2, "渐入")],
        highlighted: Some(0),
        ..Frame::default()
    };
    let multi = Frame {
        footer: Some("1/3".into()),
        next_page: true,
        ..single.clone()
    };
    for id in ["porcelain", "bamboo", "lotus-rhyme", "lotus-jiangnan"] {
        let theme = Theme::builtin(id, false).unwrap();
        for layout in [Layout::Vertical, Layout::Horizontal] {
            for scale in [1.0_f32, 1.25, 1.5, 2.0] {
                let s_ren = r.render(&single, layout, &theme, scale).unwrap();
                let m_ren = r.render(&multi, layout, &theme, scale).unwrap();
                let cand_y_single = s_ren
                    .hits
                    .iter()
                    .find(|h| h.target == HitTarget::Candidate(0))
                    .unwrap()
                    .y;
                let cand0_m = m_ren
                    .hits
                    .iter()
                    .find(|h| h.target == HitTarget::Candidate(0))
                    .unwrap();
                let next_page = m_ren
                    .hits
                    .iter()
                    .find(|h| h.target == HitTarget::Page(1))
                    .expect("multi-page inline frame must expose next_page hit target");
                assert!(
                    (cand_y_single - cand0_m.y).abs() <= 1.0,
                    "{id} {layout:?} scale={scale}: cand Y shifted {cand_y_single} -> {}",
                    cand0_m.y
                );
                assert!(
                    next_page.y > cand0_m.y,
                    "{id} {layout:?} scale={scale}: next_page Y {} must be below candidate 0 Y {}",
                    next_page.y,
                    cand0_m.y
                );
            }
        }
    }
}

#[test]
fn all_15_builtin_themes_pass_accent_surface_and_129_stop_gradient_wcag() {
    assert_eq!(GRADIENT_SAMPLE_STEPS, 129);
    let lib = ThemeLibrary::load(None);
    for (id, modes) in [
        ("zhiyi", &[false, true][..]),
        ("yima", &[false, true][..]),
        ("yiime-jade", &[false, true][..]),
        ("system-blue", &[false, true][..]),
        ("wechat", &[false, true][..]),
        ("sujian", &[false, true][..]),
        ("glass", &[false, true][..]),
        ("shuishan-glass", &[false, true][..]),
        ("liquid-highlight", &[false, true][..]),
        ("slate", &[false, true][..]),
        ("high-contrast-light", &[false][..]),
        ("high-contrast-dark", &[true][..]),
        ("bocchi", &[false][..]),
        ("dafeiyu", &[false][..]),
        ("miku", &[false][..]),
        ("sakura", &[false][..]),
    ] {
        for &dark in modes {
            let theme = lib.resolve(id, dark);
            let backdrop = if dark {
                (0.12, 0.13, 0.16)
            } else {
                (0.95, 0.96, 0.98)
            };
            let surface_c = theme.variable("surface").expect("surface var");
            let accent_c = theme.variable("accent").expect("accent var");
            let hl_text_c = theme.variable("hl_text").expect("hl_text var");
            let surface = composite_over(surface_c, backdrop);
            let accent = composite_over(accent_c, surface);

            let acc_ratio = contrast_ratio(accent, surface);
            assert!(
                acc_ratio >= 3.0,
                "{id} (dark={dark}) accent on surface {acc_ratio:.2} < 3.0"
            );

            let hl_on_acc = contrast_ratio(composite_over(hl_text_c, accent), accent);
            assert!(
                hl_on_acc >= 4.5,
                "{id} (dark={dark}) hl_text on accent {hl_on_acc:.2} < 4.5"
            );

            for var in ["text", "gloss", "faint"] {
                let fg = composite_over(theme.variable(var).unwrap(), surface);
                let ratio = contrast_ratio(fg, surface);
                assert!(
                    ratio >= 4.5,
                    "{id} (dark={dark}) `{var}` on surface {ratio:.2} < 4.5"
                );
            }

            if !id.starts_with("high-contrast") {
                let hl_top = theme.variable("hl_bg_top").unwrap();
                let hl_bottom = theme.variable("hl_bg_bottom").unwrap();
                // 展示主题使用各自定制的 @text / @gloss / @faint / @fresh / @diff，不引用 yima 的 @hl_* 胶囊色
                let vars: &[&str] = if matches!(id, "bocchi" | "dafeiyu" | "miku" | "sakura") {
                    &[]
                } else {
                    &["hl_text", "hl_gloss", "hl_faint", "hl_fresh", "hl_diff"]
                };
                for var in vars {
                    let fg = theme.variable(var).unwrap();
                    let report = gradient_worst_case_contrast(fg, surface_c, hl_top, hl_bottom);
                    assert!(
                        report.passes_aa,
                        "{id} (dark={dark}) `{var}` 129-stop gradient worst={:.2} @ t={:.2}",
                        report.worst, report.worst_stop
                    );
                }
            }
        }
    }
}

#[test]
fn ultra_compact_density_scales_line_height_and_shrinks_rendered_panel() {
    let base = Theme::builtin("zhiyi", false).unwrap();
    let compact = base.with_density(DensityPreset::Compact);
    let ultra = base.with_density(DensityPreset::UltraCompact);

    assert_eq!(base.density(), DensityPreset::Comfortable);
    assert!(!base.is_compact());
    assert!(compact.is_compact());
    assert!(ultra.is_compact());

    assert_eq!(ultra.with_dark(true).density(), DensityPreset::UltraCompact);
    assert_eq!(
        ultra.with_compact(false).density(),
        DensityPreset::Comfortable
    );

    let frame = Frame {
        preedit: Some(yiime_render::Preedit::plain("zhiyi", 5)),
        rows: vec![Row::plain(1, "知意"), Row::plain(2, "逸码")],
        highlighted: Some(0),
        footer: Some("1/2".into()),
        next_page: true,
        ..Frame::default()
    };
    let mut renderer = Renderer::new(FontLibrary::system("zh-CN").unwrap());
    for layout in [Layout::Vertical, Layout::Horizontal] {
        let h_base = renderer
            .render(&frame, layout, &base, 1.0)
            .unwrap()
            .content_height;
        let h_compact = renderer
            .render(&frame, layout, &compact, 1.0)
            .unwrap()
            .content_height;
        let h_ultra = renderer
            .render(&frame, layout, &ultra, 1.0)
            .unwrap()
            .content_height;
        assert!(
            h_compact < h_base && h_ultra < h_compact,
            "{layout:?}: expected ultra < compact < base, got {h_ultra} / {h_compact} / {h_base}"
        );
    }

    assert!((DensityPreset::UltraCompact.line_height_scale() * 24.0 - 21.0).abs() < 1e-4);
}

#[test]
fn cache_fingerprint_tracks_live_theme_edits() {
    let base = Theme::builtin("zhiyi", false).unwrap();
    let fp0 = base.cache_fingerprint();
    assert_eq!(fp0, base.clone().cache_fingerprint());
    assert_ne!(fp0, base.with_dark(true).cache_fingerprint());
    assert_ne!(
        fp0,
        base.with_density(DensityPreset::UltraCompact)
            .cache_fingerprint()
    );
    assert_ne!(fp0, base.with_corner_radius(Some(12.0)).cache_fingerprint());
    assert_ne!(fp0, base.with_panel_opacity(Some(85)).cache_fingerprint());
    let mut ov = ThemeColorOverrides::default();
    ov.set("accent", "#123456");
    assert_ne!(fp0, base.with_color_overrides(&ov).cache_fingerprint());
}

#[test]
fn wbf3_smart_glass_gate_skips_opaque_surface_and_keeps_translucent_glass() {
    let translucent_raw = r##"{
        "extends": "yiime-jade",
        "schema": 1,
        "meta": { "id": "translucent-glass", "name": "Glass" },
        "material": { "kind": "glass" },
        "variables": { "surface": "#f4f6f9d8" }
    }"##;
    let translucent_light = Theme::from_json(translucent_raw, false).unwrap();
    let translucent_dark = Theme::from_json(translucent_raw, true).unwrap();
    assert!(
        translucent_light.has_material(),
        "alpha=216 (<=236) should stay translucent glass"
    );
    assert!(
        translucent_dark.has_material(),
        "alpha=216 (<=236) dark should stay translucent glass"
    );
    let raw = r##"{
        "extends": "yiime-jade",
        "schema": 1,
        "meta": { "id": "opaque-glass", "name": "Opaque" },
        "material": { "kind": "glass" },
        "variables": { "surface": "#f4f6f9f2" }
    }"##;
    let opaque = Theme::from_json(raw, false).unwrap();
    assert!(
        !opaque.has_material(),
        "alpha=242 (>=237) must skip DWM blur"
    );
}

#[test]
fn pure_alpha_panel_opacity_overrides_surface_without_enabling_dwm_material() {
    let mut renderer = Renderer::new(FontLibrary::system("zh-CN").unwrap());
    renderer.set_material_support(true);
    let theme = Theme::builtin("yima", false)
        .unwrap()
        .with_animations(false)
        .with_panel_opacity(Some(80));
    let frame = Frame {
        rows: vec![Row::plain(1, "你好"), Row::plain(2, "世界")],
        highlighted: Some(0),
        ..Frame::default()
    };
    let rendered = renderer
        .render(&frame, Layout::Vertical, &theme, 1.0)
        .unwrap();
    assert!(
        rendered.material.is_none(),
        "panel_opacity must stay pure per-pixel alpha without DWM material"
    );
    let hit1 = rendered
        .hits
        .iter()
        .find(|h| h.target == HitTarget::Candidate(1))
        .expect("second candidate hit");
    let sx = (rendered.content_x as f32 + hit1.x + hit1.width - 3.0)
        .round()
        .clamp(0.0, (rendered.pixmap.width() - 1) as f32) as u32;
    let sy = (rendered.content_y as f32 + hit1.y + 2.0)
        .round()
        .clamp(0.0, (rendered.pixmap.height() - 1) as f32) as u32;
    let bg_px = rendered.pixmap.pixel(sx, sy).unwrap();
    assert_eq!(bg_px.alpha(), 204, "80% pure-alpha surface should be 204");

    let hit0 = rendered
        .hits
        .iter()
        .find(|h| h.target == HitTarget::Candidate(0))
        .expect("highlighted candidate hit");
    let hx = (rendered.content_x as f32 + hit0.x + hit0.width - 3.0)
        .round()
        .clamp(0.0, (rendered.pixmap.width() - 1) as f32) as u32;
    let hy = (rendered.content_y as f32 + hit0.y + hit0.height / 2.0)
        .round()
        .clamp(0.0, (rendered.pixmap.height() - 1) as f32) as u32;
    let hl_px = rendered.pixmap.pixel(hx, hy).unwrap();
    assert!(
        hl_px.alpha() >= 245,
        "highlighted capsule should stay solid (got alpha={})",
        hl_px.alpha()
    );
}
