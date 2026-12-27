//! 插件 v2 声明式 Manifest 与 `/v2/index.json` 索引 Schema（净室实现）。
//!
//! 在保留 `protocol = 0` 旧版清单完全向后兼容的前提下，新增最小权限声明：
//! - `activation`：按需 / 启动 / 能力 / 方案激活时机；
//! - `platforms`：运行平台白名单（空列表表示不限制，兼容旧版）；
//! - `network`：默认拒绝（deny-by-default）的外发主机白名单；
//! - `/v2/index.json`：独立的 v2 插件索引契约校验。

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::{PluginCapability, PluginError, PluginManifest, is_valid_plugin_id};

/// 声明式 v2 插件协议版本。
pub const PLUGIN_PROTOCOL_V2: u32 = 2;

/// 独立的 v2 插件索引路径。
pub const PLUGIN_INDEX_V2_PATH: &str = "/v2/index.json";

/// v2 索引 schema 版本。
pub const PLUGIN_INDEX_V2_SCHEMA_VERSION: u32 = 2;

/// 单个插件允许声明的网络主机白名单上限。
pub const MAX_NETWORK_HOSTS: usize = 32;

/// 支持的运行平台标识。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PluginPlatform {
    Windows,
    Macos,
    Linux,
    Android,
}

impl PluginPlatform {
    /// 返回当前编译目标对应的平台枚举（未知目标返回 `None`）。
    pub const fn current() -> Option<Self> {
        #[cfg(target_os = "windows")]
        {
            Some(Self::Windows)
        }
        #[cfg(target_os = "macos")]
        {
            Some(Self::Macos)
        }
        #[cfg(target_os = "linux")]
        {
            Some(Self::Linux)
        }
        #[cfg(target_os = "android")]
        {
            Some(Self::Android)
        }
        #[cfg(not(any(
            target_os = "windows",
            target_os = "macos",
            target_os = "linux",
            target_os = "android"
        )))]
        {
            None
        }
    }
}

/// 插件激活策略。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActivationMode {
    #[default]
    OnDemand,
    OnStartup,
    OnCapability,
    OnScheme,
}

/// 插件激活条件声明。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PluginActivation {
    #[serde(default)]
    pub mode: ActivationMode,
    #[serde(default)]
    pub schemes: Vec<String>,
    #[serde(default)]
    pub languages: Vec<String>,
}

impl PluginActivation {
    pub fn validate(&self) -> Result<(), PluginError> {
        if self.mode == ActivationMode::OnScheme && self.schemes.is_empty() {
            return Err(PluginError::InvalidManifest(
                "on_scheme activation requires non-empty `schemes`".into(),
            ));
        }
        if self.schemes.len() > 64 || self.languages.len() > 64 {
            return Err(PluginError::InvalidManifest(
                "activation filter list exceeds 64 entries".into(),
            ));
        }
        for s in self.schemes.iter().chain(self.languages.iter()) {
            if s.trim().is_empty() || s.len() > 64 {
                return Err(PluginError::InvalidManifest(
                    "invalid activation filter token".into(),
                ));
            }
        }
        Ok(())
    }

    /// 判断给定方案/语言是否满足激活条件。
    pub fn matches(&self, scheme: Option<&str>, language: Option<&str>) -> bool {
        let scheme_ok = self.schemes.is_empty()
            || scheme.is_some_and(|s| self.schemes.iter().any(|x| x.eq_ignore_ascii_case(s)));
        let lang_ok = self.languages.is_empty()
            || language.is_some_and(|l| self.languages.iter().any(|x| x.eq_ignore_ascii_case(l)));
        scheme_ok && lang_ok
    }
}

fn default_true() -> bool {
    true
}

/// 默认拒绝的网络访问白名单。
///
/// 空 `hosts` 表示完全离线，禁止任何外发网络访问。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetworkAllowlist {
    #[serde(default)]
    pub hosts: Vec<String>,
    #[serde(default = "default_true")]
    pub https_only: bool,
}

impl Default for NetworkAllowlist {
    fn default() -> Self {
        Self {
            hosts: Vec::new(),
            https_only: true,
        }
    }
}

impl NetworkAllowlist {
    pub fn is_offline(&self) -> bool {
        self.hosts.is_empty()
    }

    pub fn validate(&self) -> Result<(), PluginError> {
        if self.hosts.len() > MAX_NETWORK_HOSTS {
            return Err(PluginError::InvalidManifest(format!(
                "network host allowlist exceeds {MAX_NETWORK_HOSTS} entries"
            )));
        }
        for entry in &self.hosts {
            validate_host_pattern(entry)?;
        }
        Ok(())
    }

