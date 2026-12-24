//! 分层窗口合成：圆角背景 + 四周柔和阴影 + 一段 GDI 内容，合成进一张预乘 alpha 的 BGRA 位图，
//! `UpdateLayeredWindow` 一次贴上。候选窗口与状态条共用。位图在 [`Canvas`]，内容圆角矩形在 [`RoundRect`]。
//! 逸码渲染器画好的整张位图（已含阴影）走 [`present`]，只做 RGBA → BGRA 再贴；主题要的系统材质在 [`backdrop`]。

pub(super) mod backdrop;
mod canvas;
mod round_rect;

use std::cell::RefCell;

use windows::Win32::Foundation::{COLORREF, E_INVALIDARG, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION, HDC, SetViewportOrgEx,
};
use windows::Win32::UI::WindowsAndMessaging::{ULW_ALPHA, UpdateLayeredWindow};
use windows::core::{Error, Result};
use yiime_render::Pixmap;

use self::canvas::Canvas;
use self::round_rect::RoundRect;

/// 逸码渲染器贴图路径复用的 DIB 尺寸步长（像素）：长句逐字变宽时不必每个键都重建 DIB。
const DIB_GROW_STEP: i32 = 64;

/// 复用 DIB 的像素数上限（约 16 MB）：偶发超大窗口后回收，避免长期占用。
const DIB_SHRINK_PIXELS: i64 = 2560 * 1600;

/// 保留普通候选窗的低成本热缓冲；候选窗隐藏后，不继续持有超出 2 MiB 的 DIB。
const DIB_HIDDEN_PIXELS: i64 = 2 * 1024 * 1024 / 4;

/// 2 槽 DIB 复用池上限（`WAZ.7`）：候选窗与状态条/菜单各占一槽，互不挤占重建。
const DIB_POOL_CAP: usize = 2;

fn pick_dib_slot(sizes: &[(i32, i32)], w: i32, h: i32) -> Option<usize> {
    sizes
        .iter()
        .enumerate()
        .filter(|(_, (cw, ch))| {
            *cw >= w
                && *ch >= h
                && !(i64::from(*cw) * i64::from(*ch) > DIB_SHRINK_PIXELS
                    && i64::from(w) * i64::from(h) * 2 < DIB_SHRINK_PIXELS)
        })
        .min_by_key(|(_, (cw, ch))| i64::from(*cw) * i64::from(*ch))
        .map(|(i, _)| i)
}

fn dib_alloc_size(prev: Option<(i32, i32)>, w: i32, h: i32) -> (i32, i32) {
    let shrink = prev.is_some_and(|(cw, ch)| {
        i64::from(cw) * i64::from(ch) > DIB_SHRINK_PIXELS
            && i64::from(w) * i64::from(h) * 2 < DIB_SHRINK_PIXELS
    });
    let (mut alloc_w, mut alloc_h) = (align_up(w, DIB_GROW_STEP), align_up(h, DIB_GROW_STEP));
    if !shrink && let Some((cw, ch)) = prev {
        let (gw, gh) = (alloc_w.max(cw), alloc_h.max(ch));
        if i64::from(gw) * i64::from(gh) <= DIB_SHRINK_PIXELS {
            (alloc_w, alloc_h) = (gw, gh);
        }
    }
    (alloc_w, alloc_h)
}

thread_local! {
    /// 逸码渲染器专用的线程内 2 槽复用 DIB 池：只做纯 CPU 写像素与 `UpdateLayeredWindow`，
    /// 绝不选入任何 GDI 字体或画刷，避免 GDI 路径的句柄泄漏，同时免去候选窗/状态条交替时反复 `CreateDIBSection`。
    static PRESENT_POOL: RefCell<Vec<Canvas>> = const { RefCell::new(Vec::new()) };
    /// GDI 合成路径（`composite`）复用的单槽 DIB。
    static COMPOSITE_CANVAS: RefCell<Option<Canvas>> = const { RefCell::new(None) };
}

