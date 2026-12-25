//! 离线模型包导入与路径校验（自 `install.rs` 拆分，`WBG.2`）。

use super::*;

/// 导入本地离线模型包（支持 `.zip`、`.tar.gz`/`.tgz`、已解压的模型目录或 `.qjm` 单文件），
/// 校验路径遍历与模型文件后安装到 `<downloads>/models/<id>/`。
pub fn import_offline_model(
    source: &Path,
    downloads: &Path,
    target_id: Option<&str>,
) -> Result<OfflineModelInstall, DownloadError> {
    if !source.exists() {
        return Err(DownloadError::CantOpen(format!(
            "source does not exist: {}",
            source.display()
        )));
    }
    let models_root = downloads.join("models");
    std::fs::create_dir_all(&models_root)
        .map_err(|error| DownloadError::CantCreateInstallDir(error.to_string()))?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let work = models_root.join(format!(".import-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&work)
        .map_err(|error| DownloadError::CantCreateDir(error.to_string()))?;
    struct WorkGuard(PathBuf);
    impl Drop for WorkGuard {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let _guard = WorkGuard(work.clone());

    let model_id = if source.is_dir() {
        import_dir(source, &work, downloads, target_id)?
    } else if has_model_ext(source) {
        import_qjm(source, &work, downloads, target_id)?
    } else if has_ext(source, "zip") {
        if let Some(file_name) = source.file_name().and_then(|n| n.to_str())
            && let Some(category) = crate::offline_package::OfflineCategory::from_prefix(file_name)
            && category != crate::offline_package::OfflineCategory::Model
        {
            let bytes = std::fs::read(source)
                .map_err(|error| DownloadError::CantOpen(error.to_string()))?;
            crate::offline_package::extract_stored_zip_package(&bytes, downloads, category)
                .map_err(DownloadError::UnpackFailed)?;
            return Ok(OfflineModelInstall {
                model_id: format!("offline-{}", category.as_str()),
                install_dir: downloads.to_path_buf(),
            });
        }
        import_zip(source, &work, downloads, target_id)?
    } else if is_tar_gz(source) {
        import_tar_gz(source, &work, downloads, target_id)?
    } else {
        return Err(DownloadError::UnpackFailed(
            "unsupported offline model package (expected .zip, .tar.gz, .yim, .ymm, .qjm, or directory)"
                .to_owned(),
        ));
    };

    Ok(OfflineModelInstall {
        install_dir: downloads.join("models").join(&model_id),
        model_id,
    })
}

pub(super) fn has_ext(path: &Path, expected: &str) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case(expected))
}

pub(super) fn has_model_ext(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(is_model_ext)
}

pub(super) fn is_tar_gz(path: &Path) -> bool {
    if has_ext(path, "tgz") {
        return true;
    }
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|name| name.to_ascii_lowercase().ends_with(".tar.gz"))
}

pub(super) fn resolve_install_target(
    model_id: &str,
    downloads: &Path,
) -> Result<(String, PathBuf), DownloadError> {
    if !is_safe_name(model_id) {
        return Err(DownloadError::BadManifest(format!(
            "invalid offline model id: {model_id}"
        )));
    }
    let install_dir = format!("models/{model_id}");
    let check = Install::Archive {
        archive_dir: model_id.to_owned(),
        install_dir: install_dir.clone(),
    };
    check.check()?;
    Ok((install_dir.clone(), downloads.join(&install_dir)))
}

pub(super) fn write_offline_tag_if_missing(dir: &Path) -> Result<(), DownloadError> {
    let tag_path = dir.join(RELEASE_TAG_FILE);
    if !tag_path.exists() {
        std::fs::write(&tag_path, OFFLINE_RELEASE_TAG)
            .map_err(|error| DownloadError::CantWrite(error.to_string()))?;
    }
    Ok(())
}

pub(super) fn is_model_marker(name: &str) -> bool {
    name == "model.safetensors"
        || name == "sentence-model.safetensors"
        || name == "laya.int8g.onnx"
        || has_model_ext(Path::new(name))
}

