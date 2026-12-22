//! 私密输入：密码框、浏览器无痕窗口这类应用声明「别记」的地方。壳判定（macOS 的 Secure Input 直接不组句；
//! Windows 的 `KEYBOARD_DISABLED` compartment 同样不组句，`IS_PRIVATE` / 密码类输入范围则照常组句但走这里），
//! Core 这一侧：不学习、不记输入日志、不发云端（联想 / 翻译 / 释义兜底）；排序仍用已有的个人数据。

pub use yiime_ipc::protocol::InputPrivacy;

use super::Engine;

impl Engine {
    /// 设置三级输入框隐私状态（兼容 [`Self::set_private`]：`true` 对应 `Password`，`false` 对应 `Standard`）。
    pub fn set_privacy(&mut self, level: InputPrivacy) {
        let background_private = level.mutes_background();
        let unchanged = self.privacy == level && self.private == background_private;
        if unchanged {
            return;
        }
        if level == InputPrivacy::Password {
            self.cancel_making_word();
        }
        if self.private != background_private {
            self.ding_42_selection = None;
            self.aux_code = None;
            self.phrase_aux = None;
            // 注：不在此处清空 `active_rime_choices` 与 `composition`——Windows TSF 在组句首帧先以
            // 保守隐私级别 `Incognito` 发键，1ms 后在 `DoEditSession` 读到普通输入框再上报 `Standard`；
            // 真正的隐私边界丢弃统一由 `discard_input()` 与 `swap_session()` 执行。
            self.delimiter_single_first = false;
            self.cancel_rescoring();
            self.private = background_private;
            self.chain.reset();
            self.learner.set_private(background_private);
            self.logger.set_muted(background_private);
            if background_private {
                // 在飞的云结果不能再显示，前文也不能留
                self.cancel_prediction();
                self.rescoring_before = None;
                self.examples.clear();
            }
        }
        self.privacy = level;
    }

    pub fn privacy(&self) -> InputPrivacy {
        self.privacy
    }

    /// 进入 / 离开私密输入。壳在焦点落到私密输入框（或离开它）时调；跨会话切换焦点时按各会话的状态重设。
    /// 此方法只设置写入开关，不清组句；已确认的隐私能力边界应先调用 [`Self::discard_input`]，
    /// 避免私密缓存被普通输入继续使用。恢复另一个独立会话时不需要丢弃该会话的输入。
    pub fn set_private(&mut self, private: bool) {
        self.set_privacy(if private {
            InputPrivacy::Password
        } else {
            InputPrivacy::Standard
        });
    }

    pub fn is_private(&self) -> bool {
        self.private
    }
}

#[cfg(test)]
mod rime_privacy_tests {
    use super::*;
    use yiime_dictionary::Dictionary;

    #[test]
    fn first_frame_incognito_to_standard_preserves_rime_choices() {
        let mut engine = Engine::new(Dictionary::default());
        engine.set_rime_punctuation("full_shape:\n  '[': ['〔〕', '【】']\n");
        engine.set_privacy(InputPrivacy::Incognito);
        assert!(engine.begin_rime_choices('[', true, false));
        assert!(engine.in_rime_choices());
        // 模拟 Windows TSF 首帧异步编辑会话上报普通输入框 Standard
        engine.set_privacy(InputPrivacy::Standard);
        assert!(engine.in_rime_choices());
        let q = engine.query().unwrap();
        assert_eq!(
            q.candidates.items.first().map(|c| c.text.as_str()),
            Some("〔〕")
        );
        assert_eq!(engine.commit(&q.candidates.items[0]), "〔〕");
        assert!(!engine.in_rime_choices());
    }
}
