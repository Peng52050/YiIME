//! 输入方案与语言的切换：九宫格与十四键、注音、双拼、五笔、繁体、日语、中英。

use std::str::FromStr;

use serde::Deserialize;
use yiime_core::nine_key::Keypad;
use yiime_core::{
    CodeInputMode, CodeScheme, ReverseSettings, RomajiComposer, ShortcodeTable, ShuangpinScheme,
    TraditionalVariant,
};
use yiime_dictionary::CodeTable;

use super::Session;
use crate::frame::Frame;
use crate::store::{find_scheme_table, load_scheme_manifest, load_scheme_shortcodes};

impl Session {
    /// 切换九宫格 / 十四键方案（`keypad` 为 `None` 是全键盘）：组句中的输入先原样上屏（各键盘的缓冲区互不通用）。
    pub fn set_nine_key(&mut self, keypad: Option<Keypad>) -> Frame {
        let raw = self.engine.take_raw();
        self.engine.set_nine_key(keypad.is_some());
        if let Some(keypad) = keypad {
            self.engine.set_keypad(keypad);
        }
        self.refresh(raw)
    }

    /// 切换注音（大千）方案：组句中的输入先原样上屏。
    pub fn set_zhuyin(&mut self, on: bool) -> Frame {
        let raw = self.engine.take_raw();
        self.engine.set_zhuyin_mode(on);
        self.refresh(raw)
    }

    /// 双拼方案（`scheme` 是 Core 的方案名，如 `xiaohe`；空串或认不出为全拼）与 preedit 写法
    /// （`raw_preedit` 显示敲的键，否则展开成全拼，同 PC 的 `shuangpin_raw_preedit`）：组句中的输入先原样上屏。
    pub fn set_shuangpin(&mut self, scheme: &str, raw_preedit: bool) -> Frame {
        let raw = self.engine.take_raw();
        self.engine
            .set_shuangpin(ShuangpinScheme::from_str(scheme).ok());
        self.engine.set_shuangpin_raw_preedit(raw_preedit);
        self.refresh(raw)
    }

    /// 五笔（86 版）开关，与 PC 的 `[general] code = "wubi86"` 同一套：`mixed` 时拼音也开着（混输，编码打全的五笔候选在前），
    /// 否则只用形码；`clear_on_empty` 同 PC 的 `[code.wubi86] clear_on_empty`（只对单用形码生效）。
    /// 组句中的输入先原样上屏。码表读不了就留在拼音，原因写日志。
    pub fn set_wubi(&mut self, on: bool, mixed: bool, clear_on_empty: bool) -> Frame {
        let raw = self.engine.take_raw();
        let scheme = if on {
            CodeTable::from_path(&self.code_table)
                .inspect_err(|error| {
                    tracing::error!(%error, path = %self.code_table.display(), "五笔码表读取失败，仍用拼音");
                })
                .map(|table| {
                    let mut scheme = CodeScheme::new(WUBI_LOG_KEY, table);
                    scheme.wubi_phrases = true;
                    scheme.clear_on_empty = clear_on_empty;
                    scheme
                })
                .ok()
        } else {
            None
        };
        self.engine.set_phonetic(scheme.is_none() || mixed);
        self.engine.set_code_scheme(scheme);
        self.refresh(raw)
    }

    /// 繁体输出开关（功能面板「繁体」）：开着按键盘设置里选的字形（台湾 / 香港 / 通用，缺省台湾）出候选。
    pub fn set_traditional(&mut self, on: bool) -> Frame {
        let variant = if on {
            self.traditional_variant
        } else {
            TraditionalVariant::Off
        };
        self.engine.set_traditional(variant);
        self.refresh(String::new())
    }

    /// 切换日语罗马音：拼音组句中的字母先原样上屏，日语缓冲区里的先上屏平假名。
    pub fn set_japanese(&mut self, on: bool) -> Frame {
        let mut commit = self.engine.take_raw();
        if let Some(kana) = self.kana.take() {
            commit.push_str(&kana.hiragana());
        }
        self.kana = on.then(RomajiComposer::default);
        self.refresh(commit)
    }

    /// 应用方案级 `[scheme.overlay]` 的引擎字段（`WBL.6` / `M-18`），避免移动端静默忽略方案覆写。
    pub fn apply_scheme_overlay_flags(&mut self, flags: &SchemeOverlayFlags) {
        if let Some(on) = flags.aux_enabled {
            self.engine.set_aux_enabled(on);
        }
        if let Some(on) = flags.auto_frequency {
            self.engine.set_auto_frequency(on);
        }
        if let Some(on) = flags.learn_records {
            self.engine.set_learning(on);
        }
        if let Some(on) = flags.sentence_input {
            self.engine.set_sentence_input(on);
        }
        if (flags.auto_commit.is_some() || flags.top.is_some())
            && let Some(code) = self.engine.code_scheme()
        {
            let auto_commit = flags.auto_commit.unwrap_or(code.auto_commit);
            let top = flags.top.unwrap_or(code.top);
            self.engine.set_code_rules(auto_commit, top);
        }
    }