pub(super) fn is_ignored_metadata(name: &str) -> bool {
    name == "__MACOSX"
        || name.starts_with("__MACOSX/")
        || name
            .rsplit('/')
            .next()
            .is_some_and(|base| base == ".DS_Store" || base.starts_with("._"))
}

pub(super) fn is_reserved_windows_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name);
    matches!(
        stem.to_ascii_uppercase().as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

pub(super) fn validate_archive_rel_path(raw: &str) -> Result<Vec<&str>, DownloadError> {
    if raw.is_empty()
        || raw.starts_with('/')
        || raw.contains('\\')
        || raw.contains(':')
        || raw.contains('\0')
    {
        return Err(DownloadError::UnpackFailed(format!(
            "unsafe archive path: {raw}"
        )));
    }
    let mut parts = Vec::new();
    for segment in raw.split('/') {
        if segment.is_empty()
            || segment == "."
            || segment == ".."
            || segment.ends_with(['.', ' '])
            || is_reserved_windows_name(segment)
        {
            return Err(DownloadError::UnpackFailed(format!(
                "unsafe archive path segment: {raw}"
            )));
        }
        parts.push(segment);
    }
    Ok(parts)
}

pub(super) fn validate_qjm(path: &Path) -> Result<(), DownloadError> {
    Container::open(path, Kind::Model)
        .map_err(|error| DownloadError::UnpackFailed(error.to_string()))?;
    Ok(())
}

/// 校验一个已整理好的模型目录里包含可加载的模型文件（`.safetensors` / `.onnx` / 合法 `.qjm`）。
pub(super) fn validate_staged_model_dir(dir: &Path) -> Result<(), DownloadError> {
    if dir.join("model.safetensors").is_file()
        || dir.join("sentence-model.safetensors").is_file()
        || dir.join("laya.int8g.onnx").is_file()
    {
        return Ok(());
    }
    let mut qjms = Vec::new();
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() && has_model_ext(&path) {
                qjms.push(path);
            }
        }
    }
    if qjms.is_empty() {
        return Err(DownloadError::NoArchiveDir);
    }
    for qjm in qjms {
        validate_qjm(&qjm)?;
    }
    Ok(())
}

pub(super) fn infer_model_id_from_hint(hint: &str) -> Option<String> {
    let trimmed = hint.trim().trim_matches('/');
    let trimmed = trimmed.strip_prefix("models/").unwrap_or(trimmed);
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    let known = match lower.as_str() {
        "zhiyi/feather" | "feather" => Some("zhiyi-feather"),
        "zhiyi/flash" | "flash" => Some("zhiyi-flash"),
        "zhiyi/pumpkin" | "pumpkin" => Some("zhiyi-pumpkin"),
        "hanzhang/tongbian" | "tongbian" => Some("hanzhang-tongbian"),
        "zhiyi-onnx" | "zhiyi" => Some("zhiyi"),
        _ if lower.starts_with("msime-reranker-4m") => Some("msime-reranker-4m"),
        _ if lower.starts_with("msime-reranker-25m") => Some("msime-reranker-25m"),
        _ if lower.starts_with("zhiyi-feather") => Some("zhiyi-feather"),
        _ if lower.starts_with("zhiyi-flash") => Some("zhiyi-flash"),
        _ if lower.starts_with("zhiyi-pumpkin") => Some("zhiyi-pumpkin"),
        _ if lower.starts_with("hanzhang-tongbian") => Some("hanzhang-tongbian"),
        _ if lower.starts_with("zhiyi-onnx-") || lower.starts_with("zhiyi-v") => Some("zhiyi"),
        _ => None,
    };
    if let Some(id) = known {
        return Some(id.to_owned());
    }
    let candidate: String = trimmed
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '-'
            }
        })
        .collect();
    let candidate = candidate.trim_matches('.').to_owned();
    is_safe_name(&candidate).then_some(candidate)
}

