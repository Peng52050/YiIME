//! `WCA.4` / `SchemeBundle v2`：统一解析方案作用域（含混输音码+形码双作用域）与三层配置覆写 `[scheme_profiles."<canonical_id>"]`。

use serde::{Deserialize, Serialize};

use super::{Config, ShortcodePriorityMode};

/// 当前方案加载简码、符号引导、分号符号与标点时的有序作用域栈（底层 → 顶层）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedScopes {
    /// 主方案目录/ID（纯形码为形码 ID、纯音码为音码 ID、混输为形码 ID）。
    pub primary: String,
    /// 混输模式下的辅助作用域（音码侧 ID，防止混输丢失音码侧简码与符号）。
    pub secondary: Option<String>,
    /// 全局公共作用域（固定为 `public`）。
    pub public: &'static str,
}

/// `[scheme_profiles."<canonical_id>"]`：按方案独立的交互与符号/标点覆写（未填项跟随全局默认）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SchemeProfileOverride {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page_size: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page_keys: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aux_enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aux_mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aux_code_key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_frequency: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub learning: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sentence_input: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub punct_commits: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub full_width_punctuation: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pair_punctuation: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mixed_enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shape_mix_tier: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shortcode_priority: Option<ShortcodePriorityMode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub symbol_guide_key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rime_punctuation: Option<String>,
}

impl SchemeProfileOverride {
    pub fn is_empty(&self) -> bool {
        self == &Self::default()
    }
}

impl Config {
    /// 全仓唯一作用域解析口径：混输时同时保留音码与形码双作用域。
    pub fn resolved_scopes(&self) -> ResolvedScopes {
        let phonetic_scope = if self.general.scheme().is_on() {
            self.general
                .custom_shuangpin()
                .or_else(|| {
                    let k = self.general.scheme().key();
                    (!k.is_empty() && k != "none" && k != "custom").then(|| k.to_owned())
                })
                .or_else(|| {
                    let raw = self.general.scheme.trim();
                    (!raw.is_empty() && raw != "none").then(|| raw.to_owned())
                })
        } else {
            None
        };
        if let Some(code_id) = self.general.code() {
            let secondary = phonetic_scope.filter(|p| p != &code_id);
            ResolvedScopes {
                primary: code_id,
                secondary,
                public: yiime_core::SYMBOLS_SHARED_DIR,
            }
        } else {
            ResolvedScopes {
                primary: phonetic_scope.unwrap_or_else(|| "pinyin".to_owned()),
                secondary: None,
                public: yiime_core::SYMBOLS_SHARED_DIR,
            }
        }
    }

    /// 返回叠加了 `[scheme_profiles."<canonical_id>"]` 后的生效配置副本（不改动磁盘原配置）。
    pub fn effective_for_active_scheme(&self) -> Self {
        let mut eff = self.clone();
        let canonical = self.primary_scheme_id().canonical_key();
        let fallback_scope = self.shortcode_scope();
        let Some(ov) = self
            .scheme_profiles
            .get(&canonical)
            .or_else(|| self.scheme_profiles.get(&fallback_scope))
        else {
            return eff;
        };
        if let Some(v) = ov.page_size {
            eff.general.page_size = v.clamp(2, super::general::MAX_PAGE_SIZE);
        }
        if let Some(ref v) = ov.page_keys {
            eff.general.page_keys = v.clone();
        }
        if let Some(v) = ov.aux_enabled {
            eff.aux_code.enabled = v;
        }
        if let Some(ref v) = ov.aux_mode {
            eff.general.aux_code_mode = v.clone();
        }
        if let Some(ref v) = ov.aux_code_key {
            eff.general.aux_code_key = v.clone();
            eff.aux_code.separator = v.clone();
        }
        if let Some(v) = ov.auto_frequency {
            eff.general.auto_frequency = v;
        }
        if let Some(v) = ov.learning {
            eff.general.learning = v;
        }
        if let Some(v) = ov.sentence_input {
            eff.general.sentence_input = v;
        }
        if let Some(v) = ov.punct_commits {
            eff.general.punct_commits = v;
        }
        if let Some(v) = ov.full_width_punctuation {
            eff.general.full_width_punctuation = v;
        }
        if let Some(v) = ov.pair_punctuation {
            eff.general.pair_punctuation = v;
        }
        if let Some(v) = ov.mixed_enabled {
            eff.general.mixed_enabled = v;
        }
        if let Some(ref v) = ov.shape_mix_tier {
            eff.general.shape_mix_tier = super::ShapeMixTier::from_key(v);
        }
        if let Some(v) = ov.shortcode_priority {
            eff.shortcode_priority.insert(fallback_scope, v);
        }
        if let Some(ref v) = ov.symbol_guide_key {
            eff.general.symbol_guide_key = v.clone();
        }
        if let Some(ref v) = ov.rime_punctuation {
            eff.general.rime_punctuation = v.clone();
        }
        eff
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolved_scopes_preserves_both_sides_in_mixed_mode() {
        let mut cfg = Config::default();
        cfg.general.scheme = "pinyin".to_owned();
        cfg.general.code = "wubi86".to_owned();
        let scopes = cfg.resolved_scopes();
        assert_eq!(scopes.primary, "wubi86");
        assert_eq!(scopes.secondary.as_deref(), Some("pinyin"));
        assert_eq!(scopes.public, "public");

        cfg.general.scheme = "none".to_owned();
        cfg.general.code = "yima".to_owned();
        let shape_only = cfg.resolved_scopes();
        assert_eq!(shape_only.primary, "yima");
        assert_eq!(shape_only.secondary, None);
    }

    #[test]
    fn effective_for_active_scheme_overlays_profile_without_mutating_base() {
        let mut cfg = Config::default();
        cfg.general.scheme = "none".to_owned();
        cfg.general.code = "yima".to_owned();
        cfg.general.page_size = 9;
        cfg.general.sentence_input = true;
        cfg.scheme_profiles.insert(
            "code:yima".to_owned(),
            SchemeProfileOverride {
                page_size: Some(5),
                sentence_input: Some(false),
                symbol_guide_key: Some("".to_owned()),
                shortcode_priority: Some(ShortcodePriorityMode::Top),
                ..Default::default()
            },
        );
        let eff = cfg.effective_for_active_scheme();
        assert_eq!(eff.general.page_size, 5);
        assert!(!eff.general.sentence_input);
        assert_eq!(eff.general.symbol_guide_key(), None);
        assert_eq!(eff.shortcode_priority_mode(), ShortcodePriorityMode::Top);
        // 原基线配置不被修改
        assert_eq!(cfg.general.page_size, 9);
        assert!(cfg.general.sentence_input);
    }
}
