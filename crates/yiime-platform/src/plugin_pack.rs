//! 纯数据扩展插件包（`plugin.toml`）清单解析与安全校验（`WAO.2`）。
//!
//! 兼容水杉输入法（Metasequoia IME）社区纯数据包约定：只允许声明词库、辅码表、短语、
//! 音效与皮肤等静态数据资源，禁止引用原生可执行文件或越界相对路径。

use std::path::{Component, Path};

use serde::{Deserialize, Serialize};

/// 社区插件清单文件名。
pub const PLUGIN_TOML_FILE: &str = "plugin.toml";

/// 插件包允许携带的静态资源类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PluginAssetKind {
    Dict,
    Aux,
    Phrase,
    Skin,
    Sound,
    Model,
}

/// 单条插件资源声明。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginAsset {
    pub kind: PluginAssetKind,
    pub path: String,
    #[serde(default)]
    pub license: String,
}

/// `plugin.toml` 声明式清单结构。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginManifest {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub license: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub assets: Vec<PluginAsset>,
}

const FORBIDDEN_EXTS: &[&str] = &[
    "dll", "exe", "so", "dylib", "bat", "cmd", "ps1", "sh", "vbs", "js", "msi",
];

impl PluginManifest {
    /// 解析并执行安全校验（拒绝路径穿越与任何可执行脚本/动态库后缀）。
    pub fn parse_toml(text: &str) -> Result<Self, String> {
        let manifest: Self =
            toml::from_str(text).map_err(|e| format!("plugin.toml 解析失败：{e}"))?;
        manifest.validate()?;
        Ok(manifest)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.id.trim().is_empty() || self.name.trim().is_empty() {
            return Err("plugin.toml 缺少必填字段 id 或 name".to_owned());
        }
        if self.id.contains('/') || self.id.contains('\\') || self.id.contains("..") {
            return Err(format!("plugin.toml 非法插件 id：{}", self.id));
        }
        for asset in &self.assets {
            validate_asset_path(&asset.path)?;
        }
        Ok(())
    }
}

fn validate_asset_path(raw: &str) -> Result<(), String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("插件资源路径不能为空".to_owned());
    }
    let path = Path::new(trimmed);
    if path.is_absolute() {
        return Err(format!("插件资源路径禁止使用绝对路径：{trimmed}"));
    }
    for comp in path.components() {
        if !matches!(comp, Component::Normal(_)) {
            return Err(format!("插件资源路径包含非法片段：{trimmed}"));
        }
    }
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        let lower = ext.to_ascii_lowercase();
        if FORBIDDEN_EXTS.contains(&lower.as_str()) {
            return Err(format!("纯数据插件禁止包含可执行文件：{trimmed}"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_data_plugin_and_rejects_executables_or_traversal() {
        let ok = r#"
id = "msime-wanxiang-pack"
name = "万象扩展词包"
version = "1.0.0"
license = "CC-BY-4.0"

[[assets]]
kind = "dict"
path = "dicts/base.txt"
license = "CC-BY-4.0"
"#;
        let parsed = PluginManifest::parse_toml(ok).unwrap();
        assert_eq!(parsed.assets.len(), 1);
        assert_eq!(parsed.assets[0].kind, PluginAssetKind::Dict);

        let bad_exe = ok.replace("dicts/base.txt", "bin/helper.dll");
        assert!(PluginManifest::parse_toml(&bad_exe).is_err());

        let bad_trav = ok.replace("dicts/base.txt", "../escape.txt");
        assert!(PluginManifest::parse_toml(&bad_trav).is_err());
    }
}
