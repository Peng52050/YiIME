use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::protocol::{KeyEvent, KeyModifiers};

use super::modifiers::Modifiers;

/// 修饰键 + 一个字母键的组合，配置里写成 `control+option+t`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct KeyCombo {
    pub modifiers: Modifiers,
    pub key: char,
}

impl KeyCombo {
    pub const KEY_TAB: char = '\t';
    pub const KEY_ESCAPE: char = '\x1b';
    pub const KEY_F1: char = '\u{E001}';
    pub const KEY_F2: char = '\u{E002}';
    pub const KEY_F3: char = '\u{E003}';
    pub const KEY_F4: char = '\u{E004}';
    pub const KEY_F5: char = '\u{E005}';
    pub const KEY_F6: char = '\u{E006}';
    pub const KEY_F7: char = '\u{E007}';
    pub const KEY_F8: char = '\u{E008}';
    pub const KEY_F9: char = '\u{E009}';
    pub const KEY_F10: char = '\u{E00A}';
    pub const KEY_F11: char = '\u{E00B}';
    pub const KEY_F12: char = '\u{E00C}';
    pub const KEY_HOME: char = '\u{E010}';
    pub const KEY_END: char = '\u{E011}';
    pub const KEY_PAGE_UP: char = '\u{E012}';
    pub const KEY_PAGE_DOWN: char = '\u{E013}';
    pub const KEY_UP: char = '\u{E014}';
    pub const KEY_DOWN: char = '\u{E015}';
    pub const KEY_LEFT: char = '\u{E016}';
    pub const KEY_RIGHT: char = '\u{E017}';

    pub fn virtual_key(self) -> u32 {
        match self.key {
            'a'..='z' | 'A'..='Z' | '0'..='9' => self.key.to_ascii_uppercase() as u32,
            ' ' => 0x20,
            Self::KEY_TAB => 0x09,
            Self::KEY_ESCAPE => 0x1B,
            Self::KEY_F1..=Self::KEY_F12 => 0x70 + (self.key as u32 - Self::KEY_F1 as u32),
            Self::KEY_PAGE_UP => 0x21,
            Self::KEY_PAGE_DOWN => 0x22,
            Self::KEY_END => 0x23,
            Self::KEY_HOME => 0x24,
            Self::KEY_LEFT => 0x25,
            Self::KEY_UP => 0x26,
            Self::KEY_RIGHT => 0x27,
            Self::KEY_DOWN => 0x28,
            '.' => 0xBE,
            ',' => 0xBC,
            ';' => 0xBA,
            '/' => 0xBF,
            '`' => 0xC0,
            '[' => 0xDB,
            '\\' => 0xDC,
            ']' => 0xDD,
            '\'' => 0xDE,
            '-' => 0xBD,
            '=' => 0xBB,
            other => other.to_ascii_uppercase() as u32,
        }
    }

    pub fn character(self) -> Option<char> {
        match self.key {
            Self::KEY_TAB
            | Self::KEY_ESCAPE
            | Self::KEY_F1..=Self::KEY_F12
            | Self::KEY_HOME..=Self::KEY_RIGHT => None,
            ch => Some(ch),
        }
    }

