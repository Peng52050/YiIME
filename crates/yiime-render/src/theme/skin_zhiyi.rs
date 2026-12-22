//! 知意皮肤包（`skin.json`）净室兼容适配与图片安全校验。
//!
//! 仅依据公开皮肤格式规范用 Rust 独立实现（零拷贝 GPL-3.0-only 源码），
//! 保护 `yiime-render` 的 `GPL-3.0-or-later OR LicenseRef-Yima-Commercial` 双许可。

use std::path::Component;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::ThemeError;

/// 知意皮肤清单文件名。
pub const SKIN_JSON_FILE: &str = "skin.json";

/// 光标行遮挡处理策略。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CaretOverlapMode {
    #[default]
    Show,
    Hide,
}

/// 展开面板可选配置。
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct ZhiyiExpandedSpec {
    #[serde(default)]
    pub cell_min_width: Option<f32>,
}

/// `skin.json` 核心元数据（支持单外观 `base`、`glass`、`caret_overlap`、展开最小格宽与深浅双皮肤联动）。
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ZhiyiSkinManifest {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub version: String,
    /// 基础外观（`"light"` / `"dark"`）。
    #[serde(default = "default_light")]
    pub base: String,
    /// 是否将皮肤底面置于系统毛玻璃之上。
    #[serde(default)]
    pub glass: bool,
    /// 立绘或装饰层伸入光标行时的处理方式。
    #[serde(default)]
    pub caret_overlap: CaretOverlapMode,
    /// 可选展开面板配置。
    #[serde(default)]
    pub expanded: ZhiyiExpandedSpec,
    /// 可选背景图片相对路径（须通过安全路径与魔数校验）。
    #[serde(default)]
    pub background: Option<String>,
}

fn default_light() -> String {
    "light".to_owned()
}

impl ZhiyiSkinManifest {
    pub fn parse_json(bytes: &[u8]) -> Result<Self, String> {
        let manifest: Self =
            serde_json::from_slice(bytes).map_err(|e| format!("skin.json 解析失败：{e}"))?;
        if let Some(bg) = manifest.background.as_deref()
            && !is_safe_skin_rel_path(bg)
        {
            return Err(format!("skin.json 包含越界背景路径：{bg}"));
        }
        Ok(manifest)
    }

    pub fn is_dark(&self) -> bool {
        self.base.eq_ignore_ascii_case("dark")
    }
}

/// 读取知意皮肤目录（`dir/skin.json`），校验路径穿越与图片头后翻译为以 `zhiyi` 为基座的主题 JSON。
pub fn read_dir(dir: &Path, id: &str) -> Result<serde_json::Value, ThemeError> {
    let manifest_path = dir.join(SKIN_JSON_FILE);
    let raw = std::fs::read(&manifest_path)?;
    let manifest = ZhiyiSkinManifest::parse_json(&raw).map_err(|message| ThemeError::Invalid {
        file: SKIN_JSON_FILE.to_owned(),
        path: String::new(),
        message,
    })?;
    if let Some(bg) = manifest.background.as_deref().filter(|s| !s.is_empty()) {
        if !is_safe_skin_rel_path(bg) {
            return Err(ThemeError::Invalid {
                file: SKIN_JSON_FILE.to_owned(),
                path: "background".to_owned(),
                message: format!("unsafe background path: {bg}"),
            });
        }
        let img_path = dir.join(bg);
        if img_path.is_file() {
            let bytes = std::fs::read(&img_path)?;
            validate_skin_image_bytes(&bytes).map_err(|msg| ThemeError::Invalid {
                file: bg.to_owned(),
                path: "background".to_owned(),
                message: msg.to_owned(),
            })?;
        }
    }
    let display_name = if manifest.name.trim().is_empty() {
        id.to_owned()
    } else {
        manifest.name.trim().to_owned()
    };
    let obj = serde_json::json!({
        "schema": 1,
        "extends": "zhiyi",
        "meta": {
            "id": id,
            "name": display_name,
            "author": manifest.author,
            "appearance": if manifest.is_dark() { "dark" } else { "light" },
        }
    });
    Ok(obj)
}

