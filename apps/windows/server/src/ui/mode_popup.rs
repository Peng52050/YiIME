//! `WBY.4` / `WBY.5`: 独立 `TransientPopup`（`ModePopup v2`）鼠标/光标旁瞬态提示窗。
//!
//! - 彻底脱离 `UiCommand::StatusShow` 寄生耦合，关闭悬浮条或点击托盘（`ime_active = false`）仍正常弹出；
//! - 每次显示显式调用 `SetWindowPos(HWND_TOPMOST, ..., SWP_NOACTIVATE | SWP_SHOWWINDOW)` 确保置顶；
//! - 使用分层穿透无焦点窗口（`WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST`）；
//! - 支持 0.8s 中/英文图标（原始 / 随主题着色 / 文字）、1.8s 方案类型胶囊、
//!   语言+方案合并单胶囊（`[中] 奕码  形·42顶`）、诚实失败提示与 `reduce_motion`。

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    ANTIALIASED_QUALITY, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CLIP_DEFAULT_PRECIS,
    CreateCompatibleDC, CreateDIBSection, CreateFontW, DEFAULT_CHARSET, DIB_RGB_COLORS, DeleteDC,
    DeleteObject, FF_DONTCARE, FW_BOLD, FW_MEDIUM, FW_SEMIBOLD, GetTextExtentPoint32W,
    OUT_TT_PRECIS, SelectObject, SetBkColor, SetBkMode, SetTextColor, TRANSPARENT, TextOutW,
    VARIABLE_PITCH,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorPos, HWND_TOPMOST, KillTimer, SW_HIDE,
    SWP_NOACTIVATE, SWP_SHOWWINDOW, SetTimer, SetWindowPos, WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::{PCWSTR, Result, w};
use yiime_render::tiny_skia::{
    Color, FillRule, FilterQuality, Paint, PathBuilder, Pixmap, PixmapPaint, PremultipliedColorU8,
    Stroke, Transform,
};
use yiime_render::{CN_MODE_ICON_PNG, EN_MODE_ICON_PNG};

use super::window_class::WindowClass;
use super::{layered, monitor};
use crate::dispatch::{
    PopupIconStyle, ToastPosition, TransientPopupKind, TransientPopupView, alpha_for_elapsed,
};

const CN_PNG: &[u8] = CN_MODE_ICON_PNG;
const EN_PNG: &[u8] = EN_MODE_ICON_PNG;

const CLASS_NAME: PCWSTR = w!("YiIMEModePopup");
static CLASS: WindowClass = WindowClass::new();

const TIMER_ID: usize = 1;
const TICK_MS: u32 = 40;

/// 图标模式逻辑像素边长。
const ICON_LOGICAL_PX: u32 = 32;
/// 相对鼠标/光标锚点的偏移（逻辑像素）。
const CURSOR_OFFSET_X: i32 = 14;
const CURSOR_OFFSET_Y: i32 = 18;

struct AnimState {
    pixmap: RefCell<Option<Pixmap>>,
    pos: Cell<(i32, i32)>,
    elapsed_ms: Cell<u32>,
    duration_ms: Cell<u32>,
    reduce_motion: Cell<bool>,
    /// `WCB.1`: 单调递增弹窗代次，防快速连切时旧定时器提前隐藏新弹窗。
    popup_gen: Cell<u64>,
}

thread_local! {
    static POPUPS: RefCell<HashMap<isize, Rc<AnimState>>> = RefCell::new(HashMap::new());
}

/// 独立瞬态提示弹窗（支持图标与胶囊两种形态）。
pub(super) struct ModePopup {
    hwnd: HWND,
    state: Rc<AnimState>,
    cn_src: RefCell<Option<Pixmap>>,
    en_src: RefCell<Option<Pixmap>>,
}

