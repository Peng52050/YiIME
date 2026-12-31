//! 通用简码表（拼音 + 形码通用）：支持导入 `.txt` / `.tsv` / `.dict.yaml`，
//! 只加载当前方案，保留旧全局源文件供用户手工迁移。

use std::collections::{HashMap, HashSet};
use std::path::Path;

mod cache;

pub use cache::{ShortcodeStamp, ShortcodeUndoGeneration};
mod import;

pub use import::{ImportPreview, ShortcodeColumns};

/// 方案简码排序位置（与「个人词排序位置」一致，支持三档）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShortcodePriority {
    /// 置前（缺省）：五级梯队稳压候选顶部（T1 全局简码 > T2 方案单字 > T3 同码 GB2312 单字 > T4 方案词组 > T5 其余）。
    #[default]
    Top,
    /// 加权：随候选一并进入上下文与学习权重重排，不强制拉回首位，与个人词同层竞争。
    Boost,
    /// 默认：不置顶也不加权提升，仅在常规候选末尾去重追加。
    Normal,
}

impl ShortcodePriority {
    #[inline]
    pub const fn as_u64(self) -> u64 {
        match self {
            Self::Top => 0,
            Self::Boost => 1,
            Self::Normal => 2,
        }
    }
}

/// 简码映射表：小写编码串 → 按权重降序、同权重保持导入顺序去重后的候选词列表。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShortcodeTable {
    entries: HashMap<String, Vec<String>>,
    /// 与 `entries` 同键同下标对齐的可选第 3 列权重（全 0 桶可省略）。
    weights: HashMap<String, Vec<u32>>,
    /// 仅包含带 ASCII 标点编码键的有序清单，供 `has_punct_prefix` `O(log P)` 二分判定（`PF-09`）。
    punct_keys: Vec<String>,
}

impl ShortcodeTable {
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub(crate) fn recompute_punct_flag(&mut self) {
        self.punct_keys = self
            .entries
            .keys()
            .filter(|k| k.bytes().any(|b| b.is_ascii_punctuation()))
            .cloned()
            .collect();
        self.punct_keys.sort_unstable();
        self.punct_keys.dedup();
    }

    pub(crate) fn word_weight(&self, code: &str, idx: usize) -> u32 {
        self.weights
            .get(code)
            .and_then(|ws| ws.get(idx))
            .copied()
            .unwrap_or(0)
    }