    /// 判断目标 URL（或裸主机名）是否在允许列表中。
    pub fn allows_target(&self, target: &str) -> bool {
        if self.hosts.is_empty() {
            return false;
        }
        let Some((scheme, host)) = parse_url_scheme_and_host(target) else {
            return false;
        };
        if self.https_only && !matches!(scheme, Some("https")) {
            return false;
        }
        if let Some(s) = scheme
            && !matches!(s, "https" | "http")
        {
            return false;
        }
        self.hosts.iter().any(|pat| host_matches_pattern(host, pat))
    }
}

/// 校验单个主机模式：仅允许精确主机名或严格 `*.domain.tld` 子域通配。
pub fn validate_host_pattern(pattern: &str) -> Result<(), PluginError> {
    if pattern.is_empty() || pattern.len() > 253 {
        return Err(PluginError::InvalidManifest(
            "network host pattern length out of range".into(),
        ));
    }
    if pattern != pattern.trim()
        || pattern.contains("://")
        || pattern.contains('/')
        || pattern.contains('@')
        || pattern.contains(':')
        || pattern.contains('?')
        || pattern.contains('#')
        || pattern.chars().any(char::is_whitespace)
    {
        return Err(PluginError::InvalidManifest(format!(
            "invalid network host pattern `{pattern}`"
        )));
    }
    let host = if let Some(rest) = pattern.strip_prefix("*.") {
        // 拒绝裸 `*` 或单标签通配如 `*.com`
        if rest.contains('*') || !rest.contains('.') {
            return Err(PluginError::InvalidManifest(format!(
                "wildcard host `{pattern}` must target at least a two-label domain"
            )));
        }
        rest
    } else {
        if pattern.contains('*') {
            return Err(PluginError::InvalidManifest(format!(
                "unsupported wildcard placement in host `{pattern}`"
            )));
        }
        pattern
    };
    for label in host.split('.') {
        if label.is_empty()
            || label.len() > 63
            || label.starts_with('-')
            || label.ends_with('-')
            || !label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            return Err(PluginError::InvalidManifest(format!(
                "invalid DNS label in network host `{pattern}`"
            )));
        }
    }
    Ok(())
}

fn parse_url_scheme_and_host(target: &str) -> Option<(Option<&str>, &str)> {
    let trimmed = target.trim();
    if trimmed.is_empty() || trimmed.contains('@') || trimmed.chars().any(char::is_whitespace) {
        return None;
    }
    let (scheme, rest) = if let Some((s, r)) = trimmed.split_once("://") {
        (Some(s), r)
    } else {
        (None, trimmed)
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    let host = authority.split(':').next().unwrap_or(authority);
    if host.is_empty() {
        return None;
    }
    Some((scheme, host))
}

fn host_matches_pattern(host: &str, pattern: &str) -> bool {
    let host_lc = host.to_ascii_lowercase();
    let pat_lc = pattern.to_ascii_lowercase();
    if let Some(suffix) = pat_lc.strip_prefix("*.") {
        // 仅匹配子域（a.example.com），不匹配根域或 evilexample.com
        host_lc.len() > suffix.len() + 1
            && host_lc.ends_with(suffix)
            && host_lc.as_bytes()[host_lc.len() - suffix.len() - 1] == b'.'
    } else {
        host_lc == pat_lc
    }
}

/// 校验 `PluginManifest` 中与 v2 声明式沙箱相关的扩展字段。
pub fn validate_v2_extensions(manifest: &PluginManifest) -> Result<(), PluginError> {
    if let Some(activation) = &manifest.activation {
        activation.validate()?;
    }
    manifest.network.validate()?;
    if manifest.protocol == PLUGIN_PROTOCOL_V2 {
        if manifest.activation.is_none() {
            return Err(PluginError::InvalidManifest(
                "protocol 2 manifest requires `activation`".into(),
            ));
        }
        if manifest.platforms.is_empty() {
            return Err(PluginError::InvalidManifest(
                "protocol 2 manifest requires non-empty `platforms`".into(),
            ));
        }
        if manifest.voice.as_ref().is_some_and(|v| v.cloud) && manifest.network.is_offline() {
            return Err(PluginError::InvalidManifest(
                "protocol 2 cloud voice plugin must declare `network.hosts` allowlist".into(),
            ));
        }
    }
    Ok(())
}

/// `/v2/index.json` 单条插件条目。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginIndexV2Entry {
    pub id: String,
    pub name: String,
    pub version: String,
    pub protocol: u32,
    pub platforms: Vec<PluginPlatform>,
    pub activation: PluginActivation,
    pub capabilities: Vec<PluginCapability>,
    #[serde(default)]
    pub network: NetworkAllowlist,
    pub sha256: String,
    pub bytes: u64,
    pub url: String,
}