    pub fn key_name(self) -> Option<&'static str> {
        match self.key {
            ' ' => Some("space"),
            Self::KEY_TAB => Some("tab"),
            Self::KEY_ESCAPE => Some("esc"),
            Self::KEY_F1 => Some("f1"),
            Self::KEY_F2 => Some("f2"),
            Self::KEY_F3 => Some("f3"),
            Self::KEY_F4 => Some("f4"),
            Self::KEY_F5 => Some("f5"),
            Self::KEY_F6 => Some("f6"),
            Self::KEY_F7 => Some("f7"),
            Self::KEY_F8 => Some("f8"),
            Self::KEY_F9 => Some("f9"),
            Self::KEY_F10 => Some("f10"),
            Self::KEY_F11 => Some("f11"),
            Self::KEY_F12 => Some("f12"),
            Self::KEY_HOME => Some("home"),
            Self::KEY_END => Some("end"),
            Self::KEY_PAGE_UP => Some("pgup"),
            Self::KEY_PAGE_DOWN => Some("pgdn"),
            Self::KEY_UP => Some("up"),
            Self::KEY_DOWN => Some("down"),
            Self::KEY_LEFT => Some("left"),
            Self::KEY_RIGHT => Some("right"),
            _ => None,
        }
    }

    pub fn key_label(self) -> String {
        match self.key {
            ' ' => "Space".to_owned(),
            Self::KEY_TAB => "Tab".to_owned(),
            Self::KEY_ESCAPE => "Esc".to_owned(),
            Self::KEY_F1 => "F1".to_owned(),
            Self::KEY_F2 => "F2".to_owned(),
            Self::KEY_F3 => "F3".to_owned(),
            Self::KEY_F4 => "F4".to_owned(),
            Self::KEY_F5 => "F5".to_owned(),
            Self::KEY_F6 => "F6".to_owned(),
            Self::KEY_F7 => "F7".to_owned(),
            Self::KEY_F8 => "F8".to_owned(),
            Self::KEY_F9 => "F9".to_owned(),
            Self::KEY_F10 => "F10".to_owned(),
            Self::KEY_F11 => "F11".to_owned(),
            Self::KEY_F12 => "F12".to_owned(),
            Self::KEY_HOME => "Home".to_owned(),
            Self::KEY_END => "End".to_owned(),
            Self::KEY_PAGE_UP => "PgUp".to_owned(),
            Self::KEY_PAGE_DOWN => "PgDn".to_owned(),
            Self::KEY_UP => "↑".to_owned(),
            Self::KEY_DOWN => "↓".to_owned(),
            Self::KEY_LEFT => "←".to_owned(),
            Self::KEY_RIGHT => "→".to_owned(),
            ch => ch.to_ascii_uppercase().to_string(),
        }
    }

    pub fn matches(self, event: &KeyEvent) -> bool {
        event.virtual_key == self.virtual_key()
            && event.modifiers.chord() == KeyModifiers::from(self.modifiers)
    }
}

impl KeyCombo {
    pub const TRADITIONAL_DEFAULT: Self = Self {
        modifiers: Modifiers::SHIFT_CONTROL,
        key: 'f',
    };

    #[cfg(not(target_os = "macos"))]
    pub const CLIPBOARD_DEFAULT: Self = Self {
        key: 'v',
        ..Self::TRANSLATE_DEFAULT
    };

    #[cfg(target_os = "macos")]
    pub const CLIPBOARD_DEFAULT: Self = Self {
        modifiers: Modifiers {
            option: false,
            shift: true,
            control: false,
            command: true,
        },
        key: 'v',
    };

    pub const SINGLE_CHARS_DEFAULT: Self = Self {
        modifiers: Modifiers::CONTROL,
        key: 'd',
    };

    pub const NEXT_WORD_DEFAULT: Self = Self {
        modifiers: Modifiers::CONTROL,
        key: 'v',
    };

    pub const SEQUENCE_FORWARD_DEFAULT: Self = Self {
        modifiers: Modifiers::CONTROL,
        key: 'j',
    };
    pub const SEQUENCE_BACKWARD_DEFAULT: Self = Self {
        modifiers: Modifiers::CONTROL,
        key: 'k',
    };
    pub const SEQUENCE_RESET_DEFAULT: Self = Self {
        modifiers: Modifiers::CONTROL,
        key: 'l',
    };
    pub const SEQUENCE_PIN_DEFAULT: Self = Self {
        modifiers: Modifiers::CONTROL,
        key: 'p',
    };

    pub const CHARSET_FILTER_DEFAULT: Self = Self {
        modifiers: Modifiers::CONTROL,
        key: 'g',
    };

    pub const SWITCH_SCHEME_DEFAULT: Self = Self {
        modifiers: Modifiers {
            control: true,
            shift: true,
            option: false,
            command: false,
        },
        key: 'h',
    };

    pub const TOGGLE_STATUS_BAR_DEFAULT: Self = Self {
        modifiers: Modifiers {
            control: true,
            shift: true,
            option: false,
            command: false,
        },
        key: 'l',
    };

    pub const COMMIT_MAKE_WORD_DEFAULT: Self = Self {
        modifiers: Modifiers {
            option: false,
            shift: true,
            control: false,
            command: false,
        },
        key: ' ',
    };

