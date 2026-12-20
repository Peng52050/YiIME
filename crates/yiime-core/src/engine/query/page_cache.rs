//! 64 槽多版本查询页缓存（对齐 `WR.3`）：
//! 绑定 `(按键作用域, 版本元组指纹)`，任何词库/学习/调序/简码/方案版本变化均自动失效；
//! 超时或截断结果严禁入缓存，避免把半成品候选长期固化。

use std::collections::VecDeque;

/// 缓存槽位上限（与架构设计 64 槽一致）。
pub const PAGE_CACHE_SLOTS: usize = 64;

/// 缓存键：输入作用域 + 复合版本指纹。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PageCacheKey {
    pub scope: String,
    pub version: u64,
}

/// 缓存条目（带泛型以便同时服务候选页与完整查询快照）。
#[derive(Debug, Clone)]
pub struct VersionedPageCache<T> {
    slots: VecDeque<(PageCacheKey, T)>,
    hits: u64,
    misses: u64,
}

impl<T> Default for VersionedPageCache<T> {
    fn default() -> Self {
        Self {
            slots: VecDeque::with_capacity(PAGE_CACHE_SLOTS),
            hits: 0,
            misses: 0,
        }
    }
}

impl<T: Clone> VersionedPageCache<T> {
    /// 查询缓存；命中时移到队尾（简易 LRU）。
    pub fn get(&mut self, key: &PageCacheKey) -> Option<T> {
        if let Some(pos) = self.slots.iter().position(|(k, _)| k == key) {
            let entry = self.slots.remove(pos)?;
            let value = entry.1.clone();
            self.slots.push_back(entry);
            self.hits = self.hits.saturating_add(1);
            return Some(value);
        }
        self.misses = self.misses.saturating_add(1);
        None
    }

    /// 写入缓存；`truncated` 为真（超时/预算截断）时直接拒绝入缓存。
    pub fn insert(&mut self, key: PageCacheKey, value: T, truncated: bool) -> bool {
        if truncated || key.scope.is_empty() {
            return false;
        }
        if let Some(pos) = self.slots.iter().position(|(k, _)| k == &key) {
            self.slots.remove(pos);
        }
        self.slots.push_back((key, value));
        while self.slots.len() > PAGE_CACHE_SLOTS {
            self.slots.pop_front();
        }
        true
    }

    /// 清空全部缓存（切换方案或全量重载时调用）。
    pub fn clear(&mut self) {
        self.slots.clear();
    }

    pub fn len(&self) -> usize {
        self.slots.len()
    }

    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    pub fn stats(&self) -> (u64, u64) {
        (self.hits, self.misses)
    }
}

/// 将多个子版本计数（用户词/自学习/调序/简码/方案）折叠为单一 64 位版本指纹。
pub fn combine_versions(versions: &[u64]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for &v in versions {
        for b in v.to_le_bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caches_by_version_rejects_truncated_and_evicts_lru() {
        let mut cache: VersionedPageCache<Vec<&'static str>> = VersionedPageCache::default();
        let v1 = combine_versions(&[1, 2, 3, 4, 5]);
        let v2 = combine_versions(&[1, 2, 3, 4, 6]);
        let k1 = PageCacheKey {
            scope: "nihao".into(),
            version: v1,
        };
        let k1_v2 = PageCacheKey {
            scope: "nihao".into(),
            version: v2,
        };
        assert!(!cache.insert(k1.clone(), vec!["你好"], true));
        assert!(cache.is_empty());
        assert!(cache.insert(k1.clone(), vec!["你好"], false));
        assert_eq!(cache.get(&k1), Some(vec!["你好"]));
        assert_eq!(cache.get(&k1_v2), None);
        assert_eq!(cache.stats(), (1, 1));

        for i in 0..(PAGE_CACHE_SLOTS + 4) {
            cache.insert(
                PageCacheKey {
                    scope: format!("k{i}"),
                    version: v1,
                },
                vec!["x"],
                false,
            );
        }
        assert_eq!(cache.len(), PAGE_CACHE_SLOTS);
        assert_eq!(cache.get(&k1), None);
        assert!(cache
            .get(&PageCacheKey {
                scope: format!("k{}", PAGE_CACHE_SLOTS + 3),
                version: v1,
            })
            .is_some());
    }
}
