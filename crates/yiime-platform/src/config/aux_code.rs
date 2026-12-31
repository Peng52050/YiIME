//! 配置文件 `[aux_code]` 分节：辅码开关与用哪一套码表。

use serde::{Deserialize, Serialize};

/// 配置文件 `[aux_code]` 分节：辅码开关与用哪一套码表。
///
/// 码表来自两处：用户目录 `codes/` 下导入的 `.qj`（按文件名，不含扩展名）与 `schemes/` 里的辅码方案（按 id）。
/// 同一时间只用一套：几套码混着筛，同一个字母在不同方案里意思不同，筛得反而松。
/// `enabled` 是整条辅码线的总开关（缺省关）：关着时 `;` 完全保持原生行为，开着但没有可用码表也不进辅码态。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AuxCodeConfig {
    /// 辅码总开关，缺省关。关着时触发键 `;` 完全保持原生行为（全角标点 / 双拼韵母键）。
    pub enabled: bool,

    /// 用哪一套（码表文件名或方案 id）；空着或找不到时用第一套没被关掉的。
    pub scheme: String,

    /// 【已弃用·仅旧配置兼容】老配置逐张关掉的码表。现在只在 `scheme` 没选时用来跳过，设置程序不再写它（`WCE.12`）。
    pub disabled: Vec<String>,

    /// 直接辅码分隔符（如 `";"` 或 `"/"`，缺省 `";"`）。
    pub separator: String,

    /// 辅码有效键集（如 `"aeiuvo"`；空串表示不限制，按码表全部字符生效）。
    pub alphabet: String,
}

impl AuxCodeConfig {
    /// 解析后的直接辅码分隔符，非单个 ASCII 标点时回退 `';'`。
    pub fn separator_char(&self) -> char {
        let mut chars = self.separator.trim().chars();
        match (chars.next(), chars.next()) {
            (Some(c), None) if c.is_ascii_punctuation() => c,
            _ => ';',
        }
    }
    /// 用户目录里的码表是否启用。
    pub fn is_enabled(&self, stem: &str) -> bool {
        !self.disabled.iter().any(|d| d == stem)
    }

    /// 从可用的几套（按列出的先后）里挑当前用的：
    /// - 明确指定了 `scheme` 且存在时返回它；
    /// - 明确指定了 `scheme` 但不存在时记录告警并返回 `None`，严禁静默换用错误辅码表；
    /// - 未指定 `scheme`（空串）时返回第一套未被 `disabled` 关掉的码表。
    pub fn pick<'a>(&self, ids: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
        let ids: Vec<&'a str> = ids.into_iter().collect();
        let chosen = self.scheme.trim();
        if !chosen.is_empty() {
            if let Some(found) = ids.iter().find(|id| **id == chosen).copied() {
                return Some(found);
            }
            tracing::warn!(
                requested = chosen,
                available = ?ids,
                "指定的辅码表不存在，拒绝静默换用其他辅码表"
            );
            return None;
        }
        ids.iter().find(|id| self.is_enabled(id)).copied()
    }

    /// 同 [`Self::pick`]，但在显式指定的 `scheme` 缺失时返回结构化错误，便于界面与部署层直接展示。
    pub fn pick_checked<'a>(
        &self,
        ids: impl IntoIterator<Item = &'a str>,
    ) -> Result<Option<&'a str>, String> {
        let ids: Vec<&'a str> = ids.into_iter().collect();
        let chosen = self.scheme.trim();
        if !chosen.is_empty() {
            if let Some(found) = ids.iter().find(|id| **id == chosen).copied() {
                return Ok(Some(found));
            }
            return Err(format!("missing auxiliary code scheme '{chosen}'"));
        }
        Ok(ids.iter().find(|id| self.is_enabled(id)).copied())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pick_never_substitutes_wrong_aux_table_when_requested_is_missing() {
        let cfg = AuxCodeConfig {
            enabled: true,
            scheme: "tiger".to_owned(),
            ..AuxCodeConfig::default()
        };
        assert_eq!(cfg.pick(["stroke", "zrm"]), None);
        assert!(cfg.pick_checked(["stroke", "zrm"]).is_err());

        let exact = AuxCodeConfig {
            scheme: "zrm".to_owned(),
            ..cfg
        };
        assert_eq!(exact.pick(["stroke", "zrm"]), Some("zrm"));
        assert_eq!(exact.pick_checked(["stroke", "zrm"]), Ok(Some("zrm")));

        let auto = AuxCodeConfig {
            enabled: true,
            scheme: String::new(),
            disabled: vec!["stroke".to_owned()],
            ..AuxCodeConfig::default()
        };
        assert_eq!(auto.pick(["stroke", "zrm"]), Some("zrm"));
        assert_eq!(auto.pick_checked(["stroke", "zrm"]), Ok(Some("zrm")));
    }
}
