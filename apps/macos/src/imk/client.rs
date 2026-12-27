//! 对 IMK 客户端对象（实现 `IMKTextInput` 协议的代理）的薄封装。
//!
//! objc2-input-method-kit 没有为 IMKTextInput 生成绑定，这里用 `msg_send!` 直接发消息。

use std::cell::{Cell, RefCell};

use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{NSColor, NSUnderlineColorAttributeName, NSUnderlineStyleAttributeName};
use objc2_foundation::{
    NSAttributedString, NSDictionary, NSNotFound, NSNumber, NSRange, NSRect, NSString,
};
use yiime_core::SurroundingText;

use super::marked_text::{MarkedAction, MarkedTextBoundary};

/// `{NSNotFound, 0}`：不替换任何已有文本，插到当前位置。
const NO_REPLACEMENT: NSRange = NSRange::new(NSNotFound as usize, 0);

thread_local! {
    /// 上次 [`take_inserted`] 以来交给应用的字数，组句结束的日志用（见 `host::CompositionTrace`）。
    static INSERTED: Cell<usize> = const { Cell::new(0) };
    /// 当前活跃会话的 marked text 边界镜像（去重 + 防止 insertText 后多余清屏 + UTF-16 光标钳制）。
    static MARKED_BOUNDARY: RefCell<MarkedTextBoundary> = RefCell::new(MarkedTextBoundary::default());
}

/// 会话激活 / 失焦或切换宿主时重置 marked text 边界状态，避免跨应用状态污染。
pub fn reset_marked_text_boundary() {
    MARKED_BOUNDARY.with(|boundary| boundary.borrow_mut().reset());
}

/// 取走并清零上屏字数。
pub fn take_inserted() -> usize {
    INSERTED.with(|inserted| inserted.replace(0))
}

#[derive(Clone, Copy)]
pub struct TextClient<'a> {
    /// IMK 传进来的 `sender`。
    object: &'a AnyObject,
}

impl<'a> TextClient<'a> {
    pub fn new(object: &'a AnyObject) -> Self {
        Self { object }
    }

    /// 设置 marked text（未上屏文本），光标放在第 `cursor` 个 Unicode 字符处（内部转换为 UTF-16 码元）。空串等于清除。
    /// 经 [`MarkedTextBoundary`] 过滤冗余更新与 `insertText` 后的重复清屏，避免 Safari / Chrome / VS Code 误提交。
    pub fn set_marked_text(&self, text: &str, cursor: usize) {
        let MarkedAction::Send { cursor_utf16 } =
            MARKED_BOUNDARY.with(|boundary| boundary.borrow_mut().decide_set_marked(text, cursor))
        else {
            return;
        };
        let string = NSString::from_str(text);
        let cursor = NSRange::new(cursor_utf16, 0);
        unsafe {
            let style = NSNumber::new_i32(0);
            // 显式提供预编辑样式；宿主仍可能绘制自己的组句下划线。
            let color = NSColor::colorWithDeviceRed_green_blue_alpha(0.0, 0.0, 0.0, 0.0);
            let attributes = NSDictionary::from_slices(
                &[NSUnderlineStyleAttributeName, NSUnderlineColorAttributeName],
                &[&*style as &AnyObject, &*color],
            );
            let marked = NSAttributedString::new_with_attributes(&string, &attributes);
            let _: () = msg_send![
                self.object,
                setMarkedText: &*marked,
                selectionRange: cursor,
                replacementRange: NO_REPLACEMENT
            ];
        }
    }

    /// 上屏。空串跳过，非空串会同步清除 marked text 边界镜像。
    pub fn insert_text(&self, text: &str) {
        if !MARKED_BOUNDARY.with(|boundary| boundary.borrow_mut().decide_insert(text)) {
            return;
        }
        INSERTED.with(|inserted| inserted.set(inserted.get() + text.chars().count()));
        let string = NSString::from_str(text);
        unsafe {
            let _: () =
                msg_send![self.object, insertText: &*string, replacementRange: NO_REPLACEMENT];
        }
    }

