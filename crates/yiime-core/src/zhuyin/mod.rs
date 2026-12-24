//! 注音（Bopomofo）解码与键盘布局映射。
pub mod decoded;
pub mod layout;
pub mod syllable;
pub mod tone;

pub(crate) use decoded::decode_at;
pub use decoded::{Decoded, decode, decode_with_layout};
pub use layout::{Component, ZhuyinKeyboard, map_key, map_key_for, punctuation_for};
pub use syllable::ZhuyinSyllable;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_decode_bubu() {
        let d = decode("1j41j4");
        assert_eq!(d.pinyin(), "bu'bu");
        assert_eq!(d.marked(), "ㄅㄨˋㄅㄨˋ");
        assert_eq!(d.units().len(), 2);
        assert!(d.is_complete());
    }

    #[test]
    fn test_decode_incomplete() {
        let d = decode("su"); // ㄋㄧ
        assert_eq!(d.pinyin(), "ni");
        assert_eq!(d.marked(), "ㄋㄧ");
        assert!(!d.is_complete());
    }

    #[test]
    fn test_decode_with_space_as_tone1() {
        let d = decode("su "); // ㄋㄧ (第一聲)
        assert_eq!(d.pinyin(), "ni");
        assert_eq!(d.marked(), "ㄋㄧ"); // 第一聲不顯示標記
        assert!(d.is_complete());
    }

    #[test]
    fn test_decode_zhi() {
        let d = decode("5 "); // ㄓ (第一聲)
        assert_eq!(d.pinyin(), "zhi");
        assert_eq!(d.marked(), "ㄓ");
        assert!(d.is_complete());

        let d2 = decode("5"); // 只有聲母
        assert_eq!(d2.pinyin(), "zh"); // 未完成時作為前綴
        assert!(!d2.is_complete());
    }

    #[test]
    fn test_zhuyin_ctrl_punctuation_mapping() {
        assert_eq!(punctuation_for(',', true), Some("，"));
        assert_eq!(punctuation_for('.', true), Some("。"));
        assert_eq!(punctuation_for(';', true), Some("；"));
        assert_eq!(punctuation_for('/', true), Some("、"));
        assert_eq!(punctuation_for('\'', true), Some("、"));
        assert_eq!(punctuation_for('-', true), Some("——"));
        assert_eq!(punctuation_for(',', false), Some(","));
        assert_eq!(punctuation_for('.', false), Some("."));
        assert_eq!(punctuation_for(';', false), Some(";"));
        assert_eq!(punctuation_for('/', false), Some("/"));
        assert_eq!(punctuation_for('\'', false), Some("'"));
        assert_eq!(punctuation_for('-', false), Some("-"));
        assert_eq!(punctuation_for('a', true), None);
    }

    #[test]
    fn test_zhuyin_keyboard_from_name() {
        assert_eq!(
            ZhuyinKeyboard::from_name("daqian"),
            Some(ZhuyinKeyboard::Daqian)
        );
        assert_eq!(
            ZhuyinKeyboard::from_name("standard"),
            Some(ZhuyinKeyboard::Daqian)
        );
        assert_eq!(
            ZhuyinKeyboard::from_name("ET41"),
            Some(ZhuyinKeyboard::Eten)
        );
        assert_eq!(
            ZhuyinKeyboard::from_name("et26"),
            Some(ZhuyinKeyboard::Eten26)
        );
        assert_eq!(ZhuyinKeyboard::from_name("Hsu"), Some(ZhuyinKeyboard::Hsu));
        assert_eq!(ZhuyinKeyboard::from_name("ibm"), Some(ZhuyinKeyboard::Ibm));
        assert_eq!(
            ZhuyinKeyboard::from_name("gin-yieh"),
            Some(ZhuyinKeyboard::GinYieh)
        );
        assert_eq!(ZhuyinKeyboard::from_name("unknown"), None);
    }

    #[test]
    fn test_decode_all_six_zhuyin_keyboards() {
        let cases = [
            (ZhuyinKeyboard::Daqian, "1j4"),
            (ZhuyinKeyboard::Eten, "bx4"),
            (ZhuyinKeyboard::Eten26, "bx4"),
            (ZhuyinKeyboard::Hsu, "bx4"),
            (ZhuyinKeyboard::Ibm, "1s."),
            (ZhuyinKeyboard::GinYieh, "2iz"),
        ];
        for (layout, keys) in cases {
            let decoded = decode_with_layout(keys, layout);
            assert_eq!(decoded.pinyin(), "bu", "layout={layout:?}, keys={keys}");
            assert_eq!(decoded.marked(), "ㄅㄨˋ", "layout={layout:?}, keys={keys}");
            assert!(decoded.is_complete(), "layout={layout:?}, keys={keys}");
        }

        // 倚天 41 鍵的 `'` 是聲母 `ㄘ`，不可當成分隔符吞掉
        let eten_ci = decode_with_layout("' ", ZhuyinKeyboard::Eten);
        assert_eq!(eten_ci.marked(), "ㄘ");
        assert!(eten_ci.is_complete());

        // 精業鍵盤的 `'` 是韻母 `ㄤ`，不可當成分隔符吞掉
        let ginyieh_bang = decode_with_layout("2' ", ZhuyinKeyboard::GinYieh);
        assert_eq!(ginyieh_bang.marked(), "ㄅㄤ");
        assert!(ginyieh_bang.is_complete());
    }
}
