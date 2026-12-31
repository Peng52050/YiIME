//! 区间词图求解模型（`Stage 2`｜解决 `K02` 16 条路径上限截断）：
//! - 按原键半开区间 `[start, end)` 共享并列读音边，5 个 `bm` 键对仅用 6 个边界 + 10 条读音边完整表示 32 种解释；
//! - 严格分离只读静态命中缓存键（`StaticHitKey`）与含上下文/个人记忆的动态排序键（`DynamicRankKey`）。

use std::collections::HashMap;

use crate::fuzzy::FuzzyRules;
use crate::shuangpin::Layout;

/// 词图边类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GraphEdgeKind {
    Phonetic,
    Shape,
    English,
    LockedAux,
    Partial,
}

/// 一条原键半开区间 `[start, end)` 上的共享读音边。
#[derive(Debug, Clone, PartialEq)]
pub struct GraphEdge {
    pub from: usize,
    pub to: usize,
    pub reading: String,
    pub kind: GraphEdgeKind,
    pub penalty: f64,
    pub complete: bool,
}

/// 原键区间词图：避免对双拼歧义组合做指数展开。
#[derive(Debug, Clone, Default)]
pub struct InputGraph {
    /// 边界节点总数 = `atom_len + 1`。
    pub boundary_count: usize,
    /// `edges_by_start[pos]` 保存所有以 `pos` 为起点的有向边。
    pub edges_by_start: Vec<Vec<GraphEdge>>,
}

impl InputGraph {
    /// 为双拼输入串构图（按键对展开全部合法读音并列边，无 16 条路径截断）。
    pub fn from_shuangpin(raw: &str, layout: &Layout, fuzzy: &FuzzyRules) -> Self {
        let bytes = raw.as_bytes();
        let n = bytes.len();
        let mut edges_by_start: Vec<Vec<GraphEdge>> = vec![Vec::new(); n + 1];
        let mut i = 0usize;
        while i < n {
            if bytes[i] == b'\'' {
                i += 1;
                continue;
            }
            if i + 2 <= n && bytes[i + 1] != b'\'' {
                let mut to = i + 2;
                while to < n && bytes[to] == b'\'' {
                    to += 1;
                }
                for reading in layout.pairs(bytes[i] as char, bytes[i + 1] as char, fuzzy) {
                    edges_by_start[i].push(GraphEdge {
                        from: i,
                        to,
                        reading,
                        kind: GraphEdgeKind::Phonetic,
                        penalty: 0.0,
                        complete: true,
                    });
                }
            }
            if (i + 1 == n || bytes[i + 1] == b'\'')
                && let Some(partial) = layout.partial(bytes[i] as char)
            {
                let mut to = i + 1;
                while to < n && bytes[to] == b'\'' {
                    to += 1;
                }
                edges_by_start[i].push(GraphEdge {
                    from: i,
                    to,
                    reading: partial,
                    kind: GraphEdgeKind::Partial,
                    penalty: 0.5,
                    complete: false,
                });
            }
            i += 1;
        }
        Self {
            boundary_count: n + 1,
            edges_by_start,
        }
    }

    /// 词图中实际存储的有向边总数。
    pub fn edge_count(&self) -> usize {
        self.edges_by_start.iter().map(Vec::len).sum()
    }

