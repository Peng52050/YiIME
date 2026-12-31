//! 带 1-bit 字符定格标记（`active` / `done`）的阶段化投影编译器。

use std::collections::{BTreeMap, HashMap, HashSet};

use super::spec::{MapScope, ProjectionBudget, ProjectionError, ProjectionRule, ProjectionStage};
use super::trace::{ProjectionStep, ProjectionTrace};

/// 投影产生的一条候选拼写结果。
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectionOutput {
    pub key: String,
    pub cost: f32,
    /// 是否由 `Abbrev` 规则产出（近似码不具备精确自动上屏资格）。
    pub is_abbrev: bool,
}

/// 携带 1-bit 定格标记的字节串：≤64 字节走内联 `u64` 位图全程零堆分配，超长自动退回 `Vec<bool>`。
#[derive(Debug, Clone)]
enum LockMask {
    Inline { bits: u64, len: usize },
    Heap(Vec<bool>),
}

impl LockMask {
    fn all_active(len: usize) -> Self {
        if len <= 64 {
            Self::Inline { bits: 0, len }
        } else {
            Self::Heap(vec![false; len])
        }
    }

    fn is_done(&self, idx: usize) -> bool {
        match self {
            Self::Inline { bits, .. } => (*bits & (1u64 << idx)) != 0,
            Self::Heap(v) => v[idx],
        }
    }

    fn unlock_all(&mut self) {
        match self {
            Self::Inline { bits, .. } => *bits = 0,
            Self::Heap(v) => v.fill(false),
        }
    }

    fn replace_range(&self, start: usize, end: usize, rep_len: usize, lock: bool) -> Self {
        let old_len = match self {
            Self::Inline { len, .. } => *len,
            Self::Heap(v) => v.len(),
        };
        let new_len = old_len - (end - start) + rep_len;
        if new_len <= 64 {
            let mut bits = 0u64;
            let mut out_i = 0usize;
            for i in 0..start {
                if self.is_done(i) {
                    bits |= 1u64 << out_i;
                }
                out_i += 1;
            }
            if lock {
                for _ in 0..rep_len {
                    bits |= 1u64 << out_i;
                    out_i += 1;
                }
            } else {
                out_i += rep_len;
            }
            for i in end..old_len {
                if self.is_done(i) {
                    bits |= 1u64 << out_i;
                }
                out_i += 1;
            }
            Self::Inline { bits, len: new_len }
        } else {
            let mut v = Vec::with_capacity(new_len);
            for i in 0..start {
                v.push(self.is_done(i));
            }
            v.extend(std::iter::repeat_n(lock, rep_len));
            for i in end..old_len {
                v.push(self.is_done(i));
            }
            Self::Heap(v)
        }
    }

    fn all_active_range(&self, s: usize, e: usize) -> bool {
        match self {
            Self::Inline { bits, .. } => {
                if e <= s {
                    return true;
                }
                let width = e - s;
                let mask = if width >= 64 {
                    u64::MAX
                } else {
                    ((1u64 << width) - 1) << s
                };
                (*bits & mask) == 0
            }
            Self::Heap(v) => v[s..e].iter().all(|&d| !d),
        }
    }

    fn first_done(&self) -> Option<usize> {
        match self {
            Self::Inline { bits, len } => {
                let tz = bits.trailing_zeros() as usize;
                (tz < *len).then_some(tz)
            }
            Self::Heap(v) => v.iter().position(|&d| d),
        }
    }

    fn last_done(&self) -> Option<usize> {
        match self {
            Self::Inline { bits, len } => {
                if *bits == 0 || *len == 0 {
                    return None;
                }
                let valid_mask = if *len >= 64 {
                    u64::MAX
                } else {
                    (1u64 << *len) - 1
                };
                let masked = *bits & valid_mask;
                (masked != 0).then_some(63 - masked.leading_zeros() as usize)
            }
            Self::Heap(v) => v.iter().rposition(|&d| d),
        }
    }
}

#[derive(Debug, Clone)]
struct MarkedString {
    bytes: Vec<u8>,
    done: LockMask,
    cost: f32,
    is_abbrev: bool,
}

impl MarkedString {
    fn from_active(s: &str) -> Self {
        let bytes = s.as_bytes().to_vec();
        let done = LockMask::all_active(bytes.len());
        Self {
            bytes,
            done,
            cost: 0.0,
            is_abbrev: false,
        }
    }

    fn text(&self) -> String {
        String::from_utf8_lossy(&self.bytes).into_owned()
    }

    fn unlock_all(&mut self) {
        self.done.unlock_all();
    }

    fn apply_mapping(
        &self,
        scope: MapScope,
        mappings: &BTreeMap<String, String>,
        lock: bool,
        add_cost: f32,
        abbrev: bool,
    ) -> Option<Self> {
        let (start, end, replacement) =
            find_longest_match(&self.bytes, &self.done, scope, mappings)?;
        let rep = replacement.as_bytes();
        let mut bytes = Vec::with_capacity(self.bytes.len() - (end - start) + rep.len());
        bytes.extend_from_slice(&self.bytes[..start]);
        bytes.extend_from_slice(rep);
        bytes.extend_from_slice(&self.bytes[end..]);
        let done = self.done.replace_range(start, end, rep.len(), lock);

        Some(Self {
            bytes,
            done,
            cost: self.cost + add_cost,
            is_abbrev: self.is_abbrev || abbrev,
        })
    }