pub(super) fn import_qjm(
    source: &Path,
    work: &Path,
    downloads: &Path,
    target_id: Option<&str>,
) -> Result<String, DownloadError> {
    validate_qjm(source)?;
    let model_id = match target_id {
        Some(id) => id.to_owned(),
        None => source
            .file_stem()
            .and_then(|s| s.to_str())
            .and_then(infer_model_id_from_hint)
            .filter(|id| id == "hanzhang-tongbian")
            .unwrap_or_else(|| "hanzhang-tongbian".to_owned()),
    };
    let (_, target) = resolve_install_target(&model_id, downloads)?;
    let staging = work.join("staging");
    std::fs::create_dir_all(&staging)
        .map_err(|error| DownloadError::CantCreateDir(error.to_string()))?;
    let file_name = source
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| is_safe_name(n) && has_model_ext(Path::new(n)))
        .map_or_else(
            || Path::new("model").with_extension(MODEL_EXTENSION),
            PathBuf::from,
        );
    std::fs::copy(source, staging.join(file_name))
        .map_err(|error| DownloadError::CantWrite(error.to_string()))?;
    write_offline_tag_if_missing(&staging)?;
    replace_dir(&staging, work, &target)?;
    Ok(model_id)
}

pub(super) fn find_model_dir_with_prefix(
    root: &Path,
    max_depth: usize,
) -> Option<(PathBuf, String)> {
    let has_markers = |dir: &Path| {
        std::fs::read_dir(dir).ok().is_some_and(|entries| {
            entries.flatten().any(|entry| {
                entry.path().is_file() && entry.file_name().to_str().is_some_and(is_model_marker)
            })
        })
    };
    if has_markers(root) {
        return Some((root.to_path_buf(), String::new()));
    }
    if max_depth == 0 {
        return None;
    }
    let mut subdirs = Vec::new();
    let entries = std::fs::read_dir(root).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if name_str.starts_with('.') || name_str == "__MACOSX" {
            continue;
        }
        let path = entry.path();
        if let Ok(meta) = std::fs::symlink_metadata(&path)
            && meta.is_dir()
            && !meta.file_type().is_symlink()
        {
            subdirs.push((path, name_str.to_owned()));
        }
    }
    if subdirs.len() != 1 {
        return None;
    }
    let (child, child_name) = subdirs.into_iter().next()?;
    let (found, rest) = find_model_dir_with_prefix(&child, max_depth - 1)?;
    let prefix = if rest.is_empty() {
        child_name
    } else {
        format!("{child_name}/{rest}")
    };
    Some((found, prefix))
}

pub(super) fn copy_dir_safe(src: &Path, dst: &Path) -> Result<(), DownloadError> {
    std::fs::create_dir_all(dst)
        .map_err(|error| DownloadError::CantCreateDir(error.to_string()))?;
    let entries =
        std::fs::read_dir(src).map_err(|error| DownloadError::CantOpen(error.to_string()))?;
    for entry in entries {
        let entry = entry.map_err(|error| DownloadError::CantOpen(error.to_string()))?;
        let name = entry.file_name();
        let name_str = name.to_str().ok_or_else(|| {
            DownloadError::UnpackFailed("non-UTF-8 file name in model directory".to_owned())
        })?;
        if is_ignored_metadata(name_str) {
            continue;
        }
        if name_str == "." || name_str == ".." || is_reserved_windows_name(name_str) {
            return Err(DownloadError::UnpackFailed(format!(
                "unsafe file name in model directory: {name_str}"
            )));
        }
        let path = entry.path();
        let meta = std::fs::symlink_metadata(&path)
            .map_err(|error| DownloadError::CantOpen(error.to_string()))?;
        if meta.file_type().is_symlink() {
            return Err(DownloadError::UnpackFailed(format!(
                "symlink not allowed in model directory: {}",
                path.display()
            )));
        }
        let out = dst.join(name_str);
        if meta.is_dir() {
            copy_dir_safe(&path, &out)?;
        } else if meta.is_file() {
            std::fs::copy(&path, &out)
                .map_err(|error| DownloadError::CantWrite(error.to_string()))?;
        }
    }
    Ok(())
}

