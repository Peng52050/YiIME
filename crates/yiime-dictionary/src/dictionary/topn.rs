//! `.ym` 容器内嵌 `TOPN` 短输入预排索引构建与只读查询（对齐 `WR.3`）。
//!
//! 对所有 1–6 字节纯 ASCII 拼音前缀（去掉空格）保留词频最高的前 32 条词目下标（8B/posting），
//! 零字符串冗余；旧版无 `TOPN` 分节或词条数不匹配的 `.ym`/`.qj` 自动返回 `None` 平滑回退。

use std::collections::BTreeMap;

use yiime_format::{TopnHeader, TopnPosting};
use zerocopy::{FromBytes, Immutable, IntoBytes, KnownLayout};

use super::Dictionary;

/// 预排短键最大长度（1–6 键）。
pub const TOPN_MAX_KEY_LEN: usize = 6;
/// 每个短键最多保留的预排词条数。
pub const TOPN_LIMIT_PER_KEY: usize = 32;

/// 16 字节定长短键索引项（按键字典序升序，支持 `O(log K)` 二分）。
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, FromBytes, IntoBytes, Immutable, KnownLayout)]
pub struct TopnKeyEntry {
    pub key: [u8; TOPN_MAX_KEY_LEN],
    pub key_len: u8,
    pub reserved: u8,
    pub first: u32,
    pub count: u32,
}

const _: () = assert!(core::mem::size_of::<TopnKeyEntry>() == 16);

#[derive(Debug, Default)]
pub(super) struct TopnIndex {
    keys: Vec<TopnKeyEntry>,
    postings: Vec<TopnPosting>,
}

impl TopnIndex {
    /// 从 `.ym` 的 `TOPN` 分节原始字节校验并加载索引。
    pub(super) fn from_bytes(bytes: &[u8], dict_entry_count: u32) -> Option<Self> {
        let header_size = core::mem::size_of::<TopnHeader>();
        if bytes.len() < header_size {
            return None;
        }
        let header = TopnHeader::read_from_bytes(&bytes[..header_size]).ok()?;
        if !header.is_compatible(dict_entry_count) {
            return None;
        }
        let key_count = header.key_count as usize;
        let posting_count = header.posting_count as usize;
        let keys_len = key_count.checked_mul(core::mem::size_of::<TopnKeyEntry>())?;
        let postings_len = posting_count.checked_mul(core::mem::size_of::<TopnPosting>())?;
        let keys_start = header_size;
        let keys_end = keys_start.checked_add(keys_len)?;
        let postings_end = keys_end.checked_add(postings_len)?;
        if postings_end != bytes.len() {
            return None;
        }
        let keys = <[TopnKeyEntry]>::ref_from_bytes(&bytes[keys_start..keys_end])
            .ok()?
            .to_vec();
        let postings = <[TopnPosting]>::ref_from_bytes(&bytes[keys_end..postings_end])
            .ok()?
            .to_vec();
        // 校验区间不越界
        for entry in &keys {
            let end = (entry.first as usize).checked_add(entry.count as usize)?;
            if end > postings.len() || (entry.key_len as usize) > TOPN_MAX_KEY_LEN {
                return None;
            }
        }
        Some(Self { keys, postings })
    }

    /// 在 `O(log K)` 内查出给定 1–6 键前缀的预排词目下标切片。
    pub(super) fn lookup(&self, prefix: &str) -> Option<&[TopnPosting]> {
        let pb = prefix.as_bytes();
        if pb.is_empty() || pb.len() > TOPN_MAX_KEY_LEN {
            return None;
        }
        let idx = self
            .keys
            .binary_search_by(|entry| entry.key[..entry.key_len as usize].cmp(pb))
            .ok()?;
        let entry = self.keys[idx];
        let start = entry.first as usize;
        let end = start + entry.count as usize;
        Some(&self.postings[start..end])
    }

    pub(super) fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }
}

/// 为当前词库构建 `TOPN` 分节二进制数据；空词库返回空 `Vec`。
pub(super) fn encode_section(dict: &Dictionary) -> Vec<u8> {
    if dict.index.is_empty() || dict.slots.is_empty() {
        return Vec::new();
    }
    let mut map: BTreeMap<([u8; TOPN_MAX_KEY_LEN], u8), Vec<TopnPosting>> = BTreeMap::new();
    for entry in dict.index.iter() {
        let start = entry.key_start as usize;
        let raw_key = &dict.keys[start..start + usize::from(entry.key_len)];
        let compact: Vec<u8> = raw_key
            .bytes()
            .filter(|b| b.is_ascii_lowercase())
            .take(TOPN_MAX_KEY_LEN)
            .collect();
        if compact.is_empty() {
            continue;
        }
        let first_slot = entry.first_slot as usize;
        let slot_count = entry.slot_count as usize;
        let take_slots = slot_count.min(TOPN_LIMIT_PER_KEY);
        for len in 1..=compact.len() {
            let mut key = [0u8; TOPN_MAX_KEY_LEN];
            key[..len].copy_from_slice(&compact[..len]);
            let bucket = map.entry((key, len as u8)).or_default();
            for offset in 0..take_slots {
                let slot_idx = first_slot + offset;
                let freq = dict.slots[slot_idx].frequency;
                let score = freq.min(i32::MAX as u32) as i32;
                let posting = TopnPosting {
                    entry_index: slot_idx as u32,
                    score,
                };
                if bucket.len() < TOPN_LIMIT_PER_KEY {
                    bucket.push(posting);
                } else if let Some((min_pos, min_item)) =
                    bucket.iter().enumerate().min_by_key(|(_, p)| p.score)
                    && posting.score > min_item.score
                {
                    bucket[min_pos] = posting;
                }
            }
        }
    }
    if map.is_empty() {
        return Vec::new();
    }
    let mut keys = Vec::with_capacity(map.len());
    let mut postings = Vec::new();
    for ((key, key_len), mut bucket) in map {
        bucket.sort_by(|a, b| {
            b.score
                .cmp(&a.score)
                .then_with(|| a.entry_index.cmp(&b.entry_index))
        });
        let first = postings.len() as u32;
        let count = bucket.len() as u32;
        postings.extend(bucket);
        keys.push(TopnKeyEntry {
            key,
            key_len,
            reserved: 0,
            first,
            count,
        });
    }
    keys.sort_by(|a, b| a.key[..a.key_len as usize].cmp(&b.key[..b.key_len as usize]));
    let header = TopnHeader {
        version: TopnHeader::VERSION,
        entry_count: dict.slots.len() as u32,
        key_count: keys.len() as u32,
        posting_count: postings.len() as u32,
    };
    let mut out = Vec::with_capacity(
        core::mem::size_of::<TopnHeader>()
            + keys.len() * core::mem::size_of::<TopnKeyEntry>()
            + postings.len() * core::mem::size_of::<TopnPosting>(),
    );
    out.extend_from_slice(header.as_bytes());
    out.extend_from_slice(keys.as_slice().as_bytes());
    out.extend_from_slice(postings.as_slice().as_bytes());
    out
}
