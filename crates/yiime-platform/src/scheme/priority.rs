//! 方案源优先级与回退契约（`WBM.8` / `M-31`），以及跨端共用的 `[scheme.overlay]` 引擎应用辅助（`WBL.6` / `M-18`）。

use std::path::Path;

use yiime_core::{AutoWordMode, AuxCodeMode, Engine};

use crate::Config;
use crate::scheme_manifest::{SchemeManifest, SchemeOverlay};

/// 词库 / 简码 / 远端托管回退的统一优先级（数值越小优先级越高）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum SourcePriorityTier {
    /// 方案专属自定义短语与简码（最高优先级，允许覆盖通用词条）。
    SchemeShortcode = 0,
    /// 当前激活方案的专用词库或形码主表。
    ActiveSchemeDict = 1,
    /// 用户自行导入的扩展词库。
    UserExtraDict = 2,
    /// 随包/系统基础词库。
    SystemBaseDict = 3,
    /// 远端托管目录或云端兜底（仅在显式开启时参与，失败/超时必须无感回退本地层）。
    RemoteFallback = 4,
}

impl SourcePriorityTier {
    /// 按严格优先序返回全部层级，供设置页透明展示与一致性校验复用。
    pub const ALL: [Self; 5] = [
        Self::SchemeShortcode,
        Self::ActiveSchemeDict,
        Self::UserExtraDict,
        Self::SystemBaseDict,
        Self::RemoteFallback,
    ];

    /// 是否属于离线本地层级（远端不可用时仍保证完整可用）。
    pub const fn is_local(self) -> bool {
        !matches!(self, Self::RemoteFallback)
    }

    /// 面向 UI 与日志的稳定键名。
    pub const fn key(self) -> &'static str {
        match self {
            Self::SchemeShortcode => "scheme_shortcode",
            Self::ActiveSchemeDict => "active_scheme_dict",
            Self::UserExtraDict => "user_extra_dict",
            Self::SystemBaseDict => "system_base_dict",
            Self::RemoteFallback => "remote_fallback",
        }
    }
}

/// 给定已启用且可用的层级集合与远端开关，返回按优先级排序的实际生效链路与回退说明。
pub fn resolve_source_priority(
    available: &[SourcePriorityTier],
    allow_remote_fallback: bool,
) -> Vec<SourcePriorityTier> {
    let mut chain: Vec<SourcePriorityTier> = available
        .iter()
        .copied()
        .filter(|tier| allow_remote_fallback || tier.is_local())
        .collect();
    chain.sort();
    chain.dedup();
    chain
}

/// 跨平台统一的引擎级 `[scheme.overlay]` 应用入口（macOS / Linux / Android / Windows 共用）。
/// 壳级键位（如 `page_size`、`page_keys`、`select_second`）由各端在调用后按自身键盘路由处理。
pub fn apply_overlay_to_engine(
    engine: &mut Engine,
    overlay: &SchemeOverlay,
    page_keys: (char, char),
) {
    if let Some(mode_raw) = &overlay.aux_mode {
        let mode = match mode_raw.trim().to_ascii_lowercase().as_str() {
            "direct" => Some(AuxCodeMode::Direct),
            "trigger" | "semicolon" => Some(AuxCodeMode::Trigger),
            _ => None,
        };
        if let Some(mode) = mode {
            engine.set_aux_mode(mode);
        }
    }
    if let Some(aux_on) = overlay.aux_enabled {
        engine.set_aux_enabled(aux_on);
    }
    if let Some(af) = overlay.auto_frequency {
        engine.set_auto_frequency(af);
    }
    if let Some(lr) = overlay.learn_records {
        engine.set_learning(lr);
    }
    if let Some(aw) = overlay.auto_word {
        engine.set_auto_word_mode(if aw {
            AutoWordMode::Auto
        } else {
            AutoWordMode::ExplicitOnly
        });
    }
    if let Some(si) = overlay.sentence_input {
        engine.set_sentence_input(si);
    }
    if let Some(key) = overlay
        .aux_code_key
        .as_deref()
        .and_then(|s| s.trim().chars().next())
    {
        engine.set_aux_code_key(key, page_keys);
    }
    if let Some(raw) = &overlay.aux_code_gather_key {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            engine.set_aux_gather_key(None, page_keys);
        } else {
            let mut chars = trimmed.chars();
            if let (Some(key), None) = (chars.next(), chars.next())
                && yiime_core::is_valid_aux_code_key(key, page_keys)
            {
                engine.set_aux_gather_key(Some(key), page_keys);
            }
        }
    }
    if let Some(alpha) = &overlay.aux_alphabet {
        engine.set_aux_alphabet(alpha);
    }
    if (overlay.auto_commit.is_some() || overlay.top.is_some())
        && let Some(code) = engine.code_scheme()
    {
        let auto_commit = overlay.auto_commit.unwrap_or(code.auto_commit);
        let top = overlay.top.unwrap_or(code.top);
        engine.set_code_rules(auto_commit, top);
    }
}

/// 从 `schemes_dir`（与可选本地覆写目录）加载 `SchemeManifest`，并按「音码先、形码后」顺序
/// 应用当前激活方案的 `[scheme.overlay]` 至 `engine`。返回实际命中的覆写数量。
pub fn apply_active_scheme_overlays(
    engine: &mut Engine,
    config: &Config,
    schemes_dir: &Path,
    local_schemes_dir: Option<&Path>,
) -> usize {
    let manifest = SchemeManifest::load_with_local_overrides(schemes_dir, local_schemes_dir);
    let page_keys = config.general.page_keys();
    let mut applied = 0usize;
    let active_scheme_id = if config.general.scheme().is_on() {
        let trimmed = config.general.scheme.trim();
        if trimmed.is_empty() {
            "pinyin"
        } else {
            trimmed
        }
    } else {
        ""
    };
    if !active_scheme_id.is_empty()
        && let Some(overlay) = manifest.overlay_for(active_scheme_id)
    {
        apply_overlay_to_engine(engine, overlay, page_keys);
        applied += 1;
    }
    if let Some(code_id) = config.general.code()
        && let Some(overlay) = manifest.overlay_for(&code_id)
    {
        apply_overlay_to_engine(engine, overlay, page_keys);
        applied += 1;
    }
    applied
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_priority_orders_tiers_and_gates_remote_fallback() {
        let raw = [
            SourcePriorityTier::RemoteFallback,
            SourcePriorityTier::SystemBaseDict,
            SourcePriorityTier::SchemeShortcode,
            SourcePriorityTier::UserExtraDict,
            SourcePriorityTier::ActiveSchemeDict,
            SourcePriorityTier::SystemBaseDict,
        ];
        assert_eq!(
            resolve_source_priority(&raw, false),
            vec![
                SourcePriorityTier::SchemeShortcode,
                SourcePriorityTier::ActiveSchemeDict,
                SourcePriorityTier::UserExtraDict,
                SourcePriorityTier::SystemBaseDict,
            ]
        );
        assert_eq!(
            resolve_source_priority(&raw, true),
            SourcePriorityTier::ALL.to_vec()
        );
        assert!(SourcePriorityTier::ALL.iter().take(4).all(|t| t.is_local()));
        assert!(!SourcePriorityTier::RemoteFallback.is_local());
    }

    #[test]
    fn overlay_contract_keys_are_stable_and_unique() {
        let mut keys: Vec<&str> = SourcePriorityTier::ALL.iter().map(|t| t.key()).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), SourcePriorityTier::ALL.len());
    }
}
