//! 零 OpenSSL 纯 Rust 单源目录校验器（`WBO.8` / `WBN.2` 对齐）：
//! 供 Windows、macOS、Linux 与 Android 共用（无 `native-tls` / OpenSSL 依赖），
//! 在加载或安装目录制品前统一校验目标平台、`size_bytes` 与 `SHA-256` 摘要。

use std::fmt::Write as _;
use std::fs::File;
use std::io::Read;
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;

/// 目录条目声明的目标平台标识。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CatalogPlatform {
    Windows,
    Macos,
    Linux,
    Android,
}

impl CatalogPlatform {
    /// 与 `assets/catalog/src/**/*.yaml` 对齐的稳定小写平台名。
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Windows => "windows",
            Self::Macos => "macos",
            Self::Linux => "linux",
            Self::Android => "android",
        }
    }

    /// 大小写不敏感解析平台名；不支持的标识返回 `None`。
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "windows" | "win" | "win32" => Some(Self::Windows),
            "macos" | "darwin" | "osx" => Some(Self::Macos),
            "linux" => Some(Self::Linux),
            "android" => Some(Self::Android),
            _ => None,
        }
    }
}

/// 单个镜像下载源描述。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogMirror {
    pub name: String,
    pub url: String,
}

/// 与 `WBN.2` 单源目录 YAML / 生成索引兼容的轻量校验元数据。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CatalogEntryMeta {
    pub id: String,
    pub domain: String,
    pub version: String,
    pub sha256: String,
    #[serde(alias = "sizeBytes")]
    pub size_bytes: u64,
    /// 为空表示全平台通用；非空时必须包含当前平台。
    pub platforms: Vec<String>,
    pub mirrors: Vec<CatalogMirror>,
}

impl CatalogEntryMeta {
    /// 该条目是否允许在指定平台安装/展示。
    pub fn supports_platform(&self, platform: CatalogPlatform) -> bool {
        self.platforms.is_empty()
            || self
                .platforms
                .iter()
                .any(|raw| CatalogPlatform::parse(raw) == Some(platform))
    }
}

/// 目录校验错误。
#[derive(Debug, Error)]
pub enum CatalogVerifyError {
    #[error("entry '{id}' does not support platform '{platform}'")]
    UnsupportedPlatform { id: String, platform: &'static str },
    #[error("entry '{id}' has invalid sha256 hex digest '{digest}'")]
    InvalidHexDigest { id: String, digest: String },
    #[error("entry '{id}' size mismatch: expected {expected} bytes, got {actual} bytes")]
    SizeMismatch {
        id: String,
        expected: u64,
        actual: u64,
    },
    #[error("entry '{id}' sha256 mismatch: expected {expected}, got {actual}")]
    HashMismatch {
        id: String,
        expected: String,
        actual: String,
    },
    #[error("failed to read catalog artifact: {0}")]
    Io(#[from] std::io::Error),
}

/// 计算内存字节切片的小写十六进制 `SHA-256`。
pub fn sha256_hex_bytes(bytes: &[u8]) -> String {
    hex_lower(&Sha256::digest(bytes))
}

/// 以 64 KiB 固定缓冲流式计算文件大小与小写十六进制 `SHA-256`，避免大词库峰值内存。
pub fn sha256_hex_file(path: &Path) -> Result<(u64, String), CatalogVerifyError> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        total += n as u64;
        hasher.update(&buf[..n]);
    }
    Ok((total, hex_lower(&hasher.finalize())))
}

/// 校验 64 位十六进制 `SHA-256` 摘要并规范化为小写。
pub fn normalize_sha256_hex(id: &str, raw: &str) -> Result<String, CatalogVerifyError> {
    let trimmed = raw.trim();
    if trimmed.len() != 64 || !trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(CatalogVerifyError::InvalidHexDigest {
            id: id.to_owned(),
            digest: raw.to_owned(),
        });
    }
    Ok(trimmed.to_ascii_lowercase())
}

/// 常量时间等长十六进制摘要比较。
pub fn digests_equal(expected_lower: &str, actual_lower: &str) -> bool {
    if expected_lower.len() != actual_lower.len() {
        return false;
    }
    let mut diff = 0u8;
    for (a, b) in expected_lower.bytes().zip(actual_lower.bytes()) {
        diff |= a ^ b;
    }
    diff == 0
}

/// 校验内存中的目录制品字节（平台 + 字节数 + `SHA-256`）。
pub fn verify_bytes(
    entry: &CatalogEntryMeta,
    bytes: &[u8],
    platform: CatalogPlatform,
) -> Result<(), CatalogVerifyError> {
    check_platform_and_size(entry, bytes.len() as u64, platform)?;
    let expected = normalize_sha256_hex(&entry.id, &entry.sha256)?;
    let actual = sha256_hex_bytes(bytes);
    if !digests_equal(&expected, &actual) {
        return Err(CatalogVerifyError::HashMismatch {
            id: entry.id.clone(),
            expected,
            actual,
        });
    }
    Ok(())
}

