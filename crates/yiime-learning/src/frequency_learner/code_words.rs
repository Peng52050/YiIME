//! 按方案隔离的形码用户词，独立于拼音词库保存。

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::Path;
use std::sync::Arc;

use yiime_core::storage::write_atomic;
use yiime_dictionary::CodeTable;

use crate::LearningError;

#[derive(Debug, Default)]
pub(super) struct CodeWords {
    /// （方案 id, 词）→ 编码，落盘的就是这张表。
    pub(super) words: BTreeMap<(String, String), String>,

    /// 同一方案同一词在旧 TSV 中出现多次，不可从内存合并结果反推记录。
    pub(super) ambiguous: BTreeSet<(String, String)>,

    /// 只有持有此代次的确切记录才能删除或撤销。
    pub(super) revision: Arc<()>,

    /// 按方案 id 由 `words` 建出来的码表，查询用。
    tables: BTreeMap<String, CodeTable>,

    /// 本轮待从对应 `user_words.<scheme>.dict.yaml` 精准移除的 `(方案 id, 词)` 记录。
    pending_yaml_removals: BTreeSet<(String, String)>,

    /// 有没落盘的改动。
    pub dirty: bool,
}

impl CodeWords {
    pub fn load(&mut self, source: &str) -> usize {
        let mut skipped = 0;
        for line in super::data_lines(source) {
            let fields: Vec<_> = line.split('\t').collect();
            if let [scheme, text, code] = fields.as_slice()
                && valid(scheme, text, code)
            {
                let key = ((*scheme).into(), (*text).into());
                if self.words.insert(key.clone(), (*code).into()).is_some() {
                    self.ambiguous.insert(key);
                }
            } else {
                skipped += 1;
            }
        }
        let schemes: BTreeSet<_> = self
            .words
            .keys()
            .map(|(scheme, _)| scheme.clone())
            .collect();
        for scheme in schemes {
            self.rebuild(&scheme);
        }
        skipped
    }

    pub fn learn(&mut self, scheme: &str, text: &str, code: &str) {
        if !valid(scheme, text, code) {
            return;
        }
        let key = (scheme.to_owned(), text.to_owned());
        if self
            .words
            .get(&key)
            .is_some_and(|previous| previous == code)
        {
            return;
        }
        let replaced = self.words.insert(key, code.to_owned()).is_some();
        self.dirty = true;
        self.revision = Arc::new(());
        if replaced {
            self.rebuild(scheme);
        } else {
            self.tables
                .entry(scheme.to_owned())
                .or_default()
                .insert_phrase(text, code, 100);
        }
    }

    pub fn table(&self, scheme: &str) -> Option<&CodeTable> {
        self.tables.get(scheme)
    }

    pub fn forget(&mut self, text: &str) -> bool {
        let schemes: Vec<_> = self
            .words
            .keys()
            .filter(|(_, word)| word == text)
            .map(|(scheme, _)| scheme.clone())
            .collect();
        for scheme in &schemes {
            self.words.remove(&(scheme.clone(), text.to_owned()));
            self.pending_yaml_removals
                .insert((scheme.clone(), text.to_owned()));
            self.rebuild(scheme);
        }
        let removed = !schemes.is_empty();
        self.dirty |= removed;
        if removed {
            self.revision = Arc::new(());
        }
        removed
    }

    pub(super) fn remove_record(&mut self, key: &(String, String)) {
        self.words.remove(key);
        self.pending_yaml_removals.insert(key.clone());
        self.rebuild(&key.0);
        self.revision = Arc::new(());
    }

    fn rebuild(&mut self, scheme: &str) {
        let source: String = self
            .words
            .iter()
            .filter(|((key, _), _)| key == scheme)
            .map(|((_, text), code)| format!("{text}\t{code}\t100\n"))
            .collect();
        if source.is_empty() {
            self.tables.remove(scheme);
        } else if let Ok(table) = CodeTable::parse(&source) {
            self.tables.insert(scheme.to_owned(), table);
        }
    }

    pub fn save(&mut self, path: &Path) -> Result<(), LearningError> {
        write_atomic(path, |file| {
            writeln!(file, "# 逸码形码用户词：方案\\t词\\t编码")?;
            for ((scheme, text), code) in &self.words {
                writeln!(file, "{scheme}\t{text}\t{code}")?;
            }
            Ok(())
        })?;
        // 不再整表重写目录下的 user_words.<scheme>.dict.yaml（造词已走增量追加），
        // 仅对本轮明确遗忘/删除的 `(方案, 词)` 执行单行精准移除，
        // 完整保留其他方案、手写注释、自定义权重、多码同词及刚恢复的备份文件。
        if !self.pending_yaml_removals.is_empty()
            && let Some(dir) = path.parent()
        {
            let mut by_scheme: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
            for (scheme, text) in &self.pending_yaml_removals {
                by_scheme
                    .entry(scheme.as_str())
                    .or_default()
                    .insert(text.as_str());
            }
            for (scheme, removed_words) in by_scheme {
                let yaml_path = dir.join(format!("user_words.{scheme}.dict.yaml"));
                let Ok(raw) = std::fs::read_to_string(&yaml_path) else {
                    continue;
                };
                let mut changed = false;
                let mut kept = Vec::new();
                for line in raw.lines() {
                    if let Some(word) = line.split('\t').next()
                        && !line.trim_start().starts_with('#')
                        && line.contains('\t')
                        && removed_words.contains(word)
                    {
                        changed = true;
                        continue;
                    }
                    kept.push(line);
                }
                if changed {
                    let ends_nl = raw.ends_with('\n');
                    write_atomic(&yaml_path, |file| {
                        for (i, line) in kept.iter().enumerate() {
                            if i + 1 < kept.len() || ends_nl {
                                writeln!(file, "{line}")?;
                            } else {
                                write!(file, "{line}")?;
                            }
                        }
                        Ok(())
                    })?;
                }
            }
        }
        self.pending_yaml_removals.clear();
        self.dirty = false;
        self.ambiguous.clear();
        Ok(())
    }
}

fn valid(scheme: &str, text: &str, code: &str) -> bool {
    !scheme.is_empty()
        && !scheme.contains("..")
        && !scheme.chars().any(|c| {
            c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
        })
        && (2..=10).contains(&text.chars().count())
        && !text.chars().any(char::is_control)
        && !code.is_empty()
        && code.len() <= 10
        && code.chars().all(|character| {
            character.is_ascii_lowercase()
                || matches!(
                    character,
                    ';' | '\'' | ',' | '.' | '/' | '[' | ']' | '-' | '=' | '\\' | '`'
                )
        })
}
