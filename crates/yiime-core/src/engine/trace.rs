//! 轻量栈上查询追踪结构（净室实现）：Engine 仅填充数值字段，不直接写日志；
//! 由 Server 在请求结束作为唯一出口，结合 `mix64` 确定性采样决定是否落盘。

/// 查询追踪模式，与四档 `LogLevel` 一一对应。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TraceMode {
    /// 完全关闭追踪写入。
    Off,
    /// 仅记录错误、超时、取消等异常路径。
    Error,
    /// 记录异常、慢查询（默认 >= 30 ms）、未命中缓存较慢查询（>= 10 ms）与少量截断采样。
    #[default]
    Normal,
    /// 全量记录（短期排查）。
    Verbose,
}

/// 采样阈值配置（微秒）。
#[derive(Debug, Clone, Copy)]
pub struct TracePolicy {
    pub mode: TraceMode,
    pub slow_query_us: u64,
    pub cache_miss_slow_us: u64,
    /// 正常查询采样率（万分比，0–10000；默认 0 = 不采样）。
    pub normal_sample_bps: u32,
    /// 截断查询采样率（万分比，0–10000；默认 100 = 1%）。
    pub truncated_sample_bps: u32,
}

impl Default for TracePolicy {
    fn default() -> Self {
        Self {
            mode: TraceMode::Normal,
            slow_query_us: 30_000,
            cache_miss_slow_us: 10_000,
            normal_sample_bps: 0,
            truncated_sample_bps: 100,
        }
    }
}

/// 单次查询的定长零堆追踪记录。
#[derive(Debug, Clone, Copy, Default)]
pub struct QueryTrace {
    pub query_id: u64,
    pub session_id: u32,
    pub revision: u64,
    pub input_len: u16,
    pub candidate_count: u32,
    pub path_count: u32,
    pub exact_scans: u32,
    pub prefix_scans: u32,
    pub user_scans: u32,
    pub total_us: u64,
    pub parse_us: u64,
    pub lookup_us: u64,
    pub rank_us: u64,
    /// `query_inner()` 返回后的过滤、优先级排序、简码与缓存收尾耗时。
    pub post_us: u64,
    pub cache_hit: bool,
    pub deadline_exceeded: bool,
    pub cancelled: bool,
    pub scan_truncated: bool,
    pub topk_truncated: bool,
    pub fast_path: bool,
    pub error: bool,
}

impl QueryTrace {
    /// 任意原因导致的结果截断。
    #[inline]
    pub fn truncated(&self) -> bool {
        self.scan_truncated || self.topk_truncated || self.deadline_exceeded
    }

    /// 根据策略判断是否应当由服务端出口记录本次查询。
    pub fn should_log(&self, policy: TracePolicy) -> bool {
        match policy.mode {
            TraceMode::Off => false,
            TraceMode::Verbose => true,
            TraceMode::Error => self.error || self.deadline_exceeded || self.cancelled,
            TraceMode::Normal => {
                if self.error || self.deadline_exceeded || self.cancelled {
                    return true;
                }
                if self.total_us >= policy.slow_query_us {
                    return true;
                }
                if !self.cache_hit && self.total_us >= policy.cache_miss_slow_us {
                    return true;
                }
                if self.truncated()
                    && should_sample(
                        self.session_id,
                        self.revision,
                        self.query_id,
                        policy.truncated_sample_bps,
                    )
                {
                    return true;
                }
                should_sample(
                    self.session_id,
                    self.revision,
                    self.query_id,
                    policy.normal_sample_bps,
                )
            }
        }
    }
}

/// 分裂混洗 `mix64` 哈希（确定性，无随机状态）。
#[inline]
pub fn mix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// 按万分比（`rate_bps`，0–10000）进行确定性采样。
#[inline]
pub fn should_sample(session_id: u32, revision: u64, query_id: u64, rate_bps: u32) -> bool {
    if rate_bps == 0 {
        return false;
    }
    if rate_bps >= 10_000 {
        return true;
    }
    let key = mix64(
        u64::from(session_id).wrapping_shl(32)
            ^ revision.rotate_left(17)
            ^ query_id.wrapping_mul(0x517c_c1b7_2722_0a95),
    );
    (key % 10_000) < u64::from(rate_bps)
}

/// 单次查询预算与超时闸门（8 检查点共享）。
#[derive(Debug, Clone, Copy)]
pub struct QueryBudget {
    pub max_exact_scans: u32,
    pub max_prefix_scans: u32,
    pub max_user_scans: u32,
    pub max_paths: u32,
    pub max_results_before_merge: usize,
    pub check_interval: u32,
    pub deadline_ns: Option<std::time::Instant>,
}

