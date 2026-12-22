//! `.qj` 数据容器：词库、语言模型这些常驻数据的二进制文件格式，打开就是 mmap，不反序列化。
//!
//! 文件 = [`Header`]（魔数、格式版本、数据种类、分节数）+ 分节表（4 字节标签 + 偏移 + 长度）+ 各分节正文，
//! 分节正文按 8 字节对齐。第一节固定是 `META`：TOML 文本的 [`Metadata`]（名称、许可证、署名、来源、条数），
//! 其余分节由各数据种类自己定义（词库的 arena 与索引、语言模型的 CSR 数组），内存里是什么布局文件里就是什么布局，
//! 所以加载只是映射文件再校验一遍头与分节边界。
//!
//! 数值一律小端、原生对齐；本 crate 在大端机器上拒绝编译。字符串分节打开时校验一次 UTF-8。
//! 数据文件只整体替换（写临时文件再改名），从不就地修改。

#[cfg(target_endian = "big")]
compile_error!("yiime-format 的 .qj 文件是小端布局零拷贝读取，不支持大端机器");

mod error;
mod file;
pub mod hash;
mod layout;
mod migration;
mod paths;
pub mod qjz;
pub use qjz as yiz;
mod view;

pub use error::FormatError;
pub use file::{Container, Writer};
pub use layout::{
    FLAG_BOUNDS_VALIDATED, FLAG_KEYS_CANONICAL, FLAG_UTF8_VALIDATED, FORMAT_VERSION, Header, Kind,
    MAGIC, MAGIC_LEGACY, MAGIC_YIM, Metadata, SectionEntry, TOPN_TAG, TopnHeader, TopnPosting,
    is_valid_magic,
};
pub use migration::{
    copy_owned_cache_to_stage, remove_replaced_owned_cache,
    remove_replaced_owned_cache_with_section, upgrade_legacy_auto, upgrade_legacy_container,
    upgrade_legacy_on_read,
};
pub use paths::find_compatible_file;
pub use view::{Table, Text};

/// 元数据分节的标签，每个文件的第一节。
pub const META_TAG: [u8; 4] = *b"META";

/// 分节正文的对齐：足够让 `u64` / `f64` 字段的结构体零拷贝读取。
pub const SECTION_ALIGN: usize = 8;

/// 历史兼容文件扩展名（青简 `.qj`）。
pub const EXTENSION: &str = "qj";

/// 旧版逸码词库 / 方案缓存扩展名（兼容读取与迁移）。
pub const PREV_DICT_EXTENSION: &str = "ym";

/// 统一二进制词库 / 方案缓存扩展名（YiIME 新标准 `.yi`）。
pub const DICT_EXTENSION: &str = "yi";

/// 统一压缩分发词库扩展名（Gzip 压缩 `.yi`，下载/导入时校验并解包为 `.yi`）。
pub const COMPRESSED_DICT_EXTENSION: &str = "yiz";

/// 历史兼容压缩词库扩展名（青简 `.qjz`）。
pub const LEGACY_COMPRESSED_DICT_EXTENSION: &str = "qjz";

/// 统一二进制语言模型扩展名（YiIME 新标准 `.yim`）。
pub const MODEL_EXTENSION: &str = "yim";

/// 旧版逸码语言模型扩展名（兼容读取与迁移）。
pub const PREV_MODEL_EXTENSION: &str = "ymm";

/// 历史兼容语言模型扩展名（青简 `.qjm`）。
pub const LEGACY_MODEL_EXTENSION: &str = "qjm";

/// 统一多路反查二进制缓存扩展名（YiIME 新标准 `.yirev`）及旧版兼容 `.ymrev`。
pub const REVERSE_EXTENSION: &str = "yirev";
pub const PREV_REVERSE_EXTENSION: &str = "ymrev";

/// 简码缓存扩展名（YiIME 新标准 `.yisc`）及旧版兼容 `.ymsc`。
pub const SHORTCODE_EXTENSION: &str = "yisc";
pub const PREV_SHORTCODE_EXTENSION: &str = "ymsc";

/// 符号引导缓存扩展名（YiIME 新标准 `.yisym`）及旧版兼容 `.ymsym`。
pub const SYMBOL_EXTENSION: &str = "yisym";
pub const PREV_SYMBOL_EXTENSION: &str = "ymsym";

/// 超级 Tips 缓存扩展名（YiIME 新标准 `.yitip`）及旧版兼容 `.ymtip`。
pub const TIPS_EXTENSION: &str = "yitip";
pub const PREV_TIPS_EXTENSION: &str = "ymtip";

/// 判断扩展名是否为词库/码表容器（`.yi`、旧版 `.ym` 或青简 `.qj`）。
pub fn is_dict_ext(ext: &str) -> bool {
    ext.eq_ignore_ascii_case(DICT_EXTENSION)
        || ext.eq_ignore_ascii_case(PREV_DICT_EXTENSION)
        || ext.eq_ignore_ascii_case(EXTENSION)
}

/// 判断扩展名是否为压缩分发词库（`.yiz` 或历史兼容 `.qjz`）。
pub fn is_compressed_dict_ext(ext: &str) -> bool {
    ext.eq_ignore_ascii_case(COMPRESSED_DICT_EXTENSION)
        || ext.eq_ignore_ascii_case(LEGACY_COMPRESSED_DICT_EXTENSION)
}

/// 判断扩展名是否为语言模型容器（`.yim`、旧版 `.ymm` 或青简 `.qjm`）。
pub fn is_model_ext(ext: &str) -> bool {
    ext.eq_ignore_ascii_case(MODEL_EXTENSION)
        || ext.eq_ignore_ascii_case(PREV_MODEL_EXTENSION)
        || ext.eq_ignore_ascii_case(LEGACY_MODEL_EXTENSION)
}

/// 判断扩展名是否为反查缓存（`.yirev` 或旧版 `.ymrev`）。
pub fn is_reverse_ext(ext: &str) -> bool {
    ext.eq_ignore_ascii_case(REVERSE_EXTENSION) || ext.eq_ignore_ascii_case(PREV_REVERSE_EXTENSION)
}

/// 判断扩展名是否为简码缓存（`.yisc` 或旧版 `.ymsc`）。
pub fn is_shortcode_ext(ext: &str) -> bool {
    ext.eq_ignore_ascii_case(SHORTCODE_EXTENSION)
        || ext.eq_ignore_ascii_case(PREV_SHORTCODE_EXTENSION)
}

/// 判断扩展名是否为符号引导缓存（`.yisym` 或旧版 `.ymsym`）。
pub fn is_symbol_ext(ext: &str) -> bool {
    ext.eq_ignore_ascii_case(SYMBOL_EXTENSION) || ext.eq_ignore_ascii_case(PREV_SYMBOL_EXTENSION)
}

/// 判断扩展名是否为 Tips 缓存（`.yitip` 或旧版 `.ymtip`）。
pub fn is_tips_ext(ext: &str) -> bool {
    ext.eq_ignore_ascii_case(TIPS_EXTENSION) || ext.eq_ignore_ascii_case(PREV_TIPS_EXTENSION)
}

/// 分节标签的可读形式（日志与错误用）。
pub fn tag_str(tag: &[u8; 4]) -> String {
    tag.iter()
        .map(|&b| if b.is_ascii_graphic() { b as char } else { '?' })
        .collect()
}
