//! 统一方案主轴身份与事务化方案切换契约（`WBX.1` / `WBX.2`）。
//!
//! 消除历史遗留的 `"off"` / `"none"` 分裂与纯形码身份键碰撞（`wubi86 ↔ yima ↔ yima_yi`）。

use serde::{Deserialize, Serialize};

/// 单调递增方案世代号。
pub type SchemeEpoch = u64;

/// 服务端实例标识，用于识别服务重启后的旧请求。
pub type ServerInstanceId = u64;

/// 统一主轴方案标识。
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
pub enum PrimarySchemeId {
    /// 音码主轴（全拼 / 内置双拼 / 注音 / 自定义双拼，绝不含 `"off"` / `"none"`）。
    Phonetic(String),
    /// 纯形码主轴（`wubi86` / `yima` / `yima_yi` / 自定义形码 ID）。
    Shape(String),
    /// 显式音形混输主轴。
    Mixed { phonetic: String, code: String },
    /// 无有效方案（归一化后的 `"off"` / `"none"` / `""`）。
    #[default]
    None,
}

impl PrimarySchemeId {
    /// 归一化音码轴字符串：空串、`"off"`、`"none"`（忽略大小写）一律归为 `None`。
    pub fn normalize_phonetic_key(raw: &str) -> Option<&str> {
        let trimmed = raw.trim();
        if trimmed.is_empty()
            || trimmed.eq_ignore_ascii_case("off")
            || trimmed.eq_ignore_ascii_case("none")
        {
            None
        } else {
            Some(trimmed)
        }
    }

    /// 归一化形码轴字符串：空串、`"off"`、`"none"`（忽略大小写）一律归为 `None`。
    pub fn normalize_code_key(raw: &str) -> Option<&str> {
        let trimmed = raw.trim();
        if trimmed.is_empty()
            || trimmed.eq_ignore_ascii_case("off")
            || trimmed.eq_ignore_ascii_case("none")
        {
            None
        } else {
            Some(trimmed)
        }
    }

    /// 由 `[general] scheme` 与 `[general] code` 双轴构建统一主轴标识，兼容旧版单轴写法。
    pub fn from_axes(phonetic_raw: &str, code_raw: &str) -> Self {
        let phonetic = Self::normalize_phonetic_key(phonetic_raw);
        let code = Self::normalize_code_key(code_raw);
        match (phonetic, code) {
            // 兼容 2026-09-16 前把五笔写在 scheme 列的旧配置
            (Some("wubi" | "wubi86"), None) => Self::Shape("wubi86".to_owned()),
            (Some(p), Some(c)) => Self::Mixed {
                phonetic: p.to_owned(),
                code: c.to_owned(),
            },
            (None, Some(c)) => Self::Shape(c.to_owned()),
            (Some(p), None) => Self::Phonetic(p.to_owned()),
            (None, None) => Self::None,
        }
    }

    /// 由方案目录 ID 构建主轴标识（支持 `"code:<id>"`、`"mixed:<p>+<c>"`、`"off"`/`"none"` 与音码 ID）。
    pub fn from_catalog_id(raw: &str) -> Self {
        let trimmed = raw.trim();
        if trimmed.is_empty()
            || trimmed.eq_ignore_ascii_case("off")
            || trimmed.eq_ignore_ascii_case("none")
        {
            return Self::None;
        }
        if let Some(code_id) = trimmed.strip_prefix("code:") {
            return match Self::normalize_code_key(code_id) {
                Some(id) => Self::Shape(id.to_owned()),
                None => Self::None,
            };
        }
        if let Some(rest) = trimmed.strip_prefix("mixed:")
            && let Some((p, c)) = rest.split_once('+')
        {
            return Self::from_axes(p, c);
        }
        if matches!(trimmed, "wubi" | "wubi86") {
            return Self::Shape("wubi86".to_owned());
        }
        Self::Phonetic(trimmed.to_owned())
    }