/// 只在窗口已经隐藏后回收全部闲置缓冲（含普通热缓冲），空闲 120s 后零常驻 DIB 堆内存。
pub(super) fn release_idle_canvas() {
    PRESENT_POOL.with(|pool| pool.borrow_mut().clear());
    COMPOSITE_CANVAS.with(|slot| *slot.borrow_mut() = None);
}

/// 兼容旧调用点：仅回收超过 2 MiB 的大缓冲。
#[allow(dead_code)]
pub(super) fn release_large_canvas() {
    PRESENT_POOL.with(|pool| {
        pool.borrow_mut()
            .retain(|canvas| !oversized_when_hidden(canvas.size()));
    });
    COMPOSITE_CANVAS.with(|slot| {
        let mut guard = slot.borrow_mut();
        if guard
            .as_ref()
            .is_some_and(|canvas| oversized_when_hidden(canvas.size()))
        {
            *guard = None;
        }
    });
}

fn oversized_when_hidden((width, height): (i32, i32)) -> bool {
    i64::from(width) * i64::from(height) > DIB_HIDDEN_PIXELS
}

/// 内容四周留给阴影的宽度（逻辑像素）。
const SHADOW_MARGIN: i32 = 16;

/// 定向主阴影（光从上方来）的最浓 alpha：底部拿满、两侧减半、顶部为 0。
const KEY_MAX: f64 = 65.0;

/// 环境光晕的最浓 alpha，四边等浓。
const AMBIENT_MAX: f64 = 18.0;

/// 阴影留白的物理像素宽度（`dpi` 96 为 100%）。
pub(super) fn shadow_margin(dpi: u32) -> i32 {
    ((SHADOW_MARGIN * dpi as i32) / 96).max(1)
}

/// 一次合成的输入。
pub(super) struct Layered<'a> {
    /// 内容尺寸（不含阴影留白）。
    pub content: (i32, i32),

    /// 阴影留白（= [`shadow_margin`]）。
    pub margin: i32,

    /// 窗口左上角屏幕坐标（= 内容左上角 − 留白）。
    pub win_pos: (i32, i32),

    /// 窗口尺寸（= 内容 + 2·留白）。
    pub win_size: (i32, i32),

    /// 内容背景色。
    pub background: COLORREF,

    /// 内容圆角半径。
    pub corner_radius: i32,

    /// 在内容坐标系里画内容；`client` 是 `{0, 0, w, h}`。
    pub paint: &'a dyn Fn(HDC, RECT),
}

/// 合成一帧并贴到分层窗口上。
pub(super) fn composite(hwnd: HWND, layered: &Layered) -> Result<()> {
    let (w, h) = layered.win_size;
    if w <= 0 || h <= 0 {
        return Err(Error::from(E_INVALIDARG));
    }
    let round = RoundRect::content(layered.content, layered.margin, layered.corner_radius);
    COMPOSITE_CANVAS.with(|slot| {
        let mut guard = slot.borrow_mut();
        let needs_alloc = match guard.as_ref() {
            Some(c) => {
                let (cw, ch) = c.size();
                cw < w
                    || ch < h
                    || oversized_when_hidden((cw, ch)) && !oversized_when_hidden((w, h))
            }
            None => true,
        };
        if needs_alloc {
            *guard = None;
            *guard = Some(Canvas::new(
                align_up(w, DIB_GROW_STEP),
                align_up(h, DIB_GROW_STEP),
            )?);
        }
        let canvas = guard.as_mut().expect("composite canvas initialized above");
        let (cap_w, _) = canvas.size();
        // 按实际 w*h 填充左上角（若池化缓冲比当前窗更宽，用临时紧致缓冲避免行跨距不对齐）。
        let mut tight = if cap_w == w {
            None
        } else {
            Some(Canvas::new(w, h)?)
        };
        let active = tight.as_mut().unwrap_or(canvas);
        fill_shadow_and_background(
            active.pixels(),
            w,
            h,
            &round,
            layered.background,
            layered.margin,
        );

        // 视口原点挪到内容左上，内容闭包按自己的坐标画。
        let hdc = active.dc();
        unsafe {
            let _ = SetViewportOrgEx(hdc, layered.margin, layered.margin, None);
        }
        let client = RECT {
            left: 0,
            top: 0,
            right: layered.content.0,
            bottom: layered.content.1,
        };
        (layered.paint)(hdc, client);
        unsafe {
            let _ = SetViewportOrgEx(hdc, 0, 0, None);
        }
        // GDI 只写 RGB、把碰到的像素 alpha 留成 0（分层窗口里会全透明），画完把内容区补回 255。
        restore_content_alpha(active.pixels(), w, h, &round);
        update(hwnd, active.dc(), layered.win_pos, (w, h), 255)
    })
}

