//! 原样上屏免纠记忆表（`learning_typo.txt`）：
//! 当候选窗展示过纠错结果、而用户仍按回车原样上屏原始按键串时，记录该串（上限 2048 条，FIFO 淘汰），
//! 避免后续反复对同一个专有名词、缩写或个人习惯词做误纠。

use std::collections::VecDeque;
use std::fs;
use std::path::Path;

/// 最大记忆条数（超出时从最早一条开始淘汰）。
pub const MAX_TYPO_SUPPRESSIONS: usize = 2048;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct TypoSuppressions {
    order: VecDeque<String>,
}

impl TypoSuppressions {
    pub fn load(path: &Path) -> Self {
        let Ok(content) = fs::read_to_string(path) else {
            return Self::default();
        };
        let mut store = Self::default();
        for line in content.lines() {
            let trimmed = line.trim();
            if let Some(code) = trimmed.strip_prefix("s ") {
                store.suppress(code);
            }
        }
        store
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut out = String::with_capacity(self.order.len() * 12);
        for code in &self.order {
            out.push_str("s ");
            out.push_str(code);
            out.push('\n');
        }
        let tmp = path.with_extension("txt.tmp");
        fs::write(&tmp, out)?;
        fs::rename(&tmp, path)
    }

    /// 记录一串不再自动纠错的原始按键（大小写归一化为小写）。
    pub fn suppress(&mut self, raw: &str) {
        let key = raw.trim().to_ascii_lowercase();
        if key.is_empty() || key.len() > 64 {
            return;
        }
        if let Some(pos) = self.order.iter().position(|existing| existing == &key) {
            self.order.remove(pos);
        }
        self.order.push_back(key);
        while self.order.len() > MAX_TYPO_SUPPRESSIONS {
            self.order.pop_front();
        }
    }

    /// 若紧接上屏按退格撤销，移除该条记忆。
    pub fn unsuppress(&mut self, raw: &str) {
        let key = raw.trim().to_ascii_lowercase();
        if let Some(pos) = self.order.iter().position(|existing| existing == &key) {
            self.order.remove(pos);
        }
    }

    /// 当前输入是否已被用户标记为原样免纠。
    pub fn is_suppressed(&self, raw: &str) -> bool {
        let key = raw.trim().to_ascii_lowercase();
        self.order.iter().any(|existing| existing == &key)
    }

    pub fn len(&self) -> usize {
        self.order.len()
    }

    pub fn is_empty(&self) -> bool {
        self.order.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suppresses_unsuppresses_and_evicts_fifo() {
        let mut store = TypoSuppressions::default();
        store.suppress("Teh");
        assert!(store.is_suppressed("teh"));
        assert!(!store.is_suppressed("tehs"));
        store.unsuppress("TEH");
        assert!(!store.is_suppressed("teh"));

        for i in 0..(MAX_TYPO_SUPPRESSIONS + 5) {
            store.suppress(&format!("k{i}"));
        }
        assert_eq!(store.len(), MAX_TYPO_SUPPRESSIONS);
        assert!(!store.is_suppressed("k0"));
        assert!(store.is_suppressed(&format!("k{}", MAX_TYPO_SUPPRESSIONS + 4)));
    }
}
