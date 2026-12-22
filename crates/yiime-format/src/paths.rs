//! 资源自动发现时优先统一扩展名，仍接受锁定发布包中的旧名称。

use std::io::Read;
use std::path::{Path, PathBuf};

use zerocopy::FromBytes;

use crate::{
    Container, DICT_EXTENSION, EXTENSION, Header, Kind, LEGACY_MODEL_EXTENSION, MODEL_EXTENSION,
    PREV_DICT_EXTENSION, PREV_MODEL_EXTENSION, PREV_REVERSE_EXTENSION, PREV_SHORTCODE_EXTENSION,
    PREV_SYMBOL_EXTENSION, PREV_TIPS_EXTENSION, REVERSE_EXTENSION, SHORTCODE_EXTENSION,
    SYMBOL_EXTENSION, TIPS_EXTENSION, is_dict_ext, is_model_ext, is_reverse_ext, is_shortcode_ext,
    is_symbol_ext, is_tips_ext, is_valid_magic,
};

/// 查找自动定位的资源文件；同一主干按优先级依次查找新标准（`.yi*`）、旧逸码（`.ym*`）、青简（`.qj*`）。
/// 不用于用户明确选择的文件。非容器扩展名按原路径查找。
pub fn find_compatible_file(path: &Path) -> Option<PathBuf> {
    let ext = path.extension().and_then(|ext| ext.to_str());
    let container_choices: Option<[&str; 3]> = if ext.is_some_and(is_dict_ext) {
        Some([DICT_EXTENSION, PREV_DICT_EXTENSION, EXTENSION])
    } else if ext.is_some_and(is_model_ext) {
        Some([
            MODEL_EXTENSION,
            PREV_MODEL_EXTENSION,
            LEGACY_MODEL_EXTENSION,
        ])
    } else {
        None
    };
    if let Some(choices) = container_choices {
        let candidates: Vec<PathBuf> = choices.iter().map(|e| path.with_extension(e)).collect();
        let preferred = &candidates[0];
        let existing_fallback = candidates[1..].iter().find(|p| p.is_file());
        // 多版本并存时不让明显损坏的新副本挡住旧资源。没有旧副本时，上层仍拿到新路径并报告具体的加载错误。
        if preferred.is_file()
            && match existing_fallback {
                None => true,
                Some(legacy) => container_kind(preferred).is_some_and(|kind| {
                    container_kind(legacy).is_none_or(|old_kind| old_kind == kind)
                        && Container::open(preferred, kind).is_ok()
                }),
            }
        {
            return Some(preferred.clone());
        }
        if let Some(legacy) = existing_fallback {
            return Some(legacy.clone());
        }
        return path.is_file().then(|| path.to_owned());
    }
    let pair = if ext.is_some_and(is_reverse_ext) {
        Some([REVERSE_EXTENSION, PREV_REVERSE_EXTENSION])
    } else if ext.is_some_and(is_shortcode_ext) {
        Some([SHORTCODE_EXTENSION, PREV_SHORTCODE_EXTENSION])
    } else if ext.is_some_and(is_symbol_ext) {
        Some([SYMBOL_EXTENSION, PREV_SYMBOL_EXTENSION])
    } else if ext.is_some_and(is_tips_ext) {
        Some([TIPS_EXTENSION, PREV_TIPS_EXTENSION])
    } else {
        None
    };
    if let Some([new_ext, old_ext]) = pair {
        let preferred = path.with_extension(new_ext);
        if preferred.is_file() {
            return Some(preferred);
        }
        let legacy = path.with_extension(old_ext);
        if legacy.is_file() {
            return Some(legacy);
        }
    }
    path.is_file().then(|| path.to_owned())
}

fn container_kind(path: &Path) -> Option<Kind> {
    let mut header = [0; Header::SIZE];
    std::fs::File::open(path)
        .ok()?
        .read_exact(&mut header)
        .ok()?;
    let header = Header::read_from_bytes(&header).ok()?;
    is_valid_magic(&header.magic)
        .then(|| Kind::from_code(header.kind))
        .flatten()
}
