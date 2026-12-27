//! 受控宿主（Safari / Chrome / VS Code 等）`setMarkedText` / `insertText` 边界状态机。
//!
//! 解决三类跨宿主已知缺陷：
//! 1. 重复下发相同的 `(text, cursor_utf16)` 触发冗余 DOM `compositionupdate`；
//! 2. `insertText` 已由宿主原子消费 marked text 后，紧跟的 `setMarkedText("", 0)` 或空闲态清屏引发重复/提前提交；
//! 3. `NSString` 的 `selectionRange` 按 UTF-16 码元计位而非 Unicode 标量数，含增补平面字符（emoji / 扩展区汉字）时
//!    若直接用 `chars().count()` 会导致光标偏移或落入代理对中间。

/// `setMarkedText` 的边界判定结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MarkedAction {
    /// 与宿主当前状态一致，跳过本次 IPC 以避免副作用。
    Skip,
    /// 向宿主下发 marked text，光标已按 UTF-16 码元边界钳制。
    Send { cursor_utf16: usize },
}

/// 将 Unicode 标量下标转换为安全的 UTF-16 码元偏移（不会切在代理对中间）。
pub(crate) fn utf16_cursor(text: &str, char_cursor: usize) -> usize {
    let mut utf16 = 0usize;
    for (idx, ch) in text.chars().enumerate() {
        if idx >= char_cursor {
            break;
        }
        utf16 += ch.len_utf16();
    }
    utf16
}

/// 单个活跃输入会话上的 marked text 镜像状态。
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct MarkedTextBoundary {
    active: bool,
    last_text: String,
    last_cursor_utf16: usize,
}

impl MarkedTextBoundary {
    pub(crate) fn decide_set_marked(&mut self, text: &str, char_cursor: usize) -> MarkedAction {
        if text.is_empty() {
            if !self.active {
                return MarkedAction::Skip;
            }
            self.active = false;
            self.last_text.clear();
            self.last_cursor_utf16 = 0;
            return MarkedAction::Send { cursor_utf16: 0 };
        }
        let cursor_utf16 = utf16_cursor(text, char_cursor);
        if self.active && self.last_text == text && self.last_cursor_utf16 == cursor_utf16 {
            return MarkedAction::Skip;
        }
        self.active = true;
        self.last_text.clear();
        self.last_text.push_str(text);
        self.last_cursor_utf16 = cursor_utf16;
        MarkedAction::Send { cursor_utf16 }
    }

    /// 判定是否向宿主发送 `insertText`。空串一律跳过；非空串会按 IMK 契约原子清除当前 marked text。
    pub(crate) fn decide_insert(&mut self, text: &str) -> bool {
        if text.is_empty() {
            return false;
        }
        self.active = false;
        self.last_text.clear();
        self.last_cursor_utf16 = 0;
        true
    }

    /// 会话激活 / 失焦或切换应用时重置镜像，防止跨宿主状态串扰。
    pub(crate) fn reset(&mut self) {
        self.active = false;
        self.last_text.clear();
        self.last_cursor_utf16 = 0;
    }

    #[cfg(test)]
    pub(crate) fn is_active(&self) -> bool {
        self.active
    }
}

#[cfg(test)]
mod tests {
    use super::{MarkedAction, MarkedTextBoundary, utf16_cursor};

    #[test]
    fn safari_chrome_vscode_dedupes_updates_and_skips_clear_after_insert() {
        let mut boundary = MarkedTextBoundary::default();
        // 空闲态清屏直接跳过，避免 WebKit/Electron 收到无意义 composition 事件
        assert_eq!(boundary.decide_set_marked("", 0), MarkedAction::Skip);

        assert_eq!(
            boundary.decide_set_marked("jian", 4),
            MarkedAction::Send { cursor_utf16: 4 }
        );
        // 相同内容与光标不重复发 compositionupdate
        assert_eq!(boundary.decide_set_marked("jian", 4), MarkedAction::Skip);
        // 光标变化时正常发送
        assert_eq!(
            boundary.decide_set_marked("jian", 2),
            MarkedAction::Send { cursor_utf16: 2 }
        );

        // insertText 原子消费 marked text 后，紧跟的 setMarkedText("", 0) 不再重复发送
        assert!(boundary.decide_insert("建"));
        assert!(!boundary.is_active());
        assert_eq!(boundary.decide_set_marked("", 0), MarkedAction::Skip);
    }

    #[test]
    fn empty_insert_and_double_commit_are_suppressed() {
        let mut boundary = MarkedTextBoundary::default();
        assert_eq!(
            boundary.decide_set_marked("ying", 4),
            MarkedAction::Send { cursor_utf16: 4 }
        );
        assert!(!boundary.decide_insert(""));
        assert!(boundary.is_active());

        assert!(boundary.decide_insert("应"));
        assert!(!boundary.decide_insert(""));
        assert_eq!(boundary.decide_set_marked("", 0), MarkedAction::Skip);
    }

    #[test]
    fn hidden_zero_width_marked_text_dedupes_and_clears_on_cancel() {
        let mut boundary = MarkedTextBoundary::default();
        let hidden = "\u{200B}";
        assert_eq!(
            boundary.decide_set_marked(hidden, 0),
            MarkedAction::Send { cursor_utf16: 0 }
        );
        assert_eq!(boundary.decide_set_marked(hidden, 0), MarkedAction::Skip);
        // 用户按 Esc 取消未调用 insertText，此时必须下发一次空串清掉宿主零宽占位
        assert_eq!(
            boundary.decide_set_marked("", 0),
            MarkedAction::Send { cursor_utf16: 0 }
        );
        assert_eq!(boundary.decide_set_marked("", 0), MarkedAction::Skip);
    }

    #[test]
    fn utf16_cursor_handles_supplementary_plane_chars_without_splitting_surrogates() {
        // '😀' 占 2 个 UTF-16 码元；'𠮷'（CJK Ext-B）占 2 个 UTF-16 码元
        let sample = "a😀𠮷b";
        assert_eq!(utf16_cursor(sample, 0), 0);
        assert_eq!(utf16_cursor(sample, 1), 1);
        assert_eq!(utf16_cursor(sample, 2), 3);
        assert_eq!(utf16_cursor(sample, 3), 5);
        assert_eq!(utf16_cursor(sample, 4), 6);
        assert_eq!(utf16_cursor(sample, 99), 6);

        let mut boundary = MarkedTextBoundary::default();
        assert_eq!(
            boundary.decide_set_marked(sample, 3),
            MarkedAction::Send { cursor_utf16: 5 }
        );
    }

    #[test]
    fn reset_isolates_state_across_app_switches() {
        let mut boundary = MarkedTextBoundary::default();
        assert_eq!(
            boundary.decide_set_marked("ni", 2),
            MarkedAction::Send { cursor_utf16: 2 }
        );
        boundary.reset();
        assert!(!boundary.is_active());
        assert_eq!(boundary.decide_set_marked("", 0), MarkedAction::Skip);
        assert_eq!(
            boundary.decide_set_marked("ni", 2),
            MarkedAction::Send { cursor_utf16: 2 }
        );
    }
}
