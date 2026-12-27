//! Android 端侧轻量模型能力画像与 `WT.4` 远端语言包清单契约（`WBO.8` 净室实现）：
//! 仅定义纯 Rust 元数据、加速器选择与净室许可证守卫，不含任何 GPL-3.0 / `CC BY-NC-SA 4.0` 权重或语料。

use serde::{Deserialize, Serialize};
use thiserror::Error;
use yiime_core::catalog_verify::{CatalogEntryMeta, CatalogPlatform, normalize_sha256_hex};

/// 移动端推理加速后端。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MobileAccelerator {
    /// ARM64/NEON 纯 CPU 通用路径（最高兼容性）。
    CpuNeon,
    /// 支持 `FEAT_DotProd` 的 INT8 CPU 路径。
    CpuInt8DotProd,
    /// Android NNAPI（API 27+ 且设备驱动稳定时启用）。
    Nnapi,
}

/// 端侧轻量化模型部署预算画像。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnDeviceModelProfile {
    pub model_id: String,
    pub quantization: String,
    pub max_ram_bytes: u64,
    pub min_nnapi_api_level: u32,
    pub preferred_accelerators: Vec<MobileAccelerator>,
    pub requires_onnx_runtime: bool,
    pub notes: String,
}

/// Android 端侧知意轻量化推荐画像（INT8，64 MiB 内存上限，API 27+ 可选 NNAPI）。
pub fn android_lightweight_profile() -> OnDeviceModelProfile {
    OnDeviceModelProfile {
        model_id: "zhiyi-mobile-int8".to_owned(),
        quantization: "int8".to_owned(),
        max_ram_bytes: 64 * 1024 * 1024,
        min_nnapi_api_level: 27,
        preferred_accelerators: vec![
            MobileAccelerator::Nnapi,
            MobileAccelerator::CpuInt8DotProd,
            MobileAccelerator::CpuNeon,
        ],
        requires_onnx_runtime: false,
        notes: "Clean-room self-trained weights only; no CC BY-NC-SA weights permitted.".to_owned(),
    }
}

/// 根据设备能力选择最佳可用加速后端，NNAPI 不可用或被关闭时安全回退 CPU。
pub fn select_accelerator(
    profile: &OnDeviceModelProfile,
    api_level: u32,
    has_dotprod: bool,
    nnapi_enabled: bool,
) -> MobileAccelerator {
    for candidate in &profile.preferred_accelerators {
        match candidate {
            MobileAccelerator::Nnapi
                if nnapi_enabled && api_level >= profile.min_nnapi_api_level =>
            {
                return MobileAccelerator::Nnapi;
            }
            MobileAccelerator::CpuInt8DotProd if has_dotprod => {
                return MobileAccelerator::CpuInt8DotProd;
            }
            MobileAccelerator::CpuNeon => return MobileAccelerator::CpuNeon,
            _ => continue,
        }
    }
    MobileAccelerator::CpuNeon
}

/// `WT.4` 远端按需语言包标识。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LanguagePackId {
    #[serde(rename = "zh-Hant")]
    ZhHant,
    #[serde(rename = "yue")]
    Yue,
    #[serde(rename = "zhuyin")]
    Zhuyin,
}

impl LanguagePackId {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ZhHant => "zh-Hant",
            Self::Yue => "yue",
            Self::Zhuyin => "zhuyin",
        }
    }
}

/// `WT.4` 远端语言包清单契约（对齐 `WBN.2` 单源目录与零 OpenSSL `SHA-256` 校验）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteLanguagePackManifest {
    pub pack_id: LanguagePackId,
    pub version: String,
    pub sha256: String,
    pub size_bytes: u64,
    pub license: String,
    pub min_app_version: String,
    pub platforms: Vec<String>,
}

