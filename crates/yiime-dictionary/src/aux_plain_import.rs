//! `WBW.6`：零依赖纯文本辅助码表直导与编码检测。
//!
//! 自动识别 UTF-8 BOM、UTF-8、UTF-16LE 与 UTF-16BE，并预留 `Gbk` / `Big5` 与
//! `parse_plain_aux_with_decoder` 回调供平台层零依赖直解传统 CJK 编码，支持：
//! - `字=码`
//! - `字<Tab>码` / `码<Tab>字`
//! - `字码`（单汉字紧接 ASCII 字母/数字码）
//! - Rime `.dict.yaml`（自动跳过 YAML 头与 `...` 分隔行）
//! - 多列 CSV（支持指定 `(char_col, code_col)` 并提供预览）

use std::fmt;

/// 检测到的文本编码。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlainAuxEncoding {
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
    Gbk,
    Big5,
}

impl fmt::Display for PlainAuxEncoding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Utf8 => "UTF-8",
            Self::Utf8Bom => "UTF-8 (BOM)",
            Self::Utf16Le => "UTF-16LE",
            Self::Utf16Be => "UTF-16BE",
            Self::Gbk => "GBK (CP936)",
            Self::Big5 => "Big5 (CP950)",
        })
    }
}

/// 识别出的辅助码文本格式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlainAuxFormat {
    Equals,
    TabCharFirst,
    TabCodeFirst,
    CompactCharCode,
    RimeDictYaml,
    Csv { char_col: usize, code_col: usize },
}

impl PlainAuxFormat {
    pub fn label(self) -> &'static str {
        match self {
            Self::Equals => "字=码",
            Self::TabCharFirst => "字<Tab>码",
            Self::TabCodeFirst => "码<Tab>字",
            Self::CompactCharCode => "字码",
            Self::RimeDictYaml => "Rime .dict.yaml",
            Self::Csv { .. } => "CSV 多列",
        }
    }
}

/// 解析结果：编码、格式说明、有效词条与跳过行数。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlainAuxImportResult {
    pub encoding: PlainAuxEncoding,
    pub format: PlainAuxFormat,
    pub entries: Vec<(String, String)>,
    pub skipped_lines: usize,
}

/// 将原始字节解码为 Unicode 字符串；非 UTF 编码返回可读错误。
pub fn decode_plain_aux_bytes(bytes: &[u8]) -> Result<(PlainAuxEncoding, String), String> {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        let text = std::str::from_utf8(rest)
            .map_err(|_| "文件含 UTF-8 BOM 但正文字节不是有效 UTF-8".to_owned())?;
        return Ok((PlainAuxEncoding::Utf8Bom, text.to_owned()));
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return decode_utf16(rest, true).map(|s| (PlainAuxEncoding::Utf16Le, s));
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        return decode_utf16(rest, false).map(|s| (PlainAuxEncoding::Utf16Be, s));
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        return Ok((PlainAuxEncoding::Utf8, text.to_owned()));
    }
    Err("检测到非 UTF 编码（如 GBK/Big5）；请先转为 UTF-8 或 UTF-16 后导入".to_owned())
}

fn decode_utf16(bytes: &[u8], little_endian: bool) -> Result<String, String> {
    if !bytes.len().is_multiple_of(2) {
        return Err("UTF-16 字节长度为奇数，无法解码".to_owned());
    }
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| {
            if little_endian {
                u16::from_le_bytes([c[0], c[1]])
            } else {
                u16::from_be_bytes([c[0], c[1]])
            }
        })
        .collect();
    String::from_utf16(&units).map_err(|_| "UTF-16 序列包含非法代理项".to_owned())
}

/// 自动检测格式并解析纯文本辅助码表（`csv_cols` 显式指定 CSV 列索引）。
pub fn parse_plain_aux_table(
    bytes: &[u8],
    is_yaml_hint: bool,
    csv_cols: Option<(usize, usize)>,
) -> Result<PlainAuxImportResult, String> {
    parse_plain_aux_with_decoder(bytes, is_yaml_hint, csv_cols, |_| None)
}