    pub fn preview(&self, limit: usize) -> String {
        let mut keys = self.entries.keys().collect::<Vec<_>>();
        keys.sort_unstable();
        keys.into_iter()
            .flat_map(|k| {
                self.entries[k].iter().map(move |w| {
                    format!(
                        "{} → {}",
                        k.chars().take(24).collect::<String>(),
                        w.chars().take(36).collect::<String>()
                    )
                })
            })
            .take(limit)
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn len(&self) -> usize {
        self.entries.values().map(Vec::len).sum()
    }

    /// 精确查询编码 `code` 对应的简码词条（按导入顺序）。
    pub fn lookup(&self, code: &str) -> &[String] {
        let trimmed = code.trim();
        if trimmed.bytes().all(|b| !b.is_ascii_uppercase()) {
            return self.entries.get(trimmed).map(Vec::as_slice).unwrap_or(&[]);
        }
        let key = trimmed.to_ascii_lowercase();
        self.entries.get(&key).map(Vec::as_slice).unwrap_or(&[])
    }

    /// `text` 是否为当前编码 `code` 的精确简码命中。
    pub fn contains(&self, code: &str, text: &str) -> bool {
        self.lookup(code).iter().any(|w| w == text)
    }

    /// 简码表中是否存在以 `prefix` 开头且包含 ASCII 标点的编码（供组句态精确判定是否把标点纳入编码）。
    pub fn has_punct_prefix(&self, prefix: &str) -> bool {
        if self.punct_keys.is_empty() {
            return false;
        }
        let trimmed = prefix.trim();
        if trimmed.is_empty() {
            return false;
        }
        let owned;
        let p = if trimmed.bytes().all(|b| !b.is_ascii_uppercase()) {
            trimmed
        } else {
            owned = trimmed.to_ascii_lowercase();
            &owned
        };
        let idx = self.punct_keys.partition_point(|k| k.as_str() < p);
        self.punct_keys.get(idx).is_some_and(|k| k.starts_with(p))
    }

    /// 同 `merge`，但强制保留 `self`（手工用户层）条目稳居 `other`（自动生成层）之前，
    /// 不被 `other` 的更高权重反超（`D01`）。
    pub fn merge_prefer_self(&mut self, other: Self) {
        self.merge_inner(other, true);
    }

    /// 合并另一张简码表。三分支策略（`WCE.12`）：
    /// 1. 当前编码槽为空：直接迁入对方词条与非零权重；
    /// 2. 两侧全为无权重且合计超 32 条：走 `HashSet` 快速去重追加，保留既有顺序避免排序开销；
    /// 3. 否则：有非零权重时按 `(max_weight 降序, seq 升序)` 稳定重排去重，无权重小表按原序去重。
    pub fn merge(&mut self, other: Self) {
        self.merge_inner(other, false);
    }

    fn merge_inner(&mut self, other: Self, prefer_self: bool) {
        if !other.punct_keys.is_empty() {
            self.punct_keys.extend(other.punct_keys);
            self.punct_keys.sort_unstable();
            self.punct_keys.dedup();
        }
        let mut other_weights = other.weights;
        for (code, words) in other.entries {
            let new_ws = other_weights.remove(&code);
            let slot = self.entries.entry(code.clone()).or_default();
            if slot.is_empty() {
                *slot = words;
                if let Some(ws) = new_ws
                    && ws.iter().any(|&w| w > 0)
                {
                    self.weights.insert(code, ws);
                }
                continue;
            }
            let mut old_ws = self
                .weights
                .remove(&code)
                .unwrap_or_else(|| vec![0; slot.len()]);
            if old_ws.len() < slot.len() {
                old_ws.resize(slot.len(), 0);
            }
            let any_nonzero = old_ws.iter().any(|&w| w > 0)
                || new_ws.as_ref().is_some_and(|ws| ws.iter().any(|&w| w > 0));
            if !any_nonzero && slot.len() + words.len() > 32 && !words.is_empty() {
                let prior: HashSet<_> = slot.iter().map(String::as_str).collect();
                let mut filtered = words;
                filtered.retain(|word| !prior.contains(word.as_str()));
                slot.extend(filtered);
                continue;
            }
            if any_nonzero {
                let mut items: Vec<(u8, u32, usize, String)> = slot
                    .drain(..)
                    .zip(old_ws)
                    .enumerate()
                    .map(|(seq, (word, w))| (0u8, w, seq, word))
                    .collect();
                let mut index: HashMap<String, usize> = items
                    .iter()
                    .enumerate()
                    .map(|(i, (_, _, _, w))| (w.clone(), i))
                    .collect();
                let mut next_seq = items.len();
                for (i, word) in words.into_iter().enumerate() {
                    let w = new_ws
                        .as_ref()
                        .and_then(|ws| ws.get(i))
                        .copied()
                        .unwrap_or(0);
                    if let Some(&pos) = index.get(&word) {
                        items[pos].1 = items[pos].1.max(w);
                    } else {
                        index.insert(word.clone(), items.len());
                        items.push((u8::from(prefer_self), w, next_seq, word));
                        next_seq += 1;
                    }
                }
                items.sort_by_key(|(origin, w, s, _)| (*origin, std::cmp::Reverse(*w), *s));
                let mut sorted_words = Vec::with_capacity(items.len());
                let mut sorted_ws = Vec::with_capacity(items.len());
                for (_, w, _, word) in items {
                    sorted_words.push(word);
                    sorted_ws.push(w);
                }
                *slot = sorted_words;
                self.weights.insert(code, sorted_ws);
            } else {
                for word in words {
                    if !slot.contains(&word) {
                        slot.push(word);
                    }
                }
            }
        }
    }

    /// 解析 `.txt` / `.tsv` / `.dict.yaml` 简码文本。
    /// 自动识别 `编码\t词条` 与 `词条\t编码` 两种列序，忽略注释与 YAML 头。
    pub fn parse_text(raw: &str) -> Self {
        if import::is_canonical(raw) {
            return Self::preview_import(raw, ShortcodeColumns::CodeFirst).table;
        }
        let text = raw.strip_prefix('\u{feff}').unwrap_or(raw);
        let mut in_body = !text.lines().any(|l| l.trim() == "...");
        let mut weighted: HashMap<String, Vec<(u32, usize, String)>> = HashMap::new();
        let mut seq = 0usize;
        for line in text.lines() {
            let trimmed = line.trim();
            if !in_body {
                if trimmed == "..." {
                    in_body = true;
                }
                continue;
            }
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let cols: Vec<&str> = if trimmed.contains('\t') {
                trimmed
                    .split('\t')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .collect()
            } else {
                trimmed.split_whitespace().collect()
            };
            if cols.len() < 2 {
                continue;
            }
            let (code_raw, word) = if looks_like_code(cols[0]) && !looks_like_code(cols[1]) {
                // 支持单行一码多词（如 `jm 简 简码`）：第 3 列非数字时依次全部保留，不再静默丢弃第 2 词组。
                let third_is_weight = cols.get(2).is_some_and(|s| s.parse::<u32>().is_ok());
                if cols.len() >= 3 && !third_is_weight {
                    let code = normalize_code(cols[0]);
                    if !code.is_empty() {
                        let slot = weighted.entry(code).or_default();
                        for multi_word in &cols[1..] {
                            if multi_word.is_empty() {
                                continue;
                            }
                            if !slot.iter().any(|(_, _, w)| w == multi_word) {
                                slot.push((0, seq, (*multi_word).to_owned()));
                                seq += 1;
                            }
                        }
                    }
                    continue;
                }
                (cols[0], cols[1])
            } else if looks_like_code(cols[1]) {
                (cols[1], cols[0])
            } else {
                (cols[0], cols[1])
            };
            let weight = cols.get(2).and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
            let code = normalize_code(code_raw);
            if code.is_empty() || word.is_empty() {
                continue;
            }
            let slot = weighted.entry(code).or_default();
            if let Some(existing) = slot.iter_mut().find(|(_, _, w)| w == word) {
                existing.0 = existing.0.max(weight);
            } else {
                slot.push((weight, seq, word.to_owned()));
                seq += 1;
            }
        }
        let mut table = Self::default();
        for (code, mut items) in weighted {
            items.sort_by_key(|(w, s, _)| (std::cmp::Reverse(*w), *s));
            let any_nonzero = items.iter().any(|(w, _, _)| *w > 0);
            let mut words = Vec::with_capacity(items.len());
            let mut ws = any_nonzero.then(|| Vec::with_capacity(items.len()));
            for (w, _, word) in items {
                words.push(word);
                if let Some(buf) = &mut ws {
                    buf.push(w);
                }
            }
            table.entries.insert(code.clone(), words);
            if let Some(buf) = ws {
                table.weights.insert(code, buf);
            }
        }
        table.recompute_punct_flag();
        table
    }

    /// 仅兼容旧版的当前方案文本，不再自动引入 global 词表。
    pub fn load_from_dir(dir: &Path, active_scheme: Option<&str>) -> Self {
        let mut merged = Self::default();
        if let Some(id) = active_scheme.filter(|id| Self::valid_scope(id)) {
            load_scope_files(dir, id, &mut merged);
        }
        merged
    }
}

fn load_scope_files(dir: &Path, scope: &str, out: &mut ShortcodeTable) {
    for ext in ["dict.yaml", "tsv", "txt"] {
        let file = dir.join(format!("{scope}.{ext}"));
        if file.is_file()
            && let Ok(text) = std::fs::read_to_string(&file)
        {
            out.merge(ShortcodeTable::parse_text(&text));
        }
    }
    let subdir = dir.join(scope);
    if subdir.is_dir()
        && let Ok(entries) = std::fs::read_dir(&subdir)
    {
        let mut files: Vec<_> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file())
            .collect();
        files.sort();
        for file in files {
            if let Ok(text) = std::fs::read_to_string(&file) {
                out.merge(ShortcodeTable::parse_text(&text));
            }
        }
    }
}