pub(super) fn import_dir(
    source: &Path,
    work: &Path,
    downloads: &Path,
    target_id: Option<&str>,
) -> Result<String, DownloadError> {
    let (model_root, nested_prefix) =
        find_model_dir_with_prefix(source, 2).ok_or(DownloadError::NoArchiveDir)?;
    let model_id = match target_id {
        Some(id) => id.to_owned(),
        None => {
            let hint = if !nested_prefix.is_empty() {
                Some(nested_prefix)
            } else {
                source
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(str::to_owned)
            };
            hint.as_deref()
                .and_then(infer_model_id_from_hint)
                .ok_or_else(|| {
                    DownloadError::BadManifest(
                        "cannot infer model id from directory name".to_owned(),
                    )
                })?
        }
    };
    let (_, target) = resolve_install_target(&model_id, downloads)?;
    let staging = work.join("staging");
    copy_dir_safe(&model_root, &staging)?;
    validate_staged_model_dir(&staging)?;
    write_offline_tag_if_missing(&staging)?;
    replace_dir(&staging, work, &target)?;
    Ok(model_id)
}

pub(super) fn import_zip(
    source: &Path,
    work: &Path,
    downloads: &Path,
    target_id: Option<&str>,
) -> Result<String, DownloadError> {
    import_zip_inner(source, work, downloads, target_id, false)
}

pub(super) fn import_zip_inner(
    source: &Path,
    work: &Path,
    downloads: &Path,
    target_id: Option<&str>,
    lock_held: bool,
) -> Result<String, DownloadError> {
    let file = File::open(source).map_err(|error| DownloadError::CantOpen(error.to_string()))?;
    let mut archive = ZipArchive::new(BufReader::new(file))
        .map_err(|error| DownloadError::UnpackFailed(error.to_string()))?;
    if archive.len() > MAX_OFFLINE_ENTRIES {
        return Err(DownloadError::TooLarge);
    }

    struct EntryInfo {
        index: usize,
        parts: Vec<String>,
    }

    let mut entries = Vec::new();
    let mut marker_prefixes: Vec<Vec<String>> = Vec::new();
    for index in 0..archive.len() {
        let raw_entry = archive
            .by_index_raw(index)
            .map_err(|error| DownloadError::UnpackFailed(error.to_string()))?;
        let name = raw_entry
            .name()
            .map_err(|error| DownloadError::UnpackFailed(error.to_string()))?
            .into_owned();
        if raw_entry.is_dir() || is_ignored_metadata(&name) {
            continue;
        }
        if raw_entry.is_symlink() {
            return Err(DownloadError::UnpackFailed(format!(
                "symlink entry in zip is not allowed: {name}"
            )));
        }
        if raw_entry.encrypted() {
            return Err(DownloadError::UnpackFailed(
                "encrypted zip entry is not supported".to_owned(),
            ));
        }
        if raw_entry.enclosed_name().is_none() {
            return Err(DownloadError::UnpackFailed(format!(
                "unsafe archive path: {name}"
            )));
        }
        let parts: Vec<String> = validate_archive_rel_path(&name)?
            .into_iter()
            .map(str::to_owned)
            .collect();
        if let Some((file_name, parent)) = parts.split_last()
            && is_model_marker(file_name)
        {
            marker_prefixes.push(parent.to_vec());
        }
        entries.push(EntryInfo { index, parts });
    }

    if marker_prefixes.is_empty() {
        return Err(DownloadError::NoArchiveDir);
    }
    let first_prefix = &marker_prefixes[0];
    if marker_prefixes.iter().any(|p| p != first_prefix) || first_prefix.len() > 3 {
        return Err(DownloadError::NoArchiveDir);
    }
    let prefix = first_prefix.clone();

    let model_id = match target_id {
        Some(id) => id.to_owned(),
        None => {
            let prefix_hint = (!prefix.is_empty()).then(|| prefix.join("/"));
            prefix_hint
                .as_deref()
                .and_then(infer_model_id_from_hint)
                .or_else(|| {
                    source
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .and_then(infer_model_id_from_hint)
                })
                .ok_or_else(|| {
                    DownloadError::BadManifest("cannot infer model id from zip archive".to_owned())
                })?
        }
    };
    let (_, target) = resolve_install_target(&model_id, downloads)?;

    let staging = work.join("staging");
    std::fs::create_dir_all(&staging)
        .map_err(|error| DownloadError::CantCreateDir(error.to_string()))?;
    let mut total_bytes: u64 = 0;
    for entry in entries {
        if !entry.parts.starts_with(&prefix) {
            continue;
        }
        let rel_parts = &entry.parts[prefix.len()..];
        if rel_parts.is_empty() {
            continue;
        }
        let mut out_path = staging.clone();
        for seg in rel_parts {
            out_path.push(seg);
        }
        if let Some(parent) = out_path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| DownloadError::CantCreateDir(error.to_string()))?;
        }
        let zip_file = archive
            .by_index(entry.index)
            .map_err(|error| DownloadError::UnpackFailed(error.to_string()))?;
        let remaining = MAX_OFFLINE_UNPACK_BYTES.saturating_sub(total_bytes);
        let mut limited = zip_file.take(remaining.saturating_add(1));
        let mut out_file =
            File::create(&out_path).map_err(|error| DownloadError::CantWrite(error.to_string()))?;
        let copied = std::io::copy(&mut limited, &mut out_file)
            .map_err(|error| DownloadError::UnpackFailed(error.to_string()))?;
        total_bytes = total_bytes.saturating_add(copied);
        if total_bytes > MAX_OFFLINE_UNPACK_BYTES {
            return Err(DownloadError::TooLarge);
        }
    }

    validate_staged_model_dir(&staging)?;
    write_offline_tag_if_missing(&staging)?;
    if lock_held {
        replace_dir_checked_under_lock(&staging, work, &target)?;
    } else {
        replace_dir(&staging, work, &target)?;
    }
    Ok(model_id)
}