    /// 应用 `[scheme.overlay]` 字段并返回刷新后的帧（供 JNI 使用）。
    pub fn apply_scheme_overlay(&mut self, flags: &SchemeOverlayFlags) -> Frame {
        self.apply_scheme_overlay_flags(flags);
        self.refresh(String::new())
    }

    /// 切换形码方案（`wubi86` / `yima` / `yima_easy` / `yima_yi` / 用户自定义 `schemes/<id>`）。
    /// 支持混输、空码清码、顶功/定长模式、方案简码与清单 `[scheme.overlay]` 字段联动。
    pub fn set_shape_scheme(
        &mut self,
        id: &str,
        mixed: bool,
        clear_on_empty: bool,
        ding_mode: &str,
    ) -> Frame {
        let raw = self.engine.take_raw();
        let trimmed = id.trim().to_ascii_lowercase();
        if trimmed.is_empty() || trimmed == "off" || trimmed == "pinyin" {
            self.engine.set_phonetic(true);
            self.engine.set_code_scheme(None);
            self.engine.set_shortcodes(ShortcodeTable::default());
            return self.refresh(raw);
        }
        let key = if trimmed == "wubi86" {
            WUBI_LOG_KEY.to_owned()
        } else {
            trimmed.clone()
        };
        let table_path = if matches!(trimmed.as_str(), "wubi86" | "wubi") {
            Some(self.code_table.clone())
        } else {
            find_scheme_table(&self.data_dir, &self.user_dir, &trimmed)
        };
        let manifest = load_scheme_manifest(&self.user_dir, &trimmed);
        let scheme = table_path.and_then(|path| {
            CodeTable::from_path(&path)
                .inspect_err(|error| {
                    tracing::error!(%error, scheme = %trimmed, path = %path.display(), "形码码表读取失败，仍用拼音");
                })
                .map(|table| {
                    let mut scheme = CodeScheme::new(key.clone(), table);
                    scheme.wubi_phrases = matches!(trimmed.as_str(), "wubi86" | "wubi")
                        || manifest.as_ref().is_some_and(|m| m.wubi_phrases);
                    scheme.clear_on_empty = clear_on_empty
                        || manifest.as_ref().is_some_and(|m| m.clear_on_empty);
                    let mode_raw = if !ding_mode.trim().is_empty() {
                        ding_mode
                    } else {
                        manifest
                            .as_ref()
                            .map(|m| m.input_mode.as_str())
                            .unwrap_or("auto")
                    };
                    scheme.set_input_mode(CodeInputMode::parse_str(mode_raw));
                    if trimmed == "yima_easy" {
                        scheme.ding_42 = true;
                    }
                    if trimmed == "yima_yi" {
                        scheme.ding_42 = true;
                        scheme.toggle_ding_mode = true;
                    }
                    scheme
                })
                .ok()
        });
        self.engine.set_phonetic(scheme.is_none() || mixed);
        self.engine.set_code_scheme(scheme);
        let shortcodes = load_scheme_shortcodes(&self.user_dir, &trimmed);
        self.engine.set_shortcodes(shortcodes);
        if let Some(m) = manifest {
            let flags = SchemeOverlayFlags {
                aux_enabled: m.aux_enabled,
                auto_frequency: m.auto_frequency,
                learn_records: m.learn_records,
                sentence_input: m.sentence_input,
                auto_commit: m.auto_commit,
                top: m.top,
            };
            self.apply_scheme_overlay_flags(&flags);
        }
        self.refresh(raw)
    }

    /// 会话内切换奕码四二顶 / 三定模式，结果写入帧 `notice`。
    pub fn toggle_ding_mode(&mut self) -> Frame {
        let notice = self
            .engine
            .toggle_ding_42_fixed3()
            .map(|(_, label)| label.to_owned())
            .unwrap_or_default();
        let mut frame = self.refresh(String::new());
        frame.notice = notice;
        frame
    }

    /// 直接装载方案简码表文本（`.txt` / `.tsv`），返回有效词条数。
    pub fn set_scheme_shortcodes(&mut self, table_text: &str) -> usize {
        let table = ShortcodeTable::parse_text(table_text);
        let count = table.len();
        self.engine.set_shortcodes(table);
        count
    }