fn looks_like_code(col: &str) -> bool {
    import::is_valid_code(col)
}

fn normalize_code(raw: &str) -> String {
    let mut out = String::new();
    for part in raw.split_whitespace() {
        for c in part.chars() {
            if c.is_ascii_alphanumeric() || matches!(c, '\'' | ';' | ',' | '.' | '/' | '-' | '_') {
                out.push(c.to_ascii_lowercase());
            } else {
                break;
            }
        }
    }
    if out.bytes().any(|b| b.is_ascii_alphabetic()) {
        out
    } else {
        String::new()
    }
}

/// 简码导入冲突分类摘要（`WBR.5` / `WBR.8`：同名遮蔽透明化 + 前 5 条查询样例）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShortcodeConflictReport {
    /// 与现有表编码与词条完全相同的重复项。
    pub same_code_same_word: usize,
    /// 同编码下新增/竞争不同词条（会触发遮蔽或次序变化）。
    pub same_code_diff_word: usize,
    /// 全新编码条目数。
    pub new_entries: usize,
    /// 前 5 条冲突/合并后的查询样例（`code → existing | incoming`）。
    pub samples: Vec<String>,
}

impl ShortcodeTable {
    /// 对比待导入表与现有表，输出冲突分类统计及前 5 条样例。
    pub fn classify_conflicts(&self, existing: &ShortcodeTable) -> ShortcodeConflictReport {
        let mut report = ShortcodeConflictReport::default();
        let mut keys: Vec<&String> = self.entries.keys().collect();
        keys.sort_unstable();
        for code in keys {
            let incoming = &self.entries[code];
            let current = existing.lookup(code);
            if current.is_empty() {
                report.new_entries += incoming.len();
                continue;
            }
            let mut merged_sample: Vec<String> = Vec::new();
            for word in incoming {
                if current.iter().any(|w| w == word) {
                    report.same_code_same_word += 1;
                } else {
                    report.same_code_diff_word += 1;
                    if merged_sample.len() < 2 {
                        merged_sample.push(word.clone());
                    }
                }
            }
            if !merged_sample.is_empty() && report.samples.len() < 5 {
                let head = current
                    .iter()
                    .take(2)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join("、");
                let add = merged_sample.join("、");
                report.samples.push(format!("{code} → {head} | +{add}"));
            }
        }
        report
    }
}

