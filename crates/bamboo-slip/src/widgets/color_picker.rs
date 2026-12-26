//! 原生 2D HSV 拾色器与棋盘格 Alpha 滑块控件（`WBJ.2`，纯 CPU tiny-skia 光栅化，零 WebView）。
//!
//! 行内态显示棋盘格底半透明色块、修改圆点与 Alpha 百分比；展开态渲染 2D 饱和度-明度画布、
//! 色相彩虹条与棋盘格 Alpha 条，均通过 `on_drag_2d` 发出 `DragPhase::{Start, Move, End}` 以支持拖拽合批 Undo。

use std::hash::Hash;
use std::sync::Arc;

use taffy::{AlignItems, Dimension, FlexDirection, NodeId, Size, Style};
use tiny_skia::{Pixmap, PixmapPaint, Transform};

use super::WidgetTheme;
use super::parts::{label, row, size};
use crate::color::Color;
use crate::error::RenderError;
use crate::scene::{BoxPaint, Fill, Visual};
use crate::ui::{Cursor, DragPhase, Interact, Ui};

/// 展开面板 2D 饱和度-明度画布像素尺寸。
const SV_SIZE: (u32, u32) = (180, 128);
const BAR_HEIGHT: u32 = 16;

/// HSV + Alpha 颜色表示（`h: 0.0..360.0`，`s: 0.0..=1.0`，`v: 0.0..=1.0`，`a: 0..=255`）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HsvColor {
    pub h: f32,
    pub s: f32,
    pub v: f32,
    pub a: u8,
}

impl HsvColor {
    pub fn to_color(self) -> Color {
        hsv_to_rgb(self.h, self.s, self.v, self.a)
    }
}

/// RGB(A) 转 HSV(A)。
pub fn rgb_to_hsv(c: Color) -> HsvColor {
    let r = f32::from(c.r) / 255.0;
    let g = f32::from(c.g) / 255.0;
    let b = f32::from(c.b) / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;

    let h = if delta <= 1e-6 {
        0.0
    } else if (max - r).abs() <= 1e-6 {
        60.0 * (((g - b) / delta).rem_euclid(6.0))
    } else if (max - g).abs() <= 1e-6 {
        60.0 * ((b - r) / delta + 2.0)
    } else {
        60.0 * ((r - g) / delta + 4.0)
    };
    let s = if max <= 1e-6 { 0.0 } else { delta / max };
    HsvColor {
        h,
        s,
        v: max,
        a: c.a,
    }
}

/// HSV(A) 转 RGB(A)。
pub fn hsv_to_rgb(h: f32, s: f32, v: f32, a: u8) -> Color {
    let h = h.rem_euclid(360.0);
    let s = s.clamp(0.0, 1.0);
    let v = v.clamp(0.0, 1.0);
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0).rem_euclid(2.0) - 1.0).abs());
    let m = v - c;
    let (r1, g1, b1) = if h < 60.0 {
        (c, x, 0.0)
    } else if h < 120.0 {
        (x, c, 0.0)
    } else if h < 180.0 {
        (0.0, c, x)
    } else if h < 240.0 {
        (0.0, x, c)
    } else if h < 300.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    let to_u8 = |ch: f32| ((ch + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    Color::rgba(to_u8(r1), to_u8(g1), to_u8(b1), a)
}

/// 行内棋盘格色块 + 可展开 2D HSV 拾色面板组件。
#[derive(Debug, Clone, Copy)]
pub struct ColorSwatchPicker<'a> {
    color: Color,
    expanded: bool,
    modified: bool,
    label_text: &'a str,
}

impl<'a> ColorSwatchPicker<'a> {
    pub fn new(color: Color) -> Self {
        Self {
            color,
            expanded: false,
            modified: false,
            label_text: "",
        }
    }

    pub fn expanded(self, expanded: bool) -> Self {
        Self { expanded, ..self }
    }

    pub fn modified(self, modified: bool) -> Self {
        Self { modified, ..self }
    }