    /// 规范主键：音码用 `<id>`，纯形码用 `code:<id>`，混输用 `mixed:<p>+<c>`，空用 `none`。
    /// 彻底避免 `wubi86 ↔ yima ↔ yima_yi` 与 `"off"`/`"none"` 的身份冲突。
    pub fn canonical_key(&self) -> String {
        match self {
            Self::Phonetic(p) => p.clone(),
            Self::Shape(c) => format!("code:{c}"),
            Self::Mixed { phonetic, code } => format!("mixed:{phonetic}+{code}"),
            Self::None => "none".to_owned(),
        }
    }

    /// 健康记录键（`scheme-health.json`）：与 [`Self::canonical_key`] 保持一致。
    pub fn health_key(&self) -> String {
        self.canonical_key()
    }

    /// 状态条徽章覆盖查找键（绝不会产生 `"scheme:off"` 或 `"scheme:none"`）。
    pub fn badge_lookup_key(&self) -> Option<String> {
        match self {
            Self::Phonetic(p) => Some(format!("scheme:{p}")),
            Self::Shape(c) => Some(format!("scheme:{c}")),
            Self::Mixed { code, .. } => Some(format!("scheme:{code}")),
            Self::None => None,
        }
    }

    /// 转换回配置文件原子写入用的 `(scheme, code)` 字符串对。
    /// 规范约定：音码关闭写 `"none"`，形码关闭写 `"off"`。
    pub fn to_config_pair(&self) -> (String, String) {
        match self {
            Self::Phonetic(p) => (p.clone(), "off".to_owned()),
            Self::Shape(c) => ("none".to_owned(), c.clone()),
            Self::Mixed { phonetic, code } => (phonetic.clone(), code.clone()),
            Self::None => ("none".to_owned(), "off".to_owned()),
        }
    }

    pub fn is_shape_only(&self) -> bool {
        matches!(self, Self::Shape(_))
    }

    pub fn is_mixed(&self) -> bool {
        matches!(self, Self::Mixed { .. })
    }

    pub fn is_none(&self) -> bool {
        matches!(self, Self::None)
    }

    pub fn phonetic_id(&self) -> Option<&str> {
        match self {
            Self::Phonetic(p) | Self::Mixed { phonetic: p, .. } => Some(p.as_str()),
            Self::Shape(_) | Self::None => None,
        }
    }

    pub fn code_id(&self) -> Option<&str> {
        match self {
            Self::Shape(c) | Self::Mixed { code: c, .. } => Some(c.as_str()),
            Self::Phonetic(_) | Self::None => None,
        }
    }
}

/// 事务化方案切换请求（`WBX.2`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwitchRequest {
    pub target: PrimarySchemeId,
    /// 可选：期望的当前世代号，用于防止过期 UI 竞态覆盖。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_epoch: Option<SchemeEpoch>,
    /// 可选：期望的服务端实例 ID。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server_instance: Option<ServerInstanceId>,
    /// 切换触发来源（如 `"tray"`, `"hotkey_cycle"`, `"hotkey_recent"`, `"selector"`, `"settings"`）。
    #[serde(default)]
    pub source: String,
}

impl SwitchRequest {
    pub fn new(target: PrimarySchemeId, source: impl Into<String>) -> Self {
        Self {
            target,
            expected_epoch: None,
            server_instance: None,
            source: source.into(),
        }
    }
}

/// 事务化方案切换结果（`WBX.2`）：诚实返回实际生效方案、子模式、世代号与失败原因。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwitchResult {
    pub ok: bool,
    pub active_scheme: PrimarySchemeId,
    /// 当前生效模式/子模式标签（如 `"pinyin"`, `"42顶"`, `"三顶定"`, `"mixed"`）。
    #[serde(default)]
    pub active_mode: String,
    pub epoch: SchemeEpoch,
    #[serde(default)]
    pub server_instance: ServerInstanceId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_reason: Option<String>,
}

