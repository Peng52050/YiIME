//! 候选窗精密 HUD 装饰层（WW.1）：零布局影响，严守紧凑 `[1,1,1,1]` 与 `22.0 / 22.5pt` 度量。
//! - 顶部 `1px` 内镜面微光边（深色/玻璃圆角面板）
//! - 高亮候选左侧 `2px` 圆角能量导轨
//! - `#69` 展开态右侧 `2px` 悬浮滚动位置指示条

use bamboo_slip::taffy::{Dimension, LengthPercentageAuto, NodeId, Position, Rect, Size, Style};
use bamboo_slip::{BoxPaint, Color, Fill, RenderError, Scene, Visual};

use crate::Frame;
use crate::theme::Theme;
use crate::theme::file::ColorRef;

fn is_high_contrast(theme: &Theme) -> bool {
    matches!(theme.id(), "high-contrast-light" | "high-contrast-dark")
}

/// 在已完成一次 `scene.layout` 的候选窗根节点上追加零占位 HUD 修饰节点。
/// 返回 `true` 表示追加了节点，调用方需再做一次轻量布局刷新绝对坐标。
#[allow(clippy::too_many_arguments)]
pub(super) fn append_overlays(
    scene: &mut Scene,
    root: NodeId,
    content_width: f32,
    content_height: f32,
    frame: &Frame,
    theme: &Theme,
    highlighted_node: Option<NodeId>,
    scale: f32,
) -> Result<bool, RenderError> {
    if content_width < 24.0 || content_height < 16.0 {
        return Ok(false);
    }
    let mut added = false;
    let px = scale.max(1.0);

    // 1. 顶部 1px 内镜面微光边（仅深色圆角或玻璃材质面板，避免影响浅色/高对比主题）
    let radius = theme.window_radius();
    if radius > 0.5 && (theme.is_dark() || theme.has_material()) {
        let inset_x = (radius * scale * 0.85)
            .max(px * 4.0)
            .min(content_width * 0.25);
        let width = content_width - inset_x * 2.0;
        if width > 8.0 {
            let alpha = if theme.is_dark() { 30 } else { 96 };
            let specular = Color::rgba(255, 255, 255, alpha);
            let node = abs_box(scene, inset_x, px * 0.5, width, px, specular, 0.0)?;
            scene.append(root, node)?;
            added = true;
        }
    }

    // 2. 高亮候选光学内微光胶囊（跳过高对比无障碍主题）：
    //    - 左侧 2px 圆角能量导轨 + 12px 水平渐隐线性光带
    //    - 1px 顶部内镜面微光边
    //    - 1px 自适应同色系内描边（零外溢、零模糊算力）
    if !is_high_contrast(theme)
        && let Some(target) = highlighted_node
        && let Ok((hx, hy, hw, hh)) = scene.rect_in(target, root)
        && hw >= 12.0
        && hh >= 10.0
    {
        let dark = theme.is_dark();
        let accent = resolve_accent(theme);
        let win_radius = theme.window_radius();
        let inner_radius = if win_radius > 0.5 {
            (win_radius - 2.0).clamp(2.0, 5.0) * scale
        } else {
            0.0
        };

        // 2a. 导轨右侧 12px 水平渐隐线性光带（模拟柔和内辉光）
        let glow_w = (12.0 * scale).min(hw * 0.45);
        if glow_w > 3.0 {
            let glow_alpha = if dark { 56 } else { 36 };
            let glow_start = Color::rgba(accent.r, accent.g, accent.b, glow_alpha);
            let glow_end = Color::rgba(accent.r, accent.g, accent.b, 0);
            let glow = abs_visual(
                scene,
                hx,
                hy,
                glow_w,
                hh,
                Visual::Box(BoxPaint {
                    fill: Some(Fill::Linear {
                        angle: 90.0,
                        stops: vec![(glow_start, 0.0), (glow_end, 1.0)],
                    }),
                    border: None,
                    radius: inner_radius,
                }),
            )?;
            scene.append(root, glow)?;
        }

        // 2b. 1px 自适应同色系内描边（主题已自带高亮边框时跳过，避免双层重影）
        if !scene.has_border(target) {
            let rim_alpha = if dark { 97 } else { 71 };
            let rim_color = Color::rgba(accent.r, accent.g, accent.b, rim_alpha);
            let rim = abs_visual(
                scene,
                hx,
                hy,
                hw,
                hh,
                Visual::Box(BoxPaint {
                    fill: None,
                    border: Some((px, rim_color)),
                    radius: inner_radius,
                }),
            )?;
            scene.append(root, rim)?;
        }

        // 2c. 顶部 1px 内镜面折射微光边
        let cap_inset = inner_radius.max(px * 2.0).min(hw * 0.25);
        let spec_w = hw - cap_inset * 2.0;
        if spec_w > 6.0 {
            let spec_alpha = if dark { 36 } else { 90 };
            let spec = abs_box(
                scene,
                hx + cap_inset,
                hy + px * 0.5,
                spec_w,
                px,
                Color::rgba(255, 255, 255, spec_alpha),
                0.0,
            )?;
            scene.append(root, spec)?;
        }

        // 2d. 左侧 2px 圆角能量导轨
        let rail_w = (2.0 * scale).round().max(2.0);
        let v_pad = (hh * 0.22).max(px * 2.0).min(hh * 0.35);
        let rail_h = (hh - v_pad * 2.0).max(4.0);
        let node = abs_box(
            scene,
            hx + (px * 0.5),
            hy + v_pad,
            rail_w,
            rail_h,
            accent,
            rail_w * 0.5,
        )?;
        scene.append(root, node)?;
        added = true;
    }

    // 3. #69 展开态右侧 2px 悬浮滚动位置指示条
    if frame.columns > 0 && (frame.previous_page || frame.next_page) && content_height >= 36.0 {
        let track_w = (2.0 * scale).round().max(2.0);
        let pad_y = (8.0 * scale).min(content_height * 0.2);
        let track_h = (content_height - pad_y * 2.0).max(12.0);
        let thumb_h = (track_h * 0.36).max(8.0 * scale).min(track_h);
        let thumb_y = if !frame.previous_page {
            pad_y
        } else if !frame.next_page {
            pad_y + (track_h - thumb_h)
        } else {
            pad_y + (track_h - thumb_h) * 0.5
        };
        let thumb_x = (content_width - track_w - px * 1.5).max(0.0);
        let base = resolve_accent(theme);
        let thumb_color = Color::rgba(base.r, base.g, base.b, 145);
        let node = abs_box(
            scene,
            thumb_x,
            thumb_y,
            track_w,
            thumb_h,
            thumb_color,
            track_w * 0.5,
        )?;
        scene.append(root, node)?;
        added = true;
    }

    Ok(added)
}