impl PluginIndexV2Entry {
    pub fn validate(&self) -> Result<(), PluginError> {
        if !is_valid_plugin_id(&self.id) {
            return Err(PluginError::InvalidManifest(format!(
                "invalid plugin index id `{}`",
                self.id
            )));
        }
        if self.name.trim().is_empty() || self.name.len() > 256 {
            return Err(PluginError::InvalidManifest("invalid entry name".into()));
        }
        if self.version.trim().is_empty() || self.version.len() > 64 {
            return Err(PluginError::InvalidManifest("invalid entry version".into()));
        }
        if self.protocol != PLUGIN_PROTOCOL_V2 && self.protocol != crate::PLUGIN_PROTOCOL_VERSION {
            return Err(PluginError::InvalidManifest(format!(
                "unsupported entry protocol {}",
                self.protocol
            )));
        }
        if self.platforms.is_empty() {
            return Err(PluginError::InvalidManifest(
                "index entry requires non-empty `platforms`".into(),
            ));
        }
        if self.capabilities.is_empty() {
            return Err(PluginError::InvalidManifest(
                "index entry requires non-empty `capabilities`".into(),
            ));
        }
        self.activation.validate()?;
        self.network.validate()?;
        if !is_lower_hex_sha256(&self.sha256) {
            return Err(PluginError::InvalidManifest(
                "index entry sha256 must be 64 lowercase hex characters".into(),
            ));
        }
        if self.bytes == 0 {
            return Err(PluginError::InvalidManifest(
                "index entry bytes must be > 0".into(),
            ));
        }
        if !self.url.starts_with("https://") {
            return Err(PluginError::InvalidManifest(
                "index entry download url must use https://".into(),
            ));
        }
        Ok(())
    }
}

/// 独立的 `/v2/index.json` 插件索引响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginIndexV2 {
    pub schema_version: u32,
    pub endpoint: String,
    pub generated_at: String,
    pub plugins: Vec<PluginIndexV2Entry>,
}

impl PluginIndexV2 {
    pub fn validate(&self) -> Result<(), PluginError> {
        if self.schema_version != PLUGIN_INDEX_V2_SCHEMA_VERSION {
            return Err(PluginError::InvalidManifest(format!(
                "unsupported plugin index schema_version {}",
                self.schema_version
            )));
        }
        if !self.endpoint.ends_with(PLUGIN_INDEX_V2_PATH) {
            return Err(PluginError::InvalidManifest(format!(
                "plugin index endpoint must end with {PLUGIN_INDEX_V2_PATH}"
            )));
        }
        if self.generated_at.trim().is_empty() {
            return Err(PluginError::InvalidManifest(
                "plugin index generated_at cannot be empty".into(),
            ));
        }
        let mut seen = BTreeSet::new();
        for entry in &self.plugins {
            entry.validate()?;
            if !seen.insert(entry.id.as_str()) {
                return Err(PluginError::InvalidManifest(format!(
                    "duplicate plugin id `{}` in v2 index",
                    entry.id
                )));
            }
        }
        Ok(())
    }

    /// 过滤出支持指定平台的插件条目。
    pub fn for_platform(&self, platform: PluginPlatform) -> Vec<&PluginIndexV2Entry> {
        self.plugins
            .iter()
            .filter(|p| p.platforms.contains(&platform))
            .collect()
    }
}