    pub fn label(self, label_text: &'a str) -> Self {
        Self { label_text, ..self }
    }

    /// 构建拾色器节点；`on_toggle` 切换展开态，`on_drag` 接收拖拽合批的颜色变更（`Start/Move/End`）。
    pub fn build<M: Clone + 'static>(
        self,
        ui: &mut Ui<M>,
        theme: &WidgetTheme,
        local: impl Hash,
        on_toggle: M,
        on_drag: impl Fn(Color, DragPhase) -> M + 'static,
    ) -> Result<NodeId, RenderError> {
        let key = ui.key(local);
        let swatch_w = theme.px(28.0);
        let swatch_h = theme.px(18.0);
        let radius = theme.px(4.0);

        let swatch_pm = render_checker_swatch(
            swatch_w.round().max(8.0) as u32,
            swatch_h.round().max(8.0) as u32,
            self.color,
        );
        let swatch_node = ui.scene().node(
            Style {
                size: size(Some(swatch_w), Some(swatch_h)),
                flex_shrink: 0.0,
                ..Style::default()
            },
            if let Some(pm) = swatch_pm {
                Visual::Box(BoxPaint {
                    fill: Some(Fill::Image {
                        pixmap: Arc::new(pm),
                        slice: None,
                        pixels_per_px: 1.0,
                    }),
                    border: Some((1.0, theme.colors.line)),
                    radius,
                })
            } else {
                Visual::solid(self.color, radius)
            },
            &[],
        )?;
        ui.interact(
            swatch_node,
            key.child("swatch"),
            Interact::new().cursor(Cursor::Pointer).on_click(on_toggle),
        );

        let mut head_children = vec![swatch_node];
        if self.modified {
            let dot = theme.px(6.0);
            let dot_node = ui.scene().node(
                Style {
                    size: size(Some(dot), Some(dot)),
                    flex_shrink: 0.0,
                    ..Style::default()
                },
                Visual::solid(Color::rgb(0xF5, 0x82, 0x20), dot / 2.0),
                &[],
            )?;
            head_children.push(dot_node);
        }
        if !self.label_text.is_empty() {
            head_children.push(label(
                ui,
                theme,
                self.label_text,
                theme.small,
                400,
                theme.colors.secondary,
            )?);
        }
        let header = ui
            .scene()
            .node(row(theme, 6.0), Visual::Group, &head_children)?;
        if !self.expanded {
            return Ok(header);
        }

        let hsv = rgb_to_hsv(self.color);
        let panel_w = theme.px(SV_SIZE.0 as f32);
        let sv_h = theme.px(SV_SIZE.1 as f32);
        let bar_h = theme.px(BAR_HEIGHT as f32);

        let on_drag_sv = std::rc::Rc::new(on_drag);
        let on_drag_hue = std::rc::Rc::clone(&on_drag_sv);
        let on_drag_alpha = std::rc::Rc::clone(&on_drag_sv);

        let sv_node = ui.scene().node(
            Style {
                size: size(Some(panel_w), Some(sv_h)),
                flex_shrink: 0.0,
                ..Style::default()
            },
            if let Some(pm) = render_sv_plane(SV_SIZE.0, SV_SIZE.1, hsv.h) {
                Visual::Box(BoxPaint {
                    fill: Some(Fill::Image {
                        pixmap: Arc::new(pm),
                        slice: None,
                        pixels_per_px: 1.0,
                    }),
                    border: None,
                    radius,
                })
            } else {
                Visual::solid(self.color, radius)
            },
            &[],
        )?;
        let (h_cur, a_cur) = (hsv.h, hsv.a);
        ui.interact(
            sv_node,
            key.child("sv"),
            Interact::new()
                .cursor(Cursor::Pointer)
                .on_drag_2d(move |fx, fy, phase| {
                    let next = hsv_to_rgb(h_cur, fx, 1.0 - fy, a_cur);
                    Some(on_drag_sv(next, phase))
                }),
        );

        let hue_node = ui.scene().node(
            Style {
                size: size(Some(panel_w), Some(bar_h)),
                flex_shrink: 0.0,
                ..Style::default()
            },
            if let Some(pm) = render_hue_bar(SV_SIZE.0, BAR_HEIGHT) {
                Visual::Box(BoxPaint {
                    fill: Some(Fill::Image {
                        pixmap: Arc::new(pm),
                        slice: None,
                        pixels_per_px: 1.0,
                    }),
                    border: None,
                    radius,
                })
            } else {
                Visual::solid(Color::rgb(255, 0, 0), radius)
            },
            &[],
        )?;
        let (s_cur, v_cur) = (hsv.s, hsv.v);
        ui.interact(
            hue_node,
            key.child("hue"),
            Interact::new()
                .cursor(Cursor::Pointer)
                .on_drag_2d(move |fx, _fy, phase| {
                    let next = hsv_to_rgb(fx * 359.9, s_cur, v_cur, a_cur);
                    Some(on_drag_hue(next, phase))
                }),
        );

        let alpha_node = ui.scene().node(
            Style {
                size: size(Some(panel_w), Some(bar_h)),
                flex_shrink: 0.0,
                ..Style::default()
            },
            if let Some(pm) = render_alpha_bar(SV_SIZE.0, BAR_HEIGHT, self.color) {
                Visual::Box(BoxPaint {
                    fill: Some(Fill::Image {
                        pixmap: Arc::new(pm),
                        slice: None,
                        pixels_per_px: 1.0,
                    }),
                    border: None,
                    radius,
                })
            } else {
                Visual::solid(self.color, radius)
            },
            &[],
        )?;
        let base_rgb = self.color;
        ui.interact(
            alpha_node,
            key.child("alpha"),
            Interact::new()
                .cursor(Cursor::Pointer)
                .on_drag_2d(move |fx, _fy, phase| {
                    let a = (fx.clamp(0.0, 1.0) * 255.0).round() as u8;
                    Some(on_drag_alpha(
                        Color::rgba(base_rgb.r, base_rgb.g, base_rgb.b, a),
                        phase,
                    ))
                }),
        );

        let panel = ui.scene().node(
            Style {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FLEX_START,
                gap: Size {
                    width: taffy::LengthPercentage::length(theme.px(6.0)),
                    height: taffy::LengthPercentage::length(theme.px(6.0)),
                },
                padding: taffy::Rect::length(theme.px(8.0)),
                size: Size {
                    width: Dimension::length(panel_w + theme.px(16.0)),
                    height: Dimension::auto(),
                },
                ..Style::default()
            },
            Visual::Box(BoxPaint {
                fill: Some(Fill::Solid(theme.colors.surface)),
                border: Some((1.0, theme.colors.line)),
                radius: theme.px(8.0),
            }),
            &[sv_node, hue_node, alpha_node],
        )?;

        ui.scene().node(
            Style {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FLEX_START,
                gap: Size {
                    width: taffy::LengthPercentage::length(theme.px(6.0)),
                    height: taffy::LengthPercentage::length(theme.px(6.0)),
                },
                ..Style::default()
            },
            Visual::Group,
            &[header, panel],
        )
    }
}

