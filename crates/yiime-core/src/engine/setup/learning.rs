//! 学习与五笔组词的注入、开关和只读访问。

use crate::engine::{Engine, Learner};

impl Engine {
    /// 默认隔离各应用场景的个人 n-gram；允许用户显式恢复全局合并回退。
    pub fn set_scene_global_fallback(&mut self, enabled: bool) {
        if self.learner.set_scene_global_fallback(enabled) {
            self.cancel_rescoring();
        }
    }

    /// 学习开关（`[general] learning`）：关掉后不再记词频、用户词、个人 n-gram 与敲错表，已学的照常参与排序；
    /// 私密输入是另一个独立的开关（[`Self::set_private`]）。
    pub fn set_learning(&mut self, enabled: bool) {
        if self.learner.set_disabled(!enabled) {
            self.chain.clear_code_words();
            if !enabled {
                self.cancel_making_word();
            }
        }
    }

    /// 系统词库自动调频排序开关（`[general] auto_frequency`）：
    /// 关闭后不再读取或写入历史词频/选词权重，保留手动造词、删词、个人词库与手动置顶。
    pub fn set_auto_frequency(&mut self, enabled: bool) {
        if self.learner.set_auto_frequency(enabled) {
            self.forget_span_cache();
            self.cancel_rescoring();
        }
    }

    /// 整句输入双栖总控（`[general] sentence_input`）：
    /// 开启时音码与形码均可走整句切分；关闭时音码退化为单段词组查词，形码保持即时顶功/定长流。
    pub fn set_sentence_input(&mut self, enabled: bool) {
        if self.sentence_input != enabled {
            self.sentence_input = enabled;
            self.forget_span_cache();
            self.cancel_rescoring();
        }
    }

    pub fn sentence_input(&self) -> bool {
        self.sentence_input
    }

    pub fn auto_frequency(&self) -> bool {
        self.learner.auto_frequency()
    }

    pub fn learning_enabled(&self) -> bool {
        !self.learner.learning_disabled()
    }

    pub fn auto_word_mode(&self) -> crate::AutoWordMode {
        self.auto_word_mode
    }

    /// 五笔连续上屏组词；不改变拼音学习规则、已有词与词频学习。
    pub fn set_auto_phrase(&mut self, enabled: bool, max_chars: usize) {
        let max_chars = max_chars.clamp(2, 10);
        if self.auto_phrase != enabled || self.auto_phrase_max_chars != max_chars {
            self.chain.clear_code_words();
        }
        self.auto_phrase = enabled;
        self.auto_phrase_max_chars = max_chars;
    }

    pub fn with_learner(mut self, learner: Box<dyn Learner>) -> Self {
        self.learner.replace(learner);
        self.forget_span_cache();
        self
    }

    /// 热替换学习器（用于备份恢复 / 同步完成后的 `ReloadLearning` IPC），同时作废格子缓存。
    pub fn replace_learner(&mut self, learner: Box<dyn Learner>) {
        self.learner.replace(learner);
        self.forget_span_cache();
    }

    pub fn learner(&self) -> &dyn Learner {
        self.learner.inner()
    }

    /// 拿到可变的 Learner 就当它要改：格子缓存一起作废。
    pub fn learner_mut(&mut self) -> &mut dyn Learner {
        self.forget_span_cache();
        self.learner.inner_mut()
    }
}