    fn matches_any(&self, scope: MapScope, keys: &[String]) -> bool {
        find_longest_key(&self.bytes, &self.done, scope, keys).is_some()
    }
}

/// 在仅由 `active` (`!done`) 字符组成的连续区间内查找最长匹配项（无 `Vec` 拷贝排序）。
fn find_longest_match<'a>(
    bytes: &[u8],
    done: &LockMask,
    scope: MapScope,
    mappings: &'a BTreeMap<String, String>,
) -> Option<(usize, usize, &'a str)> {
    let mut best: Option<(usize, usize, &'a str, usize)> = None;
    let consider = |best: &mut Option<(usize, usize, &'a str, usize)>,
                    start: usize,
                    end: usize,
                    val: &'a str,
                    key_len: usize| {
        let replace = match best {
            None => true,
            Some((_, _, _, best_len)) => key_len > *best_len,
        };
        if replace {
            *best = Some((start, end, val, key_len));
        }
    };

    match scope {
        MapScope::Exact => {
            if !done.all_active_range(0, bytes.len()) {
                return None;
            }
            if let Ok(text) = std::str::from_utf8(bytes)
                && let Some(val) = mappings.get(text)
            {
                return Some((0, bytes.len(), val.as_str()));
            }
        }
        MapScope::Prefix => {
            let active_end = done.first_done().unwrap_or(bytes.len());
            for (k, v) in mappings {
                let kb = k.as_bytes();
                if kb.len() <= active_end && &bytes[..kb.len()] == kb {
                    consider(&mut best, 0, kb.len(), v.as_str(), kb.len());
                }
            }
        }
        MapScope::Suffix => {
            let active_start = done.last_done().map_or(0, |idx| idx + 1);
            for (k, v) in mappings {
                let kb = k.as_bytes();
                if kb.len() <= bytes.len() - active_start && &bytes[bytes.len() - kb.len()..] == kb
                {
                    consider(
                        &mut best,
                        bytes.len() - kb.len(),
                        bytes.len(),
                        v.as_str(),
                        kb.len(),
                    );
                }
            }
        }
        MapScope::Any => {
            for (k, v) in mappings {
                let kb = k.as_bytes();
                if kb.is_empty() || kb.len() > bytes.len() {
                    continue;
                }
                if best.is_some_and(|(_, _, _, bl)| kb.len() <= bl) {
                    continue;
                }
                for start in 0..=bytes.len() - kb.len() {
                    let end = start + kb.len();
                    if done.all_active_range(start, end) && &bytes[start..end] == kb {
                        consider(&mut best, start, end, v.as_str(), kb.len());
                        break;
                    }
                }
            }
        }
    }
    best.map(|(s, e, v, _)| (s, e, v))
}

/// 零分配 `Erase` 键集合匹配（不再临时构造 `BTreeMap`）。
fn find_longest_key(bytes: &[u8], done: &LockMask, scope: MapScope, keys: &[String]) -> Option<()> {
    match scope {
        MapScope::Exact => {
            if !done.all_active_range(0, bytes.len()) {
                return None;
            }
            keys.iter().any(|k| bytes == k.as_bytes()).then_some(())
        }
        MapScope::Prefix => {
            let active_end = done.first_done().unwrap_or(bytes.len());
            keys.iter()
                .any(|k| {
                    let kb = k.as_bytes();
                    kb.len() <= active_end && &bytes[..kb.len()] == kb
                })
                .then_some(())
        }
        MapScope::Suffix => {
            let active_start = done.last_done().map_or(0, |idx| idx + 1);
            keys.iter()
                .any(|k| {
                    let kb = k.as_bytes();
                    kb.len() <= bytes.len() - active_start && &bytes[bytes.len() - kb.len()..] == kb
                })
                .then_some(())
        }
        MapScope::Any => keys
            .iter()
            .any(|k| {
                let kb = k.as_bytes();
                !kb.is_empty()
                    && kb.len() <= bytes.len()
                    && (0..=bytes.len() - kb.len()).any(|s| {
                        done.all_active_range(s, s + kb.len()) && &bytes[s..s + kb.len()] == kb
                    })
            })
            .then_some(()),
    }
}

/// 装载期强校验：拒绝重复规则 ID、空映射键与负/`NaN`/无穷代价。
pub fn validate_stages(stages: &[ProjectionStage]) -> Result<(), ProjectionError> {
    let mut seen_ids = HashSet::new();
    for stage in stages {
        for rule in &stage.rules {
            if !seen_ids.insert(rule.id()) {
                return Err(ProjectionError::DuplicateRuleId(rule.id().to_owned()));
            }
            match rule {
                ProjectionRule::Replace {
                    id, mappings, cost, ..
                }
                | ProjectionRule::Derive {
                    id, mappings, cost, ..
                }
                | ProjectionRule::Abbrev {
                    id, mappings, cost, ..
                } => {
                    if !cost.is_finite() || *cost < 0.0 {
                        return Err(ProjectionError::InvalidCost {
                            rule_id: id.clone(),
                            reason: "cost must be finite and >= 0.0",
                        });
                    }
                    if mappings.keys().any(|k| k.is_empty()) {
                        return Err(ProjectionError::EmptyKey {
                            rule_id: id.clone(),
                        });
                    }
                }
                ProjectionRule::Erase { id, keys, .. } => {
                    if keys.iter().any(|k| k.is_empty()) {
                        return Err(ProjectionError::EmptyKey {
                            rule_id: id.clone(),
                        });
                    }
                }
            }
        }
    }
    Ok(())
}

/// 将一个规范音节经全部阶段展开并按语义合并去重（同写法同语义取较低代价，正式优先于近似）。
pub fn run_projection(
    syllable: &str,
    stages: &[ProjectionStage],
    budget: ProjectionBudget,
    mut trace: Option<&mut ProjectionTrace>,
) -> Result<Vec<ProjectionOutput>, ProjectionError> {
    let mut branches = vec![MarkedString::from_active(syllable)];
    for stage in stages {
        for rule in &stage.rules {
            let mut next = Vec::with_capacity(branches.len());
            match rule {
                ProjectionRule::Replace {
                    id,
                    scope,
                    mappings,
                    lock,
                    cost,
                } => {
                    for b in branches {
                        if let Some(out) = b.apply_mapping(*scope, mappings, *lock, *cost, false) {
                            if let Some(t) = trace.as_deref_mut() {
                                t.record(ProjectionStep {
                                    stage_id: stage.id.clone(),
                                    rule_id: id.clone(),
                                    before: b.text(),
                                    after: out.text(),
                                    locked: *lock,
                                    cost_delta: *cost,
                                });
                            }
                            next.push(out);
                        } else {
                            next.push(b);
                        }
                    }
                }
                ProjectionRule::Derive {
                    id,
                    scope,
                    mappings,
                    lock,
                    cost,
                } => {
                    for b in branches {
                        if let Some(out) = b.apply_mapping(*scope, mappings, *lock, *cost, false) {
                            if let Some(t) = trace.as_deref_mut() {
                                t.record(ProjectionStep {
                                    stage_id: stage.id.clone(),
                                    rule_id: id.clone(),
                                    before: b.text(),
                                    after: out.text(),
                                    locked: *lock,
                                    cost_delta: *cost,
                                });
                            }
                            next.push(b);
                            next.push(out);
                        } else {
                            next.push(b);
                        }
                    }
                }
                ProjectionRule::Abbrev {
                    id,
                    scope,
                    mappings,
                    lock,
                    cost,
                } => {
                    for b in branches {
                        if let Some(out) = b.apply_mapping(*scope, mappings, *lock, *cost, true) {
                            if let Some(t) = trace.as_deref_mut() {
                                t.record(ProjectionStep {
                                    stage_id: stage.id.clone(),
                                    rule_id: id.clone(),
                                    before: b.text(),
                                    after: out.text(),
                                    locked: *lock,
                                    cost_delta: *cost,
                                });
                            }
                            next.push(b);
                            next.push(out);
                        } else {
                            next.push(b);
                        }
                    }
                }
                ProjectionRule::Erase { scope, keys, .. } => {
                    for b in branches {
                        if !b.matches_any(*scope, keys) {
                            next.push(b);
                        }
                    }
                }
            }
            if next.len() > budget.max_derivations_per_syllable {
                return Err(ProjectionError::BudgetExceeded {
                    syllable: syllable.to_owned(),
                    count: next.len(),
                    limit: budget.max_derivations_per_syllable,
                });
            }
            branches = next;
        }
        // 阶段结束统一释放 1-bit 定格标记
        for b in &mut branches {
            b.unlock_all();
        }
    }

    // 路径合并：同 key 正式优先于近似，同级取较低代价并稳定破同分
    let mut merged: HashMap<String, ProjectionOutput> = HashMap::with_capacity(branches.len());
    let mut order = Vec::with_capacity(branches.len());
    for b in branches {
        let key = b.text();
        let cand = ProjectionOutput {
            key: key.clone(),
            cost: b.cost,
            is_abbrev: b.is_abbrev,
        };
        match merged.get_mut(&key) {
            Some(existing) => {
                let better = (!cand.is_abbrev && existing.is_abbrev)
                    || (cand.is_abbrev == existing.is_abbrev && cand.cost < existing.cost);
                if better {
                    *existing = cand;
                }
            }
            None => {
                order.push(key.clone());
                merged.insert(key, cand);
            }
        }
    }
    Ok(order
        .into_iter()
        .filter_map(|k| merged.remove(&k))
        .collect())
}
