//! TSF 行内预编辑真实落盘账本（`WBI.1`）：
//! 仅在异步 `DoEditSession` 真正成功调用 `ITfRange::SetText` 写入宿主文档后更新 `flushed_inline_text`；
//! 非行内模式（「只在候选窗口」/「盲打」）恒为空串。
//! 用于区分「宿主强终时确实把前段文字固化在文档里」与「首键尚未落盘 / 无行内组句」，彻底消除误调 `client.commit()` 拆词上屏。

/// 记录宿主文档中当前已被 TSF 实际写入的行内组句文本。
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct DocPreeditLedger {
    flushed_inline_text: String,
}

impl DocPreeditLedger {
    pub(crate) fn flushed(&self) -> &str {
        &self.flushed_inline_text
    }

    pub(crate) fn set_flushed(&mut self, text: &str) {
        self.flushed_inline_text.clear();
        self.flushed_inline_text.push_str(text);
    }

    pub(crate) fn clear(&mut self) {
        self.flushed_inline_text.clear();
    }
}

/// 当宿主回调 `OnCompositionTerminated` 后，决定下一键是否应当保留 Server 端现有缓冲直接拼合。
/// - `flushed_inline` 为空（首键异步会话尚未落盘，或处于「只在候选窗口 / 盲打」模式），且新键为常规组字字符：
///   严禁调 `client.commit()` 强拆首键上屏，直接把新键送进 Server 拼成完整串（如 `y` + `i` -> `yi`）。
/// - 宿主已经固化了非空行内文本时，返回 `false` 走差量回收。
pub(crate) fn should_keep_server_buffer(flushed_inline: &str, is_printable_continue: bool) -> bool {
    flushed_inline.is_empty() && is_printable_continue
}

/// 计算 Server 残留缓冲相对于宿主已落盘行内文本的未落盘后缀。
pub(crate) fn unflushed_suffix(server_left: &str, flushed_inline: &str) -> Option<String> {
    if server_left.is_empty() {
        return None;
    }
    let server_count = server_left.chars().count();
    let flushed_count = flushed_inline.chars().count();
    if server_count <= flushed_count {
        return None;
    }
    let suffix: String = server_left.chars().skip(flushed_count).collect();
    (!suffix.is_empty()).then_some(suffix)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fast_yi_without_flushed_inline_keeps_server_buffer() {
        // 首键 `y` 尚未写入宿主文档（或只在候选窗口模式），紧跟 `i` 到达时绝不拆词上屏 `y`
        assert!(should_keep_server_buffer("", true));
        // 若宿主确实已把 `y` 写进文档固化为普通文本，则走差量回收路径
        assert!(!should_keep_server_buffer("y", true));
        // 功能键/命令键不保留
        assert!(!should_keep_server_buffer("", false));
    }

    #[test]
    fn unflushed_suffix_handles_window_only_and_partial_flush() {
        // 「只在候选窗口」模式：宿主未写任何行内字，`stale + commit_pending` 须补写全部未落盘文本
        assert_eq!(unflushed_suffix("yi", ""), Some("yi".to_owned()));
        // 行内已写入 `j`，Server 缓冲已有 `jia`：仅补写差量 `ia`
        assert_eq!(unflushed_suffix("jia", "j"), Some("ia".to_owned()));
        // 两者长度相等或 Server 更短：不重复插入
        assert_eq!(unflushed_suffix("j", "j"), None);
        assert_eq!(unflushed_suffix("", "j"), None);
    }
}
