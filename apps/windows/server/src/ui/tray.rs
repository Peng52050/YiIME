//! 独立系统托盘通知区「逸」主控图标（方案 2，`Shell_NotifyIconW`）：
//! 规避 Windows `explorer.exe` 锁定 TSF 品牌图标左键的限制，100% 承接：
//! - 左键单击：切换中英 / 多语言轮换（`StatusEvent::ToggleMode`）
//! - 中键单击：显示 / 隐藏悬浮状态条（`StatusEvent::ToggleStatusBar`）
//! - 右键单击：弹出完整方案切换与系统菜单（`StatusEvent::ShowTrayMenu`）
//!
//! 监听 `TaskbarCreated` 在 `explorer.exe` 重启后自动恢复图标；析构时自动 `NIM_DELETE`。

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    ANTIALIASED_QUALITY, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CLIP_DEFAULT_PRECIS, CreateBitmap,
    CreateCompatibleDC, CreateDIBSection, CreateFontW, DEFAULT_CHARSET, DIB_RGB_COLORS, DeleteDC,
    DeleteObject, FF_DONTCARE, FW_BOLD, GetTextExtentPoint32W, OUT_TT_PRECIS, SelectObject,
    SetBkColor, SetBkMode, SetTextColor, TRANSPARENT, TextOutW, VARIABLE_PITCH,
};
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
    Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIconIndirect, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyWindow, GetCursorPos,
    HICON, ICONINFO, RegisterWindowMessageW, WM_APP, WM_LBUTTONUP, WM_MBUTTONUP, WM_RBUTTONUP,
    WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::{PCWSTR, Result, w};

use super::StatusEvents;
use super::window_class::WindowClass;
use crate::dispatch::StatusEvent;

const CLASS_NAME: PCWSTR = w!("YimaTrayHost");
static CLASS: WindowClass = WindowClass::new();

const WM_TRAY: u32 = WM_APP + 0x51;
const TRAY_ID: u32 = 1;

struct TrayInner {
    events: StatusEvents,
    taskbar_created: u32,
    visible: Cell<bool>,
    added: Cell<bool>,
    badge: RefCell<String>,
    light: Cell<bool>,
    icon: Cell<isize>,
}

thread_local! {
    static TRAYS: RefCell<HashMap<isize, Rc<TrayInner>>> = RefCell::new(HashMap::new());
}

pub(super) struct TrayIcon {
    hwnd: HWND,
    inner: Rc<TrayInner>,
}

impl TrayIcon {
    pub(super) fn new(events: StatusEvents) -> Result<Self> {
        CLASS.ensure(|| WNDCLASSEXW {
            lpfnWndProc: Some(wndproc),
            hInstance: super::module_handle(),
            lpszClassName: CLASS_NAME,
            ..Default::default()
        })?;
        let taskbar_created = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW,
                CLASS_NAME,
                w!("YimaTray"),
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
        let inner = Rc::new(TrayInner {
            events,
            taskbar_created,
            visible: Cell::new(false),
            added: Cell::new(false),
            badge: RefCell::new("逸".to_owned()),
            light: Cell::new(taskbar_is_light()),
            icon: Cell::new(0),
        });
        TRAYS.with(|map| map.borrow_mut().insert(hwnd.0 as isize, Rc::clone(&inner)));
        Ok(Self { hwnd, inner })
    }

    /// 同步托盘图标显隐与当前方案/模式短标（如「逸」「易」「奕」「EN」）。
    pub(super) fn sync(&self, enabled: bool, badge: &str, tooltip: &str) {
        let light = taskbar_is_light();
        let norm = short_badge(badge);
        if !enabled {
            self.inner.visible.set(false);
            self.remove_icon();
            return;
        }
        let changed = !self.inner.visible.get()
            || !self.inner.added.get()
            || *self.inner.badge.borrow() != norm
            || self.inner.light.get() != light;
        if !changed {
            return;
        }
        self.inner.visible.set(true);
        *self.inner.badge.borrow_mut() = norm.clone();
        self.inner.light.set(light);
        self.apply_icon(&norm, light, tooltip);
    }