impl QueryBudget {
    /// 按输入长度分档动态创建预算：短输入展开路径多但首屏只需少量高频候选。
    pub fn for_input(input_len: usize, page_size: usize, deadline_ms: u64) -> Self {
        let (max_exact, max_prefix, max_before_merge) = match input_len {
            0..=1 => (128, 512, 32),
            2 => (256, 1024, 48),
            3..=4 => (512, 2048, 64),
            _ => (1024, 4096, 96),
        };
        let floor = page_size.max(8) * 2;
        Self {
            max_exact_scans: max_exact,
            max_prefix_scans: max_prefix,
            max_user_scans: 256,
            max_paths: 256,
            max_results_before_merge: max_before_merge.max(floor),
            check_interval: 64,
            deadline_ns: (deadline_ms > 0)
                .then(|| std::time::Instant::now() + std::time::Duration::from_millis(deadline_ms)),
        }
    }

    /// 检查是否已超出时间预算。
    #[inline]
    pub fn is_expired(&self) -> bool {
        self.deadline_ns
            .is_some_and(|deadline| std::time::Instant::now() >= deadline)
    }

    /// 按固定步长（默认每 64 项）检查一次超时，避免热循环频繁系统调用。
    #[inline]
    pub fn check_step(&self, count: u32) -> bool {
        if self.deadline_ns.is_none() {
            return false;
        }
        let interval = self.check_interval.max(1);
        count.is_multiple_of(interval) && self.is_expired()
    }
}

/// 固定容量 Top-K 收集器：小容量数组线性替换最小值，比堆和全表排序更缓存友好。
#[derive(Debug)]
pub struct TopKCollector<T> {
    capacity: usize,
    items: Vec<(i64, T)>,
    min_index: usize,
    pub truncated: bool,
}

impl<T> TopKCollector<T> {
    pub fn new(capacity: usize) -> Self {
        let capacity = capacity.max(1);
        Self {
            capacity,
            items: Vec::with_capacity(capacity.min(256)),
            min_index: 0,
            truncated: false,
        }
    }

    pub fn offer(&mut self, score: i64, item: T) {
        if self.items.len() < self.capacity {
            let idx = self.items.len();
            if idx == 0 || score < self.items[self.min_index].0 {
                self.min_index = idx;
            }
            self.items.push((score, item));
            return;
        }
        self.truncated = true;
        if score <= self.items[self.min_index].0 {
            return;
        }
        self.items[self.min_index] = (score, item);
        let mut min_idx = 0;
        let mut min_score = self.items[0].0;
        for (idx, (s, _)) in self.items.iter().enumerate().skip(1) {
            if *s < min_score {
                min_score = *s;
                min_idx = idx;
            }
        }
        self.min_index = min_idx;
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn finish(mut self) -> Vec<T> {
        self.items.sort_by_key(|item| std::cmp::Reverse(item.0));
        self.items.into_iter().map(|(_, item)| item).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trace_policy_samples_deterministically() {
        let policy = TracePolicy::default();
        let fast = QueryTrace {
            query_id: 42,
            total_us: 200,
            cache_hit: true,
            ..Default::default()
        };
        assert!(!fast.should_log(policy));
        assert!(fast.should_log(TracePolicy {
            mode: TraceMode::Verbose,
            ..policy
        }));
        assert!(!fast.should_log(TracePolicy {
            mode: TraceMode::Off,
            ..policy
        }));
        let slow = QueryTrace {
            total_us: 35_000,
            ..fast
        };
        assert!(slow.should_log(policy));
        assert!(!slow.should_log(TracePolicy {
            mode: TraceMode::Error,
            ..policy
        }));
        assert!(!slow.should_log(TracePolicy {
            mode: TraceMode::Off,
            ..policy
        }));
        let err = QueryTrace {
            error: true,
            ..fast
        };
        assert!(err.should_log(TracePolicy {
            mode: TraceMode::Error,
            ..policy
        }));
        assert_eq!(should_sample(7, 11, 13, 500), should_sample(7, 11, 13, 500));
    }

    #[test]
    fn topk_collector_keeps_highest_scores_in_order() {
        let mut collector = TopKCollector::new(3);
        for v in [5, 1, 9, 3, 7, 2] {
            collector.offer(v, v);
        }
        assert!(collector.truncated);
        assert_eq!(collector.finish(), vec![9, 7, 5]);
    }
}