/// 同 [`parse_plain_aux_table`]，当 UTF-8/UTF-16 解码失败时调用平台层提供的 `fallback_decoder`
/// （例如 Windows `MultiByteToWideChar` 解码原始 GBK/Big5），保持 `yiime-dictionary` 零 `unsafe`。
pub fn parse_plain_aux_with_decoder<F>(
    bytes: &[u8],
    is_yaml_hint: bool,
    csv_cols: Option<(usize, usize)>,
    fallback_decoder: F,
) -> Result<PlainAuxImportResult, String>
where
    F: FnOnce(&[u8]) -> Option<(PlainAuxEncoding, String)>,
{
    let (encoding, text) = match decode_plain_aux_bytes(bytes) {
        Ok(decoded) => decoded,
        Err(utf_err) => match fallback_decoder(bytes) {
            Some(decoded) => decoded,
            None => return Err(utf_err),
        },
    };
    let (format, entries, skipped_lines) = if let Some((char_col, code_col)) = csv_cols {
        let (rows, skipped) = parse_csv(&text, char_col, code_col);
        (PlainAuxFormat::Csv { char_col, code_col }, rows, skipped)
    } else if is_yaml_hint || text.lines().take(20).any(|l| l.trim() == "...") {
        let (rows, skipped) = parse_rime_yaml(&text);
        (PlainAuxFormat::RimeDictYaml, rows, skipped)
    } else {
        let fmt = detect_text_format(&text);
        let (rows, skipped) = parse_lines_with_format(&text, fmt);
        (fmt, rows, skipped)
    };
    Ok(PlainAuxImportResult {
        encoding,
        format,
        entries,
        skipped_lines,
    })
}

fn is_ascii_code(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn is_cjk_word(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| !c.is_ascii() && !c.is_whitespace())
}

fn detect_text_format(text: &str) -> PlainAuxFormat {
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((l, r)) = line.split_once('=')
            && !l.trim().is_empty()
            && is_ascii_code(r.trim())
        {
            return PlainAuxFormat::Equals;
        }
        if let Some((l, r)) = line.split_once('\t') {
            let left = l.trim();
            let right = r.split('\t').next().unwrap_or(r).trim();
            if is_ascii_code(left) && is_cjk_word(right) {
                return PlainAuxFormat::TabCodeFirst;
            }
            return PlainAuxFormat::TabCharFirst;
        }
        if line.contains(',') {
            return PlainAuxFormat::Csv {
                char_col: 0,
                code_col: 1,
            };
        }
        let mut chars = line.chars();
        if let Some(first) = chars.next()
            && !first.is_ascii()
            && is_ascii_code(chars.as_str().trim())
        {
            return PlainAuxFormat::CompactCharCode;
        }
    }
    PlainAuxFormat::TabCharFirst
}

fn parse_lines_with_format(text: &str, fmt: PlainAuxFormat) -> (Vec<(String, String)>, usize) {
    let mut entries = Vec::new();
    let mut skipped = 0usize;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let pair = match fmt {
            PlainAuxFormat::Equals => line.split_once('=').map(|(w, c)| (w.trim(), c.trim())),
            PlainAuxFormat::TabCharFirst => line
                .split_once('\t')
                .map(|(w, c)| (w.trim(), c.split('\t').next().unwrap_or(c).trim())),
            PlainAuxFormat::TabCodeFirst => line
                .split_once('\t')
                .map(|(c, w)| (w.split('\t').next().unwrap_or(w).trim(), c.trim())),
            PlainAuxFormat::CompactCharCode => {
                let mut chars = line.chars();
                chars.next().map(|ch| {
                    let word = &line[..ch.len_utf8()];
                    (word, chars.as_str().trim())
                })
            }
            PlainAuxFormat::Csv { char_col, code_col } => {
                let cols: Vec<&str> = line.split(',').map(str::trim).collect();
                cols.get(char_col)
                    .zip(cols.get(code_col))
                    .map(|(&w, &c)| (w, c))
            }
            PlainAuxFormat::RimeDictYaml => None,
        };
        if let Some((word, code)) = pair
            && !word.is_empty()
            && is_ascii_code(code)
        {
            entries.push((word.to_owned(), code.to_ascii_lowercase()));
        } else {
            skipped += 1;
        }
    }
    (entries, skipped)
}

fn parse_rime_yaml(text: &str) -> (Vec<(String, String)>, usize) {
    let mut in_body = !text.lines().take(20).any(|l| l.trim() == "...");
    let mut entries = Vec::new();
    let mut skipped = 0usize;
    for raw in text.lines() {
        let line = raw.trim();
        if !in_body {
            if line == "..." {
                in_body = true;
            }
            continue;
        }
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split('\t');
        let word = parts.next().unwrap_or("").trim();
        let code = parts.next().unwrap_or("").trim();
        if !word.is_empty() && is_ascii_code(code) {
            entries.push((word.to_owned(), code.to_ascii_lowercase()));
        } else {
            skipped += 1;
        }
    }
    (entries, skipped)
}

