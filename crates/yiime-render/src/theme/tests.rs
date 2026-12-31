use super::*;

#[test]
fn builtin_themes_parse_without_problems() {
    for theme in Theme::builtins() {
        assert!(
            validate::problems(theme.file()).is_empty(),
            "{}: {:?}",
            theme.id(),
            validate::problems(theme.file())
        );
    }
    assert_eq!(Theme::builtins().len(), BUILTINS.len());
    let theme = Theme::light();
    assert_eq!(theme.id(), "yiime-jade");
    assert!(Theme::builtin("porcelain", true).is_some());
    assert!(Theme::builtin("nope", false).is_none());
    assert_eq!(
        theme.color(&ColorRef::Variable("accent".to_owned())),
        Color::rgb(0x12, 0x67, 0x5f)
    );
    assert_eq!(
        Theme::dark().color(&ColorRef::Variable("accent".to_owned())),
        Color::rgb(0x7c, 0xe4, 0xd1)
    );
}

#[test]
fn wbd15_inline_bottom_pager_keeps_first_candidate_at_top() {
    use crate::frame::{Frame, Row};
    use crate::layout::Layout;
    use crate::renderer::HitTarget;

    let mut r = crate::Renderer::new(bamboo_slip::FontLibrary::system("zh-CN").unwrap());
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
    for id in [
        "yiime-jade",
        "zhiyi",
        "yima",
        "porcelain",
        "bamboo",
        "lotus-rhyme",
        "lotus-jiangnan",
        "high-contrast-light",
        "high-contrast-dark",
    ] {
        for dark in [false, true] {
            let theme = Theme::builtin(id, dark).unwrap();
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
                    let cand_y_multi = m_ren
                        .hits
                        .iter()
                        .find(|h| h.target == HitTarget::Candidate(0))
                        .unwrap()
                        .y;
                    let next_page_y = m_ren
                        .hits
                        .iter()
                        .find(|h| h.target == HitTarget::Page(1))
                        .expect("multi-page inline frame must expose next_page hit target")
                        .y;
                    assert!(
                        (cand_y_single - cand_y_multi).abs() <= 1.0,
                        "{id} dark={dark} {layout:?} scale={scale}: cand Y shifted {cand_y_single} -> {cand_y_multi}"
                    );
                    assert!(
                        next_page_y > cand_y_multi,
                        "{id} dark={dark} {layout:?} scale={scale}: next_page Y {next_page_y} must be below candidate 0 Y {cand_y_multi}"
                    );
                }
            }
        }
    }
}

#[test]
fn theme_file_accepts_comments_trailing_commas_and_schema_key() {
    let theme = Theme::from_json(
        r##"{
            "$schema": "https://github.com/Peng52050/YiIME/schema/theme-1.json",
            "extends": "yima", // 以逸码青为底
            "schema": 1,
            "meta": { "id": "jsonc", "name": "注释", },
            /* 只改高亮色 */
            "variables": { "accent": "#ffb7d5", },
        }"##,
        false,
    )
    .unwrap();
    assert_eq!(theme.id(), "jsonc");
    assert_eq!(
        theme.color(&ColorRef::Variable("accent".to_owned())),
        Color::rgb(0xff, 0xb7, 0xd5)
    );
}

#[test]
fn builtin_images_are_all_embedded() {
    for theme in Theme::builtins() {
        for path in assets::image_paths(theme.file()) {
            assert!(
                theme.image(&path).is_some() || theme.svg(&path).is_some(),
                "内置主题 {} 用到的 {path} 没有编进程序",
                theme.id()
            );
        }
    }
}

#[test]
fn user_theme_inherits_builtin_theme() {
    let dir = std::env::temp_dir().join("yima-theme-inherits-zhiyi");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("theme.json"),
        r##"{ "extends": "zhiyi", "schema": 1, "meta": { "id": "my-zhiyi", "name": "我的知意" },
             "variables": { "text": "#000000" } }"##,
    )
    .unwrap();
    let theme = Theme::from_dir(&dir, false).unwrap();
    assert!(theme.svg("images/highlight.svg").is_some());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn user_theme_without_extends_builds_on_yima() {
    let theme = Theme::from_json(
        r##"{ "schema": 1, "meta": { "id": "red", "name": "红" }, "variables": { "accent": "#ff0000" } }"##,
        false,
    )
    .unwrap();
    assert_eq!(
        theme.color(&ColorRef::Variable("accent".to_owned())),
        Color::rgb(255, 0, 0)
    );
    assert_eq!(
        theme.font("candidate"),
        Theme::builtin("yima", false).unwrap().font("candidate")
    );
}

