use windows::Win32::Foundation::COLORREF;
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::{
    GetTextExtentPoint32W, HDC, HFONT, SelectObject, SetTextColor, TextOutW,
};

thread_local! {
    static UTF16_SCRATCH: std::cell::RefCell<Vec<u16>> = std::cell::RefCell::new(Vec::with_capacity(128));
}

/// 画一段文字，`(x, y)` 是左上角，返回宽度。调用方先 `SetBkMode(TRANSPARENT)`。
pub(crate) fn draw_text(hdc: HDC, font: HFONT, color: COLORREF, x: i32, y: i32, text: &str) -> i32 {
    UTF16_SCRATCH.with(|buf| {
        let mut utf16 = buf.borrow_mut();
        utf16.clear();
        utf16.extend(text.encode_utf16());
        let mut size = SIZE::default();
        unsafe {
            SelectObject(hdc, font.into());
            SetTextColor(hdc, color);
            let _ = TextOutW(hdc, x, y, &utf16);
            let _ = GetTextExtentPoint32W(hdc, &utf16, &mut size);
        }
        size.cx
    })
}

pub(crate) fn measure(hdc: HDC, font: HFONT, text: &str) -> SIZE {
    UTF16_SCRATCH.with(|buf| {
        let mut utf16 = buf.borrow_mut();
        utf16.clear();
        utf16.extend(text.encode_utf16());
        let mut size = SIZE::default();
        unsafe {
            SelectObject(hdc, font.into());
            let _ = GetTextExtentPoint32W(hdc, &utf16, &mut size);
        }
        size
    })
}

pub(super) fn line_height(hdc: HDC, font: HFONT) -> i32 {
    measure(hdc, font, "x").cy
}