fn premul_pixel(c: Color) -> [u8; 4] {
    let a = f32::from(c.a) / 255.0;
    let pm = |v: u8| (f32::from(v) * a).round().clamp(0.0, 255.0) as u8;
    [pm(c.r), pm(c.g), pm(c.b), c.a]
}

fn blend_over_checker(x: u32, y: u32, fg: Color) -> [u8; 4] {
    let cell = ((x / 5) + (y / 5)).is_multiple_of(2);
    let bg = if cell { 232u8 } else { 196u8 };
    let a = f32::from(fg.a) / 255.0;
    let mix = |f: u8| (f32::from(f) * a + f32::from(bg) * (1.0 - a)).round() as u8;
    [mix(fg.r), mix(fg.g), mix(fg.b), 255]
}

fn render_checker_swatch(w: u32, h: u32, color: Color) -> Option<Pixmap> {
    let mut pm = Pixmap::new(w, h)?;
    let data = pm.data_mut();
    for y in 0..h {
        for x in 0..w {
            let idx = ((y * w + x) * 4) as usize;
            let px = blend_over_checker(x, y, color);
            data[idx..idx + 4].copy_from_slice(&px);
        }
    }
    let _ = (PixmapPaint::default(), Transform::identity());
    Some(pm)
}

fn render_sv_plane(w: u32, h: u32, hue: f32) -> Option<Pixmap> {
    let mut pm = Pixmap::new(w, h)?;
    let data = pm.data_mut();
    let wf = (w.saturating_sub(1)).max(1) as f32;
    let hf = (h.saturating_sub(1)).max(1) as f32;
    for y in 0..h {
        let v = 1.0 - y as f32 / hf;
        for x in 0..w {
            let s = x as f32 / wf;
            let c = hsv_to_rgb(hue, s, v, 255);
            let idx = ((y * w + x) * 4) as usize;
            data[idx..idx + 4].copy_from_slice(&premul_pixel(c));
        }
    }
    Some(pm)
}

