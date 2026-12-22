//! 文件里的固定布局：文件头、分节表条目、数据种类编号、元数据分节的内容。

mod header;
mod kind;
mod metadata;
mod section_entry;
mod topn;

pub use header::{
    FLAG_BOUNDS_VALIDATED, FLAG_KEYS_CANONICAL, FLAG_UTF8_VALIDATED, FORMAT_VERSION, Header, MAGIC, MAGIC_LEGACY,
    MAGIC_YIM, is_valid_magic,
};
pub use kind::Kind;
pub use metadata::Metadata;
pub use section_entry::SectionEntry;
pub use topn::{TOPN_TAG, TopnHeader, TopnPosting};
