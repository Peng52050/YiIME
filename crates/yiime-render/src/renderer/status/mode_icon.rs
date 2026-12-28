//! 状态条首格「中/英」图标素材与 Alpha 蒙版自动着色（复用 `ico/cn.ico` & `ico/en.ico` RGBA PNG）。

use std::sync::{Arc, OnceLock};

use bamboo_slip::Color;
use bamboo_slip::tiny_skia::{FilterQuality, Pixmap, PixmapPaint, PremultipliedColorU8, Transform};

/// 内嵌中文模式 PNG（实为 247×256 8-bit RGBA PNG，扩名 `.ico`）。
pub const CN_MODE_ICON_PNG: &[u8] = include_bytes!("../../../../../ico/cn.ico");
/// 内嵌英文模式 PNG（实为 256×243 8-bit RGBA PNG，扩名 `.ico`）。
pub const EN_MODE_ICON_PNG: &[u8] = include_bytes!("../../../../../ico/en.ico");

static CN_DECODED: OnceLock<Option<Pixmap>> = OnceLock::new();
static EN_DECODED: OnceLock<Option<Pixmap>> = OnceLock::new();

fn source_pixmap(english: bool) -> Option<&'static Pixmap> {
    let slot = if english { &EN_DECODED } else { &CN_DECODED };
    let bytes = if english {
        EN_MODE_ICON_PNG
    } else {
        CN_MODE_ICON_PNG
    };
    slot.get_or_init(|| Pixmap::decode_png(bytes).ok()).as_ref()
}

/// 将原图作为 Alpha 蒙版按目标色预乘着色（保留抗锯齿透明度，彻底消除深色主题低对比度问题）。
pub fn tint_png_alpha(src: &Pixmap, color: Color) -> Pixmap {
    let mut out = src.clone();
    let tr = f32::from(color.r) / 255.0;
    let tg = f32::from(color.g) / 255.0;
    let tb = f32::from(color.b) / 255.0;
    let ta = f32::from(color.a) / 255.0;
    for px in out.pixels_mut() {
        let a = ((f32::from(px.alpha()) * ta).round() as u32).min(255) as u8;
        if a == 0 {
            *px = PremultipliedColorU8::TRANSPARENT;
            continue;
        }
        let r = ((tr * f32::from(a)).round() as u32).min(u32::from(a)) as u8;
        let g = ((tg * f32::from(a)).round() as u32).min(u32::from(a)) as u8;
        let b = ((tb * f32::from(a)).round() as u32).min(u32::from(a)) as u8;
        *px = PremultipliedColorU8::from_rgba(r, g, b, a)
            .unwrap_or(PremultipliedColorU8::TRANSPARENT);
    }
    out
}

/// 按目标像素边长缩放并按需以主题强调色着色，生成可直接贴入 `Fill::Image` 的位图。
pub(crate) fn status_mode_pixmap(
    english: bool,
    tint: bool,
    color: Color,
    size_px: u32,
) -> Option<Arc<Pixmap>> {
    let src = source_pixmap(english)?;
    let side = size_px.max(8);
    let mut dst = Pixmap::new(side, side)?;
    let scale = (side as f32 / src.width() as f32).min(side as f32 / src.height() as f32);
    let dx = (side as f32 - src.width() as f32 * scale) * 0.5;
    let dy = (side as f32 - src.height() as f32 * scale) * 0.5;
    dst.draw_pixmap(
        0,
        0,
        src.as_ref(),
        &PixmapPaint {
            quality: FilterQuality::Bilinear,
            ..PixmapPaint::default()
        },
        Transform::from_scale(scale, scale).post_translate(dx, dy),
        None,
    );
    if tint {
        Some(Arc::new(tint_png_alpha(&dst, color)))
    } else {
        Some(Arc::new(dst))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_embedded_icons_and_tints_alpha_mask() {
        let cn = source_pixmap(false).expect("decode cn PNG");
        let en = source_pixmap(true).expect("decode en PNG");
        assert_eq!((cn.width(), cn.height()), (247, 256));
        assert_eq!((en.width(), en.height()), (256, 243));

        let mut sample = Pixmap::new(2, 1).unwrap();
        sample.pixels_mut()[0] = PremultipliedColorU8::TRANSPARENT;
        sample.pixels_mut()[1] = PremultipliedColorU8::from_rgba(9, 139, 65, 200).unwrap();
        let tinted = tint_png_alpha(&sample, Color::rgba(40, 120, 255, 255));
        assert_eq!(tinted.pixels()[0].alpha(), 0);
        let p = tinted.pixels()[1];
        assert_eq!(p.alpha(), 200);
        assert!(p.blue() > p.green() && p.green() > p.red());
    }
}