fn render_hue_bar(w: u32, h: u32) -> Option<Pixmap> {
    let mut pm = Pixmap::new(w, h)?;
    let data = pm.data_mut();
    let wf = (w.saturating_sub(1)).max(1) as f32;
    for x in 0..w {
        let hue = (x as f32 / wf) * 359.9;
        let px = premul_pixel(hsv_to_rgb(hue, 1.0, 1.0, 255));
        for y in 0..h {
            let idx = ((y * w + x) * 4) as usize;
            data[idx..idx + 4].copy_from_slice(&px);
        }
    }
    Some(pm)
}

fn render_alpha_bar(w: u32, h: u32, color: Color) -> Option<Pixmap> {
    let mut pm = Pixmap::new(w, h)?;
    let data = pm.data_mut();
    let wf = (w.saturating_sub(1)).max(1) as f32;
    for y in 0..h {
        for x in 0..w {
            let a = ((x as f32 / wf) * 255.0).round() as u8;
            let px = blend_over_checker(x, y, Color::rgba(color.r, color.g, color.b, a));
            let idx = ((y * w + x) * 4) as usize;
            data[idx..idx + 4].copy_from_slice(&px);
        }
    }
    Some(pm)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgb_hsv_roundtrip_preserves_color() {
        for sample in [
            Color::rgba(255, 0, 0, 255),
            Color::rgba(32, 180, 96, 200),
            Color::rgba(12, 48, 220, 128),
            Color::rgba(240, 240, 240, 255),
            Color::rgba(0, 0, 0, 0),
        ] {
            let hsv = rgb_to_hsv(sample);
            let back = hsv.to_color();
            assert!((i16::from(back.r) - i16::from(sample.r)).abs() <= 1);
            assert!((i16::from(back.g) - i16::from(sample.g)).abs() <= 1);
            assert!((i16::from(back.b) - i16::from(sample.b)).abs() <= 1);
            assert_eq!(back.a, sample.a);
        }
    }

    #[test]
    fn color_swatch_picker_builds_collapsed_and_expanded() {
        let theme = WidgetTheme::new(crate::WidgetColors::LIGHT, 1.0);
        let interaction = crate::Interaction::new();
        let mut ui = Ui::<()>::new(&interaction);
        let collapsed = ColorSwatchPicker::new(Color::rgba(40, 120, 200, 180))
            .modified(true)
            .label("71%")
            .build(&mut ui, &theme, "c", (), |_, _| ())
            .expect("collapsed builds");
        let expanded = ColorSwatchPicker::new(Color::rgba(40, 120, 200, 180))
            .expanded(true)
            .build(&mut ui, &theme, "e", (), |_, _| ())
            .expect("expanded builds");
        assert_ne!(collapsed, expanded);
    }
}
