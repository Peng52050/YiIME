//! 本机零文本「个人输入效率看板」统计（`profile_stats.json`）。
//!
//! 严格隐私边界：仅按本地日期累加字数、模型推荐帮到率（`helped`）、联想采纳率与耗时分桶；
//! **绝不记录**输入正文、窗口标题、应用名或具体时刻；密码框与无痕框完全跳过；不上传、不进备份。

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// 默认保留最近 400 天（覆盖完整一年热力图）。
pub const DEFAULT_KEEP_DAYS: usize = 400;

/// 单日模型效率计数。
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelDayStats {
    /// 展示过推荐标记并发生选择的次数。
    pub used: u64,
    /// 用户选中推荐候选的次数。
    pub picked_top: u64,
    /// 选中了由模型从后排提到第一位的候选次数（帮到率分子）。
    pub helped: u64,
}

/// 单日输入汇总（仅数字，零文本）。
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DailyProfileStats {
    pub han_chars: u64,
    pub latin_words: u64,
    pub commits: u64,
    pub next_shown: u64,
    pub next_taken: u64,
    #[serde(default)]
    pub models: BTreeMap<String, ModelDayStats>,
    /// 按延迟分桶（<5, <10, <20, <50, <100, <200, >=200 ms）。
    #[serde(default)]
    pub latency_buckets: [u64; 7],
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct ProfileStatsStore {
    pub first_day: Option<String>,
    pub days: BTreeMap<String, DailyProfileStats>,
}

impl ProfileStatsStore {
    pub fn load(path: &Path) -> Self {
        fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&mut self, path: &Path, keep_days: usize) -> std::io::Result<()> {
        self.prune(keep_days);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let body = serde_json::to_vec_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, body)?;
        fs::rename(&tmp, path)
    }

    /// 记录一次普通上屏（调用方须确保不在密码/无痕框）。
    pub fn record_commit(
        &mut self,
        day_iso: &str,
        han_chars: u64,
        latin_words: u64,
        latency_ms: u64,
    ) {
        if han_chars == 0 && latin_words == 0 {
            return;
        }
        if self.first_day.is_none() {
            self.first_day = Some(day_iso.to_owned());
        }
        let entry = self.days.entry(day_iso.to_owned()).or_default();
        entry.han_chars += han_chars;
        entry.latin_words += latin_words;
        entry.commits += 1;
        let bucket = match latency_ms {
            0..=4 => 0,
            5..=9 => 1,
            10..=19 => 2,
            20..=49 => 3,
            50..=99 => 4,
            100..=199 => 5,
            _ => 6,
        };
        entry.latency_buckets[bucket] += 1;
    }

    /// 记录模型推荐是否真正帮到了用户。
    pub fn record_model_pick(
        &mut self,
        day_iso: &str,
        provider: &str,
        picked_top: bool,
        helped: bool,
    ) {
        let day = self.days.entry(day_iso.to_owned()).or_default();
        let m = day.models.entry(provider.to_owned()).or_default();
        m.used += 1;
        if picked_top {
            m.picked_top += 1;
        }
        if helped {
            m.helped += 1;
        }
    }

    /// 清除全部统计数据。
    pub fn clear(&mut self) {
        self.first_day = None;
        self.days.clear();
    }

    /// 仅保留最近 `keep_days` 天。
    pub fn prune(&mut self, keep_days: usize) {
        let limit = keep_days.max(1);
        while self.days.len() > limit {
            let Some(oldest) = self.days.keys().next().cloned() else {
                break;
            };
            self.days.remove(&oldest);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_zero_text_counts_and_prunes_old_days() {
        let mut store = ProfileStatsStore::default();
        store.record_commit("2026-12-19", 12, 2, 7);
        store.record_model_pick("2026-12-19", "builtin:zhiyi", true, true);
        store.record_commit("2026-12-20", 0, 0, 1); // 标点/空串不计数
        assert_eq!(store.days.len(), 1);
        let d = &store.days["2026-12-19"];
        assert_eq!(d.han_chars, 12);
        assert_eq!(d.latin_words, 2);
        assert_eq!(d.latency_buckets[1], 1);
        assert_eq!(d.models["builtin:zhiyi"].helped, 1);

        store.record_commit("2026-12-21", 3, 0, 2);
        store.prune(1);
        assert_eq!(store.days.len(), 1);
        assert!(store.days.contains_key("2026-12-21"));
    }
}
