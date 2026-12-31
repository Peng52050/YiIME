//! `Stage 5`：服务端已确认生效设置快照（与 [`super::draft::SettingsDraft`] 成对使用）。
//!
//! 关键契约：
//! - 未经服务端确认写入成功前，不覆写 `EffectiveSnapshot`；
//! - 区分“当前页面草稿值”与“服务端实际生效值”，消除保存失败/热重载延迟导致的假生效 UI。

use std::collections::BTreeMap;

use super::draft::DraftChange;
#[cfg(test)]
use super::draft::SettingsDraft;

/// 服务端已确认生效的带作用域键值快照。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EffectiveSnapshot {
    revision: u64,
    values: BTreeMap<(String, String), String>,
}

impl EffectiveSnapshot {
    #[cfg(test)]
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// 以服务端确认后的键值对更新快照并递增版本号。
    pub fn commit_changes(&mut self, changes: &[DraftChange]) {
        if changes.is_empty() {
            return;
        }
        for c in changes {
            self.values
                .insert((c.scope.clone(), c.key.clone()), c.new_value.clone());
        }
        self.revision = self.revision.wrapping_add(1).max(1);
    }

    #[cfg(test)]
    pub fn get(&self, scope: &str, key: &str) -> Option<&str> {
        self.values
            .get(&(scope.to_owned(), key.to_owned()))
            .map(String::as_str)
    }

    /// 判断草稿中哪些字段与服务端已确认生效值存在偏离（待应用/待热重载确认）。
    #[cfg(test)]
    pub fn pending_against(&self, draft: &SettingsDraft) -> Vec<String> {
        draft
            .diff()
            .into_iter()
            .filter(|c| self.get(&c.scope, &c.key) != Some(c.new_value.as_str()))
            .map(|c| format!("{}.{}", c.scope, c.key))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effective_snapshot_tracks_confirmed_revision_and_pending_drafts() {
        let mut eff = EffectiveSnapshot::default();
        let mut draft = SettingsDraft::default();
        draft.set("appearance", "theme", "yima", "yiime-jade");
        assert_eq!(eff.revision(), 0);
        assert_eq!(eff.pending_against(&draft), vec!["appearance.theme"]);

        // 模拟服务端确认成功后再提交快照
        let applied = draft.take_all();
        eff.commit_changes(&applied);
        assert_eq!(eff.revision(), 1);
        assert_eq!(eff.get("appearance", "theme"), Some("yiime-jade"));
        assert!(eff.pending_against(&draft).is_empty());
    }
}