    pub const TOGGLE_TIPS_DEFAULT: Self = Self {
        modifiers: Modifiers::CONTROL,
        key: 't',
    };

    /// 删除不能由普通输入键触发；设置和宿主读取手改文件共用此限制。
    pub fn valid_user_code_deletion(self) -> bool {
        self.key.is_ascii_alphabetic()
            && (self.modifiers.control || self.modifiers.option || self.modifiers.command)
    }

    /// Windows 默认精确删除当前个人形码词。
    pub const DELETE_USER_CODE_WORD_DEFAULT: Self = Self {
        modifiers: Modifiers::SHIFT_CONTROL,
        key: 's',
    };

    /// 顶功 42顶 ↔ 3定 热切换快捷键（默认 `ctrl+shift+d`）。
    pub const TOGGLE_DING_MODE_DEFAULT: Self = Self {
        modifiers: Modifiers {
            control: true,
            shift: true,
            option: false,
            command: false,
        },
        key: 'd',
    };

    pub const PREDICT_DEFAULT: Self = Self {
        key: 'j',
        ..Self::TRANSLATE_DEFAULT
    };

    pub const TRANSLATE_PANEL_DEFAULT: Self = Self {
        key: 'y',
        ..Self::TRANSLATE_DEFAULT
    };

    pub const TRANSLATE_DEFAULT: Self = Self {
        modifiers: Modifiers {
            option: true,
            shift: false,
            control: true,
            command: false,
        },
        key: 't',
    };

    pub fn is_supported_key(key: char) -> bool {
        key.is_ascii_alphanumeric()
            || matches!(
                key,
                ' ' | '.'
                    | ','
                    | ';'
                    | '/'
                    | '`'
                    | '['
                    | '\\'
                    | ']'
                    | '\''
                    | '-'
                    | '='
                    | Self::KEY_TAB
                    | Self::KEY_ESCAPE
                    | Self::KEY_F1..=Self::KEY_F12
                    | Self::KEY_HOME..=Self::KEY_RIGHT
            )
    }

    pub fn key_string(&self) -> String {
        if let Some(name) = self.key_name() {
            format!("{}+{name}", self.modifiers.key())
        } else {
            format!("{}+{}", self.modifiers.key(), self.key)
        }
    }

    pub fn label(&self) -> String {
        format!("{}{}", self.modifiers.label(), self.key_label())
    }
}

impl Default for KeyCombo {
    fn default() -> Self {
        Self::TRANSLATE_DEFAULT
    }
}

impl FromStr for KeyCombo {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let (modifiers, key) = text
            .trim()
            .rsplit_once('+')
            .ok_or_else(|| format!("expected modifiers+key, got {text:?}"))?;
        let trimmed_key = key.trim();
        let key = match trimmed_key.to_ascii_lowercase().as_str() {
            "space" => ' ',
            "tab" => Self::KEY_TAB,
            "esc" | "escape" => Self::KEY_ESCAPE,
            "f1" => Self::KEY_F1,
            "f2" => Self::KEY_F2,
            "f3" => Self::KEY_F3,
            "f4" => Self::KEY_F4,
            "f5" => Self::KEY_F5,
            "f6" => Self::KEY_F6,
            "f7" => Self::KEY_F7,
            "f8" => Self::KEY_F8,
            "f9" => Self::KEY_F9,
            "f10" => Self::KEY_F10,
            "f11" => Self::KEY_F11,
            "f12" => Self::KEY_F12,
            "home" => Self::KEY_HOME,
            "end" => Self::KEY_END,
            "pgup" | "pageup" => Self::KEY_PAGE_UP,
            "pgdn" | "pagedown" => Self::KEY_PAGE_DOWN,
            "up" | "arrowup" => Self::KEY_UP,
            "down" | "arrowdown" => Self::KEY_DOWN,
            "left" | "arrowleft" => Self::KEY_LEFT,
            "right" | "arrowright" => Self::KEY_RIGHT,
            _ => {
                let mut chars = trimmed_key.chars();
                let (Some(ch), None) = (chars.next(), chars.next()) else {
                    return Err(format!("key must be a single character: {key:?}"));
                };
                if !Self::is_supported_key(ch) {
                    return Err(format!("unsupported key in KeyCombo: {ch:?}"));
                }
                ch.to_ascii_lowercase()
            }
        };
        Ok(Self {
            modifiers: modifiers.parse()?,
            key,
        })
    }
}