    /// 从共享区间词图展开读音路径（最高 `max_paths`，突破旧版 16 条路径上限）。
    /// 按首边（`edges_by_start[0]`）轮询采样，防止 `bm × 7..10` 等长歧义串因 DFS 偏向吞掉全部次读首音（`D05`）。
    pub fn expand_decoded(&self, raw: &str, max_paths: usize) -> Vec<crate::shuangpin::Decoded> {
        let target = self.boundary_count.saturating_sub(1);
        if target == 0 || max_paths == 0 {
            return Vec::new();
        }
        let seeds: Vec<&GraphEdge> = self.edges_by_start[0]
            .iter()
            .filter(|e| e.kind == GraphEdgeKind::Phonetic && e.to <= target)
            .collect();
        if seeds.is_empty() {
            return Vec::new();
        }
        let mut results: Vec<crate::shuangpin::Decoded> = Vec::new();
        let mut queues: Vec<Vec<(usize, Vec<crate::shuangpin::Unit>, usize)>> = seeds
            .into_iter()
            .map(|edge| {
                let end_key = (edge.from + 2).min(raw.len());
                vec![(
                    edge.to,
                    vec![crate::shuangpin::Unit {
                        keys: raw[edge.from..end_key].to_owned(),
                        pinyin: edge.reading.clone(),
                        complete: edge.complete,
                    }],
                    1,
                )]
            })
            .collect();
        while results.len() < max_paths {
            let mut progressed = false;
            for stack in &mut queues {
                if results.len() >= max_paths {
                    break;
                }
                while let Some((pos, units, steps)) = stack.pop() {
                    if pos >= target {
                        if !units.is_empty() {
                            results.push(crate::shuangpin::Decoded::new(units, String::new()));
                            progressed = true;
                            break;
                        }
                        continue;
                    }
                    if steps > target {
                        continue;
                    }
                    for edge in self.edges_by_start[pos].iter().rev() {
                        let is_tail_partial =
                            edge.kind == GraphEdgeKind::Partial && edge.to >= target;
                        if (edge.kind == GraphEdgeKind::Phonetic || is_tail_partial)
                            && edge.to <= target
                        {
                            let mut next = units.clone();
                            let end_key = (edge.from + 2).min(raw.len());
                            next.push(crate::shuangpin::Unit {
                                keys: raw[edge.from..end_key].to_owned(),
                                pinyin: edge.reading.clone(),
                                complete: edge.complete,
                            });
                            stack.push((edge.to, next, steps + 1));
                        }
                    }
                }
            }
            if !progressed {
                break;
            }
        }
        results
    }

    /// 用动态规划统计从 `0` 到末尾 `boundary_count - 1` 的完整解释数量（saturating，不实例化全部路径）。
    pub fn count_paths(&self) -> u128 {
        if self.boundary_count == 0 {
            return 0;
        }
        let target = self.boundary_count - 1;
        let mut dp = vec![0u128; self.boundary_count];
        dp[0] = 1;
        for u in 0..target {
            if dp[u] == 0 {
                continue;
            }
            for e in &self.edges_by_start[u] {
                if e.to < self.boundary_count {
                    dp[e.to] = dp[e.to].saturating_add(dp[u]);
                }
            }
        }
        dp[target]
    }
}

/// 静态只读命中缓存键（严禁混入个人词频或上下文分数）。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct StaticHitKey {
    pub projection_fp: u64,
    pub dict_fp: u64,
    pub span_keys: String,
    pub constraint_fp: u64,
}

/// 动态排序缓存键（严格隔离上下文、记忆代次、策略与模型版本）。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DynamicRankKey {
    pub static_key: StaticHitKey,
    pub context_hash: u64,
    pub learner_epoch: u64,
    pub policy_ver: u32,
    pub model_ver: u32,
}

/// 计算追加/删除键后最早可能受影响的图起点（无安全上界时返回 0 全量重算）。
pub fn dirty_start_boundary(old_len: usize, new_len: usize, max_word_span: usize) -> usize {
    if max_word_span == 0 {
        return 0;
    }
    let change_at = old_len.min(new_len);
    change_at.saturating_sub(max_word_span)
}

/// 轻量只读跨度命中缓存，避免动态/静态串味。
#[derive(Debug, Default)]
pub struct SplitSpanCache<V> {
    static_hits: HashMap<StaticHitKey, V>,
    dynamic_ranks: HashMap<DynamicRankKey, V>,
    max_entries: usize,
}

impl<V> SplitSpanCache<V> {
    pub fn with_capacity_limit(max_entries: usize) -> Self {
        Self {
            static_hits: HashMap::new(),
            dynamic_ranks: HashMap::new(),
            max_entries: max_entries.max(1),
        }
    }

    pub fn insert_static(&mut self, key: StaticHitKey, value: V) {
        if self.static_hits.len() >= self.max_entries {
            self.static_hits.clear();
        }
        self.static_hits.insert(key, value);
    }

    pub fn get_static(&self, key: &StaticHitKey) -> Option<&V> {
        self.static_hits.get(key)
    }

    pub fn insert_dynamic(&mut self, key: DynamicRankKey, value: V) {
        if self.dynamic_ranks.len() >= self.max_entries {
            self.dynamic_ranks.clear();
        }
        self.dynamic_ranks.insert(key, value);
    }

