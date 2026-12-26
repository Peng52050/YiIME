//! 竖排首选左对齐与 `hl_indicator` 嵌套回归测试：
//! 确保 `hl_indicator` 嵌套于 `highlight` 胶囊内，不挤占竖排表格第 1 列，也不会跨全表纵向拉伸；
//! 同时验证 `material: { kind: "glass", tint: "@surface" }` 在磨砂安全透光（`0xD8` / `0xDC`）下通过智能材质门禁。

use bamboo_slip::FontLibrary;
use yiime_render::{Frame, HitTarget, Layout, Renderer, Row, Theme, Tone};

fn sample_vertical_frame() -> Frame {
    let mut r0 = Row::plain(0, "你好");
    r0.annotation = vec![("int. hello · int. hi".into(), Tone::Gloss)];
    let r1 = Row::plain(1, "你好好");
    let mut r2 = Row::plain(2, "你好像");
    r2.annotation = vec![("phr. you seem".into(), Tone::Gloss)];
    Frame {
        rows: vec![r0, r1, r2],
        highlighted: Some(0),
        ..Frame::default()
    }
}

#[test]
fn builtin_indicator_themes_keep_vertical_first_candidate_left_aligned() {
    let frame = sample_vertical_frame();
    let mut renderer = Renderer::new(FontLibrary::system("zh-CN").unwrap());
    renderer.set_material_support(true);

    for id in ["yima", "glass", "shuishan-glass", "slate", "zhiyi"] {
        for dark in [false, true] {
            let theme = Theme::builtin(id, dark).unwrap().with_animations(false);
            let rendered = renderer
                .render(&frame, Layout::Vertical, &theme, 2.0)
                .unwrap();
            let hit0 = rendered
                .hits
                .iter()
                .find(|h| h.target == HitTarget::Candidate(0))
                .expect("candidate 0 hit");
            let hit1 = rendered
                .hits
                .iter()
                .find(|h| h.target == HitTarget::Candidate(1))
                .expect("candidate 1 hit");
            assert!(
                (hit1.x - hit0.x).abs() <= 16.0,
                "{id} (dark={dark}): row0.x={} vs row1.x={} indicates column shift",
                hit0.x,
                hit1.x
            );
        }
    }
}

#[test]
fn tinted_frosted_glass_theme_passes_smart_glass_gate_and_renders_cleanly() {
    let json = r##"{
      "extends": "yiime",
      "schema": 1,
      "meta": { "id": "ext-frosted-sample", "name": "磨砂样例", "appearance": "dark" },
      "variables": {
        "surface": "#191511d8",
        "hl_indicator": "#ffd166"
      },
      "material": { "kind": "glass", "tint": "@surface" }
    }"##;
    let theme = Theme::from_json(json, true).unwrap().with_animations(false);
    assert!(
        theme.has_material(),
        "0xD8 surface alpha must pass <= 236 Smart Glass Gate"
    );

    let mut renderer = Renderer::new(FontLibrary::system("zh-CN").unwrap());
    renderer.set_material_support(true);
    renderer.set_material_tint_opacity(Some(82));
    let rendered = renderer
        .render(&sample_vertical_frame(), Layout::Vertical, &theme, 2.0)
        .unwrap();
    assert!(rendered.material.is_some());
}
