//! `WBW.7`：短语 / 习惯 / 屏蔽词 / 中文释义统一管理表格状态机（搜索 / 多选 / 批删 / 撤销 / TSV 导入导出）。

use std::collections::BTreeSet;

/// 统一表格单行条目。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableEntry {
    pub key: String,
    pub value: String,
    pub note: String,
}

/// 统一管理表格模型（最多保留 8 步撤销快照）。
#[derive(Debug, Clone, Default)]
pub struct UnifiedTable {
    entries: Vec<TableEntry>,
    selected: BTreeSet<usize>,
    query: String,
    undo_stack: Vec<Vec<TableEntry>>,
}

impl UnifiedTable {
    pub fn from_entries(entries: Vec<TableEntry>) -> Self {
        Self {
            entries,
            selected: BTreeSet::new(),
            query: String::new(),
            undo_stack: Vec::new(),
        }
    }

    pub fn entries(&self) -> &[TableEntry] {
        &self.entries
    }

    pub fn set_query(&mut self, query: impl Into<String>) {
        self.query = query.into().trim().to_lowercase();
    }

    /// 返回匹配当前搜索词的行索引。
    pub fn visible_indices(&self) -> Vec<usize> {
        if self.query.is_empty() {
            return (0..self.entries.len()).collect();
        }
        self.entries
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                e.key.to_lowercase().contains(&self.query)
                    || e.value.to_lowercase().contains(&self.query)
                    || e.note.to_lowercase().contains(&self.query)
            })
            .map(|(i, _)| i)
            .collect()
    }

    pub fn toggle_select(&mut self, index: usize) {
        if index < self.entries.len() && !self.selected.remove(&index) {
            self.selected.insert(index);
        }
    }

    pub fn is_selected(&self, index: usize) -> bool {
        self.selected.contains(&index)
    }

    pub fn selected_count(&self) -> usize {
        self.selected.len()
    }

    /// 批量删除当前选中的行并压入撤销栈。
    pub fn delete_selected(&mut self) -> usize {
        if self.selected.is_empty() {
            return 0;
        }
        self.push_undo();
        let mut removed = 0usize;
        let mut idx = 0usize;
        self.entries.retain(|_| {
            let drop = self.selected.contains(&idx);
            idx += 1;
            if drop {
                removed += 1;
            }
            !drop
        });
        self.selected.clear();
        removed
    }

    /// 撤销最近一次批量删除或导入覆盖。
    pub fn undo(&mut self) -> bool {
        if let Some(prev) = self.undo_stack.pop() {
            self.entries = prev;
            self.selected.clear();
            true
        } else {
            false
        }
    }

    /// 从 TSV（`key\tvalue[\tnote]`）导入并合并，保留撤销快照。
    pub fn import_tsv(&mut self, tsv: &str) -> usize {
        self.push_undo();
        let mut added = 0usize;
        for raw in tsv.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut parts = line.split('\t');
            let key = parts.next().unwrap_or("").trim();
            let value = parts.next().unwrap_or("").trim();
            let note = parts.next().unwrap_or("").trim();
            if !key.is_empty() {
                self.entries.push(TableEntry {
                    key: key.to_owned(),
                    value: value.to_owned(),
                    note: note.to_owned(),
                });
                added += 1;
            }
        }
        added
    }

    pub fn export_tsv(&self) -> String {
        let mut out = String::new();
        for e in &self.entries {
            out.push_str(&e.key);
            out.push('\t');
            out.push_str(&e.value);
            if !e.note.is_empty() {
                out.push('\t');
                out.push_str(&e.note);
            }
            out.push('\n');
        }
        out
    }

    fn push_undo(&mut self) {
        if self.undo_stack.len() >= 8 {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(self.entries.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unified_table_search_multiselect_delete_undo_and_tsv() {
        let mut tbl = UnifiedTable::default();
        assert_eq!(
            tbl.import_tsv("# header\nai\t人工智能\t术语\ncode\t代码\n"),
            2
        );
        tbl.set_query("术语");
        assert_eq!(tbl.visible_indices(), vec![0]);
        tbl.toggle_select(0);
        assert!(tbl.is_selected(0));
        assert!(!tbl.is_selected(1));
        assert_eq!(tbl.selected_count(), 1);
        assert_eq!(tbl.delete_selected(), 1);
        assert_eq!(tbl.entries().len(), 1);
        assert!(tbl.undo());
        assert_eq!(tbl.entries().len(), 2);
        let tsv = tbl.export_tsv();
        assert!(tsv.contains("ai\t人工智能\t术语"));
        assert!(tsv.contains("code\t代码"));
    }
}