/// 根据系统深浅色与用户配置挑选当前生效皮肤 ID（空串回退内置知意浅/深色）。
pub fn resolve_follow_system_skin<'a>(
    follow_system: bool,
    system_dark: bool,
    skin_light: &'a str,
    skin_dark: &'a str,
) -> &'a str {
    if !follow_system {
        return if !skin_light.trim().is_empty() {
            skin_light.trim()
        } else {
            "zhiyi"
        };
    }
    let chosen = if system_dark { skin_dark } else { skin_light }.trim();
    if chosen.is_empty() { "zhiyi" } else { chosen }
}

/// 校验皮肤 zip 内相对路径（严防 Zip-Slip / 绝对路径 / Windows 盘符）。
pub fn is_safe_skin_rel_path(rel: &str) -> bool {
    if rel.is_empty() || rel.contains('\0') || rel.starts_with('/') || rel.starts_with('\\') {
        return false;
    }
    if rel.as_bytes().get(1) == Some(&b':') {
        return false;
    }
    Path::new(rel)
        .components()
        .all(|c| matches!(c, Component::Normal(_)))
}

/// 解析 JPEG APP1 EXIF IFD0 中的 Orientation 标签（`0x0112`，返回 `1..=8`）。
/// 任何截断或畸形段均安全返回 `None`，不触发 panic。
pub fn jpeg_exif_orientation(bytes: &[u8]) -> Option<u16> {
    if bytes.len() < 4 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
        return None;
    }
    let mut pos = 2;
    while pos + 4 <= bytes.len() {
        if bytes[pos] != 0xFF {
            return None;
        }
        let marker = bytes[pos + 1];
        if marker == 0xDA || marker == 0xD9 {
            return None;
        }
        let seg_len = usize::from(u16::from_be_bytes([bytes[pos + 2], bytes[pos + 3]]));
        if seg_len < 2 || pos + 2 + seg_len > bytes.len() {
            return None;
        }
        if marker == 0xE1 && seg_len >= 16 {
            let payload = &bytes[pos + 4..pos + 2 + seg_len];
            if payload.starts_with(b"Exif\0\0") {
                return parse_tiff_orientation(&payload[6..]);
            }
        }
        pos += 2 + seg_len;
    }
    None
}