impl ModePopup {
    pub(super) fn new() -> Result<Self> {
        CLASS.ensure(|| WNDCLASSEXW {
            lpfnWndProc: Some(wndproc),
            hInstance: super::module_handle(),
            lpszClassName: CLASS_NAME,
            ..Default::default()
        })?;
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_NOACTIVATE
                    | WS_EX_TOOLWINDOW
                    | WS_EX_TOPMOST,
                CLASS_NAME,
                w!("逸输入法瞬态提示"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(super::module_handle()),
                None,
            )?
        };
        let state = Rc::new(AnimState {
            pixmap: RefCell::new(None),
            pos: Cell::new((0, 0)),
            elapsed_ms: Cell::new(0),
            duration_ms: Cell::new(TransientPopupView::DEFAULT_ICON_DURATION_MS),
            reduce_motion: Cell::new(false),
            popup_gen: Cell::new(0),
        });
        POPUPS.with(|m| m.borrow_mut().insert(hwnd.0 as isize, state.clone()));
        Ok(Self {
            hwnd,
            state,
            cn_src: RefCell::new(None),
            en_src: RefCell::new(None),
        })
    }

    /// 独立显示瞬态提示（无视状态条开关与 `ime_active`，也不吞首次切换）。
    pub(super) fn show_popup(&self, view: TransientPopupView) {
        let anchor_pt = self.resolve_anchor(&view);
        let dpi = monitor::dpi_near(anchor_pt).unwrap_or(96).max(96);
        let scale = f32::from(dpi as u16) / 96.0;
        let pixmap = match &view.kind {
            TransientPopupKind::ModeIcon {
                english,
                style: PopupIconStyle::Original,
            } => {
                let size_px = (ICON_LOGICAL_PX as f32 * scale).round().max(16.0) as u32;
                self.scaled_icon(*english, size_px, None)
            }
            TransientPopupKind::ModeIcon {
                english,
                style: PopupIconStyle::ThemeTint,
            } => {
                let size_px = (ICON_LOGICAL_PX as f32 * scale).round().max(16.0) as u32;
                let tint = view.accent_rgb.unwrap_or(if view.dark {
                    (45, 212, 191)
                } else {
                    (15, 118, 110)
                });
                self.scaled_icon(*english, size_px, Some(tint))
            }
            TransientPopupKind::ModeIcon {
                english,
                style: PopupIconStyle::ThemeText,
            } => render_pill(
                None,
                if *english { "EN" } else { "中" },
                None,
                scale,
                view.dark,
                false,
                view.accent_rgb,
            ),
            TransientPopupKind::SchemePill { .. } | TransientPopupKind::MergedPill { .. } => {
                let (badge, main, tag) = view.pill_text();
                render_pill(
                    badge,
                    &main,
                    tag,
                    scale,
                    view.dark,
                    view.is_failure(),
                    view.accent_rgb,
                )
            }
        };
        let Some(pixmap) = pixmap else {
            return;
        };

        let w = pixmap.width() as i32;
        let h = pixmap.height() as i32;
        let mut x = anchor_pt.x + (CURSOR_OFFSET_X as f32 * scale).round() as i32;
        let mut y = anchor_pt.y + (CURSOR_OFFSET_Y as f32 * scale).round() as i32;
        let work = monitor::work_area_near(anchor_pt);
        if x + w > work.right {
            x = (anchor_pt.x - w - 6).max(work.left);
        }
        if y + h > work.bottom {
            y = (anchor_pt.y - h - 6).max(work.top);
        }

        let duration_ms = view.duration_ms.max(TICK_MS);
        let next_gen = self.state.popup_gen.get().wrapping_add(1).max(1);
        self.state.popup_gen.set(next_gen);
        self.state.pos.set((x, y));
        self.state.elapsed_ms.set(0);
        self.state.duration_ms.set(duration_ms);
        self.state.reduce_motion.set(view.reduce_motion);
        *self.state.pixmap.borrow_mut() = Some(pixmap);

        // WCB.1: 重弹前先杀旧定时器，避免快切时上一轮 WM_TIMER 提前隐藏本轮弹窗。
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TIMER_ID);
        }
        let ulw_ok = if let Some(ref pm) = *self.state.pixmap.borrow() {
            match layered::present_with_alpha(self.hwnd, pm, (x, y), 255) {
                Ok(()) => true,
                Err(error) => {
                    tracing::warn!(%error, x, y, w, h, "mode_popup UpdateLayeredWindow 失败");
                    false
                }
            }
        } else {
            false
        };
        // WBY.4 / WCB.1: 每次弹出显式重申 HWND_TOPMOST 并记录异常，杜绝静默吞错。
        let swp_ok = unsafe {
            match SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                x,
                y,
                w,
                h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            ) {
                Ok(()) => true,
                Err(error) => {
                    tracing::warn!(%error, x, y, w, h, "mode_popup SetWindowPos 失败");
                    false
                }
            }
        };
        unsafe {
            let _ = SetTimer(Some(self.hwnd), TIMER_ID, TICK_MS, None);
        }
        tracing::debug!(
            gen = next_gen,
            x,
            y,
            w,
            h,
            duration_ms,
            pos = ?view.position,
            ulw_ok,
            swp_ok,
            "mode_popup shown"
        );
    }

    fn resolve_anchor(&self, view: &TransientPopupView) -> POINT {
        if view.position == ToastPosition::Caret
            && let Some((ax, ay)) = view.anchor
            && (ax != 0 || ay != 0)
        {
            let candidate = POINT { x: ax, y: ay };
            let work = monitor::work_area_near(candidate);
            let valid_area = work.right > work.left && work.bottom > work.top;
            let in_work = candidate.x >= work.left - 32
                && candidate.x <= work.right + 32
                && candidate.y >= work.top - 32
                && candidate.y <= work.bottom + 32;
            if valid_area && in_work {
                return candidate;
            }
            tracing::debug!(ax, ay, "mode_popup Caret 锚点越界或无效，回退鼠标坐标");
        }
        let mut cursor = POINT::default();
        let _ = unsafe { GetCursorPos(&mut cursor) };
        cursor
    }

    fn scaled_icon(
        &self,
        is_english: bool,
        size_px: u32,
        tint_rgb: Option<(u8, u8, u8)>,
    ) -> Option<Pixmap> {
        let (src_slot, bytes) = if is_english {
            (&self.en_src, EN_PNG)
        } else {
            (&self.cn_src, CN_PNG)
        };
        if src_slot.borrow().is_none() {
            let decoded = Pixmap::decode_png(bytes).ok()?;
            *src_slot.borrow_mut() = Some(decoded);
        }
        let src_ref = src_slot.borrow();
        let src = src_ref.as_ref()?;
        let mut dst = Pixmap::new(size_px, size_px)?;
        let scale = (size_px as f32 / src.width() as f32).min(size_px as f32 / src.height() as f32);
        let dx = (size_px as f32 - src.width() as f32 * scale) * 0.5;
        let dy = (size_px as f32 - src.height() as f32 * scale) * 0.5;
        let transform = Transform::from_scale(scale, scale).post_translate(dx, dy);
        dst.draw_pixmap(
            0,
            0,
            src.as_ref(),
            &PixmapPaint {
                quality: FilterQuality::Bilinear,
                ..PixmapPaint::default()
            },
            transform,
            None,
        );
        if let Some((tr, tg, tb)) = tint_rgb {
            for px in dst.pixels_mut() {
                let a = px.alpha();
                if a == 0 {
                    continue;
                }
                let r = ((u16::from(tr) * u16::from(a) + 127) / 255) as u8;
                let g = ((u16::from(tg) * u16::from(a) + 127) / 255) as u8;
                let b = ((u16::from(tb) * u16::from(a) + 127) / 255) as u8;
                *px = PremultipliedColorU8::from_rgba(r, g, b, a).unwrap_or(*px);
            }
        }
        Some(dst)
    }
}