/// 把渲染器出的预乘 RGBA 位图（已含阴影边）贴到分层窗口上，`win_pos` 是位图左上角的屏幕坐标。
pub(super) fn present(hwnd: HWND, pixmap: &Pixmap, win_pos: (i32, i32)) -> Result<()> {
    present_with_alpha(hwnd, pixmap, win_pos, 255)
}

/// 同 [`present`]，整个窗口再乘一个不透明度（255 为不透明）。
pub(super) fn present_with_alpha(
    hwnd: HWND,
    pixmap: &Pixmap,
    win_pos: (i32, i32),
    alpha: u8,
) -> Result<()> {
    let (w, h) = (pixmap.width() as i32, pixmap.height() as i32);
    if w <= 0 || h <= 0 {
        return Err(Error::from(E_INVALIDARG));
    }
    PRESENT_POOL.with(|pool| {
        let mut slots = pool.borrow_mut();
        let sizes: Vec<(i32, i32)> = slots.iter().map(Canvas::size).collect();
        let idx = if let Some(hit) = pick_dib_slot(&sizes, w, h) {
            hit
        } else {
            let prev = if slots.len() >= DIB_POOL_CAP {
                // 先释放最旧槽再分配，避免峰值翻倍
                Some(slots.remove(0).size())
            } else {
                None
            };
            let (alloc_w, alloc_h) = dib_alloc_size(prev, w, h);
            slots.push(Canvas::new(alloc_w, alloc_h)?);
            slots.len() - 1
        };
        let canvas = &mut slots[idx];
        let (cap_w, _) = canvas.size();
        let dst_stride = cap_w as usize * 4;
        let src_width = w as usize;
        let dst_bytes = canvas.pixels_direct();
        let src_pixels = pixmap.pixels();
        // tiny-skia 是预乘 RGBA，DIB 是预乘 BGRA；按行写入左上角 w×h，UpdateLayeredWindow 按 size=(w,h) 读取。
        for row in 0..h as usize {
            let src_row = &src_pixels[row * src_width..(row + 1) * src_width];
            let dst_row = &mut dst_bytes[row * dst_stride..row * dst_stride + src_width * 4];
            for (dst, src) in dst_row.as_chunks_mut::<4>().0.iter_mut().zip(src_row) {
                *dst = [src.blue(), src.green(), src.red(), src.alpha()];
            }
        }
        let result = update(hwnd, canvas.dc(), win_pos, (w, h), alpha);
        // 命中的槽位挪至队尾（LRU 语义）
        if idx + 1 < slots.len() {
            let used = slots.remove(idx);
            slots.push(used);
        }
        result
    })
}

fn align_up(value: i32, step: i32) -> i32 {
    ((value + step - 1) / step) * step
}

/// `UpdateLayeredWindow`：整张位图按预乘 alpha 贴上并挪到 `win_pos`，`alpha` 是整窗不透明度。
fn update(
    hwnd: HWND,
    hdc: HDC,
    win_pos: (i32, i32),
    win_size: (i32, i32),
    alpha: u8,
) -> Result<()> {
    let (w, h) = win_size;
    let dst = POINT {
        x: win_pos.0,
        y: win_pos.1,
    };
    let size = SIZE { cx: w, cy: h };
    let src = POINT { x: 0, y: 0 };
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: alpha,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    unsafe {
        UpdateLayeredWindow(
            hwnd,
            None,
            Some(&dst),
            Some(&size),
            Some(hdc),
            Some(&src),
            COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        )
    }
}