#[test]
fn text_sizes_scale_styles_and_rows() {
    let theme = Theme::light();
    let (candidate, index, annotation) = (
        theme.font("candidate"),
        theme.font("index"),
        theme.font("annotation"),
    );
    let ratio = 26.0 / candidate.size;
    let sized = theme.with_text_sizes(TextSizes::new(26.0, 0.0));
    assert!((sized.font("candidate").size - 26.0).abs() < 1e-4);
    assert_eq!(
        sized.font("candidate").line_height,
        candidate.line_height * ratio
    );
    assert_eq!(sized.font("index").size, index.size * ratio);
    assert_eq!(sized.font("annotation"), annotation);
    assert_eq!(sized.candidate_scale(), ratio);
    // 换外观不丢设置里的字号
    assert!((sized.with_dark(true).font("candidate").size - 26.0).abs() < 1e-4);
    // 在样式上写死的字号（手机候选条）按同一比例缩放
    let inline: FontRef =
        serde_json::from_str(r#"{ "base": "candidate", "size": 19, "line_height": 23 }"#).unwrap();
    assert_eq!(theme.font_ref(&inline).size, 19.0);
    assert_eq!(sized.font_ref(&inline).size, 19.0 * ratio);
    assert_eq!(sized.font_ref(&inline).line_height, 23.0 * ratio);
    // 不是正数当没填
    assert_eq!(TextSizes::new(-1.0, f32::NAN), TextSizes::default());
}

#[test]
fn candidate_weight_overrides_the_candidate_style_only() {
    let theme = Theme::light();
    let bold = theme.with_candidate_weight(Some(700));
    assert_eq!(bold.font("candidate").weight, FontWeight(700));
    assert_eq!(bold.font("annotation"), theme.font("annotation"));
    assert_eq!(
        bold.with_dark(true).font("candidate").weight,
        FontWeight(700)
    );
    assert_eq!(
        bold.theme_weight("candidate"),
        theme.theme_weight("candidate")
    );
    // 节点上自己写了字重的不动，只写字号的跟着设置
    let semibold: FontRef =
        serde_json::from_str(r#"{ "base": "candidate", "weight": "semibold" }"#).unwrap();
    assert_eq!(bold.font_ref(&semibold).weight, FontWeight(600));
    let sized: FontRef = serde_json::from_str(r#"{ "base": "candidate", "size": 19 }"#).unwrap();
    assert_eq!(bold.font_ref(&sized).weight, FontWeight(700));
    assert_eq!(
        theme.with_candidate_weight(None).font("candidate"),
        theme.font("candidate")
    );
}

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
fn builtin_glass_and_contrast_themes_meet_wcag_aa() {
    let lib = ThemeLibrary::load(None);
    for (id, dark_modes) in [
        ("yima", &[false, true][..]),
        ("yiime-jade", &[false, true][..]),
        ("zhiyi", &[false, true][..]),
        ("porcelain", &[false, true][..]),
        ("bamboo", &[false, true][..]),
        ("lotus-rhyme", &[false, true][..]),
        ("lotus-jiangnan", &[false, true][..]),
        ("high-contrast-light", &[false][..]),
        ("high-contrast-dark", &[true][..]),
    ] {
        for &dark in dark_modes {
            let theme = lib.resolve(id, dark);
            let backdrop = if dark {
                (0.12, 0.13, 0.16)
            } else {
                (0.95, 0.96, 0.98)
            };
            let surface =
                composite_over(theme.color(&ColorRef::Variable("surface".into())), backdrop);
            for var in ["text", "gloss", "faint"] {
                let fg = composite_over(theme.color(&ColorRef::Variable(var.into())), surface);
                let ratio = contrast_ratio(fg, surface);
                assert!(
                    ratio >= 4.5,
                    "theme {id} (dark={dark}) `{var}` contrast {ratio:.2} < 4.5"
                );
            }
            let accent = composite_over(theme.color(&ColorRef::Variable("accent".into())), surface);
            let hl_text =
                composite_over(theme.color(&ColorRef::Variable("hl_text".into())), accent);
            let hl_ratio = contrast_ratio(hl_text, accent);
            assert!(
                hl_ratio >= 4.5,
                "theme {id} (dark={dark}) `hl_text` on `accent` contrast {hl_ratio:.2} < 4.5"
            );
            let mut hl_bgs: Vec<(&str, (f32, f32, f32))> = Vec::new();
            if id.starts_with("high-contrast") {
                hl_bgs.push(("accent", accent));
            } else {
                let top = composite_over(
                    theme.color(&ColorRef::Variable("hl_bg_top".into())),
                    surface,
                );
                let bottom = composite_over(
                    theme.color(&ColorRef::Variable("hl_bg_bottom".into())),
                    surface,
                );
                hl_bgs.push(("hl_bg_top", top));
                hl_bgs.push(("hl_bg_bottom", bottom));
            }
            if id == "zhiyi" && !dark {
                hl_bgs.push((
                    "svg:#1d5bd6",
                    (
                        0x1d as f32 / 255.0,
                        0x5b as f32 / 255.0,
                        0xd6 as f32 / 255.0,
                    ),
                ));
                hl_bgs.push((
                    "svg:#2d55d6",
                    (
                        0x2d as f32 / 255.0,
                        0x55 as f32 / 255.0,
                        0xd6 as f32 / 255.0,
                    ),
                ));
                hl_bgs.push((
                    "svg:#693de0",
                    (
                        0x69 as f32 / 255.0,
                        0x3d as f32 / 255.0,
                        0xe0 as f32 / 255.0,
                    ),
                ));
            }
            for (bg_name, bg) in hl_bgs {
                for var in ["hl_text", "hl_gloss", "hl_faint", "hl_fresh", "hl_diff"] {
                    let fg = composite_over(theme.color(&ColorRef::Variable(var.into())), bg);
                    let ratio = contrast_ratio(fg, bg);
                    assert!(
                        ratio >= 4.5,
                        "theme {id} (dark={dark}) `{var}` on `{bg_name}` contrast {ratio:.2} < 4.5"
                    );
                }
            }
        }
    }
}

#[test]
fn wbe3_inline_mode_with_trailing_renders_single_bottom_pager_below_first_candidate() {
    use crate::frame::{Frame, Row};
    use crate::layout::Layout;
    use crate::renderer::HitTarget;

    let mut r = crate::Renderer::new(bamboo_slip::FontLibrary::system("zh-CN").unwrap());
    let plain = Frame {
        rows: vec![Row::plain(1, "键入"), Row::plain(2, "渐入")],
        highlighted: Some(0),
        ..Frame::default()
    };
    let with_trailing = Frame {
        sentence: Some("很高兴认识你".into()),
        footer: Some("1/3".into()),
        next_page: true,
        ..plain.clone()
    };
    for id in [
        "yiime-jade",
        "yima",
        "zhiyi",
        "porcelain",
        "bamboo",
        "lotus-rhyme",
        "lotus-jiangnan",
    ] {
        for dark in [false, true] {
            let theme = Theme::builtin(id, dark).unwrap();
            for layout in [Layout::Vertical, Layout::Horizontal] {
                let p_ren = r.render(&plain, layout, &theme, 1.0).unwrap();
                let t_ren = r.render(&with_trailing, layout, &theme, 1.0).unwrap();
                let cand_y_plain = p_ren
                    .hits
                    .iter()
                    .find(|h| h.target == HitTarget::Candidate(0))
                    .unwrap()
                    .y;
                let cand0 = t_ren
                    .hits
                    .iter()
                    .find(|h| h.target == HitTarget::Candidate(0))
                    .unwrap();
                let next_hits: Vec<_> = t_ren
                    .hits
                    .iter()
                    .filter(|h| h.target == HitTarget::Page(1))
                    .collect();
                assert_eq!(
                    next_hits.len(),
                    1,
                    "{id} dark={dark} {layout:?}: expected single next_page hit, got {}",
                    next_hits.len()
                );
                assert!(
                    (cand_y_plain - cand0.y).abs() <= 1.0,
                    "{id} dark={dark} {layout:?}: cand Y shifted {} -> {}",
                    cand_y_plain,
                    cand0.y
                );
                assert!(
                    next_hits[0].y >= cand0.y + cand0.height - 0.5,
                    "{id} dark={dark} {layout:?}: next_page Y {} must be below cand0 bottom {}",
                    next_hits[0].y,
                    cand0.y + cand0.height
                );
            }
        }
    }
}

#[test]
fn builtin_themes_match_zhiyi_baseline_and_compact_mode_shrinks_cleanly() {
    let lib = ThemeLibrary::load(None);
    for id in ["yima", "zhiyi", "high-contrast-light", "high-contrast-dark"] {
        let normal = lib.resolve(id, false).with_compact(false);
        let cand = normal.font("candidate");
        let idx = normal.font("index");
        let ann = normal.font("annotation");
        assert!(
            (cand.size - 18.7).abs() < 0.01,
            "{id} candidate size={}",
            cand.size
        );
        assert!(
            (cand.line_height - 24.0).abs() < 0.01,
            "{id} candidate lh={}",
            cand.line_height
        );
        assert!(
            (idx.size - 15.0).abs() < 0.01,
            "{id} index size={}",
            idx.size
        );
        assert!(
            (ann.size - 14.0).abs() < 0.01,
            "{id} annotation size={}",
            ann.size
        );

        let frame = crate::Frame {
            preedit: Some(crate::Preedit {
                segments: vec![crate::PreeditSegment {
                    text: "zhiyi".into(),
                    style: crate::PreeditStyle::Typed,
                }],
                cursor: 5,
            }),
            rows: vec![crate::Row::plain(1, "知意"), crate::Row::plain(2, "逸码")],
            highlighted: Some(0),
            footer: Some("1/2".into()),
            previous_page: false,
            next_page: true,
            ..crate::Frame::default()
        };
        let mut renderer = crate::Renderer::new(bamboo_slip::FontLibrary::system("zh-CN").unwrap());
        let vn = renderer
            .render(&frame, crate::Layout::Vertical, &normal, 1.0)
            .unwrap();
        let compact = normal.with_compact(true);
        let vc = renderer
            .render(&frame, crate::Layout::Vertical, &compact, 1.0)
            .unwrap();
        assert!(
            vc.content_height < vn.content_height,
            "{id} vertical compact height {} should be < normal {}",
            vc.content_height,
            vn.content_height
        );
        assert!(
            vc.content_width <= vn.content_width,
            "{id} vertical compact width {} should be <= normal {}",
            vc.content_width,
            vn.content_width
        );
        let hn = renderer
            .render(&frame, crate::Layout::Horizontal, &normal, 1.0)
            .unwrap();
        let hc = renderer
            .render(&frame, crate::Layout::Horizontal, &compact, 1.0)
            .unwrap();
        assert!(
            hc.content_height < hn.content_height,
            "{id} horizontal compact height {} should be < normal {}",
            hc.content_height,
            hn.content_height
        );
        println!(
            "{id:20} V: {}x{} -> {}x{} | H: {}x{} -> {}x{}",
            vn.content_width,
            vn.content_height,
            vc.content_width,
            vc.content_height,
            hn.content_width,
            hn.content_height,
            hc.content_width,
            hc.content_height
        );
    }
}

#[test]
fn wan4_squeeze_highlight_and_cells_vertical_default_false_and_parse_true() {
    let base = Theme::light();
    assert!(!base.squeeze_highlight());
    assert!(!base.cells_vertical());

    let raw = include_str!("../../themes/zhiyi/theme.json");
    let patched = raw.replace(
        "\"schema\": 1,",
        "\"schema\": 1,\n  \"squeeze_highlight\": true,\n  \"cells_vertical\": true,",
    );
    let custom = Theme::from_json(&patched, false).expect("parse theme with wan4 presets");
    assert!(custom.squeeze_highlight());
    assert!(custom.cells_vertical());
    assert!(!custom.with_animations(false).squeeze_highlight());
}
