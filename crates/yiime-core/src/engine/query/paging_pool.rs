//! 查询复用缓冲池与惰性分页池（对齐 `WR.2`）：
//! - `QueryScratch`：复用去重缓冲（首屏 `<= 128` 条线性去重比 `HashSet` 更缓存友好），避免稳态击键反复堆分配；
//! - `PagingPool`：按 `PagingKey` 惰性切片并幂等去重，首页仅取 `max(2 * page_size, 16)` 条，翻页再按需扩展。

use std::collections::HashSet;

/// 首屏线性去重切换阈值（`<= 128` 时线性扫描远快于哈希表分配与探测）。
pub const LINEAR_DEDUP_THRESHOLD: usize = 128;

/// 惰性分页池键：绑定输入作用域与方案/词库版本元组。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PagingKey {
    pub scope: String,
    pub version: u64,
}

/// 可复用的查询临时缓冲池。
#[derive(Debug, Default)]
pub struct QueryScratch {
    seen_keys: Vec<String>,
    seen_set: HashSet<String>,
}

impl QueryScratch {
    /// 重置并保留已分配容量。
    pub fn reset(&mut self) {
        self.seen_keys.clear();
        self.seen_set.clear();
    }

    /// 幂等插入去重键：若首次出现返回 `true`，已存在返回 `false`。
    pub fn insert_unique(&mut self, key: &str) -> bool {
        if self.seen_set.is_empty() && self.seen_keys.len() < LINEAR_DEDUP_THRESHOLD {
            if self.seen_keys.iter().any(|existing| existing == key) {
                return false;
            }
            self.seen_keys.push(key.to_owned());
            return true;
        }
        if self.seen_set.is_empty() {
            for existing in self.seen_keys.drain(..) {
                self.seen_set.insert(existing);
            }
        }
        self.seen_set.insert(key.to_owned())
    }

    pub fn unique_count(&self) -> usize {
        if self.seen_set.is_empty() {
            self.seen_keys.len()
        } else {
            self.seen_set.len()
        }
    }
}

/// 惰性分页池：持有已产出候选，按页幂等切片供翻页/展开复用。
#[derive(Debug, Clone)]
pub struct PagingPool<T> {
    pub key: PagingKey,
    items: Vec<T>,
    exhausted: bool,
}

impl<T: Clone> PagingPool<T> {
    pub fn new(key: PagingKey) -> Self {
        Self {
            key,
            items: Vec::new(),
            exhausted: false,
        }
    }

    /// 首页最小快轨配额：`max(2 * page_size, 16)`。
    pub const fn first_page_target(page_size: usize) -> usize {
        let doubled = page_size.saturating_mul(2);
        if doubled > 16 { doubled } else { 16 }
    }

    /// 追加一批候选（调用方配合 `QueryScratch` 完成幂等去重）。
    pub fn extend(&mut self, batch: impl IntoIterator<Item = T>, exhausted: bool) {
        self.items.extend(batch);
        self.exhausted = exhausted;
    }

    /// 按 `[offset, offset + limit)` 惰性读取一页候选。
    pub fn slice(&self, offset: usize, limit: usize) -> &[T] {
        if offset >= self.items.len() {
            return &[];
        }
        let end = offset.saturating_add(limit).min(self.items.len());
        &self.items[offset..end]
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn is_exhausted(&self) -> bool {
        self.exhausted
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scratch_transitions_from_linear_to_hash_and_pool_slices_lazily() {
        let mut scratch = QueryScratch::default();
        assert!(scratch.insert_unique("你好"));
        assert!(!scratch.insert_unique("你好"));
        for i in 0..140 {
            assert!(scratch.insert_unique(&format!("w{i}")));
        }
        assert!(!scratch.insert_unique("w10"));
        assert_eq!(scratch.unique_count(), 141);

        scratch.reset();
        assert_eq!(scratch.unique_count(), 0);
        assert!(scratch.insert_unique("你好"));

        assert_eq!(PagingPool::<&str>::first_page_target(5), 16);
        assert_eq!(PagingPool::<&str>::first_page_target(9), 18);
        let mut pool = PagingPool::new(PagingKey {
            scope: "ni".into(),
            version: 7,
        });
        pool.extend(["你", "尼", "泥", "拟"], false);
        assert_eq!(pool.slice(0, 2), &["你", "尼"]);
        assert_eq!(pool.slice(2, 5), &["泥", "拟"]);
        assert_eq!(pool.slice(10, 5), &[] as &[&str]);
        assert!(!pool.is_exhausted());
    }
}
