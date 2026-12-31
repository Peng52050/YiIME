//! 词库物理资产、逻辑用途与优先级解耦模型（`Stage 4`｜对齐 `Trellis` `role` 模型与 `L01–L04`）。

use std::collections::HashMap;

/// 词库逻辑用途（对齐 `Trellis scheme-authoring.html`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LexiconRole {
    /// 参与正常解码与词图评分（基础单字、方案码表、领域词库）。
    Decode,
    /// 固定精确置顶（自定义短语与手工简码全串命中）。
    Pinned,
    /// 只读点查或注释（反查、拆字、释义、辅码表，不改变普通解码首选）。
    Lookup,
}

/// 不可变物理词库资产元数据（多方案按 `sha256` 共享同一份只读句柄）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LexiconAssetMeta {
    pub sha256: String,
    pub format_ver: u32,
    pub norm_ver: u32,
    pub byte_size: u64,
    pub rel_path: String,
    pub verified: bool,
}

/// 逻辑挂载绑定实例：停用或删除只变更绑定，最后引用释放后才允许回收物理文件。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LexiconBinding {
    pub source_id: String,
    pub asset_sha256: String,
    pub role: LexiconRole,
    pub scope: String,
    pub tier: u8,
    pub enabled: bool,
    pub bias: i32,
    /// Windows 文件映射尚未释放时置 `true`，待最后引用销毁后回收。
    pub pending_reclaim: bool,
}

/// 候选命中证据链（`L04`）：诊断与来源徽章统一读取获胜记录。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CandidateEvidence {
    pub winning_source_id: String,
    pub role: LexiconRole,
    pub exact: bool,
    pub static_freq: u32,
    pub merged_sources: Vec<String>,
    pub tie_reason: &'static str,
}

/// 可选兼容排序策略开关（`L01–L03` 均默认 `false`，零破坏老用户词序）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LexiconRankPolicy {
    /// `L01`：保护手工简码位置，自动项仅补空位。
    pub protect_manual_shortcode_pos: bool,
    /// `L02`：混输同权时主方案优先。
    pub primary_scheme_tiebreak: bool,
    /// `L03`：频率与序号强制取自同一词条记录。
    pub same_record_freq_and_order: bool,
}

/// 引用计数资产注册表：同内容底表在多方案间零重复拷贝。
#[derive(Debug, Default)]
pub struct LexiconRegistry {
    assets: HashMap<String, LexiconAssetMeta>,
    bindings: Vec<LexiconBinding>,
}

impl LexiconRegistry {
    pub fn register_asset(&mut self, asset: LexiconAssetMeta) {
        self.assets.entry(asset.sha256.clone()).or_insert(asset);
    }

    pub fn bind(&mut self, binding: LexiconBinding) {
        self.bindings.retain(|b| b.source_id != binding.source_id);
        self.bindings.push(binding);
    }

    /// 停用某个逻辑来源而不影响复用同一物理资产的其他方案。
    pub fn set_enabled(&mut self, source_id: &str, enabled: bool) -> bool {
        if let Some(b) = self.bindings.iter_mut().find(|b| b.source_id == source_id) {
            b.enabled = enabled;
            true
        } else {
            false
        }
    }

    /// 解除绑定；仅当该物理资产无任何剩余引用时才返回可回收资产路径。
    pub fn unbind(&mut self, source_id: &str, mapped_busy: bool) -> Option<String> {
        let idx = self
            .bindings
            .iter()
            .position(|b| b.source_id == source_id)?;
        let removed = self.bindings.remove(idx);
        let still_used = self
            .bindings
            .iter()
            .any(|b| b.asset_sha256 == removed.asset_sha256);
        if still_used {
            return None;
        }
        if mapped_busy {
            return None;
        }
        self.assets
            .remove(&removed.asset_sha256)
            .map(|a| a.rel_path)
    }

    pub fn active_bindings_for(&self, scope: &str, role: LexiconRole) -> Vec<&LexiconBinding> {
        self.bindings
            .iter()
            .filter(|b| b.enabled && b.role == role && (b.scope == "*" || b.scope == scope))
            .collect()
    }

    pub fn asset_count(&self) -> usize {
        self.assets.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_asset_unbind_preserves_other_schemes_and_respects_busy_mapping() {
        let mut reg = LexiconRegistry::default();
        reg.register_asset(LexiconAssetMeta {
            sha256: "abc123".to_owned(),
            format_ver: 2,
            norm_ver: 1,
            byte_size: 4096,
            rel_path: "dicts/base.yi".to_owned(),
            verified: true,
        });
        reg.bind(LexiconBinding {
            source_id: "pinyin:base".to_owned(),
            asset_sha256: "abc123".to_owned(),
            role: LexiconRole::Decode,
            scope: "pinyin".to_owned(),
            tier: 5,
            enabled: true,
            bias: 0,
            pending_reclaim: false,
        });
        reg.bind(LexiconBinding {
            source_id: "xiaohe:base".to_owned(),
            asset_sha256: "abc123".to_owned(),
            role: LexiconRole::Decode,
            scope: "xiaohe".to_owned(),
            tier: 5,
            enabled: true,
            bias: 0,
            pending_reclaim: false,
        });
        assert_eq!(reg.asset_count(), 1);
        // 解除全拼绑定不影响小鹤，也不回收共享资产
        assert_eq!(reg.unbind("pinyin:base", false), None);
        assert_eq!(
            reg.active_bindings_for("xiaohe", LexiconRole::Decode).len(),
            1
        );
        assert_eq!(reg.asset_count(), 1);
        // 若被 Windows 占用映射，暂不回收
        assert_eq!(reg.unbind("xiaohe:base", true), None);
        assert_eq!(reg.asset_count(), 1);
        // 默认策略严格兼容旧词序
        assert_eq!(
            LexiconRankPolicy::default(),
            LexiconRankPolicy {
                protect_manual_shortcode_pos: false,
                primary_scheme_tiebreak: false,
                same_record_freq_and_order: false,
            }
        );
    }
}