impl TryFrom<String> for KeyCombo {
    type Error = String;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        text.parse()
    }
}

impl From<KeyCombo> for String {
    fn from(combo: KeyCombo) -> Self {
        combo.key_string()
    }
}

impl fmt::Display for KeyCombo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.key_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_labels() {
        let combo: KeyCombo = "control+option+t".parse().unwrap();
        assert_eq!(combo, KeyCombo::TRANSLATE_DEFAULT);
        assert_eq!(combo.label(), "⌃⌥T");
        assert_eq!(combo.key_string(), "control+option+t");
        assert!("t".parse::<KeyCombo>().is_err());
        assert!("option+tt".parse::<KeyCombo>().is_err());
        assert!("option+?".parse::<KeyCombo>().is_err());
        let slash: KeyCombo = "ctrl+[".parse().unwrap();
        assert_eq!(slash.virtual_key(), 0xDB);
        assert_eq!("option+-".parse::<KeyCombo>().unwrap().virtual_key(), 0xBD);
    }

    #[test]
    fn virtual_key_and_matches_work() {
        let combo: KeyCombo = "ctrl+.".parse().unwrap();
        assert_eq!(combo.virtual_key(), 0xBE);
        let matching = KeyEvent::new(
            0xBE,
            None,
            KeyModifiers {
                ctrl: true,
                caps: true,
                english_mode: true,
                ..KeyModifiers::default()
            },
        );
        assert!(combo.matches(&matching));
        let delete_key = KeyEvent::new(
            0x2E,
            None,
            KeyModifiers {
                ctrl: true,
                ..KeyModifiers::default()
            },
        );
        assert!(!combo.matches(&delete_key));
    }

    #[test]
    fn parses_matches_and_formats_special_keys() {
        let cases = [
            ("ctrl+f1", "control+f1", "⌃F1", 0x70, true, false, false),
            (
                "ctrl+shift+f12",
                "control+shift+f12",
                "⌃⇧F12",
                0x7B,
                true,
                true,
                false,
            ),
            ("alt+tab", "option+tab", "⌥Tab", 0x09, false, false, true),
            ("ctrl+esc", "control+esc", "⌃Esc", 0x1B, true, false, false),
            (
                "ctrl+home",
                "control+home",
                "⌃Home",
                0x24,
                true,
                false,
                false,
            ),
            ("ctrl+end", "control+end", "⌃End", 0x23, true, false, false),
            (
                "ctrl+pgup",
                "control+pgup",
                "⌃PgUp",
                0x21,
                true,
                false,
                false,
            ),
            (
                "ctrl+pgdn",
                "control+pgdn",
                "⌃PgDn",
                0x22,
                true,
                false,
                false,
            ),
            ("ctrl+up", "control+up", "⌃↑", 0x26, true, false, false),
            ("ctrl+down", "control+down", "⌃↓", 0x28, true, false, false),
            ("ctrl+left", "control+left", "⌃←", 0x25, true, false, false),
            (
                "ctrl+right",
                "control+right",
                "⌃→",
                0x27,
                true,
                false,
                false,
            ),
        ];
        for (input, canon, label, vk, ctrl, shift, alt) in cases {
            let combo: KeyCombo = input.parse().unwrap();
            assert_eq!(combo.key_string(), canon, "{input}");
            assert_eq!(combo.label(), label, "{input}");
            assert_eq!(combo.virtual_key(), vk, "{input}");
            assert_eq!(combo.character(), None, "{input}");
            let reparsed: KeyCombo = canon.parse().unwrap();
            assert_eq!(reparsed, combo, "{input}");
            let ev = KeyEvent::new(
                vk,
                None,
                KeyModifiers {
                    ctrl,
                    shift,
                    alt,
                    caps: true,
                    ..KeyModifiers::default()
                },
            );
            assert!(combo.matches(&ev), "{input}");
        }
        assert!("ctrl+f0".parse::<KeyCombo>().is_err());
        assert!("ctrl+f13".parse::<KeyCombo>().is_err());
        assert!("option+tt".parse::<KeyCombo>().is_err());
    }
}
