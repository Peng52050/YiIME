//! 任务栏中 / 英 / 越 / A 图标。SVG 预先栅格化成四档 DPI 的 8 位 alpha 蒙版（`assets/icon/windows/render-mode-icons.sh`），
//! 这里按系统 DPI 挑一档、按任务栏深浅色填白或填黑拼成 HICON；系统取走后负责销毁。

use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::{
    ANTIALIASED_QUALITY, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CLIP_DEFAULT_PRECIS, CreateBitmap,
    CreateCompatibleDC, CreateDIBSection, CreateFontW, DEFAULT_CHARSET, DIB_RGB_COLORS, DeleteDC,
    DeleteObject, FF_DONTCARE, FW_BOLD, GetTextExtentPoint32W, OUT_TT_PRECIS, SelectObject,
    SetBkColor, SetBkMode, SetTextColor, TRANSPARENT, TextOutW, VARIABLE_PITCH,
};
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, HICON, ICONINFO};
use windows::core::{Result, w};

/// 四个图标。
#[derive(Clone, Copy)]
pub(super) enum Glyph {
    Chinese,
    English,
    Vietnamese,
    CapsLock,
}

/// 四档边长（像素）：100% / 125% / 150% / 200% 缩放下的 16pt。
const SIZES: [usize; 4] = [16, 20, 24, 32];

macro_rules! masks {
    ($name:literal) => {
        [
            include_bytes!(concat!("../../../resources/mode/", $name, "-16.alpha")),
            include_bytes!(concat!("../../../resources/mode/", $name, "-20.alpha")),
            include_bytes!(concat!("../../../resources/mode/", $name, "-24.alpha")),
            include_bytes!(concat!("../../../resources/mode/", $name, "-32.alpha")),
        ]
    };
}

const CHINESE: [&[u8]; 4] = masks!("zh");
const ENGLISH: [&[u8]; 4] = masks!("en");
const VIETNAMESE: [&[u8]; 4] = masks!("vi");
const CAPS_LOCK: [&[u8]; 4] = masks!("caps");

impl Glyph {
    fn masks(self) -> &'static [&'static [u8]; 4] {
        match self {
            Self::Chinese => &CHINESE,
            Self::English => &ENGLISH,
            Self::Vietnamese => &VIETNAMESE,
            Self::CapsLock => &CAPS_LOCK,
        }
    }
}

pub(super) fn make(glyph: Glyph) -> Result<HICON> {
    let index = pick_size();
    let size = SIZES[index];
    let mask = glyph.masks()[index];
    debug_assert_eq!(mask.len(), size * size);
    let ink: u32 = if taskbar_is_light() { 0x00 } else { 0xFF };
    let side = size as i32;
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: side,
            biHeight: -side, // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits: *mut core::ffi::c_void = core::ptr::null_mut();
    unsafe {
        let color = CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits, None, 0)?;
        // 32 位色图按预乘 alpha 解释。
        let pixels = std::slice::from_raw_parts_mut(bits.cast::<u32>(), size * size);
        for (pixel, &alpha) in pixels.iter_mut().zip(mask) {
            let alpha = u32::from(alpha);
            let channel = ink * alpha / 255;
            *pixel = (alpha << 24) | (channel << 16) | (channel << 8) | channel;
        }
        // 掩码全 0，透明靠色图的 alpha（传 None 会保留未初始化内存，导致任务栏图标随机缺块）。
        let stride = size.div_ceil(16) * 2;
        let zero_mask = vec![0u8; stride * size];
        let mono = CreateBitmap(side, side, 1, 1, Some(zero_mask.as_ptr().cast()));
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

/// 使用 2× 超采样 GDI 绘制动态汉字/短标图标（方案 1：TSF 可交互按钮直接显示「逸 / 易 / 奕」）。
pub(super) fn make_text_badge(text: &str) -> Result<HICON> {
    let size = SIZES[pick_size()];
    let ss = size * 2;
    let ink: u32 = if taskbar_is_light() { 0x00 } else { 0xFF };
    let bmi_ss = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: ss as i32,
            biHeight: -(ss as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits_ss: *mut core::ffi::c_void = core::ptr::null_mut();
    unsafe {
        let hdc = CreateCompatibleDC(None);
        let dib_ss = CreateDIBSection(None, &bmi_ss, DIB_RGB_COLORS, &mut bits_ss, None, 0)?;
        let prev_bm = SelectObject(hdc, dib_ss.into());
        let font_px = (ss as i32) * 90 / 100;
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
        let side = size as i32;
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: side,
                biHeight: -side,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut core::ffi::c_void = core::ptr::null_mut();
        let color = CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits, None, 0)?;
        let dst = std::slice::from_raw_parts_mut(bits.cast::<u32>(), size * size);
        for y in 0..size {
            for x in 0..size {
                let mut sum = 0u32;
                for dy in 0..2 {
                    for dx in 0..2 {
                        sum += src[(y * 2 + dy) * ss + (x * 2 + dx)] & 0xFF;
                    }
                }
                let alpha = (sum / 4).min(255);
                let channel = ink * alpha / 255;
                dst[y * size + x] = (alpha << 24) | (channel << 16) | (channel << 8) | channel;
            }
        }
        let _ = DeleteObject(dib_ss.into());
        let stride = size.div_ceil(16) * 2;
        let zero_mask = vec![0u8; stride * size];
        let mono = CreateBitmap(side, side, 1, 1, Some(zero_mask.as_ptr().cast()));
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

/// 16pt 换成当前 DPI 下的像素，取不小于它的最近一档。
fn pick_size() -> usize {
    let dpi = unsafe { GetDpiForSystem() }.max(96) as usize;
    let px = 16 * dpi / 96;
    SIZES
        .iter()
        .position(|&s| s >= px)
        .unwrap_or(SIZES.len() - 1)
}

/// 任务栏浅色（`SystemUsesLightTheme = 1`）画黑字，深色画白字；读不到按深色。注册输入法图标时也按它挑深浅版。
pub(crate) fn taskbar_is_light() -> bool {
    windows_registry::CURRENT_USER
        .open(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        .and_then(|key| key.get_u32("SystemUsesLightTheme"))
        .is_ok_and(|value| value == 1)
}
