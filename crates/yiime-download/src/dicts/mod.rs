//! 词库仓库的清单 `index.json`，缓存成 `dict-index.json`；怎么取见 [`crate::RemoteIndex`]。

mod author;
mod entry;
mod index_file;
mod kind;

pub use author::{Author, is_safe_link};
pub use entry::DictEntry;
pub use kind::DictKind;

use crate::{DownloadError, Listing, RemoteIndex, Repo};

pub type DictIndex = RemoteIndex<DictEntry>;

pub type IndexState = crate::IndexState<DictEntry>;

impl Listing for DictEntry {
    const REPO: Repo = Repo::Dicts;

    const CACHE_FILE: &'static str = "dict-index.json";

    const WHAT: &'static str = "dictionaries";

    fn parse(bytes: &[u8]) -> Result<Vec<Self>, DownloadError> {
        index_file::IndexFile::parse(bytes)
    }

    fn fallback() -> Vec<Self> {
        index_file::IndexFile::parse(include_bytes!("builtin.json")).unwrap_or_default()
    }

    fn id(&self) -> &str {
        &self.id
    }

    /// 缓存若缺少随包 `builtin.json` 中的词库、丢失 `raw_path` 或版本落后，离线时优先使用随包新清单。
    fn prefer_cache(cached: &[Self], fallback: &[Self]) -> bool {
        for expected in fallback {
            let Some(found) = cached.iter().find(|entry| entry.id == expected.id) else {
                return false;
            };
            if expected.raw_path.is_some() && found.raw_path.is_none() {
                return false;
            }
            if version_lt(&found.version, &expected.version) {
                return false;
            }
        }
        true
    }
}

fn version_lt(a: &str, b: &str) -> bool {
    let parse = |s: &str| -> Vec<u32> {
        s.split(|c: char| !c.is_ascii_digit())
            .filter(|part| !part.is_empty())
            .filter_map(|part| part.parse::<u32>().ok())
            .collect()
    };
    let pa = parse(a);
    let pb = parse(b);
    if !pa.is_empty() && !pb.is_empty() {
        pa < pb
    } else {
        a < b
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_dict_cache_yields_to_fresh_builtin_and_newer_cache_wins() {
        let fallback = DictEntry::fallback();
        assert!(!fallback.is_empty());
        assert!(DictEntry::prefer_cache(&fallback, &fallback));

        let mut missing_raw = fallback.clone();
        if let Some(entry) = missing_raw.iter_mut().find(|e| e.raw_path.is_some()) {
            entry.raw_path = None;
        }
        assert!(!DictEntry::prefer_cache(&missing_raw, &fallback));

        let mut missing_item = fallback.clone();
        missing_item.pop();
        assert!(!DictEntry::prefer_cache(&missing_item, &fallback));

        let mut newer = fallback.clone();
        newer[0].version = "9.9.9".to_owned();
        assert!(DictEntry::prefer_cache(&newer, &fallback));
    }
}