/// 流式校验本地文件（平台 + 字节数 + `SHA-256`）。
pub fn verify_file(
    entry: &CatalogEntryMeta,
    path: &Path,
    platform: CatalogPlatform,
) -> Result<(), CatalogVerifyError> {
    if !entry.supports_platform(platform) {
        return Err(CatalogVerifyError::UnsupportedPlatform {
            id: entry.id.clone(),
            platform: platform.as_str(),
        });
    }
    let (actual_size, actual_hash) = sha256_hex_file(path)?;
    if entry.size_bytes > 0 && actual_size != entry.size_bytes {
        return Err(CatalogVerifyError::SizeMismatch {
            id: entry.id.clone(),
            expected: entry.size_bytes,
            actual: actual_size,
        });
    }
    let expected = normalize_sha256_hex(&entry.id, &entry.sha256)?;
    if !digests_equal(&expected, &actual_hash) {
        return Err(CatalogVerifyError::HashMismatch {
            id: entry.id.clone(),
            expected,
            actual: actual_hash,
        });
    }
    Ok(())
}

/// 按目标平台过滤目录条目列表。
pub fn filter_entries_for_platform(
    entries: &[CatalogEntryMeta],
    platform: CatalogPlatform,
) -> Vec<&CatalogEntryMeta> {
    entries
        .iter()
        .filter(|entry| entry.supports_platform(platform))
        .collect()
}

fn check_platform_and_size(
    entry: &CatalogEntryMeta,
    actual_size: u64,
    platform: CatalogPlatform,
) -> Result<(), CatalogVerifyError> {
    if !entry.supports_platform(platform) {
        return Err(CatalogVerifyError::UnsupportedPlatform {
            id: entry.id.clone(),
            platform: platform.as_str(),
        });
    }
    if entry.size_bytes > 0 && actual_size != entry.size_bytes {
        return Err(CatalogVerifyError::SizeMismatch {
            id: entry.id.clone(),
            expected: entry.size_bytes,
            actual: actual_size,
        });
    }
    Ok(())
}

fn hex_lower(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_entry(payload: &[u8]) -> CatalogEntryMeta {
        CatalogEntryMeta {
            id: "dict-base".to_owned(),
            domain: "dicts".to_owned(),
            version: "1.0.0".to_owned(),
            sha256: sha256_hex_bytes(payload),
            size_bytes: payload.len() as u64,
            platforms: vec!["windows".to_owned(), "android".to_owned()],
            mirrors: vec![CatalogMirror {
                name: "cdn".to_owned(),
                url: "https://example.invalid/base.yiz".to_owned(),
            }],
        }
    }

    #[test]
    fn verifies_bytes_and_uppercase_digest_and_filters_platforms() {
        let data = b"yiime-clean-room-catalog-payload";
        let mut entry = sample_entry(data);
        entry.sha256 = entry.sha256.to_ascii_uppercase();

        assert!(verify_bytes(&entry, data, CatalogPlatform::Android).is_ok());
        assert!(matches!(
            verify_bytes(&entry, data, CatalogPlatform::Macos),
            Err(CatalogVerifyError::UnsupportedPlatform { .. })
        ));
        assert!(matches!(
            verify_bytes(&entry, b"short", CatalogPlatform::Windows),
            Err(CatalogVerifyError::SizeMismatch { .. })
        ));
        let mut tampered = data.to_vec();
        tampered[0] ^= 0x01;
        assert!(matches!(
            verify_bytes(&entry, &tampered, CatalogPlatform::Windows),
            Err(CatalogVerifyError::HashMismatch { .. })
        ));
        entry.sha256 = "not-a-sha256".to_owned();
        assert!(matches!(
            verify_bytes(&entry, data, CatalogPlatform::Windows),
            Err(CatalogVerifyError::InvalidHexDigest { .. })
        ));

        let universal = CatalogEntryMeta {
            id: "shared".to_owned(),
            ..CatalogEntryMeta::default()
        };
        let list = [sample_entry(data), universal];
        assert_eq!(
            filter_entries_for_platform(&list, CatalogPlatform::Macos)
                .into_iter()
                .map(|e| e.id.as_str())
                .collect::<Vec<_>>(),
            vec!["shared"]
        );
    }

    #[test]
    fn verifies_file_streaming_and_accepts_camel_case_size_bytes() {
        let dir = std::env::temp_dir().join(format!("yiime-cat-verify-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("pack.bin");
        let payload = vec![0x5Au8; 100 * 1024];
        std::fs::write(&path, &payload).unwrap();

        let digest = sha256_hex_bytes(&payload);
        let toml_text = format!(
            "id = \"wt4-yue\"\ndomain = \"dicts\"\nversion = \"1\"\nsha256 = \"{digest}\"\nsizeBytes = {}\nplatforms = [\"android\"]\n",
            payload.len()
        );
        let parsed: CatalogEntryMeta = toml::from_str(&toml_text).unwrap();
        assert_eq!(parsed.size_bytes, payload.len() as u64);
        assert!(verify_file(&parsed, &path, CatalogPlatform::Android).is_ok());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
