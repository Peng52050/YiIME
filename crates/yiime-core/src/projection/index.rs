//! 版本化双向投影索引（`canonical ↔ keys`）与稳定内容指纹。

use std::collections::{BTreeMap, HashMap};
use std::hash::{Hash, Hasher};

use super::compile::{ProjectionOutput, run_projection, validate_stages};
use super::spec::{ProjectionBudget, ProjectionError, ProjectionRule, ProjectionStage};

pub const PROJECTION_INDEX_VERSION: u32 = 1;

/// 一条从输入键反查规范音节的记录。
#[derive(Debug, Clone, PartialEq)]
pub struct CanonicalHit {
    pub canonical: String,
    pub cost: f32,
    pub is_abbrev: bool,
}

/// 不可变双向投影索引：物理词典仅存规范词条，各布局以紧凑索引共享。
#[derive(Debug, Clone)]
pub struct ProjectionIndex {
    fingerprint: u64,
    canonical_to_keys: BTreeMap<String, Vec<ProjectionOutput>>,
    key_to_canonical: HashMap<String, Vec<CanonicalHit>>,
}

impl ProjectionIndex {
    /// 编译一组规范音节与阶段规则为双向索引。
    pub fn compile<'a>(
        canonical_syllables: impl IntoIterator<Item = &'a str>,
        stages: &[ProjectionStage],
        budget: ProjectionBudget,
    ) -> Result<Self, ProjectionError> {
        validate_stages(stages)?;
        let syllables: Vec<&'a str> = canonical_syllables.into_iter().collect();
        let fingerprint = compute_fingerprint(&syllables, stages);

        let mut canonical_to_keys: BTreeMap<String, Vec<ProjectionOutput>> = BTreeMap::new();
        let mut key_to_canonical: HashMap<String, Vec<CanonicalHit>> = HashMap::new();

        for syl in syllables {
            let outputs = run_projection(syl, stages, budget, None)?;
            for out in &outputs {
                let list = key_to_canonical.entry(out.key.clone()).or_default();
                if let Some(existing) = list.iter_mut().find(|h| h.canonical == syl) {
                    let better = (!out.is_abbrev && existing.is_abbrev)
                        || (out.is_abbrev == existing.is_abbrev && out.cost < existing.cost);
                    if better {
                        existing.cost = out.cost;
                        existing.is_abbrev = out.is_abbrev;
                    }
                } else {
                    list.push(CanonicalHit {
                        canonical: syl.to_owned(),
                        cost: out.cost,
                        is_abbrev: out.is_abbrev,
                    });
                }
            }
            canonical_to_keys.insert(syl.to_owned(), outputs);
        }

        // 反查结果按正式优先、代价升序、规范音节稳定排序
        for list in key_to_canonical.values_mut() {
            list.sort_by(|a, b| {
                a.is_abbrev
                    .cmp(&b.is_abbrev)
                    .then_with(|| a.cost.total_cmp(&b.cost))
                    .then_with(|| a.canonical.cmp(&b.canonical))
            });
        }

        Ok(Self {
            fingerprint,
            canonical_to_keys,
            key_to_canonical,
        })
    }

    /// 规则/顺序/版本/规范音节变化时指纹必然变更，杜绝错用旧缓存。
    pub fn fingerprint(&self) -> u64 {
        self.fingerprint
    }

    /// 编译方向：规范音节 → 合法键串集合。
    pub fn keys_for(&self, canonical: &str) -> &[ProjectionOutput] {
        self.canonical_to_keys
            .get(canonical)
            .map_or(&[], Vec::as_slice)
    }

    /// 输入方向：按键串 → 零个或多个规范音节路径。
    pub fn decode_key(&self, key: &str) -> &[CanonicalHit] {
        self.key_to_canonical.get(key).map_or(&[], Vec::as_slice)
    }
}

/// 跨进程/跨版本稳定的 64 位 FNV-1a hasher（替代不稳定的 `DefaultHasher`）。
struct Fnv1a64(u64);

impl Fnv1a64 {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;

    fn new() -> Self {
        Self(Self::OFFSET)
    }
}

impl Hasher for Fnv1a64 {
    fn write(&mut self, bytes: &[u8]) {
        let mut hash = self.0;
        for &b in bytes {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(Self::PRIME);
        }
        self.0 = hash;
    }

    fn finish(&self) -> u64 {
        self.0
    }
}

fn compute_fingerprint(syllables: &[&str], stages: &[ProjectionStage]) -> u64 {
    let mut h = Fnv1a64::new();
    PROJECTION_INDEX_VERSION.hash(&mut h);
    syllables.hash(&mut h);
    for stage in stages {
        stage.id.hash(&mut h);
        for rule in &stage.rules {
            match rule {
                ProjectionRule::Replace {
                    id,
                    scope,
                    mappings,
                    lock,
                    cost,
                } => {
                    0u8.hash(&mut h);
                    (id, scope, mappings, lock, cost.to_bits()).hash(&mut h);
                }
                ProjectionRule::Derive {
                    id,
                    scope,
                    mappings,
                    lock,
                    cost,
                } => {
                    1u8.hash(&mut h);
                    (id, scope, mappings, lock, cost.to_bits()).hash(&mut h);
                }
                ProjectionRule::Abbrev {
                    id,
                    scope,
                    mappings,
                    lock,
                    cost,
                } => {
                    2u8.hash(&mut h);
                    (id, scope, mappings, lock, cost.to_bits()).hash(&mut h);
                }
                ProjectionRule::Erase { id, scope, keys } => {
                    3u8.hash(&mut h);
                    (id, scope, keys).hash(&mut h);
                }
            }
        }
    }
    h.finish()
}
