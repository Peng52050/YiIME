//! `.ym` 容器内嵌 `TOPN` 短输入预排索引段（8 Bytes/posting，零拷贝映射，复用主表字符串）。
//!
//! 仅记录词典词条下标与构建期预排分数，不冗余存储文本与读音；旧版无 `TOPN` 段的 `.ym`/`.qj`
//! 自动平滑回退标准查询管道。

use zerocopy::{FromBytes, Immutable, IntoBytes, KnownLayout};

/// `TOPN` 分节标签（4 字节 ASCII）。
pub const TOPN_TAG: [u8; 4] = *b"TOPN";

/// 单条预排候选指针（固定 8 字节，按分数降序排列）。
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, FromBytes, IntoBytes, Immutable, KnownLayout)]
pub struct TopnPosting {
    /// 对应主词典词条数组下标。
    pub entry_index: u32,
    /// 构建期预计算的综合排序分（组基数 + 对数词频 + 拼写可信度）。
    pub score: i32,
}

const _: () = assert!(core::mem::size_of::<TopnPosting>() == 8);

/// `TOPN` 分节头部（16 字节，紧随其后是定长索引表与 postings 切片）。
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, FromBytes, IntoBytes, Immutable, KnownLayout)]
pub struct TopnHeader {
    /// 版本号（当前为 1）。
    pub version: u32,
    /// 词典词条总数（与主词典绑定，不匹配即拒绝使用并回退）。
    pub entry_count: u32,
    /// 预排短键个数。
    pub key_count: u32,
    /// 总 posting 条数。
    pub posting_count: u32,
}

const _: () = assert!(core::mem::size_of::<TopnHeader>() == 16);

impl TopnHeader {
    pub const VERSION: u32 = 1;

    pub fn is_compatible(&self, dict_entry_count: u32) -> bool {
        self.version == Self::VERSION && self.entry_count == dict_entry_count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn topn_pod_layout_is_compact_and_zero_copy() {
        assert_eq!(core::mem::size_of::<TopnPosting>(), 8);
        assert_eq!(core::mem::size_of::<TopnHeader>(), 16);
        let h = TopnHeader {
            version: TopnHeader::VERSION,
            entry_count: 1000,
            key_count: 50,
            posting_count: 300,
        };
        assert!(h.is_compatible(1000));
        assert!(!h.is_compatible(999));
        let bytes = h.as_bytes();
        let decoded = TopnHeader::read_from_bytes(bytes).unwrap();
        assert_eq!(decoded, h);
    }
}