impl Drop for ModePopup {
    fn drop(&mut self) {
        POPUPS.with(|m| {
            m.borrow_mut().remove(&(self.hwnd.0 as isize));
        });
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TIMER_ID);
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_TIMER && wparam.0 == TIMER_ID {
        let state = POPUPS.with(|m| m.borrow().get(&(hwnd.0 as isize)).cloned());
        if let Some(state) = state {
            let gen_snapshot = state.popup_gen.get();
            let next = state.elapsed_ms.get().saturating_add(TICK_MS);
            if state.popup_gen.get() != gen_snapshot {
                return LRESULT(0);
            }
            state.elapsed_ms.set(next);
            let alpha = alpha_for_elapsed(next, state.duration_ms.get(), state.reduce_motion.get());
            if alpha == 0 {
                unsafe {
                    let _ = KillTimer(Some(hwnd), TIMER_ID);
                    let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindow(hwnd, SW_HIDE);
                }
            } else if !state.reduce_motion.get()
                && let Some(ref pm) = *state.pixmap.borrow()
                && let Err(error) = layered::present_with_alpha(hwnd, pm, state.pos.get(), alpha)
            {
                tracing::warn!(%error, gen = gen_snapshot, "mode_popup 淡出帧更新失败");
            }
        }
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// 在带圆角阴影的 `tiny_skia::Pixmap` 胶囊上叠加清晰抗锯齿文字（不依赖 `Painter` 是否初始化）。
fn render_pill(
    badge: Option<&str>,
    main_text: &str,
    tag_text: Option<&str>,
    scale: f32,
    dark: bool,
    failed: bool,
    accent_rgb: Option<(u8, u8, u8)>,
) -> Option<Pixmap> {
    let font_main_px = (13.5 * scale).round().max(11.0) as i32;
    let font_small_px = (11.5 * scale).round().max(10.0) as i32;
    let pad_x = (10.0 * scale).round() as i32;
    let pad_y = (6.0 * scale).round() as i32;
    let gap = (7.0 * scale).round() as i32;
    let badge_pad_x = (6.0 * scale).round() as i32;
    let badge_pad_y = (2.0 * scale).round() as i32;
    let shadow = (5.0 * scale).round().max(2.0) as i32;

    let badge_size = badge.map(|b| measure_text(b, font_small_px, FW_BOLD.0 as i32));
    let main_size = measure_text(main_text, font_main_px, FW_SEMIBOLD.0 as i32);
    let tag_size = tag_text
        .filter(|s| !s.is_empty())
        .map(|t| measure_text(t, font_small_px, FW_MEDIUM.0 as i32));

    let badge_w = badge_size.map_or(0, |s| s.cx + badge_pad_x * 2);
    let tag_w = tag_size.map_or(0, |s| s.cx);
    let mut content_w = pad_x * 2 + main_size.cx;
    if badge_w > 0 {
        content_w += badge_w + gap;
    }
    if tag_w > 0 {
        content_w += gap + tag_w;
    }
    let content_h = (main_size.cy + pad_y * 2)
        .max(badge_size.map_or(0, |s| s.cy + badge_pad_y * 2 + pad_y))
        .max((28.0 * scale).round() as i32);

    let win_w = (content_w + shadow * 2).max(24) as u32;
    let win_h = (content_h + shadow * 2).max(24) as u32;
    let mut pm = Pixmap::new(win_w, win_h)?;

    let (ar, ag, ab) = if failed {
        if dark {
            (248u8, 113u8, 113u8)
        } else {
            (185u8, 28u8, 28u8)
        }
    } else {
        accent_rgb.unwrap_or(if dark { (45, 212, 191) } else { (15, 118, 110) })
    };
    let (bg_r, bg_g, bg_b, fg_rgb, tag_rgb, border_a) = if dark {
        (
            24u8,
            34u8,
            33u8,
            (242u8, 247u8, 246u8),
            (176u8, 198u8, 195u8),
            115u8,
        )
    } else {
        (
            248u8,
            252u8,
            251u8,
            (17u8, 28u8, 27u8),
            (72u8, 96u8, 93u8),
            85u8,
        )
    };

    let sx = shadow as f32;
    let sy = shadow as f32;
    let cw = content_w as f32;
    let ch = content_h as f32;
    let radius = (ch * 0.5).min(14.0 * scale);

    // 柔和阴影
    if let Some(shadow_path) = rounded_rect_path(sx, sy + 1.5 * scale, cw, ch, radius) {
        let mut p = Paint::default();
        p.set_color(Color::from_rgba8(0, 0, 0, if dark { 110 } else { 42 }));
        p.anti_alias = true;
        pm.fill_path(
            &shadow_path,
            &p,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }

    // 胶囊底色与 1px 描边
    if let Some(body) = rounded_rect_path(sx, sy, cw, ch, radius) {
        let mut fill = Paint::default();
        fill.set_color(Color::from_rgba8(bg_r, bg_g, bg_b, 244));
        fill.anti_alias = true;
        pm.fill_path(&body, &fill, FillRule::Winding, Transform::identity(), None);

        let mut stroke_p = Paint::default();
        stroke_p.set_color(Color::from_rgba8(ar, ag, ab, border_a));
        stroke_p.anti_alias = true;
        let stroke = Stroke {
            width: (1.0 * scale).max(1.0),
            ..Stroke::default()
        };
        pm.stroke_path(&body, &stroke_p, &stroke, Transform::identity(), None);
    }

    let mut cur_x = shadow + pad_x;
    if let (Some(b), Some(bs)) = (badge, badge_size) {
        let bw = (bs.cx + badge_pad_x * 2) as f32;
        let bh = (bs.cy + badge_pad_y * 2).min(content_h - 6) as f32;
        let by = sy + (ch - bh) * 0.5;
        if let Some(bp) = rounded_rect_path(cur_x as f32, by, bw, bh, bh * 0.38) {
            let mut p = Paint::default();
            p.set_color(Color::from_rgba8(ar, ag, ab, if dark { 56 } else { 32 }));
            p.anti_alias = true;
            pm.fill_path(&bp, &p, FillRule::Winding, Transform::identity(), None);
        }
        draw_text_mask(
            &mut pm,
            b,
            cur_x + badge_pad_x,
            shadow + (content_h - bs.cy) / 2,
            font_small_px,
            FW_BOLD.0 as i32,
            (ar, ag, ab),
        );
        cur_x += bs.cx + badge_pad_x * 2 + gap;
    }

    draw_text_mask(
        &mut pm,
        main_text,
        cur_x,
        shadow + (content_h - main_size.cy) / 2,
        font_main_px,
        FW_SEMIBOLD.0 as i32,
        fg_rgb,
    );
    cur_x += main_size.cx + gap;

    if let (Some(t), Some(ts)) = (tag_text.filter(|s| !s.is_empty()), tag_size) {
        draw_text_mask(
            &mut pm,
            t,
            cur_x,
            shadow + (content_h - ts.cy) / 2,
            font_small_px,
            FW_MEDIUM.0 as i32,
            tag_rgb,
        );
    }

    Some(pm)
}

fn rounded_rect_path(
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
) -> Option<yiime_render::tiny_skia::Path> {
    let r = r.clamp(0.0, (w.min(h)) * 0.5);
    let k = r * 0.552_284_8;
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
}

fn make_font(height_px: i32, weight: i32) -> windows::Win32::Graphics::Gdi::HFONT {
    let face: Vec<u16> = "Microsoft YaHei UI"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mut face_buf = [0u16; 32];
    let n = face.len().min(32);
    face_buf[..n].copy_from_slice(&face[..n]);
    unsafe {
        CreateFontW(
            -height_px,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_TT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            ANTIALIASED_QUALITY,
            VARIABLE_PITCH.0 as u32 | FF_DONTCARE.0 as u32,
            PCWSTR(face_buf.as_ptr()),
        )
    }
}

fn measure_text(text: &str, height_px: i32, weight: i32) -> SIZE {
    let wide: Vec<u16> = text.encode_utf16().collect();
    if wide.is_empty() {
        return SIZE::default();
    }
    let mut size = SIZE::default();
    unsafe {
        let dc = CreateCompatibleDC(None);
        if !dc.is_invalid() {
            let font = make_font(height_px, weight);
            let old = SelectObject(dc, font.into());
            let _ = GetTextExtentPoint32W(dc, &wide, &mut size);
            let _ = SelectObject(dc, old);
            let _ = DeleteObject(font.into());
            let _ = DeleteDC(dc);
        }
    }
    size
}

/// 使用黑底白字离屏 DIB 渲染文字覆盖率蒙版，按预乘 alpha 合成到 `pm`（文字主体 100% 锐利不发虚）。
fn draw_text_mask(
    pm: &mut Pixmap,
    text: &str,
    dst_x: i32,
    dst_y: i32,
    height_px: i32,
    weight: i32,
    rgb: (u8, u8, u8),
) {
    let wide: Vec<u16> = text.encode_utf16().collect();
    if wide.is_empty() {
        return;
    }
    let sz = measure_text(text, height_px, weight);
    let w = (sz.cx + 2).max(1);
    let h = (sz.cy + 2).max(1);
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
    unsafe {
        let dc = CreateCompatibleDC(None);
        if dc.is_invalid() {
            return;
        }
        let dib = CreateDIBSection(Some(dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0);
        let Ok(dib) = dib else {
            let _ = DeleteDC(dc);
            return;
        };
        if bits.is_null() {
            let _ = DeleteObject(dib.into());
            let _ = DeleteDC(dc);
            return;
        }
        let old_bmp = SelectObject(dc, dib.into());
        let font = make_font(height_px, weight);
        let old_font = SelectObject(dc, font.into());
        let _ = SetBkMode(dc, TRANSPARENT);
        let _ = SetBkColor(dc, windows::Win32::Foundation::COLORREF(0));
        let _ = SetTextColor(dc, windows::Win32::Foundation::COLORREF(0x00FF_FFFF));
        let _ = TextOutW(dc, 0, 0, &wide);

        let pm_w = pm.width() as i32;
        let pm_h = pm.height() as i32;
        let src = std::slice::from_raw_parts(bits.cast::<u8>(), (w * h * 4) as usize);
        let pixels = pm.pixels_mut();
        for row in 0..h {
            let py = dst_y + row;
            if py < 0 || py >= pm_h {
                continue;
            }
            for col in 0..w {
                let px = dst_x + col;
                if px < 0 || px >= pm_w {
                    continue;
                }
                let si = ((row * w + col) * 4) as usize;
                // 白字黑底取亮度最大通道作为抗锯齿覆盖率
                let cov = src[si].max(src[si + 1]).max(src[si + 2]);
                if cov == 0 {
                    continue;
                }
                let cov_f = f32::from(cov) / 255.0;
                let inv = 1.0 - cov_f;
                let di = (py * pm_w + px) as usize;
                let d = pixels[di];
                let out_r = (f32::from(rgb.0) * cov_f + f32::from(d.red()) * inv)
                    .round()
                    .min(255.0) as u8;
                let out_g = (f32::from(rgb.1) * cov_f + f32::from(d.green()) * inv)
                    .round()
                    .min(255.0) as u8;
                let out_b = (f32::from(rgb.2) * cov_f + f32::from(d.blue()) * inv)
                    .round()
                    .min(255.0) as u8;
                let out_a = (cov_f * 255.0 + f32::from(d.alpha()) * inv)
                    .round()
                    .min(255.0) as u8;
                pixels[di] = PremultipliedColorU8::from_rgba(
                    out_r.min(out_a),
                    out_g.min(out_a),
                    out_b.min(out_a),
                    out_a,
                )
                .unwrap_or(d);
            }
        }

        let _ = SelectObject(dc, old_font);
        let _ = SelectObject(dc, old_bmp);
        let _ = DeleteObject(font.into());
        let _ = DeleteObject(dib.into());
        let _ = DeleteDC(dc);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_cn_and_en_icons_decode_as_png() {
        let cn = Pixmap::decode_png(CN_PNG).expect("decode cn.ico PNG");
        let en = Pixmap::decode_png(EN_PNG).expect("decode en.ico PNG");
        assert!(cn.width() > 0 && cn.height() > 0);
        assert!(en.width() > 0 && en.height() > 0);
        assert_eq!(alpha_for_elapsed(0, 800, false), 255);
        assert!(alpha_for_elapsed(700, 800, false) < 255);
        assert_eq!(alpha_for_elapsed(800, 800, false), 0);
        assert_eq!(alpha_for_elapsed(799, 800, true), 255);
    }
}