/// 远端语言包清单校验错误。
#[derive(Debug, Error)]
pub enum LanguagePackError {
    #[error("language pack '{0}' has empty size_bytes")]
    EmptySize(String),
    #[error("language pack '{0}' has invalid sha256 digest")]
    InvalidDigest(String),
    #[error("language pack '{pack}' uses disallowed license '{license}' (clean-room policy)")]
    DisallowedLicense { pack: String, license: String },
    #[error("language pack '{pack}' does not target platform '{platform}'")]
    UnsupportedPlatform {
        pack: String,
        platform: &'static str,
    },
}

impl RemoteLanguagePackManifest {
    /// 转换为 `yiime_core::catalog_verify::CatalogEntryMeta`，复用零 OpenSSL `SHA-256` 校验器。
    pub fn as_catalog_entry(&self) -> CatalogEntryMeta {
        CatalogEntryMeta {
            id: format!("langpack-{}", self.pack_id.as_str()),
            domain: "language_packs".to_owned(),
            version: self.version.clone(),
            sha256: self.sha256.clone(),
            size_bytes: self.size_bytes,
            platforms: self.platforms.clone(),
            mirrors: Vec::new(),
        }
    }

    /// 校验摘要格式、非空字节数、目标平台与净室许可证红线（拒绝 `GPL-3.0` / `CC BY-NC-SA`）。
    pub fn validate(&self, platform: CatalogPlatform) -> Result<(), LanguagePackError> {
        let pack = self.pack_id.as_str().to_owned();
        if self.size_bytes == 0 {
            return Err(LanguagePackError::EmptySize(pack));
        }
        normalize_sha256_hex(&pack, &self.sha256)
            .map_err(|_| LanguagePackError::InvalidDigest(pack.clone()))?;
        let lic_norm = self.license.trim().to_ascii_lowercase();
        if lic_norm.is_empty() || lic_norm.contains("nc-sa") || lic_norm.contains("gpl-3") {
            return Err(LanguagePackError::DisallowedLicense {
                pack,
                license: self.license.clone(),
            });
        }
        if !self.as_catalog_entry().supports_platform(platform) {
            return Err(LanguagePackError::UnsupportedPlatform {
                pack,
                platform: platform.as_str(),
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accelerator_selection_respects_api_level_dotprod_and_nnapi_toggle() {
        let profile = android_lightweight_profile();
        assert_eq!(profile.quantization, "int8");
        assert_eq!(
            select_accelerator(&profile, 34, true, true),
            MobileAccelerator::Nnapi
        );
        assert_eq!(
            select_accelerator(&profile, 34, true, false),
            MobileAccelerator::CpuInt8DotProd
        );
        assert_eq!(
            select_accelerator(&profile, 26, true, true),
            MobileAccelerator::CpuInt8DotProd
        );
        assert_eq!(
            select_accelerator(&profile, 26, false, false),
            MobileAccelerator::CpuNeon
        );
    }

    #[test]
    fn language_pack_manifest_validates_digest_platform_and_clean_room_license() {
        let ok = RemoteLanguagePackManifest {
            pack_id: LanguagePackId::Yue,
            version: "1.0.0".to_owned(),
            sha256: "a".repeat(64),
            size_bytes: 1024,
            license: "Apache-2.0".to_owned(),
            min_app_version: "1.4.0".to_owned(),
            platforms: vec!["android".to_owned(), "macos".to_owned()],
        };
        assert!(ok.validate(CatalogPlatform::Android).is_ok());
        assert!(matches!(
            ok.validate(CatalogPlatform::Linux),
            Err(LanguagePackError::UnsupportedPlatform { .. })
        ));

        let nc_sa = RemoteLanguagePackManifest {
            license: "CC BY-NC-SA 4.0".to_owned(),
            ..ok.clone()
        };
        assert!(matches!(
            nc_sa.validate(CatalogPlatform::Android),
            Err(LanguagePackError::DisallowedLicense { .. })
        ));

        let gpl = RemoteLanguagePackManifest {
            license: "GPL-3.0-only".to_owned(),
            ..ok
        };
        assert!(matches!(
            gpl.validate(CatalogPlatform::Android),
            Err(LanguagePackError::DisallowedLicense { .. })
        ));
    }
}