/// 圆角矩形内填背景色（alpha 255），外面画黑色阴影。阴影纯黑、背景不透明，所以不用真做预乘。
/// 阴影从内容边缘就开始淡出，不偏移、不填实心色带（否则底边多一道生硬暗带）。
fn fill_shadow_and_background(
    pixels: &mut [u8],
    w: i32,
    h: i32,
    round: &RoundRect,
    background: COLORREF,
    margin: i32,
) {
    // COLORREF 低位到高位是 R、G、B；DIB 每像素是 B、G、R、A。
    let bg = background.0;
    let bg_r = (bg & 0xFF) as u8;
    let bg_g = ((bg >> 8) & 0xFF) as u8;
    let bg_b = ((bg >> 16) & 0xFF) as u8;
    let margin = (margin as f64).max(1.0);
    for y in 0..h {
        for x in 0..w {
            let idx = ((y * w + x) * 4) as usize;
            let d = round.distance(x, y);
            if d <= 0.0 {
                pixels[idx] = bg_b;
                pixels[idx + 1] = bg_g;
                pixels[idx + 2] = bg_r;
                pixels[idx + 3] = 255;
            } else {
                let fall = (1.0 - d / margin).max(0.0);
                let fall = fall * fall;
                let ambient = AMBIENT_MAX * fall;
                let key = KEY_MAX * round.down_weight(x, y) * fall;
                pixels[idx] = 0;
                pixels[idx + 1] = 0;
                pixels[idx + 2] = 0;
                pixels[idx + 3] = (ambient + key).min(255.0) as u8;
            }
        }
    }
}

/// 把内容区所有像素 alpha 补成 255。
fn restore_content_alpha(pixels: &mut [u8], w: i32, h: i32, round: &RoundRect) {
    for y in 0..h {
        for x in 0..w {
            if round.distance(x, y) <= 0.0 {
                let idx = ((y * w + x) * 4) as usize;
                pixels[idx + 3] = 255;
            }
        }
    }
}

const SAMPLE_W: i32 = 12;
const SAMPLE_H: i32 = 8;
const SAMPLE_COUNT: usize = (SAMPLE_W * SAMPLE_H) as usize;

thread_local! {
    /// 光标旁 `12×8`（384 B）屏幕底色采样缓冲：仅在候选窗由隐藏转为显示的首帧采样一次，零重复分配。
    static SAMPLE_CANVAS: RefCell<Option<Canvas>> = const { RefCell::new(None) };
}

/// 按 BGRA 像素块的中位数感知亮度（ITU-R BT.709 `Y = (54*R + 183*G + 19*B) >> 8`）判定宿主画布深浅：
/// - `Y < 90` 视为深色编辑器画布（`Some(true)`，如 VS Code Dark / 终端）；
/// - `Y > 150` 视为浅色编辑器画布（`Some(false)`，如记事本 / Word / 网页 / 微信白底）；
/// - `90..=150` 中灰过渡区返回 `None`，回退系统全局亮暗偏好，避免临界灰底闪烁。
///
/// 取中位数而非均值，使局部文字笔画或光标线（通常占比 < 30%）不干扰底色判定。
fn median_backdrop_dark(bgra: &[u8]) -> Option<bool> {
    if bgra.len() < SAMPLE_COUNT * 4 {
        return None;
    }
    let mut lumas = [0u8; SAMPLE_COUNT];
    for (i, px) in bgra
        .as_chunks::<4>()
        .0
        .iter()
        .take(SAMPLE_COUNT)
        .enumerate()
    {
        let b = u32::from(px[0]);
        let g = u32::from(px[1]);
        let r = u32::from(px[2]);
        lumas[i] = ((54 * r + 183 * g + 19 * b) >> 8) as u8;
    }
    lumas.sort_unstable();
    let median = (u16::from(lumas[SAMPLE_COUNT / 2 - 1]) + u16::from(lumas[SAMPLE_COUNT / 2])) / 2;
    if median < 90 {
        Some(true)
    } else if median > 150 {
        Some(false)
    } else {
        None
    }
}