    fn apply_icon(&self, badge: &str, light: bool, tooltip: &str) {
        let new_icon = match make_text_badge_icon(badge, light) {
            Ok(icon) => icon,
            Err(error) => {
                tracing::warn!(%error, "生成托盘「逸」图标失败");
                return;
            }
        };
        let mut nid = base_nid(self.hwnd);
        nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        nid.uCallbackMessage = WM_TRAY;
        nid.hIcon = new_icon;
        write_tip(&mut nid.szTip, tooltip);
        let cmd = if self.inner.added.get() {
            NIM_MODIFY
        } else {
            NIM_ADD
        };
        let ok = unsafe { Shell_NotifyIconW(cmd, &nid) }.as_bool();
        if ok {
            self.inner.added.set(true);
        } else if cmd == NIM_MODIFY {
            // Explorer 刚重启时可能丢失旧项，补一次 NIM_ADD。
            let added = unsafe { Shell_NotifyIconW(NIM_ADD, &nid) }.as_bool();
            self.inner.added.set(added);
        }
        let old = self.inner.icon.replace(new_icon.0 as isize);
        if old != 0 {
            let _ = unsafe { DestroyIcon(HICON(old as _)) };
        }
    }

    fn remove_icon(&self) {
        if self.inner.added.replace(false) {
            let nid = base_nid(self.hwnd);
            let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &nid) };
        }
        let old = self.inner.icon.replace(0);
        if old != 0 {
            let _ = unsafe { DestroyIcon(HICON(old as _)) };
        }
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        self.remove_icon();
        TRAYS.with(|map| map.borrow_mut().remove(&(self.hwnd.0 as isize)));
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
}

fn base_nid(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: core::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_ID,
        ..Default::default()
    }
}

fn write_tip(dst: &mut [u16; 128], text: &str) {
    dst.fill(0);
    let encoded: Vec<u16> = text.encode_utf16().collect();
    let n = encoded.len().min(dst.len() - 1);
    dst[..n].copy_from_slice(&encoded[..n]);
}

/// 通知区小图标最多取 1 个汉字或 2 个 ASCII 字符（保持 16px 清晰锐利）。
fn short_badge(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "逸".to_owned();
    }
    if trimmed.is_ascii() {
        trimmed.chars().take(2).collect()
    } else {
        trimmed
            .chars()
            .next()
            .map_or_else(|| "逸".to_owned(), |c| c.to_string())
    }
}

