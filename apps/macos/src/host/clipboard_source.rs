//! 系统剪贴板 → v 模式的 `cb` 参数。
//!
//! 只在参数里真的打了 `cb` 时才读一次（判定在 `shortcut::clipboard::substitute`），
//! 读不到文本或内容过长时当作没有，`cb` 退化成普通参数。

use objc2_app_kit::{NSPasteboard, NSPasteboardTypeString};
use yiime_core::shortcut::clipboard::Source;

/// 太长的内容不读：`cb` 是往候选里放文本，几十万字的剪贴板没有意义，也拖慢一次上屏。
const MAX_CHARS: usize = 4096;

/// 读取 macOS 系统剪贴板里的纯文本。
pub struct SystemClipboard;

impl Source for SystemClipboard {
    fn text(&self) -> Option<String> {
        let pasteboard = NSPasteboard::generalPasteboard();
        // SAFETY: NSPasteboardTypeString 是 AppKit 导出的只读常量。
        let text = pasteboard
            .stringForType(unsafe { NSPasteboardTypeString })?
            .to_string();
        if text.is_empty() || text.chars().count() > MAX_CHARS {
            return None;
        }
        Some(text)
    }
}