    /// 应用里当前选中的文字与它的范围（翻译用）。没有选区、应用不支持读文本、超过 `max_chars` 个字符都返回 `None`。
    pub fn selected_text(&self, max_chars: usize) -> Option<(String, NSRange)> {
        let selected: NSRange = unsafe { msg_send![self.object, selectedRange] };
        if selected.location == NSNotFound as usize
            || selected.length == 0
            || selected.length > max_chars
        {
            return None;
        }
        let text: Option<Retained<NSAttributedString>> =
            unsafe { msg_send![self.object, attributedSubstringFromRange: selected] };
        let text = text?.string().to_string();
        (!text.trim().is_empty()).then_some((text, selected))
    }

    /// 用 `text` 替换应用里 `range` 那段文字（翻译结果替换选区）。
    pub fn replace_range(&self, text: &str, range: NSRange) {
        let string = NSString::from_str(text);
        unsafe {
            let _: () = msg_send![self.object, insertText: &*string, replacementRange: range];
        }
    }

    /// 读光标附近的文本给联想当上下文：marked text 之前 `before` 个字符、之后 `after` 个字符。
    /// 应用不支持 `attributedSubstringFromRange:`（不少 Electron / 终端）时返回 `None`，由 Core 退回本地历史。
    pub fn surrounding_text(&self, before: usize, after: usize) -> Option<SurroundingText> {
        let (length, selected, marked): (usize, NSRange, NSRange) = unsafe {
            (
                msg_send![self.object, length],
                msg_send![self.object, selectedRange],
                msg_send![self.object, markedRange],
            )
        };
        if selected.location == NSNotFound as usize || length == 0 {
            return None;
        }
        // 组句中光标在 marked text 里；上下文以 marked text 为界
        let (start, end) = if marked.location == NSNotFound as usize {
            (selected.location, selected.location + selected.length)
        } else {
            (marked.location, marked.location + marked.length)
        };
        let start = start.min(length);
        let end = end.min(length);
        let before_range = NSRange::new(
            start.saturating_sub(before),
            start - start.saturating_sub(before),
        );
        let after_range = NSRange::new(end, after.min(length - end));
        let read = |range: NSRange| -> Option<String> {
            if range.length == 0 {
                return Some(String::new());
            }
            let text: Option<Retained<NSAttributedString>> =
                unsafe { msg_send![self.object, attributedSubstringFromRange: range] };
            text.map(|t| t.string().to_string())
        };
        Some(SurroundingText {
            before: read(before_range)?,
            after: read(after_range)?,
        })
    }

    /// 探测无 Marked Text 时光标紧前方的一个 Unicode 字符，供 `auto_space` 与 `english_punct_after_alnum`
    /// 感知 ABC 切回或移动光标后的上下文（对齐 Hime `syncContextChar`）。
    /// - 返回 `None`：宿主不支持可靠文档读取（如终端、微信），调用方应保留 Rust 侧会话历史不变；
    /// - 返回 `Some(None)`：宿主确认光标位于非空文档起点（无前文）；
    /// - 返回 `Some(Some(ch))`：宿主确认光标前一个字符为 `ch`。
    pub fn context_char_before_caret(&self) -> Option<Option<char>> {
        let (marked, selected): (NSRange, NSRange) = unsafe {
            (
                msg_send![self.object, markedRange],
                msg_send![self.object, selectedRange],
            )
        };
        if marked.location != NSNotFound as usize && marked.length > 0 {
            return None;
        }
        if selected.location == NSNotFound as usize {
            return None;
        }
        if selected.location == 0 {
            let doc_len: usize = unsafe { msg_send![self.object, length] };
            return (doc_len != NSNotFound as usize && doc_len > 0).then_some(None);
        }
        // 取最多 2 个 UTF-16 码元，确保增补平面字符（如扩展区汉字 / emoji）不从代理对中间截断。
        let probe_len = selected.location.min(2);
        let range = NSRange::new(selected.location - probe_len, probe_len);
        let text: Option<Retained<NSAttributedString>> =
            unsafe { msg_send![self.object, attributedSubstringFromRange: range] };
        let ch = text?.string().to_string().chars().last()?;
        Some(Some(ch))
    }

