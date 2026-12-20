//! 知意本机用户词表（`user_*.tsv`）与释义表（`.gloss`）本地转换器（净室实现，仅用户本机自用）。
//!
//! 绝不向官方仓分发第三方衍生词库；仅在用户显式导入本机文件时转为 `.ym` 容器供自身输入法加载。

use std::path::Path;

use yiime_format::Metadata;

use super::{Imported, finish_import, normalize_pinyin_tsv, stem_of, target_name};
use crate::dictionary::Dictionary;
use crate::error::DictionaryError;

/// 解析知意释义表文本（每行 `词<Tab>释义`，跳过空行与 `#` 注释）。
pub fn parse_zhiyi_gloss(text: &str) -> Vec<(String, String)> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut entries = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim_end_matches('\r');
        if trimmed.trim().is_empty() || trimmed.trim_start().starts_with('#') {
            continue;
        }
        let mut parts = trimmed.splitn(2, '\t');
        if let (Some(word), Some(gloss)) = (parts.next(), parts.next()) {
            let word = word.trim();
            let gloss = gloss.trim();
            if !word.is_empty() && !gloss.is_empty() {
                entries.push((word.to_owned(), gloss.to_owned()));
            }
        }
    }
    entries
}

/// 将知意 `user_*.tsv` 规范化为逸码标准 `词<Tab>空格分隔纯 ASCII 拼音[<Tab>词频]` TSV。
/// 自动识别首列为读音（`ni'hao\t你好\t10`）或首列为词条（`你好\tni'hao\t10`）。
pub fn normalize_zhiyi_user_tsv(text: &str) -> String {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        let trimmed = line.trim_end_matches('\r');
        if trimmed.trim().is_empty() || trimmed.trim_start().starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = trimmed.split('\t').collect();
        if parts.len() < 2 {
            continue;
        }
        let col0 = parts[0].trim();
        let col1 = parts[1].trim();
        let (word, raw_reading) = if is_ascii_reading(col0) && !is_ascii_reading(col1) {
            (col1, col0)
        } else {
            (col0, col1)
        };
        if word.is_empty() || raw_reading.is_empty() {
            continue;
        }
        out.push_str(word);
        out.push('\t');
        out.push_str(raw_reading);
        if let Some(freq) = parts.get(2).map(|s| s.trim()).filter(|s| !s.is_empty()) {
            out.push('\t');
            out.push_str(freq);
        }
        out.push('\n');
    }
    normalize_pinyin_tsv(&out)
}

fn is_ascii_reading(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || matches!(b, b' ' | b'\'' | b';'))
}

/// 导入本机知意 `user_*.tsv` 文件并写出 `.ym` 到 `dest_dir`。
pub fn import_zhiyi_user_tsv(source: &Path, dest_dir: &Path) -> Result<Imported, DictionaryError> {
    let stem = stem_of(source)?;
    let raw = std::fs::read_to_string(source)?;
    let tsv = normalize_zhiyi_user_tsv(&raw);
    let dictionary = Dictionary::parse(&tsv)?;
    std::fs::create_dir_all(dest_dir)?;
    let target = dest_dir.join(target_name(&stem));
    let metadata = Metadata {
        name: stem,
        source: source.display().to_string(),
        ..Metadata::default()
    };
    finish_import(dictionary, metadata, target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_both_column_orders_and_parses_gloss() {
        let user_tsv = "\u{feff}# comment\nni'hao\t你好\t42\n世界\tshì jiè\t15\n";
        let normalized = normalize_zhiyi_user_tsv(user_tsv);
        assert!(normalized.contains("你好\tni hao\t42\n"));
        assert!(normalized.contains("世界\tshi jie\t15\n"));

        let gloss = "\u{feff}# gloss\n逸码\t轻量跨平台输入法\n\n知意\t开源拼音输入法\n";
        assert_eq!(
            parse_zhiyi_gloss(gloss),
            vec![
                ("逸码".to_owned(), "轻量跨平台输入法".to_owned()),
                ("知意".to_owned(), "开源拼音输入法".to_owned()),
            ]
        );
    }
}