fn is_lower_hex_sha256(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{VoiceMode, VoiceSpec};
    use std::collections::BTreeMap;

    fn sample_v2_manifest() -> PluginManifest {
        PluginManifest {
            protocol: PLUGIN_PROTOCOL_V2,
            name: "Cleanroom Ranker".into(),
            version: "2.0.0".into(),
            description: "Declarative v2 plugin".into(),
            command: vec!["worker.exe".into()],
            capabilities: vec![PluginCapability::Rank],
            generate: false,
            env: BTreeMap::new(),
            voice: None,
            activation: Some(PluginActivation {
                mode: ActivationMode::OnScheme,
                schemes: vec!["yima".into()],
                languages: vec!["zh".into()],
            }),
            platforms: vec![PluginPlatform::Windows, PluginPlatform::Linux],
            network: NetworkAllowlist {
                hosts: vec!["api.example.com".into(), "*.cdn.example.org".into()],
                https_only: true,
            },
        }
    }

    #[test]
    fn v0_legacy_manifest_json_remains_backward_compatible() {
        let raw = r#"{
            "protocol": 0,
            "name": "legacy",
            "version": "1.0.0",
            "command": ["legacy.exe"],
            "capabilities": ["rank"]
        }"#;
        let m: PluginManifest = serde_json::from_str(raw).unwrap();
        assert!(m.validate().is_ok());
        assert!(m.activation.is_none());
        assert!(m.platforms.is_empty());
        assert!(m.network.is_offline());
        assert!(m.supports_platform(PluginPlatform::Windows));
        assert!(m.supports_platform(PluginPlatform::Android));
    }

    #[test]
    fn v2_manifest_validates_activation_platforms_and_cloud_network() {
        let m = sample_v2_manifest();
        assert!(m.validate().is_ok());
        assert!(m.supports_platform(PluginPlatform::Windows));
        assert!(!m.supports_platform(PluginPlatform::Macos));

        let mut no_activation = m.clone();
        no_activation.activation = None;
        assert!(no_activation.validate().is_err());

        let mut no_platforms = m.clone();
        no_platforms.platforms.clear();
        assert!(no_platforms.validate().is_err());

        let mut cloud_offline = m;
        cloud_offline.capabilities = vec![PluginCapability::Voice];
        cloud_offline.voice = Some(VoiceSpec {
            mode: VoiceMode::Final,
            cloud: true,
            languages: vec!["zh".into()],
        });
        cloud_offline.network = NetworkAllowlist::default();
        assert!(cloud_offline.validate().is_err());

        let act = PluginActivation {
            mode: ActivationMode::OnScheme,
            schemes: vec!["yima".into()],
            languages: vec!["zh".into()],
        };
        assert!(act.matches(Some("YIMA"), Some("zh")));
        assert!(!act.matches(Some("wubi86"), Some("zh")));
    }

    #[test]
    fn network_allowlist_enforces_strict_host_and_https_rules() {
        let allow = NetworkAllowlist {
            hosts: vec!["api.example.com".into(), "*.cdn.example.org".into()],
            https_only: true,
        };
        assert!(allow.allows_target("https://api.example.com/v1/rank"));
        assert!(allow.allows_target("https://edge1.cdn.example.org/model"));
        assert!(!allow.allows_target("http://api.example.com/v1/rank"));
        assert!(!allow.allows_target("https://cdn.example.org/model"));
        assert!(!allow.allows_target("https://evilcdn.example.org/model"));
        assert!(!allow.allows_target("https://api.example.com@evil.com/"));
        assert!(!allow.allows_target("api.example.com"));

        for bad in [
            "*",
            "*.com",
            "https://api.example.com",
            "a b.com",
            "a.com/x",
        ] {
            let bad_list = NetworkAllowlist {
                hosts: vec![bad.into()],
                https_only: true,
            };
            assert!(bad_list.validate().is_err(), "expected reject for {bad}");
        }
    }

    #[test]
    fn plugin_index_v2_validates_endpoint_uniqueness_and_filters_platform() {
        let entry = PluginIndexV2Entry {
            id: "ranker.demo".into(),
            name: "Demo Ranker".into(),
            version: "2.0.0".into(),
            protocol: PLUGIN_PROTOCOL_V2,
            platforms: vec![PluginPlatform::Windows],
            activation: PluginActivation::default(),
            capabilities: vec![PluginCapability::Rank],
            network: NetworkAllowlist::default(),
            sha256: "a".repeat(64),
            bytes: 1024,
            url: "https://example.com/plugins/ranker.zip".into(),
        };
        let index = PluginIndexV2 {
            schema_version: PLUGIN_INDEX_V2_SCHEMA_VERSION,
            endpoint: "https://example.com/plugins/v2/index.json".into(),
            generated_at: "2026-12-27T00:00:00Z".into(),
            plugins: vec![entry.clone()],
        };
        assert!(index.validate().is_ok());
        assert_eq!(index.for_platform(PluginPlatform::Windows).len(), 1);
        assert_eq!(index.for_platform(PluginPlatform::Linux).len(), 0);

        let mut dup = index.clone();
        dup.plugins.push(entry.clone());
        assert!(dup.validate().is_err());

        let mut bad_ep = index.clone();
        bad_ep.endpoint = "https://example.com/plugins/index.json".into();
        assert!(bad_ep.validate().is_err());

        let mut bad_sha = index;
        bad_sha.plugins[0].sha256 = "DEAD".into();
        assert!(bad_sha.validate().is_err());
    }
}