    pub fn get_dynamic(&self, key: &DynamicRankKey) -> Option<&V> {
        self.dynamic_ranks.get(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shuangpin::Scheme;

    #[test]
    fn k02_xiaolang_bm_graph_keeps_all_exponential_paths_without_truncation() {
        let layout = Scheme::Xiaolang.layout();
        let fuzzy = FuzzyRules::default();
        // 5 个 bm 键对 = 10 条完整读音边（外加 1 条末尾 partial 备选边），完整路径恰好 32 种
        let g5 = InputGraph::from_shuangpin("bmbmbmbmbm", layout, &fuzzy);
        assert_eq!(g5.boundary_count, 11);
        let phonetic_edges_5: usize = g5
            .edges_by_start
            .iter()
            .flatten()
            .filter(|e| e.kind == GraphEdgeKind::Phonetic)
            .count();
        assert_eq!(phonetic_edges_5, 10);
        assert_eq!(g5.count_paths(), 32);

        // 8 个 bm 键对 = 16 条完整读音边，完整保留 256 种解释（远超旧版 16 条上限）
        let g8 = InputGraph::from_shuangpin("bmbmbmbmbmbmbmbm", layout, &fuzzy);
        let phonetic_edges_8: usize = g8
            .edges_by_start
            .iter()
            .flatten()
            .filter(|e| e.kind == GraphEdgeKind::Phonetic)
            .count();
        assert_eq!(phonetic_edges_8, 16);
        assert_eq!(g8.count_paths(), 256);
        // 实证 expand_decoded 突破旧版 16 条上限
        let expanded = g8.expand_decoded("bmbmbmbmbmbmbmbm", 64);
        assert_eq!(expanded.len(), 64);

        // D05 回归：10 个 bm 键对（1,024 种路径）在 cap=64 下首音必须同时保留 `ben` 与 `biang`
        let bm10 = "bmbmbmbmbmbmbmbmbmbm";
        let g10 = InputGraph::from_shuangpin(bm10, layout, &fuzzy);
        let exp10 = g10.expand_decoded(bm10, 64);
        assert_eq!(exp10.len(), 64);
        let first_readings: std::collections::HashSet<&str> = exp10
            .iter()
            .filter_map(|d| d.units().first().map(|u| u.pinyin.as_str()))
            .collect();
        assert!(
            first_readings.contains("ben") && first_readings.contains("biang"),
            "expected both ben and biang in bm x 10 leading readings, got {first_readings:?}"
        );
    }

    #[test]
    fn static_and_dynamic_caches_never_cross_contaminate() {
        let s_key = StaticHitKey {
            projection_fp: 1,
            dict_fp: 2,
            span_keys: "nihao".to_owned(),
            constraint_fp: 0,
        };
        let d_a = DynamicRankKey {
            static_key: s_key.clone(),
            context_hash: 100,
            learner_epoch: 1,
            policy_ver: 1,
            model_ver: 0,
        };
        let d_b = DynamicRankKey {
            context_hash: 200,
            ..d_a.clone()
        };
        let mut cache = SplitSpanCache::with_capacity_limit(8);
        cache.insert_static(s_key.clone(), "base");
        cache.insert_dynamic(d_a.clone(), "ctx-a");
        assert_eq!(cache.get_static(&s_key), Some(&"base"));
        assert_eq!(cache.get_dynamic(&d_a), Some(&"ctx-a"));
        assert_eq!(cache.get_dynamic(&d_b), None);
        assert_eq!(dirty_start_boundary(10, 11, 4), 6);
        assert_eq!(dirty_start_boundary(2, 3, 4), 0);
    }

    #[test]
    fn k02_input_graph_matches_layout_pairs_across_all_builtin_shuangpin_schemes() {
        let fuzzy = FuzzyRules::default();
        let pairs = ["bm", "dk", "lk", "nl", "ll"];
        for scheme in Scheme::ALL {
            let layout = scheme.layout();
            for pair in pairs {
                let mut bytes = pair.bytes();
                let (a, b) = (bytes.next().unwrap() as char, bytes.next().unwrap() as char);
                let expected = layout.pairs(a, b, &fuzzy);
                let graph = InputGraph::from_shuangpin(pair, layout, &fuzzy);
                let actual: Vec<String> = graph.edges_by_start[0]
                    .iter()
                    .filter(|e| e.kind == GraphEdgeKind::Phonetic && e.to == 2)
                    .map(|e| e.reading.clone())
                    .collect();
                assert_eq!(actual, expected, "scheme={scheme:?} pair={pair}");
            }
        }
    }
}
