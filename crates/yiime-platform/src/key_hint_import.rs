//! 自定义方案键位图导入校验器（`WCL.6`）：
//! - 推荐结构化动态联动格式：`key_hint.json` / `key_hint.toml`（≤ 512 KB，单键 SVG ≤ 16 KB）
//! - 兼容静态底图格式：`key_hint.{svg,png,webp}`（SVG ≤ 512 KB，PNG/WebP ≤ 2 MB）
//! - 安全门禁：严禁 `<script>`、`<foreignObject>`、`javascript:` 与外链 `http://` / `https://` 资源。

use std::path::Path;

use serde::{Deserialize, Serialize};

pub const MAX_KEY_HINT_MANIFEST_BYTES: usize = 512 * 1024;
pub const MAX_KEY_HINT_KEY_SVG_BYTES: usize = 16 * 1024;
pub const MAX_KEY_HINT_IMAGE_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyHintCapSpec {
    pub key: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub zone: Option<String>,
    #[serde(default)]
    pub initial: Option<String>,
    #[serde(default)]
    pub finals: Vec<String>,
    #[serde(default)]
    pub roots: Vec<String>,
    #[serde(default)]
    pub svg: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyHintManifest {
    pub schema_version: u32,
    pub scheme_id: String,
    pub rows: Vec<Vec<KeyHintCapSpec>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyHintAssetKind {
    DynamicManifest,
    StaticSvg,
    StaticRaster,
}

pub fn check_svg_safety(svg: &str, max_bytes: usize) -> Result<(), String> {
    if svg.len() > max_bytes {
        return Err(format!(
            "SVG size {} exceeds limit {}",
            svg.len(),
            max_bytes
        ));
    }
    let lower = svg.to_ascii_lowercase();
    for forbidden in [
        "<script",
        "<foreignobject",
        "javascript:",
        "http://",
        "https://",
        "<!entity",
    ] {
        // 允许标准 SVG 命名空间 xmlns="http://www.w3.org/2000/svg"
        if forbidden == "http://" {
            let stripped = lower.replace("http://www.w3.org/2000/svg", "");
            if stripped.contains("http://") {
                return Err("SVG contains forbidden external http:// reference".to_owned());
            }
            continue;
        }
        if lower.contains(forbidden) {
            return Err(format!("SVG contains forbidden token: {forbidden}"));
        }
    }
    Ok(())
}

pub fn validate_key_hint_manifest_bytes(
    bytes: &[u8],
    is_toml: bool,
) -> Result<KeyHintManifest, String> {
    if bytes.len() > MAX_KEY_HINT_MANIFEST_BYTES {
        return Err(format!(
            "key hint manifest {} bytes exceeds limit {}",
            bytes.len(),
            MAX_KEY_HINT_MANIFEST_BYTES
        ));
    }
    let manifest: KeyHintManifest = if is_toml {
        let raw = std::str::from_utf8(bytes).map_err(|e| format!("invalid UTF-8: {e}"))?;
        toml::from_str(raw).map_err(|e| format!("invalid TOML key hint: {e}"))?
    } else {
        serde_json::from_slice(bytes).map_err(|e| format!("invalid JSON key hint: {e}"))?
    };
    if manifest.schema_version != 1 {
        return Err(format!(
            "unsupported schema_version {} (expected 1)",
            manifest.schema_version
        ));
    }
    if manifest.scheme_id.trim().is_empty() {
        return Err("scheme_id must not be empty".to_owned());
    }
    if !(3..=4).contains(&manifest.rows.len()) {
        return Err(format!(
            "rows length {} must be 3 or 4",
            manifest.rows.len()
        ));
    }
    for row in &manifest.rows {
        for cap in row {
            if cap.key.trim().is_empty() {
                return Err("key cap must not have empty key".to_owned());
            }
            if let Some(svg) = cap.svg.as_deref() {
                check_svg_safety(svg, MAX_KEY_HINT_KEY_SVG_BYTES)?;
            }
        }
    }
    Ok(manifest)
}

pub fn validate_static_key_hint_file(path: &Path) -> Result<KeyHintAssetKind, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("stat failed: {e}"))?;
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "json" | "toml" => {
            let bytes = std::fs::read(path).map_err(|e| format!("read failed: {e}"))?;
            validate_key_hint_manifest_bytes(&bytes, ext == "toml")?;
            Ok(KeyHintAssetKind::DynamicManifest)
        }
        "svg" => {
            if meta.len() as usize > MAX_KEY_HINT_MANIFEST_BYTES {
                return Err("static SVG exceeds 512 KB limit".to_owned());
            }
            let raw = std::fs::read_to_string(path).map_err(|e| format!("read failed: {e}"))?;
            check_svg_safety(&raw, MAX_KEY_HINT_MANIFEST_BYTES)?;
            Ok(KeyHintAssetKind::StaticSvg)
        }
        "png" | "webp" => {
            if meta.len() as usize > MAX_KEY_HINT_IMAGE_BYTES {
                return Err("static image exceeds 2 MB limit".to_owned());
            }
            Ok(KeyHintAssetKind::StaticRaster)
        }
        _ => Err(format!("unsupported key hint extension: .{ext}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_dynamic_json_and_blocks_unsafe_svg() {
        let valid = br#"{
            "schema_version": 1,
            "scheme_id": "demo",
            "rows": [
                [{"key": "q", "label": "Q", "svg": "<svg xmlns=\"http://www.w3.org/2000/svg\"><path d=\"M0 0L1 1\"/></svg>"}],
                [{"key": "a", "label": "A"}],
                [{"key": "z", "label": "Z"}]
            ]
        }"#;
        let parsed = validate_key_hint_manifest_bytes(valid, false).unwrap();
        assert_eq!(parsed.scheme_id, "demo");

        let bad_script = "<svg><script>alert(1)</script></svg>";
        assert!(check_svg_safety(bad_script, MAX_KEY_HINT_KEY_SVG_BYTES).is_err());
        let bad_ext = "<svg><image href=\"https://evil.example/a.png\"/></svg>";
        assert!(check_svg_safety(bad_ext, MAX_KEY_HINT_KEY_SVG_BYTES).is_err());
        let bad_fo = "<svg><foreignObject/></svg>";
        assert!(check_svg_safety(bad_fo, MAX_KEY_HINT_KEY_SVG_BYTES).is_err());
        let bad_rows = br#"{"schema_version":1,"scheme_id":"demo","rows":[[{"key":"q"}]]}"#;
        assert!(validate_key_hint_manifest_bytes(bad_rows, false).is_err());
    }
}
