//! 平台层纯文本辅助码表解码：在 Windows 上通过系统 `MultiByteToWideChar` 零依赖直解
//! 原始 GBK（CP936）与 Big5（CP950），保持 `yiime-dictionary` 的 `#![forbid(unsafe_code)]`。

use yiime_dictionary::{PlainAuxEncoding, PlainAuxImportResult, parse_plain_aux_with_decoder};

/// 自动识别编码与格式并解析纯文本辅助码表（UTF-8 / UTF-8 BOM / UTF-16LE / UTF-16BE，
/// Windows 另通过系统 API 直解原始 GBK / Big5）。
pub fn parse_plain_aux_any_encoding(
    bytes: &[u8],
    is_yaml_hint: bool,
    csv_cols: Option<(usize, usize)>,
) -> Result<PlainAuxImportResult, String> {
    parse_plain_aux_with_decoder(bytes, is_yaml_hint, csv_cols, decode_legacy_cjk)
}

#[cfg(windows)]
fn decode_legacy_cjk(bytes: &[u8]) -> Option<(PlainAuxEncoding, String)> {
    const CP_GBK: u32 = 936;
    const CP_BIG5: u32 = 950;
    let gbk = decode_windows_codepage(bytes, CP_GBK);
    let big5 = decode_windows_codepage(bytes, CP_BIG5);
    match (gbk, big5) {
        (Some(g), Some(b)) => {
            if cjk_readability_score(&b) > cjk_readability_score(&g) {
                Some((PlainAuxEncoding::Big5, b))
            } else {
                Some((PlainAuxEncoding::Gbk, g))
            }
        }
        (Some(g), None) => Some((PlainAuxEncoding::Gbk, g)),
        (None, Some(b)) => Some((PlainAuxEncoding::Big5, b)),
        (None, None) => None,
    }
}

#[cfg(not(windows))]
fn decode_legacy_cjk(_bytes: &[u8]) -> Option<(PlainAuxEncoding, String)> {
    None
}

#[cfg(windows)]
fn cjk_readability_score(text: &str) -> i32 {
    let mut score = 0i32;
    for ch in text.chars() {
        match ch {
            '\u{4E00}'..='\u{9FFF}' => score += 2,
            '\u{3000}'..='\u{303F}' | '\u{FF00}'..='\u{FFEF}' => score += 1,
            '\u{0009}' | '\u{000A}' | '\u{000D}' | '\u{0020}'..='\u{007E}' => score += 1,
            '\u{FFFD}' => return i32::MIN,
            _ => score -= 1,
        }
    }
    score
}

#[cfg(windows)]
fn decode_windows_codepage(bytes: &[u8], code_page: u32) -> Option<String> {
    const MB_ERR_INVALID_CHARS: u32 = 0x0000_0008;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn MultiByteToWideChar(
            code_page: u32,
            dw_flags: u32,
            lp_multi_byte_str: *const u8,
            cb_multi_byte: i32,
            lp_wide_char_str: *mut u16,
            cch_wide_char: i32,
        ) -> i32;
    }

    if bytes.is_empty() {
        return Some(String::new());
    }
    let len = i32::try_from(bytes.len()).ok()?;
    // SAFETY: `bytes` is valid for `len` bytes and NULL/0 queries the required UTF-16 length.
    let needed = unsafe {
        MultiByteToWideChar(
            code_page,
            MB_ERR_INVALID_CHARS,
            bytes.as_ptr(),
            len,
            std::ptr::null_mut(),
            0,
        )
    };
    if needed <= 0 {
        return None;
    }
    let mut wide = vec![0u16; needed as usize];
    // SAFETY: `wide` has capacity for exactly `needed` UTF-16 code units as returned above.
    let written = unsafe {
        MultiByteToWideChar(
            code_page,
            MB_ERR_INVALID_CHARS,
            bytes.as_ptr(),
            len,
            wide.as_mut_ptr(),
            needed,
        )
    };
    if written <= 0 {
        return None;
    }
    wide.truncate(written as usize);
    let text = String::from_utf16(&wide).ok()?;
    if text.contains('\u{FFFD}') {
        return None;
    }
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_legacy_gbk_and_big5_bytes_on_windows() {
        let raw_gbk = [0xD6, 0xD0, b'=', b'z', b'd'];
        let raw_big5 = [0xA4, 0x40, b'=', b'y', b'q'];
        #[cfg(windows)]
        {
            let parsed_gbk = parse_plain_aux_any_encoding(&raw_gbk, false, None).unwrap();
            assert_eq!(parsed_gbk.encoding, PlainAuxEncoding::Gbk);
            assert_eq!(parsed_gbk.entries, vec![("中".into(), "zd".into())]);

            // Big5 "一=yq" (0xA4 0x40) is invalid in GBK, so it resolves unambiguously to Big5.
            let parsed_big5 = parse_plain_aux_any_encoding(&raw_big5, false, None).unwrap();
            assert_eq!(parsed_big5.encoding, PlainAuxEncoding::Big5);
            assert_eq!(parsed_big5.entries, vec![("一".into(), "yq".into())]);

            let invalid = [0x80, 0x01, 0xFF, 0xFE];
            assert!(parse_plain_aux_any_encoding(&invalid, false, None).is_err());
        }
        #[cfg(not(windows))]
        {
            assert!(parse_plain_aux_any_encoding(&raw_gbk, false, None).is_err());
            assert!(parse_plain_aux_any_encoding(&raw_big5, false, None).is_err());
        }
    }
}
