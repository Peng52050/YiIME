//! 统一 Stored-Zip 离线包规范检查器 + 本机已装知意模型探测复用器（零合规风险）。
//!
//! 对齐 `Todo/仓库重构.md`：`yima-offline-<category>-<id>-v<version>.zip` 为平铺不压缩 zip，
//! 内含与在线分发完全相同的签名清单（`.json` + `.sig`）及载荷文件。

use std::path::{Path, PathBuf};

/// 离线包六大标准分类。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OfflineCategory {
    Core,
    Dict,
    Reverse,
    Scheme,
    Model,
    Theme,
}

impl OfflineCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Core => "core",
            Self::Dict => "dict",
            Self::Reverse => "reverse",
            Self::Scheme => "scheme",
            Self::Model => "model",
            Self::Theme => "theme",
        }
    }

    pub fn from_prefix(name: &str) -> Option<Self> {
        let lower = name.to_ascii_lowercase();
        let rest = lower
            .strip_prefix("yima-offline-")
            .or_else(|| lower.strip_prefix("zhiyi-offline-"))?;
        if rest.starts_with("core-") {
            Some(Self::Core)
        } else if rest.starts_with("dict-") || rest.starts_with("glossary-") {
            Some(Self::Dict)
        } else if rest.starts_with("reverse-") {
            Some(Self::Reverse)
        } else if rest.starts_with("scheme-") {
            Some(Self::Scheme)
        } else if rest.starts_with("model-")
            || rest.starts_with("translator-")
            || rest.starts_with("voice-")
        {
            Some(Self::Model)
        } else if rest.starts_with("theme-") {
            Some(Self::Theme)
        } else {
            None
        }
    }
}

/// 校验离线包内条目名：必须为安全平铺文件名（禁止目录分隔符、盘符、隐藏点开头）。
pub fn is_plain_archive_entry(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && !name.starts_with('.')
        && !name
            .chars()
            .any(|c| matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
}

/// 探测本机已安装知意输入法的 `Apache-2.0` 模型目录，供用户免重复下载零拷贝复用。
pub fn detect_local_zhiyi_model_dirs() -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut candidates = Vec::new();
    if let Some(profile) = std::env::var_os("USERPROFILE") {
        candidates.push(PathBuf::from(&profile).join("zhiyi/models/laya"));
        candidates.push(PathBuf::from(&profile).join("zhiyi/models"));
    }
    if let Some(pf) = std::env::var_os("ProgramFiles") {
        candidates.push(PathBuf::from(pf).join("ZhiyiIME/models/laya"));
    }
    for dir in candidates {
        if has_zhiyi_model_files(&dir) {
            found.push(dir);
        }
    }
    found
}

fn has_zhiyi_model_files(dir: &Path) -> bool {
    dir.join("tokenizer.json").is_file()
        && dir.join("unified_vocab.json").is_file()
        && (dir.join("laya.feather.onnx").is_file()
            || dir.join("laya.int8g.onnx").is_file()
            || dir.join("model.safetensors").is_file())
}

/// 校验全品类 Stored-Zip 离线包头：仅允许平铺安全文件名且压缩方式为 `0`（Stored，零膨胀炸弹风险）。
pub fn validate_stored_zip_package(bytes: &[u8]) -> Result<Vec<String>, &'static str> {
    let mut pos = 0;
    let mut entries = Vec::new();
    while pos + 30 <= bytes.len() {
        let sig = u32::from_le_bytes([
            bytes[pos],
            bytes[pos + 1],
            bytes[pos + 2],
            bytes[pos + 3],
        ]);
        if sig != 0x0403_4b50 {
            break;
        }
        let method = u16::from_le_bytes([bytes[pos + 8], bytes[pos + 9]]);
        if method != 0 {
            return Err("offline package must use Stored (uncompressed) zip method 0");
        }
        let comp_size = u32::from_le_bytes([
            bytes[pos + 18],
            bytes[pos + 19],
            bytes[pos + 20],
            bytes[pos + 21],
        ]) as usize;
        let name_len = u16::from_le_bytes([bytes[pos + 26], bytes[pos + 27]]) as usize;
        let extra_len = u16::from_le_bytes([bytes[pos + 28], bytes[pos + 29]]) as usize;
        let header_end = pos + 30;
        let name_end = header_end + name_len;
        let data_start = name_end + extra_len;
        let data_end = data_start.checked_add(comp_size).ok_or("zip size overflow")?;
        if data_end > bytes.len() {
            return Err("truncated zip entry");
        }
        let name = std::str::from_utf8(&bytes[header_end..name_end])
            .map_err(|_| "non-utf8 zip entry name")?;
        if !is_plain_archive_entry(name) {
            return Err("unsafe or nested zip entry name");
        }
        entries.push(name.to_owned());
        pos = data_end;
    }
    if entries.is_empty() {
        return Err("empty or invalid stored zip archive");
    }
    Ok(entries)
}