impl SwitchResult {
    pub fn ok(
        active_scheme: PrimarySchemeId,
        active_mode: impl Into<String>,
        epoch: SchemeEpoch,
        server_instance: ServerInstanceId,
    ) -> Self {
        Self {
            ok: true,
            active_scheme,
            active_mode: active_mode.into(),
            epoch,
            server_instance,
            error_reason: None,
        }
    }

    pub fn err(
        retained_scheme: PrimarySchemeId,
        retained_mode: impl Into<String>,
        epoch: SchemeEpoch,
        server_instance: ServerInstanceId,
        reason: impl Into<String>,
    ) -> Self {
        Self {
            ok: false,
            active_scheme: retained_scheme,
            active_mode: retained_mode.into(),
            epoch,
            server_instance,
            error_reason: Some(reason.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_legacy_off_and_none_consistently() {
        assert_eq!(
            PrimarySchemeId::from_axes("off", "off"),
            PrimarySchemeId::None
        );
        assert_eq!(
            PrimarySchemeId::from_axes("none", ""),
            PrimarySchemeId::None
        );
        assert_eq!(
            PrimarySchemeId::from_axes("OFF", "yima"),
            PrimarySchemeId::Shape("yima".into())
        );
        assert_eq!(
            PrimarySchemeId::from_axes("none", "yima_yi"),
            PrimarySchemeId::Shape("yima_yi".into())
        );
        assert_eq!(
            PrimarySchemeId::from_axes("wubi86", "off"),
            PrimarySchemeId::Shape("wubi86".into())
        );
        assert_eq!(PrimarySchemeId::None.badge_lookup_key(), None);
        assert_eq!(
            PrimarySchemeId::Shape("yima".into()).to_config_pair(),
            ("none".into(), "yima".into())
        );
        assert_eq!(
            PrimarySchemeId::Phonetic("pinyin".into()).to_config_pair(),
            ("pinyin".into(), "off".into())
        );
    }

    #[test]
    fn distinguishes_pure_shape_identities_and_roundtrips_json() {
        let wubi = PrimarySchemeId::from_catalog_id("code:wubi86");
        let yima = PrimarySchemeId::from_catalog_id("code:yima");
        let yima_yi = PrimarySchemeId::from_catalog_id("code:yima_yi");
        assert_ne!(wubi.canonical_key(), yima.canonical_key());
        assert_ne!(yima.canonical_key(), yima_yi.canonical_key());
        assert_eq!(yima_yi.health_key(), "code:yima_yi");
        assert_eq!(
            yima_yi.badge_lookup_key().as_deref(),
            Some("scheme:yima_yi")
        );

        let req = SwitchRequest {
            target: yima_yi.clone(),
            expected_epoch: Some(7),
            server_instance: Some(42),
            source: "hotkey_cycle".into(),
        };
        let json = serde_json::to_string(&req).unwrap();
        let parsed: SwitchRequest = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, req);

        let res = SwitchResult::err(yima, "2码顶", 7, 42, "validation failed");
        assert!(!res.ok);
        assert_eq!(res.error_reason.as_deref(), Some("validation failed"));
        let res_json = serde_json::to_string(&res).unwrap();
        let res_parsed: SwitchResult = serde_json::from_str(&res_json).unwrap();
        assert_eq!(res_parsed, res);
    }

    #[test]
    fn mixed_catalog_id_parses_and_converts() {
        let id = PrimarySchemeId::from_catalog_id("mixed:xiaohe+yima");
        assert!(id.is_mixed());
        assert_eq!(id.phonetic_id(), Some("xiaohe"));
        assert_eq!(id.code_id(), Some("yima"));
        assert_eq!(id.canonical_key(), "mixed:xiaohe+yima");
        assert_eq!(id.to_config_pair(), ("xiaohe".into(), "yima".into()));
    }
}
