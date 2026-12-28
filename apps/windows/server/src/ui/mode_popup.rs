//! 参考 Rime/Weasel 的鼠标位置中/英文切换图标气泡：
//! 内嵌 `ico/cn.ico` 与 `ico/en.ico`（实为 8-bit RGBA PNG），切换中/英时在鼠标光标旁
//! 以分层穿透无焦点窗口显示 32×32 逻辑像素图标，550ms 实显 + 250ms 淡出（总计 800ms）。

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorPos, KillTimer, SW_HIDE, SW_SHOWNA,
    SetTimer, ShowWindow, WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::{PCWSTR, Result, w};
use yiime_render::tiny_skia::{FilterQuality, Pixmap, PixmapPaint, Transform};
use yiime_render::{CN_MODE_ICON_PNG, EN_MODE_ICON_PNG};

use super::window_class::WindowClass;
use super::{layered, monitor};

const CN_PNG: &[u8] = CN_MODE_ICON_PNG;
const EN_PNG: &[u8] = EN_MODE_ICON_PNG;

const CLASS_NAME: PCWSTR = w!("YiIMEModePopup");
static CLASS: WindowClass = WindowClass::new();

const TIMER_ID: usize = 1;
const TICK_MS: u32 = 50;
const HOLD_TICKS: u32 = 11; // 550ms
const FADE_TICKS: u32 = 5; // 250ms
const TOTAL_TICKS: u32 = HOLD_TICKS + FADE_TICKS; // 800ms

/// 逻辑像素边长（类似 Weasel 小巧清晰不遮视线）。
const ICON_LOGICAL_PX: u32 = 32;
/// 相对鼠标热点的偏移（逻辑像素）。
const CURSOR_OFFSET_X: i32 = 14;
const CURSOR_OFFSET_Y: i32 = 18;

/// 计算淡出帧透明度（0–255）；`tick >= TOTAL_TICKS` 返回 `0`。
pub(super) fn alpha_for_tick(tick: u32) -> u8 {
    if tick < HOLD_TICKS {
        255
    } else if tick < TOTAL_TICKS {
        let remain = TOTAL_TICKS - tick;
        ((remain * 255) / FADE_TICKS) as u8
    } else {
        0
    }
}

struct AnimState {
    pixmap: RefCell<Option<Pixmap>>,
    pos: Cell<(i32, i32)>,
    tick: Cell<u32>,
}

thread_local! {
    static POPUPS: RefCell<HashMap<isize, Rc<AnimState>>> = RefCell::new(HashMap::new());
}

/// 鼠标位置中/英文瞬态图标弹窗。
pub(super) struct ModePopup {
    hwnd: HWND,
    state: Rc<AnimState>,
    cn_src: RefCell<Option<Pixmap>>,
    en_src: RefCell<Option<Pixmap>>,
    cached_size: Cell<u32>,
    cn_scaled: RefCell<Option<Pixmap>>,
    en_scaled: RefCell<Option<Pixmap>>,
    last_mode: Cell<Option<bool>>,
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
                w!("逸码模式指示"),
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
            tick: Cell::new(0),
        });
        POPUPS.with(|m| m.borrow_mut().insert(hwnd.0 as isize, state.clone()));
        Ok(Self {
            hwnd,
            state,
            cn_src: RefCell::new(None),
            en_src: RefCell::new(None),
            cached_size: Cell::new(0),
            cn_scaled: RefCell::new(None),
            en_scaled: RefCell::new(None),
            last_mode: Cell::new(None),
        })
    }

    /// 仅当模式确实由「中 ↔ 英」翻转时（首次初始化不弹）在鼠标位置展示对应图标。
    pub(super) fn notify_mode(&self, input_mode: &str) {
        let is_english = match input_mode {
            "英" => true,
            "中" => false,
            _ => return,
        };
        let prev = self.last_mode.replace(Some(is_english));
        if prev.is_some() && prev != Some(is_english) {
            self.show_at_cursor(is_english);
        }
    }

    fn show_at_cursor(&self, is_english: bool) {
        let mut cursor = POINT::default();
        if unsafe { GetCursorPos(&mut cursor) }.is_err() {
            return;
        }
        let dpi = monitor::dpi_near(cursor).unwrap_or(96).max(96);
        let scale = f32::from(dpi as u16) / 96.0;
        let size_px = (ICON_LOGICAL_PX as f32 * scale).round().max(16.0) as u32;
        let Some(pixmap) = self.scaled_icon(is_english, size_px) else {
            return;
        };
        let mut x = cursor.x + (CURSOR_OFFSET_X as f32 * scale).round() as i32;
        let mut y = cursor.y + (CURSOR_OFFSET_Y as f32 * scale).round() as i32;
        let work = monitor::work_area_near(cursor);
        let s = size_px as i32;
        if x + s > work.right {
            x = (cursor.x - s - 6).max(work.left);
        }
        if y + s > work.bottom {
            y = (cursor.y - s - 6).max(work.top);
        }
        self.state.pos.set((x, y));
        self.state.tick.set(0);
        *self.state.pixmap.borrow_mut() = Some(pixmap);
        if let Some(ref pm) = *self.state.pixmap.borrow() {
            let _ = layered::present_with_alpha(self.hwnd, pm, (x, y), 255);
        }
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOWNA);
            let _ = SetTimer(Some(self.hwnd), TIMER_ID, TICK_MS, None);
        }
    }

    fn scaled_icon(&self, is_english: bool, size_px: u32) -> Option<Pixmap> {
        if self.cached_size.get() != size_px {
            *self.cn_scaled.borrow_mut() = None;
            *self.en_scaled.borrow_mut() = None;
            self.cached_size.set(size_px);
        }
        let (src_slot, dst_slot, bytes) = if is_english {
            (&self.en_src, &self.en_scaled, EN_PNG)
        } else {
            (&self.cn_src, &self.cn_scaled, CN_PNG)
        };
        if let Some(pm) = dst_slot.borrow().as_ref() {
            return Some(pm.clone());
        }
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
        *dst_slot.borrow_mut() = Some(dst.clone());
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
            let next = state.tick.get().saturating_add(1);
            state.tick.set(next);
            let alpha = alpha_for_tick(next);
            if alpha == 0 {
                unsafe {
                    let _ = KillTimer(Some(hwnd), TIMER_ID);
                    let _ = ShowWindow(hwnd, SW_HIDE);
                }
            } else if let Some(ref pm) = *state.pixmap.borrow() {
                let _ = layered::present_with_alpha(hwnd, pm, state.pos.get(), alpha);
            }
        }
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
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
        assert_eq!(alpha_for_tick(0), 255);
        assert_eq!(alpha_for_tick(HOLD_TICKS), 255);
        assert!(alpha_for_tick(HOLD_TICKS + 2) < 255 && alpha_for_tick(HOLD_TICKS + 2) > 0);
        assert_eq!(alpha_for_tick(TOTAL_TICKS), 0);
    }
}