pub(super) fn import_tar_gz(
    source: &Path,
    work: &Path,
    downloads: &Path,
    target_id: Option<&str>,
) -> Result<String, DownloadError> {
    let probe = work.join("probe");
    let file = File::open(source).map_err(|error| DownloadError::CantOpen(error.to_string()))?;
    unpack_model_tar(file, &probe)?;

    let (model_root, archive_dir) =
        find_model_dir_with_prefix(&probe, 3).ok_or(DownloadError::NoArchiveDir)?;
    let model_id = match target_id {
        Some(id) => id.to_owned(),
        None => (!archive_dir.is_empty())
            .then_some(archive_dir.as_str())
            .and_then(infer_model_id_from_hint)
            .or_else(|| {
                let name = source.file_name()?.to_str()?;
                let stem = name
                    .strip_suffix(".tar.gz")
                    .or_else(|| name.strip_suffix(".tgz"))
                    .unwrap_or(name);
                infer_model_id_from_hint(stem)
            })
            .ok_or_else(|| {
                DownloadError::BadManifest("cannot infer model id from tar archive".to_owned())
            })?,
    };
    let (install_dir, target) = resolve_install_target(&model_id, downloads)?;
    if archive_dir.is_empty() {
        validate_staged_model_dir(&model_root)?;
        write_offline_tag_if_missing(&model_root)?;
        replace_dir(&model_root, work, &target)?;
    } else {
        validate_staged_model_dir(&model_root)?;
        let _ = std::fs::remove_dir_all(&probe);
        let run_work = work.join("run");
        std::fs::create_dir_all(&run_work)
            .map_err(|error| DownloadError::CantCreateDir(error.to_string()))?;
        Install::Archive {
            archive_dir,
            install_dir,
        }
        .run(source, &run_work, downloads, OFFLINE_RELEASE_TAG)?;
    }
    Ok(model_id)
}

/// Windows 下若输入法后台刚收到卸载配置、正在释放 mmap 权重，短暂重试后再改名换出旧目录。
pub(super) fn rename_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        for attempt in 0..16 {
            match std::fs::rename(from, to) {
                Ok(()) => return Ok(()),
                Err(error)
                    if (error.kind() == std::io::ErrorKind::PermissionDenied
                        || matches!(error.raw_os_error(), Some(5 | 32 | 1224)))
                        && attempt < 15 =>
                {
                    std::thread::sleep(std::time::Duration::from_millis(150));
                }
                Err(error) => return Err(error),
            }
        }
        std::fs::rename(from, to)
    }
    #[cfg(not(windows))]
    {
        std::fs::rename(from, to)
    }
}
