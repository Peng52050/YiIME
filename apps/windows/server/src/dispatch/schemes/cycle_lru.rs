use super::*;

impl Router {
    /// 零拷贝将当前方案多词库整包移入 LRU-2 热缓存（`WAZ.12` + `WBD.13` 字节预算上限 128 MiB）。
    pub(in crate::dispatch::schemes) fn stash_active_scheme_lexicon_lru(&mut self) {
        self.stash_active_scheme_lexicon_lru_with_budget(SCHEME_LRU_MAX_BYTES, scheme_bundle_bytes);
    }

    pub(in crate::dispatch::schemes) fn stash_active_scheme_lexicon_lru_with_budget(
        &mut self,
        max_bytes: u64,
        size_of: impl Fn(&[PathBuf]) -> u64,
    ) {
        let prev_paths = std::mem::take(&mut self.active_scheme_lexicon_paths);
        if prev_paths.is_empty() {
            return;
        }
        let taken = self.engine.take_scheme_dictionaries();
        if taken.len() == prev_paths.len() && !taken.is_empty() {
            let new_bytes = size_of(&prev_paths);
            if new_bytes > max_bytes {
                tracing::debug!(
                    new_bytes,
                    max_bytes,
                    "方案词库包超出 LRU 字节预算，跳过热缓存"
                );
                return;
            }
            self.scheme_dict_lru.retain(|(p, _)| p != &prev_paths);
            let mut total_bytes: u64 = self.scheme_dict_lru.iter().map(|(p, _)| size_of(p)).sum();
            while self.scheme_dict_lru.len() >= 2
                || (total_bytes.saturating_add(new_bytes) > max_bytes
                    && !self.scheme_dict_lru.is_empty())
            {
                if let Some((evicted_paths, _)) = self.scheme_dict_lru.pop_front() {
                    self.scheme_dict_stamps.remove(&evicted_paths);
                    total_bytes = total_bytes.saturating_sub(size_of(&evicted_paths));
                }
            }
            let stamp = scheme_bundle_content_stamps(&prev_paths);
            self.scheme_dict_stamps.insert(prev_paths.clone(), stamp);
            self.scheme_dict_lru.push_back((prev_paths, taken));
        }
    }
}