/// 在候选窗尚未显示时采样光标右侧输入行画布底色；远程桌面、无效锚点或采样受限时返回 `None`。
pub(super) fn sample_backdrop_dark(anchor: RECT, work: RECT) -> Option<bool> {
    use windows::Win32::Graphics::Gdi::{BitBlt, GetDC, ReleaseDC, SRCCOPY};
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_REMOTESESSION};

    if (anchor.left == 0 && anchor.top == 0 && anchor.right == 0 && anchor.bottom == 0)
        || work.right - work.left < SAMPLE_W
        || work.bottom - work.top < SAMPLE_H
    {
        return None;
    }
    if unsafe { GetSystemMetrics(SM_REMOTESESSION) } != 0 {
        return None;
    }
    let sx = (anchor.right.max(anchor.left) + 4).clamp(work.left, work.right - SAMPLE_W);
    let cy = anchor.top + (anchor.bottom - anchor.top) / 2;
    let sy = (cy - SAMPLE_H / 2).clamp(work.top, work.bottom - SAMPLE_H);

    SAMPLE_CANVAS.with(|slot| {
        let mut guard = slot.borrow_mut();
        if guard.is_none() {
            *guard = Canvas::new(SAMPLE_W, SAMPLE_H).ok();
        }
        let canvas = guard.as_mut()?;
        let screen_dc = unsafe { GetDC(None) };
        if screen_dc.is_invalid() {
            return None;
        }
        let copied = unsafe {
            BitBlt(
                canvas.dc(),
                0,
                0,
                SAMPLE_W,
                SAMPLE_H,
                Some(screen_dc),
                sx,
                sy,
                SRCCOPY,
            )
        };
        unsafe {
            ReleaseDC(None, screen_dc);
        }
        copied.ok()?;
        median_backdrop_dark(canvas.pixels())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_window_keeps_small_dib_but_releases_large_one() {
        assert!(!oversized_when_hidden((768, 256)));
        assert!(!oversized_when_hidden((1024, 512)));
        assert!(oversized_when_hidden((1024, 513)));
        assert!(oversized_when_hidden((2560, 1600)));
    }

    #[test]
    fn waz7_dib_pool_picks_smallest_fitting_slot_and_shrinks_oversized() {
        let slots = [(640, 128), (192, 64)];
        assert_eq!(pick_dib_slot(&slots, 180, 48), Some(1));
        assert_eq!(pick_dib_slot(&slots, 500, 100), Some(0));
        assert_eq!(pick_dib_slot(&slots, 700, 100), None);
        // 超大槽（> 16 MB）对小窗口触发收缩重分配
        assert_eq!(pick_dib_slot(&[(2560, 1800)], 200, 64), None);
        assert_eq!(dib_alloc_size(Some((2560, 1800)), 200, 64), (256, 64));
    }

    #[test]
    fn median_backdrop_luminance_classifies_dark_light_and_ignores_glyph_strokes() {
        let mut dark_editor = vec![0u8; SAMPLE_COUNT * 4];
        for (i, px) in dark_editor.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let v = if i < 24 { 255 } else { 0x1E };
            px.copy_from_slice(&[v, v, v, 255]);
        }
        assert_eq!(median_backdrop_dark(&dark_editor), Some(true));

        let mut light_editor = vec![0u8; SAMPLE_COUNT * 4];
        for (i, px) in light_editor.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let v = if i < 24 { 0x18 } else { 0xFF };
            px.copy_from_slice(&[v, v, v, 255]);
        }
        assert_eq!(median_backdrop_dark(&light_editor), Some(false));

        let neutral = [0x78u8, 0x78, 0x78, 0xFF].repeat(SAMPLE_COUNT);
        assert_eq!(median_backdrop_dark(&neutral), None);
    }
}