fn parse_csv(text: &str, char_col: usize, code_col: usize) -> (Vec<(String, String)>, usize) {
    let mut entries = Vec::new();
    let mut skipped = 0usize;
    for (idx, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let cols: Vec<&str> = line.split(',').map(str::trim).collect();
        if let Some((&word, &code)) = cols.get(char_col).zip(cols.get(code_col)) {
            let is_header = idx == 0
                && matches!(
                    code.to_ascii_lowercase().as_str(),
                    "code" | "aux" | "aux_code" | "编码" | "辅码"
                );
            if !is_header && !word.is_empty() && is_ascii_code(code) {
                entries.push((word.to_owned(), code.to_ascii_lowercase()));
                continue;
            }
        }
        skipped += 1;
    }
    (entries, skipped)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_utf_encodings_and_rejects_raw_non_utf() {
        let bom_utf8 = [0xEF, 0xBB, 0xBF, b'a', b'b'];
        let (enc, s) = decode_plain_aux_bytes(&bom_utf8).unwrap();
        assert_eq!(enc, PlainAuxEncoding::Utf8Bom);
        assert_eq!(s, "ab");

        let mut utf16le = vec![0xFF, 0xFE];
        for u in "中=zd".encode_utf16() {
            utf16le.extend_from_slice(&u.to_le_bytes());
        }
        let parsed = parse_plain_aux_table(&utf16le, false, None).unwrap();
        assert_eq!(parsed.encoding, PlainAuxEncoding::Utf16Le);
        assert_eq!(parsed.format, PlainAuxFormat::Equals);
        assert_eq!(parsed.entries, vec![("中".into(), "zd".into())]);

        let raw_gbk = [0xD6, 0xD0, b'=', b'z', b'd'];
        assert!(decode_plain_aux_bytes(&raw_gbk).is_err());
        let with_fb = parse_plain_aux_with_decoder(&raw_gbk, false, None, |_| {
            Some((PlainAuxEncoding::Gbk, "中=zd".to_owned()))
        })
        .unwrap();
        assert_eq!(with_fb.encoding, PlainAuxEncoding::Gbk);
        assert_eq!(with_fb.entries, vec![("中".into(), "zd".into())]);
    }

    #[test]
    fn parses_all_five_plain_aux_formats() {
        let eq = parse_plain_aux_table("你=wq\n好=vb\n".as_bytes(), false, None).unwrap();
        assert_eq!(eq.format, PlainAuxFormat::Equals);
        assert_eq!(eq.entries.len(), 2);

        let tab_wc = parse_plain_aux_table("你\twq\n好\tvb\n".as_bytes(), false, None).unwrap();
        assert_eq!(tab_wc.format, PlainAuxFormat::TabCharFirst);
        assert_eq!(tab_wc.entries.len(), 2);

        let tab_cw = parse_plain_aux_table("wq\t你\nvb\t好\n".as_bytes(), false, None).unwrap();
        assert_eq!(tab_cw.format, PlainAuxFormat::TabCodeFirst);
        assert_eq!(
            tab_cw.entries,
            vec![("你".into(), "wq".into()), ("好".into(), "vb".into())]
        );

        let compact = parse_plain_aux_table("你wq\n好vb\n".as_bytes(), false, None).unwrap();
        assert_eq!(compact.format, PlainAuxFormat::CompactCharCode);
        assert_eq!(compact.entries.len(), 2);

        let yaml = "---\nname: demo\n...\n你\twq\t10\n好\tvb\n";
        let yres = parse_plain_aux_table(yaml.as_bytes(), true, None).unwrap();
        assert_eq!(yres.format, PlainAuxFormat::RimeDictYaml);
        assert_eq!(yres.entries.len(), 2);

        let csv = "idx,word,code\n1,你,wq\n2,好,vb\n";
        let cres = parse_plain_aux_table(csv.as_bytes(), false, Some((1, 2))).unwrap();
        assert_eq!(
            cres.format,
            PlainAuxFormat::Csv {
                char_col: 1,
                code_col: 2
            }
        );
        assert_eq!(
            cres.entries,
            vec![("你".into(), "wq".into()), ("好".into(), "vb".into())]
        );
        assert_eq!(cres.skipped_lines, 1);
    }
}