    /// 正在输入的应用的 bundle identifier（`com.apple.Terminal`），按应用改行为用；应用没给返回 `None`。
    pub fn bundle_identifier(&self) -> Option<String> {
        let bundle: Option<Retained<NSString>> =
            unsafe { msg_send![self.object, bundleIdentifier] };
        bundle.map(|b| b.to_string()).filter(|b| !b.is_empty())
    }

    /// 光标（marked text 起点）所在行在屏幕坐标系里的矩形，用来定位候选窗口。
    ///
    /// 按与 Hime macOS 端一致的三级回退取可用矩形：
    /// 1. `attributesForCharacterIndex:0 lineHeightRectangle:`（IMKit 标准定位接口，锚定组字起点，窗口不随打字横跳）；
    /// 2. `markedRange` 末尾与起点 `firstRectForCharacterRange:`；
    /// 3. `selectedRange` 的 `firstRectForCharacterRange:`。
    ///
    /// 丢弃 Chromium/Electron 偶发返回的未初始化异常值（NaN、负高、数十万坐标）；全部不可用时返回零矩形。
    pub fn caret_rect(&self) -> NSRect {
        let mut rect = NSRect::ZERO;
        unsafe {
            let _: Option<Retained<NSDictionary>> = msg_send![self.object, attributesForCharacterIndex: 0usize, lineHeightRectangle: &mut rect];
        }
        if is_usable_caret_rect(rect) {
            return rect;
        }
        let marked: NSRange = unsafe { msg_send![self.object, markedRange] };
        if marked.location != NSNotFound as usize {
            let end = NSRange::new(marked.location.saturating_add(marked.length), 0);
            let rect = self.first_rect(end);
            if is_usable_caret_rect(rect) {
                return rect;
            }
            let head = self.first_rect(marked);
            if is_usable_caret_rect(head) {
                return head;
            }
        }
        let selected: NSRange = unsafe { msg_send![self.object, selectedRange] };
        if selected.location != NSNotFound as usize {
            let rect = self.first_rect(selected);
            if is_usable_caret_rect(rect) {
                return rect;
            }
        }
        NSRect::ZERO
    }

    fn first_rect(&self, range: NSRange) -> NSRect {
        unsafe {
            msg_send![
                self.object,
                firstRectForCharacterRange: range,
                actualRange: std::ptr::null_mut::<NSRange>()
            ]
        }
    }
}

/// 校验宿主返回的光标行矩形：坐标和尺寸必须有限、行高至少 1pt、且落在合理屏幕量级内。
pub(crate) fn is_usable_caret_rect(rect: NSRect) -> bool {
    rect.origin.x.is_finite()
        && rect.origin.y.is_finite()
        && rect.size.width.is_finite()
        && rect.size.height.is_finite()
        && rect.size.height >= 1.0
        && rect.origin.x.abs() < 100_000.0
        && rect.origin.y.abs() < 100_000.0
}

#[cfg(test)]
mod tests {
    use objc2_foundation::{NSPoint, NSRect, NSSize};

    use super::is_usable_caret_rect;

    #[test]
    fn usable_caret_rect_rejects_zero_nan_negative_and_chromium_garbage() {
        assert!(!is_usable_caret_rect(NSRect::ZERO));
        assert!(!is_usable_caret_rect(NSRect::new(
            NSPoint::new(100.0, 200.0),
            NSSize::new(2.0, 0.0),
        )));
        assert!(!is_usable_caret_rect(NSRect::new(
            NSPoint::new(100.0, 200.0),
            NSSize::new(2.0, -18.0),
        )));
        assert!(!is_usable_caret_rect(NSRect::new(
            NSPoint::new(f64::NAN, 200.0),
            NSSize::new(2.0, 18.0),
        )));
        assert!(!is_usable_caret_rect(NSRect::new(
            NSPoint::new(0.0, 500_000.0),
            NSSize::new(1.0, 18.0),
        )));
        assert!(is_usable_caret_rect(NSRect::new(
            NSPoint::new(-1200.0, 420.0),
            NSSize::new(0.0, 18.0),
        )));
    }
}