    /// 配置辅码开关与引导键（默认 `;`，翻页键沿用 `[` / `]`）。
    pub fn set_aux_config(&mut self, enabled: bool, trigger_key: char) -> Frame {
        self.engine.set_aux_enabled(enabled);
        let key = if trigger_key.is_ascii_graphic() {
            trigger_key
        } else {
            ';'
        };
        self.engine.set_aux_code_key(key, ('[', ']'));
        self.refresh(String::new())
    }

    /// 配置单键/前缀反查设置。
    pub fn set_reverse_lookup(
        &mut self,
        enabled: bool,
        shape_prefix: &str,
        pinyin_prefix: &str,
        show_main_code: bool,
        show_toned_pinyin: bool,
    ) -> Frame {
        let settings = ReverseSettings {
            enabled,
            shape_prefix: if shape_prefix.trim().is_empty() {
                "`x".to_owned()
            } else {
                shape_prefix.trim().to_owned()
            },
            pinyin_prefix: if pinyin_prefix.trim().is_empty() {
                "z".to_owned()
            } else {
                pinyin_prefix.trim().to_owned()
            },
            show_main_code,
            show_toned_pinyin,
            ..ReverseSettings::default()
        };
        self.engine.set_reverse_settings(settings);
        self.refresh(String::new())
    }

    /// 中 / 英切换：组句中的字母先原样上屏。
    pub fn set_english_mode(&mut self, on: bool) -> Frame {
        let raw = self.engine.take_raw();
        self.engine.set_english_mode(on);
        self.refresh(raw)
    }
}

/// Android 侧方案级 `[scheme.overlay]` 引擎参数子集（与 `yiime_platform::SchemeOverlay` 对齐，不引入额外平台依赖）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct SchemeOverlayFlags {
    pub aux_enabled: Option<bool>,
    pub auto_frequency: Option<bool>,
    pub learn_records: Option<bool>,
    pub sentence_input: Option<bool>,
    pub auto_commit: Option<bool>,
    pub top: Option<bool>,
}

/// 输入日志里五笔的方案键，与 PC 的随包 86 五笔一致（回放靠它认出形码）。
const WUBI_LOG_KEY: &str = "wubi";

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use yiime_core::Engine;
    use yiime_core::dictionary::Dictionary;

    use super::*;

    fn test_session() -> Session {
        let dict = Dictionary::parse("你\tni\t9000\n好\thao\t8000\n").unwrap();
        Session::new(
            Engine::new(dict),
            PathBuf::new(),
            PathBuf::new(),
            PathBuf::new(),
        )
    }

    #[test]
    fn overlay_flags_apply_and_parse_from_json() {
        let mut session = test_session();
        let flags: SchemeOverlayFlags = serde_json::from_str(
            r#"{"aux_enabled":false,"auto_frequency":true,"learn_records":false,"sentence_input":false,"auto_commit":true,"top":true}"#,
        )
        .unwrap();
        session.apply_scheme_overlay_flags(&flags);
        assert!(session.engine.auto_frequency());
        assert!(!session.engine.learning_enabled());
        assert!(!session.engine.sentence_input());
    }

    #[test]
    fn aux_reverse_and_shortcodes_configure_engine() {
        let mut session = test_session();
        session.set_aux_config(false, '/');
        assert_eq!(session.engine.aux_code_key(), '/');
        session.set_aux_config(true, ';');
        assert_eq!(session.engine.aux_code_key(), ';');

        let loaded = session.set_scheme_shortcodes("a\t啊\nb\t不\n");
        assert_eq!(loaded, 2);

        let frame = session.set_reverse_lookup(true, "`x", "z", true, true);
        assert!(frame.commit.is_empty());
    }

    #[test]
    fn set_shape_scheme_loads_custom_table_and_clears_when_off() {
        let dir = std::env::temp_dir().join(format!("yiime-android-ss-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let scheme_dir = dir.join("schemes/demo");
        std::fs::create_dir_all(&scheme_dir).unwrap();
        std::fs::write(scheme_dir.join("table.tsv"), "我\tq\n你\tw\n").unwrap();
        std::fs::write(scheme_dir.join("shortcodes.tsv"), "z\t在\n").unwrap();
        std::fs::write(
            scheme_dir.join("scheme.json"),
            r#"{"id":"demo","name":"Demo","input_mode":"fixed_3","table_file":"table.tsv","aux_enabled":false,"learn_records":false}"#,
        )
        .unwrap();

        let dict = Dictionary::parse("你\tni\t9000\n").unwrap();
        let mut session = Session::new(Engine::new(dict), PathBuf::new(), PathBuf::new(), dir);
        let frame = session.set_shape_scheme("demo", false, true, "");
        assert!(frame.commit.is_empty());
        assert!(session.engine.code_scheme().is_some());
        assert!(!session.engine.learning_enabled());

        session.set_shape_scheme("off", false, false, "");
        assert!(session.engine.code_scheme().is_none());
    }
}