/// 将已校验的平铺 Stored-Zip 离线包解出至 `<downloads>/<subdir>/`（原子写 + 临时文件替换）。
pub fn extract_stored_zip_package(
    bytes: &[u8],
    downloads_root: &Path,
    category: OfflineCategory,
) -> Result<Vec<PathBuf>, String> {
    let entries = validate_stored_zip_package(bytes).map_err(str::to_owned)?;
    let subdir = match category {
        OfflineCategory::Core | OfflineCategory::Dict => "dicts",
        OfflineCategory::Reverse => "reverse",
        OfflineCategory::Scheme => "schemes",
        OfflineCategory::Model => "models",
        OfflineCategory::Theme => "themes",
    };
    let dest_dir = downloads_root.join(subdir);
    std::fs::create_dir_all(&dest_dir).map_err(|e| e.to_string())?;
    let mut written = Vec::with_capacity(entries.len());
    let mut pos = 0;
    while pos + 30 <= bytes.len() {
        let sig = u32::from_le_bytes([
            bytes[pos],
            bytes[pos + 1],
            bytes[pos + 2],
            bytes[pos + 3],
        ]);
        if sig != 0x0403_4b50 {
            break;
        }
        let comp_size = u32::from_le_bytes([
            bytes[pos + 18],
            bytes[pos + 19],
            bytes[pos + 20],
            bytes[pos + 21],
        ]) as usize;
        let name_len = u16::from_le_bytes([bytes[pos + 26], bytes[pos + 27]]) as usize;
        let extra_len = u16::from_le_bytes([bytes[pos + 28], bytes[pos + 29]]) as usize;
        let header_end = pos + 30;
        let name_end = header_end + name_len;
        let data_start = name_end + extra_len;
        let data_end = data_start + comp_size;
        let name = std::str::from_utf8(&bytes[header_end..name_end]).map_err(|e| e.to_string())?;
        let target = dest_dir.join(name);
        let tmp = dest_dir.join(format!(".{name}.tmp"));
        std::fs::write(&tmp, &bytes[data_start..data_end]).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &target).map_err(|e| e.to_string())?;
        written.push(target);
        pos = data_end;
    }
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_yima_and_zhiyi_offline_package_names() {
        assert_eq!(
            OfflineCategory::from_prefix("yima-offline-core-general-v1.0.1.zip"),
            Some(OfflineCategory::Core)
        );
        assert_eq!(
            OfflineCategory::from_prefix("yima-offline-reverse-component-v1.0.0.zip"),
            Some(OfflineCategory::Reverse)
        );
        assert_eq!(
            OfflineCategory::from_prefix("zhiyi-offline-translator-v5.zip"),
            Some(OfflineCategory::Model)
        );
        assert_eq!(
            OfflineCategory::from_prefix("zhiyi-offline-glossary-20261201.zip"),
            Some(OfflineCategory::Dict)
        );
        assert!(is_plain_archive_entry("component.ymrev"));
        assert!(!is_plain_archive_entry("../evil.ym"));
        assert!(!is_plain_archive_entry("sub/file.ym"));
        assert!(!is_plain_archive_entry(".hidden"));
    }

    #[test]
    fn validates_stored_zip_and_rejects_deflated_or_traversal() {
        let make_local = |name: &str, method: u16, data: &[u8]| -> Vec<u8> {
            let mut buf = Vec::new();
            buf.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
            buf.extend_from_slice(&20u16.to_le_bytes());
            buf.extend_from_slice(&0u16.to_le_bytes());
            buf.extend_from_slice(&method.to_le_bytes());
            buf.extend_from_slice(&[0u8; 8]);
            buf.extend_from_slice(&(data.len() as u32).to_le_bytes());
            buf.extend_from_slice(&(data.len() as u32).to_le_bytes());
            buf.extend_from_slice(&(name.len() as u16).to_le_bytes());
            buf.extend_from_slice(&0u16.to_le_bytes());
            buf.extend_from_slice(name.as_bytes());
            buf.extend_from_slice(data);
            buf
        };
        let ok = make_local("component.ymrev", 0, b"rev");
        assert_eq!(
            validate_stored_zip_package(&ok),
            Ok(vec!["component.ymrev".to_owned()])
        );
        let deflated = make_local("component.ymrev", 8, b"rev");
        assert!(validate_stored_zip_package(&deflated).is_err());
        let nested = make_local("sub/component.ymrev", 0, b"rev");
        assert!(validate_stored_zip_package(&nested).is_err());
        assert!(validate_stored_zip_package(b"").is_err());

        let tmp = std::env::temp_dir().join(format!("yima-stored-extract-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let written = extract_stored_zip_package(&ok, &tmp, OfflineCategory::Reverse).unwrap();
        assert_eq!(written.len(), 1);
        assert_eq!(std::fs::read(&written[0]).unwrap(), b"rev");
        assert!(written[0].starts_with(tmp.join("reverse")));
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