#[cfg(test)]
mod conflict_tests {
    use super::*;

    #[test]
    fn wbr5_wbr8_shortcode_conflict_classification_and_samples() {
        let existing = ShortcodeTable::parse_text("ab\t甲\nac\t乙\n");
        let incoming = ShortcodeTable::parse_text("ab\t甲\nab\t丙\nad\t丁\n");
        let report = incoming.classify_conflicts(&existing);
        assert_eq!(report.same_code_same_word, 1);
        assert_eq!(report.same_code_diff_word, 1);
        assert_eq!(report.new_entries, 1);
        assert_eq!(report.samples.len(), 1);
        assert_eq!(report.samples[0], "ab → 甲 | +丙");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_code_word_and_rime_dict_yaml_preserving_order() {
        let tsv = "# comment\nym\t逸码\n你好\tnh\nym\t一码\n";
        let table = ShortcodeTable::parse_text(tsv);
        assert_eq!(table.lookup("ym"), &["逸码", "一码"]);
        assert_eq!(table.lookup("nh"), &["你好"]);
        assert!(table.contains("YM", "逸码"));

        let yaml = "---\nname: shortcodes\n...\n逸码输入法\tym;ab\t100\n";
        let table2 = ShortcodeTable::parse_text(yaml);
        assert_eq!(table2.lookup("ym;ab"), &["逸码输入法"]);
        assert_eq!(table2.word_weight("ym;ab", 0), 100);
    }

    #[test]
    fn loads_active_scheme_only() {
        let dir = std::env::temp_dir().join(format!("yima-shortcodes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("global.tsv"), "ym\t逸码\n").unwrap();
        std::fs::write(dir.join("wubi86.tsv"), "g\t一\n").unwrap();
        std::fs::write(dir.join("other.tsv"), "x\t别处\n").unwrap();

        let table = ShortcodeTable::load_from_dir(&dir, Some("wubi86"));
        assert!(table.lookup("ym").is_empty());
        assert!(ShortcodeTable::load_from_dir(&dir, Some("global")).is_empty());
        assert_eq!(table.lookup("g"), &["一"]);
        assert!(table.lookup("x").is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_multi_word_single_line_shortcode() {
        let table = ShortcodeTable::parse_text("jm 简 简码 简称\n");
        assert_eq!(table.lookup("jm"), &["简", "简码", "简称"]);
    }

    #[test]
    fn way9_auto_and_user_shortcodes_are_physically_split_and_user_wins() {
        let root = std::env::temp_dir().join(format!(
            "yima-sc-split-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();

        let auto1 = ShortcodeTable::parse_text("ab\t自动旧词\nac\t自动专属\n");
        assert_eq!(
            ShortcodeTable::save_auto_compiled(&root, "demo", &auto1).unwrap(),
            2
        );
        let stamp_auto1 = ShortcodeTable::source_stamp(&root, "demo")
            .unwrap()
            .unwrap();
        assert!(root.join("demo/build/demo_auto.source").is_file());
        assert!(root.join("demo/build/demo_auto.yisc").is_file());
        assert!(!root.join("demo/build/demo_simp.source").exists());

        // 用户导入同码 `ab`，必须物理分仓且用户词优先于自动词。
        ShortcodeTable::import_for_scheme(&root, "demo", "ab\t用户词\n").unwrap();
        assert!(root.join("demo/build/demo_simp.source").is_file());
        assert_eq!(ShortcodeTable::existing_count(&root, "demo"), 1);
        assert_eq!(ShortcodeTable::auto_count(&root, "demo"), 2);
        let merged = ShortcodeTable::for_scheme(&root, "demo");
        assert_eq!(merged.lookup("ab"), &["用户词", "自动旧词"]);
        assert_eq!(merged.lookup("ac"), &["自动专属"]);

        // 二次覆盖用户层再撤销，不得破坏自动层。
        ShortcodeTable::import_for_scheme(&root, "demo", "ab\t用户新词\n").unwrap();
        ShortcodeTable::undo_import(&root, "demo").unwrap();
        assert_eq!(
            ShortcodeTable::for_scheme(&root, "demo").lookup("ab"),
            &["用户词", "自动旧词"]
        );

        // 重编自动层清理旧词 `ac`，不触碰用户层，且 source_stamp 变化。
        let auto2 = ShortcodeTable::parse_text("ad\t自动新词\n");
        ShortcodeTable::save_auto_compiled(&root, "demo", &auto2).unwrap();
        let merged2 = ShortcodeTable::for_scheme(&root, "demo");
        assert_eq!(merged2.lookup("ab"), &["用户词"]);
        assert!(merged2.lookup("ac").is_empty());
        assert_eq!(merged2.lookup("ad"), &["自动新词"]);
        let stamp_auto2 = ShortcodeTable::source_stamp(&root, "demo")
            .unwrap()
            .unwrap();
        assert_ne!(stamp_auto1.2, stamp_auto2.2);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn d01_merge_prefer_self_keeps_manual_low_weight_over_auto_high_weight() {
        let mut manual = ShortcodeTable::parse_text("ab\t手工低权\t10\n");
        let auto = ShortcodeTable::parse_text("ab\t自动高权\t99\n");
        manual.merge_prefer_self(auto);
        assert_eq!(manual.lookup("ab"), &["手工低权", "自动高权"]);
    }
}
