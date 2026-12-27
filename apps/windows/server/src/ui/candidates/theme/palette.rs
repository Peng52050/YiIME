//! 浅色 / 深色配色。

use windows::Win32::Foundation::COLORREF;

use super::rgb;

/// 浅色 / 深色各一套。
pub(super) struct Palette {
    pub(super) text_color: COLORREF,
    pub(super) gloss_color: COLORREF,
    pub(super) pos_color: COLORREF,
    pub(super) fresh_color: COLORREF,
    pub(super) index_color: COLORREF,
    pub(super) cloud_color: COLORREF,
    pub(super) background: COLORREF,
    pub(super) highlight: COLORREF,
}

impl Palette {
    /// 贴近 mac light：label / secondary / tertiary label、systemOrange、systemTeal。
    /// `WBR.7` / `U02`：校准序号色对比度至普通与选中底色均 `>= 4.5:1`。
    pub(super) fn light() -> Self {
        Self {
            text_color: rgb(0x1d, 0x1d, 0x1f),
            gloss_color: rgb(0x52, 0x52, 0x58),
            pos_color: rgb(0x59, 0x62, 0x70),
            fresh_color: rgb(0x9a, 0x4b, 0x00),
            index_color: rgb(0x49, 0x59, 0x72),
            cloud_color: rgb(0x0b, 0x66, 0x80),
            background: rgb(0xf8, 0xf8, 0xf8),
            // sRGB(0,0.48,1.0) @16% 叠在浅背景上。
            highlight: rgb(0xcf, 0xe4, 0xf9),
        }
    }

    /// 贴近 mac dark（`WBR.7` / `U02`：序号与辅助文字在深底/高亮底均 `>= 4.5:1`）。
    pub(super) fn dark() -> Self {
        Self {
            text_color: rgb(0xf5, 0xf5, 0xf7),
            gloss_color: rgb(0xc2, 0xc6, 0xd0),
            pos_color: rgb(0xb8, 0xc0, 0xce),
            fresh_color: rgb(0xff, 0xb3, 0x40),
            index_color: rgb(0xc4, 0xce, 0xdf),
            cloud_color: rgb(0x5e, 0xd4, 0xec),
            background: rgb(0x2a, 0x2a, 0x2c),
            // 深背景上按约 28% 预混才够醒目。
            highlight: rgb(0x2f, 0x4d, 0x72),
        }
    }
}
