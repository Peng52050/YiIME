//! `Stage 5`：带作用域的设置草稿模型（区分“用户编辑草稿”与“服务端已确认生效值”）。

use std::collections::BTreeMap;

/// 一条待提交的带作用域配置变更。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftChange {
    pub scope: String,
    pub key: String,
    pub old_value: String,
    pub new_value: String,
}

/// 隔离草稿与已生效快照：未点击“应用”前绝不写入 `config.toml` 或触发热重载。
#[derive(Debug, Clone, Default)]
pub struct SettingsDraft {
    changes: BTreeMap<(String, String), DraftChange>,
}

impl SettingsDraft {
    pub fn set(
        &mut self,
        scope: impl Into<String>,
        key: impl Into<String>,
        old_value: impl Into<String>,
        new_value: impl Into<String>,
    ) {
        let scope = scope.into();
        let key = key.into();
        let old_value = old_value.into();
        let new_value = new_value.into();
        if old_value == new_value {
            self.changes.remove(&(scope, key));
        } else {
            self.changes.insert(
                (scope.clone(), key.clone()),
                DraftChange {
                    scope,
                    key,
                    old_value,
                    new_value,
                },
            );
        }
    }

    #[cfg(test)]
    pub fn is_dirty(&self) -> bool {
        !self.changes.is_empty()
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.changes.len()
    }

    #[cfg(test)]
    pub fn diff(&self) -> Vec<&DraftChange> {
        self.changes.values().collect()
    }

    pub fn take_all(&mut self) -> Vec<DraftChange> {
        std::mem::take(&mut self.changes).into_values().collect()
    }

    pub fn discard(&mut self) {
        self.changes.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draft_collapses_reverted_changes_and_preserves_diff() {
        let mut draft = SettingsDraft::default();
        draft.set("general", "panel_opacity", "92", "80");
        assert_eq!(draft.len(), 1);
        draft.set("general", "panel_opacity", "92", "92");
        assert!(!draft.is_dirty());
        draft.set("appearance", "theme", "yima", "yiime-jade");
        let taken = draft.take_all();
        assert_eq!(taken.len(), 1);
        assert!(!draft.is_dirty());
    }
}