fn parse_tiff_orientation(tiff: &[u8]) -> Option<u16> {
    if tiff.len() < 8 {
        return None;
    }
    let little = match &tiff[0..2] {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let read_u16 = |off: usize| -> Option<u16> {
        let s = tiff.get(off..off + 2)?;
        Some(if little {
            u16::from_le_bytes([s[0], s[1]])
        } else {
            u16::from_be_bytes([s[0], s[1]])
        })
    };
    let read_u32 = |off: usize| -> Option<u32> {
        let s = tiff.get(off..off + 4)?;
        Some(if little {
            u32::from_le_bytes([s[0], s[1], s[2], s[3]])
        } else {
            u32::from_be_bytes([s[0], s[1], s[2], s[3]])
        })
    };
    if read_u16(2)? != 42 {
        return None;
    }
    let ifd_off = read_u32(4)? as usize;
    let count = usize::from(read_u16(ifd_off)?);
    let mut entry = ifd_off + 2;
    for _ in 0..count {
        if entry + 12 > tiff.len() {
            return None;
        }
        let tag = read_u16(entry)?;
        if tag == 0x0112 {
            let val = read_u16(entry + 8)?;
            return (1..=8).contains(&val).then_some(val);
        }
        entry += 12;
    }
    None
}

/// 最小安全图片格式校验：检查 PNG 签名 + IHDR 块，或 JPEG SOI 标记（防止畸形文件拖垮渲染器）。
pub fn validate_skin_image_bytes(bytes: &[u8]) -> Result<&'static str, &'static str> {
    const PNG_SIG: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    if bytes.len() >= 24 && bytes[..8] == PNG_SIG && &bytes[12..16] == b"IHDR" {
        let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
        let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
        if width == 0 || height == 0 || width > 8192 || height > 8192 {
            return Err("PNG dimensions out of safe bounds");
        }
        return Ok("png");
    }
    if bytes.len() >= 4 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        return Ok("jpeg");
    }
    Err("unsupported or malformed image header")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_skin_manifest_paths_and_image_headers() {
        let raw = br#"{
            "name": "Demo",
            "base": "dark",
            "glass": true,
            "caret_overlap": "hide",
            "expanded": { "cell_min_width": 84.0 },
            "background": "assets/bg.png"
        }"#;
        let parsed = ZhiyiSkinManifest::parse_json(raw).unwrap();
        assert!(parsed.is_dark());
        assert!(parsed.glass);
        assert_eq!(parsed.caret_overlap, CaretOverlapMode::Hide);
        assert_eq!(parsed.expanded.cell_min_width, Some(84.0));

        assert!(!is_safe_skin_rel_path("../secret.png"));
        assert!(!is_safe_skin_rel_path("C:\\windows\\bg.png"));
        assert!(is_safe_skin_rel_path("assets/bg.png"));

        assert_eq!(
            resolve_follow_system_skin(true, true, "light-id", "dark-id"),
            "dark-id"
        );
        assert_eq!(
            resolve_follow_system_skin(true, false, "", "dark-id"),
            "zhiyi"
        );

        let mut png = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
        png.extend_from_slice(&13u32.to_be_bytes());
        png.extend_from_slice(b"IHDR");
        png.extend_from_slice(&640u32.to_be_bytes());
        png.extend_from_slice(&480u32.to_be_bytes());
        assert_eq!(validate_skin_image_bytes(&png), Ok("png"));
        assert!(validate_skin_image_bytes(b"not-an-image").is_err());

        // JPEG SOI + APP1 Exif (little-endian) with Orientation tag 0x0112 = 6 (90° CW)
        let mut tiff = Vec::new();
        tiff.extend_from_slice(b"II");
        tiff.extend_from_slice(&42u16.to_le_bytes());
        tiff.extend_from_slice(&8u32.to_le_bytes());
        tiff.extend_from_slice(&1u16.to_le_bytes());
        tiff.extend_from_slice(&0x0112u16.to_le_bytes());
        tiff.extend_from_slice(&3u16.to_le_bytes());
        tiff.extend_from_slice(&1u32.to_le_bytes());
        tiff.extend_from_slice(&6u16.to_le_bytes());
        tiff.extend_from_slice(&0u16.to_le_bytes());
        let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE1];
        let seg_len = (2 + 6 + tiff.len()) as u16;
        jpeg.extend_from_slice(&seg_len.to_be_bytes());
        jpeg.extend_from_slice(b"Exif\0\0");
        jpeg.extend_from_slice(&tiff);
        assert_eq!(jpeg_exif_orientation(&jpeg), Some(6));
        assert_eq!(jpeg_exif_orientation(b"\xFF\xD8\xFF\xD9"), None);

        // End-to-end Theme::from_skin_zhiyi_dir roundtrip + traversal rejection
        let dir = std::env::temp_dir().join(format!("yima-zhiyi-skin-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join(SKIN_JSON_FILE),
            br#"{"name":"Zhiyi Demo","base":"dark"}"#,
        )
        .unwrap();
        let theme = super::super::Theme::from_skin_zhiyi_dir(&dir, "zhiyi-demo", true).unwrap();
        assert_eq!(theme.id(), "zhiyi-demo");
        assert_eq!(theme.name(), "Zhiyi Demo");
        assert_eq!(theme.locked_dark(), Some(true));
        std::fs::write(
            dir.join(SKIN_JSON_FILE),
            br#"{"name":"Bad","background":"../secret.png"}"#,
        )
        .unwrap();
        assert!(super::super::Theme::from_skin_zhiyi_dir(&dir, "zhiyi-demo", false).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
