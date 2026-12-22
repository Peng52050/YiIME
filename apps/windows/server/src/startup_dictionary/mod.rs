//! 启动时按 .yi、.ym、.qj、样例的顺序探测正式词库；只有词库加载失败才换下一份。

use std::path::{Path, PathBuf};

#[cfg(test)]
pub(super) fn load<T, E>(
    bundled: &Path,
    override_path: Option<PathBuf>,
    sample: PathBuf,
    attempt: impl FnMut(&Path, bool) -> Result<T, E>,
    retryable: impl FnMut(&Path, &E) -> bool,
) -> Result<(T, PathBuf), E> {
    load_with_fallback(bundled, override_path, None, sample, attempt, retryable)
}

/// 探测顺序：显式指定路径 > 随包 `dict.{yi,ym,qj}` > 按需下载的 `user/downloads/dicts/base.yi` > `sample`。
pub(super) fn load_with_fallback<T, E>(
    bundled: &Path,
    override_path: Option<PathBuf>,
    downloaded_base: Option<PathBuf>,
    sample: PathBuf,
    mut attempt: impl FnMut(&Path, bool) -> Result<T, E>,
    mut retryable: impl FnMut(&Path, &E) -> bool,
) -> Result<(T, PathBuf), E> {
    let bundled_only = override_path.is_none();
    let candidates: Vec<(PathBuf, bool)> = match override_path {
        Some(path) => vec![(path, false)],
        None => {
            let mut list: Vec<(PathBuf, bool)> = ["dict.yi", "dict.ym", "dict.qj", "dict-chars.yi"]
                .into_iter()
                .map(|name| bundled.join(name))
                .filter(|path| path.is_file())
                .map(|path| (path, bundled_only))
                .collect();
            if let Some(base) = downloaded_base.filter(|p| p.is_file())
                && !list.iter().any(|(existing, _)| existing == &base)
            {
                list.push((base, true));
            }
            list
        }
    };
    for (path, require_binary) in candidates.into_iter().filter(|(path, _)| path != &sample) {
        match attempt(&path, require_binary) {
            Ok(value) => return Ok((value, path)),
            Err(error) if retryable(&path, &error) => {}
            Err(error) => return Err(error),
        }
    }
    attempt(&sample, false).map(|value| (value, sample))
}

#[cfg(test)]
mod tests;