fn taskbar_is_light() -> bool {
    use std::sync::Once;
    use std::sync::atomic::{AtomicBool, Ordering};
    static STARTED: Once = Once::new();
    static DIRTY: AtomicBool = AtomicBool::new(true);
    static CACHED_LIGHT: AtomicBool = AtomicBool::new(false);

    // WR.4: 通过 RegNotifyChangeKeyValue 后台监听任务栏深浅色变化，消除每次 sync() 轮询注册表。
    STARTED.call_once(|| {
        let _ = std::thread::Builder::new()
            .name("yiime-tray-theme".into())
            .stack_size(128 * 1024)
            .spawn(|| {
                use windows::Win32::System::Registry::{
                    HKEY, HKEY_CURRENT_USER, KEY_NOTIFY, REG_NOTIFY_CHANGE_LAST_SET, RegCloseKey,
                    RegNotifyChangeKeyValue, RegOpenKeyExW,
                };
                let mut hkey = HKEY::default();
                let open = unsafe {
                    RegOpenKeyExW(
                        HKEY_CURRENT_USER,
                        w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
                        Some(0),
                        KEY_NOTIFY,
                        &mut hkey,
                    )
                };
                if open.is_err() {
                    return;
                }
                loop {
                    let wait = unsafe {
                        RegNotifyChangeKeyValue(
                            hkey,
                            false,
                            REG_NOTIFY_CHANGE_LAST_SET,
                            None,
                            false,
                        )
                    };
                    if wait.is_err() {
                        break;
                    }
                    DIRTY.store(true, Ordering::Release);
                }
                let _ = unsafe { RegCloseKey(hkey) };
            });
    });

    if DIRTY.swap(false, Ordering::AcqRel) {
        let light = windows_registry::CURRENT_USER
            .open(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
            .and_then(|key| key.get_u32("SystemUsesLightTheme"))
            .is_ok_and(|value| value == 1);
        CACHED_LIGHT.store(light, Ordering::Release);
        light
    } else {
        CACHED_LIGHT.load(Ordering::Acquire)
    }
}

/// 以 2× 超采样在内存 DC 上绘制抗锯齿徽章并缩采样为 32bpp 预乘 alpha `HICON`。
fn make_text_badge_icon(text: &str, light_taskbar: bool) -> Result<HICON> {
    let dpi = unsafe { GetDpiForSystem() }.max(96) as usize;
    let size = (16 * dpi / 96).clamp(16, 48);
    let ss = size * 2;
    let bmi_ss = make_bmi(ss as i32);
    let mut bits_ss: *mut core::ffi::c_void = core::ptr::null_mut();
    unsafe {
        let hdc = CreateCompatibleDC(None);
        let dib_ss = CreateDIBSection(None, &bmi_ss, DIB_RGB_COLORS, &mut bits_ss, None, 0)?;
        let prev_bm = SelectObject(hdc, dib_ss.into());
        let font_px = if text.is_ascii() {
            (ss as i32) * 72 / 100
        } else {
            (ss as i32) * 90 / 100
        };
        let font = CreateFontW(
            -font_px,
            0,
            0,
            0,
            FW_BOLD.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_TT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            ANTIALIASED_QUALITY,
            u32::from(VARIABLE_PITCH.0 | FF_DONTCARE.0),
            w!("Microsoft YaHei UI"),
        );
        let prev_font = SelectObject(hdc, font.into());
        let _ = SetBkMode(hdc, TRANSPARENT);
        let _ = SetBkColor(hdc, windows::Win32::Foundation::COLORREF(0));
        let _ = SetTextColor(hdc, windows::Win32::Foundation::COLORREF(0x00FF_FFFF));
        let wide: Vec<u16> = text.encode_utf16().collect();
        let mut extent = SIZE::default();
        let _ = GetTextExtentPoint32W(hdc, &wide, &mut extent);
        let x = ((ss as i32) - extent.cx) / 2;
        let y = ((ss as i32) - extent.cy) / 2;
        let _ = TextOutW(hdc, x, y, &wide);
        let _ = SelectObject(hdc, prev_font);
        let _ = DeleteObject(font.into());
        let _ = SelectObject(hdc, prev_bm);
        let _ = DeleteDC(hdc);

        let src = std::slice::from_raw_parts(bits_ss.cast::<u32>(), ss * ss);
        let bmi = make_bmi(size as i32);
        let mut bits: *mut core::ffi::c_void = core::ptr::null_mut();
        let color = CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits, None, 0)?;
        let dst = std::slice::from_raw_parts_mut(bits.cast::<u32>(), size * size);
        let ink: u32 = if light_taskbar { 0x00 } else { 0xFF };
        for y in 0..size {
            for x in 0..size {
                let mut sum = 0u32;
                for dy in 0..2 {
                    for dx in 0..2 {
                        let px = src[(y * 2 + dy) * ss + (x * 2 + dx)];
                        sum += px & 0xFF;
                    }
                }
                let alpha = (sum / 4).min(255);
                let ch = ink * alpha / 255;
                dst[y * size + x] = (alpha << 24) | (ch << 16) | (ch << 8) | ch;
            }
        }
        let _ = DeleteObject(dib_ss.into());
        let stride = size.div_ceil(16) * 2;
        let zero_mask = vec![0u8; stride * size];
        let mono = CreateBitmap(
            size as i32,
            size as i32,
            1,
            1,
            Some(zero_mask.as_ptr().cast()),
        );
        let info = ICONINFO {
            fIcon: true.into(),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mono,
            hbmColor: color,
        };
        let icon = CreateIconIndirect(&info);
        let _ = DeleteObject(mono.into());
        let _ = DeleteObject(color.into());
        icon
    }
}

fn make_bmi(side: i32) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: core::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: side,
            biHeight: -side,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let inner = TRAYS.with(|map| map.borrow().get(&(hwnd.0 as isize)).cloned());
    if let Some(inner) = inner {
        if inner.taskbar_created != 0 && msg == inner.taskbar_created && inner.visible.get() {
            let badge = inner.badge.borrow().clone();
            let light = taskbar_is_light();
            inner.added.set(false);
            inner.light.set(light);
            if let Ok(new_icon) = make_text_badge_icon(&badge, light) {
                let mut nid = base_nid(hwnd);
                nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
                nid.uCallbackMessage = WM_TRAY;
                nid.hIcon = new_icon;
                write_tip(&mut nid.szTip, &format!("逸输入法（{badge}）"));
                if unsafe { Shell_NotifyIconW(NIM_ADD, &nid) }.as_bool() {
                    inner.added.set(true);
                }
                let old = inner.icon.replace(new_icon.0 as isize);
                if old != 0 {
                    let _ = unsafe { DestroyIcon(HICON(old as _)) };
                }
            }
            return LRESULT(0);
        }
        if msg == WM_TRAY {
            match (lparam.0 as u32) & 0xFFFF {
                WM_LBUTTONUP => (inner.events)(StatusEvent::ToggleMode),
                WM_MBUTTONUP => (inner.events)(StatusEvent::ToggleStatusBar),
                WM_RBUTTONUP => {
                    let mut pt = POINT::default();
                    let _ = unsafe { GetCursorPos(&mut pt) };
                    (inner.events)(StatusEvent::ShowTrayMenu { x: pt.x, y: pt.y });
                }
                _ => {}
            }
            return LRESULT(0);
        }
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}