fn resolve_accent(theme: &Theme) -> Color {
    let from_theme = theme.color(&ColorRef::Variable("accent".to_owned()));
    if from_theme.a > 0 {
        Color::rgba(from_theme.r, from_theme.g, from_theme.b, 210)
    } else if theme.is_dark() {
        Color::rgba(110, 193, 255, 195)
    } else {
        Color::rgba(37, 99, 235, 185)
    }
}

fn abs_box(
    scene: &mut Scene,
    left: f32,
    top: f32,
    width: f32,
    height: f32,
    color: Color,
    radius: f32,
) -> Result<NodeId, RenderError> {
    abs_visual(
        scene,
        left,
        top,
        width,
        height,
        Visual::solid(color, radius),
    )
}

fn abs_visual(
    scene: &mut Scene,
    left: f32,
    top: f32,
    width: f32,
    height: f32,
    visual: Visual,
) -> Result<NodeId, RenderError> {
    scene.node(
        Style {
            position: Position::Absolute,
            inset: Rect {
                left: LengthPercentageAuto::length(left),
                top: LengthPercentageAuto::length(top),
                right: LengthPercentageAuto::auto(),
                bottom: LengthPercentageAuto::auto(),
            },
            size: Size {
                width: Dimension::length(width),
                height: Dimension::length(height),
            },
            ..Style::default()
        },
        visual,
        &[],
    )
}

#[cfg(test)]
mod tests {
    use crate::{FontLibrary, Layout, Renderer, ThemeLibrary, sample};

    #[test]
    fn optical_inner_rim_renders_cleanly_across_dark_light_and_high_contrast_themes() {
        let library = FontLibrary::system("zh-CN").unwrap();
        let mut renderer = Renderer::new(library);
        let frame = sample::nihao();
        for id in ["yima", "zhiyi", "high-contrast-light"] {
            let base = ThemeLibrary::resolve_one(None, id, false);
            for dark in [false, true] {
                let rendered = renderer
                    .render(&frame, Layout::Vertical, &base.with_dark(dark), 1.0)
                    .unwrap();
                assert!(rendered.content_width > 0 && rendered.content_height > 0);
            }
        }
    }

    #[test]
    fn glass_themes_preserve_readable_surface_tint_for_unhighlighted_candidates() {
        let library = FontLibrary::system("zh-CN").unwrap();
        let mut renderer = Renderer::new(library);
        renderer.set_material_support(true);
        let frame = sample::nihao();

        for opacity in [20_u8, 82_u8, 95_u8] {
            renderer.set_material_tint_opacity(Some(opacity));
            let expected_min_alpha = match opacity {
                0..=35 => 89,
                _ => 188,
            };
            for id in ["yiime-jade", "porcelain", "lotus-jiangnan"] {
                let raw = format!(
                    r#"{{ "extends": "{id}", "schema": 1, "meta": {{ "id": "{id}-glass", "name": "{id}" }}, "material": {{ "kind": "glass" }} }}"#
                );
                let base = crate::Theme::from_json(&raw, false)
                    .unwrap()
                    .with_animations(false);
                for dark in [false, true] {
                    let rendered = renderer
                        .render(&frame, Layout::Vertical, &base.with_dark(dark), 1.0)
                        .unwrap();
                    assert!(
                        rendered.material.is_some(),
                        "{id} dark={dark} should activate glass material"
                    );
                    let unhighlighted_hit = rendered
                        .hits
                        .iter()
                        .find(|h| matches!(h.target, crate::HitTarget::Candidate(1)))
                        .expect("second candidate hit region");
                    let sx =
                        (rendered.content_x as f32 + unhighlighted_hit.x + unhighlighted_hit.width
                            - 4.0)
                            .round()
                            .clamp(0.0, (rendered.pixmap.width() - 1) as f32)
                            as u32;
                    let sy = (rendered.content_y as f32 + unhighlighted_hit.y + 2.0)
                        .round()
                        .clamp(0.0, (rendered.pixmap.height() - 1) as f32)
                        as u32;
                    let px = rendered.pixmap.pixel(sx, sy).expect("valid sample pixel");
                    assert!(
                        px.alpha() >= expected_min_alpha,
                        "{id} dark={dark} opacity={opacity} unhighlighted bg alpha={} must be >= {expected_min_alpha}",
                        px.alpha()
                    );
                }
            }
        }
    }
}
