use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum IndicatorCommand {
    TogglePunctuation,
    ToggleStatusBar,
    OpenSettings,
    OpenLegacySettings,
    OpenDownload,
    OpenSymbolPanel,
    ShowMenu { x: i32, y: i32 },
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct IndicatorState {
    pub full_width_punctuation: bool,
    pub english_full_width_punctuation: bool,
    pub status_bar: bool,
    pub update_available: bool,
    pub symbol_panel: bool,
    /// 当前中文方案短标 UTF-8（定长 `Copy` 兼容，如 `"逸"`/`"易"`/`"奕"`/`"繁"`/`"粵"`；空串按 `"逸"`）。
    pub badge_utf8: [u8; 16],
    pub badge_len: u8,
}

impl IndicatorState {
    /// 设置中文态动态徽章短标（自动按 UTF-8 字符边界截断至 ≤ 16 字节）。
    pub fn set_badge(&mut self, text: &str) {
        self.badge_utf8 = [0u8; 16];
        let mut len = 0usize;
        for ch in text.trim().chars() {
            let n = ch.len_utf8();
            if len + n > self.badge_utf8.len() {
                break;
            }
            ch.encode_utf8(&mut self.badge_utf8[len..]);
            len += n;
        }
        self.badge_len = len as u8;
    }

    /// 读取中文态动态徽章短标，为空时回退 `"逸"`。
    pub fn badge(&self) -> &str {
        let len = (self.badge_len as usize).min(self.badge_utf8.len());
        if len == 0 {
            return "逸";
        }
        core::str::from_utf8(&self.badge_utf8[..len]).unwrap_or("逸")
    }
}
