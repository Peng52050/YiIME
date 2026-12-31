//! 下完、核对过之后怎么装：模型是 tar.gz 里的一个目录，词库是一个 `.qjz`。中途失败都不动原来装着的。

use std::fs::File;
use std::io::{BufReader, Read, Seek, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use yiime_format::{Container, Kind, MODEL_EXTENSION, is_model_ext, qjz};
use zip::ZipArchive;

use crate::DownloadError;
use crate::path::{is_safe_name, is_safe_rel_path};
use crate::release_auth::{self, PROOF_FILE, Proof};

/// 模型目录里记录已安装 Release 标签的文件名；旧版未写入该文件时视为待更新。
pub const RELEASE_TAG_FILE: &str = ".release-tag";

/// 模型安装元信息文件名（记录 `tag`、`version` 与 `sha256`）：
/// 统一 Release Tag（如 `assets-models-v1`）下靠 `sha256` / `version` 精准识别版本更新。
pub const RELEASE_META_FILE: &str = ".release-meta";

/// 已安装模型的元信息记录（简单 `key=value` 文本格式）。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ReleaseMeta {
    pub tag: String,
    pub version: Option<String>,
    pub sha256: Option<String>,
}

/// 写入模型 `.release-meta` 与兼容旧版的 `.release-tag`。
pub fn write_release_meta(
    dir_or_file: &Path,
    tag: &str,
    version: Option<&str>,
    sha256: Option<&str>,
) -> std::io::Result<()> {
    let meta_path = if dir_or_file.is_dir() {
        dir_or_file.join(RELEASE_META_FILE)
    } else {
        let name = dir_or_file
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("model");
        dir_or_file.with_file_name(format!("{name}{RELEASE_META_FILE}"))
    };
    let mut text = format!("tag={}\n", tag.trim());
    if let Some(ver) = version.map(str::trim).filter(|s| !s.is_empty()) {
        text.push_str(&format!("version={ver}\n"));
    }
    if let Some(hash) = sha256.map(str::trim).filter(|s| !s.is_empty()) {
        text.push_str(&format!("sha256={}\n", hash.to_ascii_lowercase()));
    }
    std::fs::write(&meta_path, text)?;
    if dir_or_file.is_dir() {
        let _ = std::fs::write(
            dir_or_file.join(RELEASE_TAG_FILE),
            format!("{}\n", tag.trim()),
        );
    }
    Ok(())
}

/// 读取模型 `.release-meta`（目录或单文件旁路）。
pub fn read_release_meta(dir_or_file: &Path) -> Option<ReleaseMeta> {
    let meta_path = if dir_or_file.is_dir() {
        dir_or_file.join(RELEASE_META_FILE)
    } else {
        let name = dir_or_file
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("model");
        dir_or_file.with_file_name(format!("{name}{RELEASE_META_FILE}"))
    };
    let content = std::fs::read_to_string(meta_path).ok()?;
    let mut meta = ReleaseMeta::default();
    for line in content.lines() {
        let line = line.trim();
        if let Some(v) = line.strip_prefix("tag=") {
            meta.tag = v.trim().to_owned();
        } else if let Some(v) = line.strip_prefix("version=") {
            let v = v.trim();
            if !v.is_empty() {
                meta.version = Some(v.to_owned());
            }
        } else if let Some(v) = line.strip_prefix("sha256=") {
            let v = v.trim();
            if !v.is_empty() {
                meta.sha256 = Some(v.to_ascii_lowercase());
            }
        }
    }
    if meta.tag.is_empty() && meta.version.is_none() && meta.sha256.is_none() {
        None
    } else {
        Some(meta)
    }
}

/// 离线模型包最多允许的归档条目数与最大解压体积（2 GiB，防 zip bomb）。
const MAX_OFFLINE_ENTRIES: usize = 512;
const MAX_OFFLINE_UNPACK_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const OFFLINE_RELEASE_TAG: &str = "offline";

/// 离线模型包导入结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfflineModelInstall {
    /// 安装在 `downloads/models/<model_id>/` 下的模型目录名（如 `"zhiyi-flash"`、`"hanzhang-tongbian"`）。
    pub model_id: String,
    /// 最终模型目录路径。
    pub install_dir: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Install {
    /// 模型：压缩包里的 `archive_dir` 整个换进下载目录（`downloads/`）下的 `install_dir`（与输入法读的位置一致）。
    Archive {
        archive_dir: String,

        install_dir: String,
    },

    /// 词库：`.qjz` 解成下载目录（`downloads/`）下的 `dest`（相对路径，如 `dicts/domain-medicine.qj`），解出来要是 `kind`。
    Qjz { dest: String, kind: Kind },

    /// 单文件直下：如 Release 附件 `general-v1.0.1.yi` / `zhangju-full-v1.0.0.yim` / `component-reverse-v1.0.0.yirev`，
    /// 流式下载并核对可选 SHA-256 后原子落盘到下载目录下的 `dest`。
    DirectFile {
        dest: String,
        kind: Kind,
        file: String,
        sha256: Option<String>,
        fallback_urls: Vec<String>,
    },
}

impl Install {
    /// 装到的目录的上一级：下载的临时目录放这里。
    pub(crate) fn parent(&self, downloads: &Path) -> PathBuf {
        let target = self.target(downloads);
        target.parent().map_or(target.clone(), Path::to_path_buf)
    }

    /// 清单里的相对路径先校验再拼：`install_dir` 与 `archive_dir` 都来自远端 `index.json`，
    /// 带 `..` 或绝对路径时会落到下载目录外面（`run` 会先建父目录、再换名字）。
    pub(crate) fn check(&self) -> Result<(), DownloadError> {
        let (archive_dir, install_dir, extra_file) = match self {
            Self::Archive {
                archive_dir,
                install_dir,
            } => (Some(archive_dir.as_str()), install_dir.as_str(), None),
            Self::Qjz { dest, .. } => (None, dest.as_str(), None),
            Self::DirectFile { dest, file, .. } => (None, dest.as_str(), Some(file.as_str())),
        };
        let unsafe_path = !is_safe_rel_path(install_dir)
            || archive_dir.is_some_and(|dir| !is_safe_rel_path(dir))
            || extra_file.is_some_and(|file| !is_safe_name(file));
        if unsafe_path {
            return Err(DownloadError::BadManifest(
                "index points outside the download directory".to_owned(),
            ));
        }
        Ok(())
    }

    pub(crate) fn target(&self, downloads: &Path) -> PathBuf {
        match self {
            Self::Archive { install_dir, .. } => downloads.join(install_dir),
            Self::Qjz { dest, .. } | Self::DirectFile { dest, .. } => downloads.join(dest),
        }
    }

    /// 把下好的 `archive` 装进下载目录；`work` 是这次下载的临时目录，`tag` 记进模型目录用于判断是否有更新。
    pub(crate) fn run(
        &self,
        archive: &Path,
        work: &Path,
        downloads: &Path,
        tag: &str,
    ) -> Result<(), DownloadError> {
        self.check()?;
        let _lock = crate::install_lock::acquire(&self.target(downloads))?;
        self.run_under_lock(archive, work, downloads, tag, None)
    }

    pub(crate) fn run_under_lock(
        &self,
        archive: &Path,
        work: &Path,
        downloads: &Path,
        tag: &str,
        proof: Option<&Proof>,
    ) -> Result<(), DownloadError> {
        self.check()?;
        let target = self.target(downloads);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| DownloadError::CantCreateInstallDir(error.to_string()))?;
        }
        match self {
            Self::Archive { archive_dir, .. } => {
                recover_previous(&target)?;
                let current = release_auth::installed(&target)?;
                let verified = if let Some(proof) = proof {
                    let verified = proof.verify()?;
                    let model_id = target
                        .file_name()
                        .and_then(|name| name.to_str())
                        .ok_or(DownloadError::WrongManifest)?;
                    verified.check(model_id, tag, current.as_ref())?;
                    Some((verified.archive_sha256, proof.to_record()?))
                } else if current.is_some() {
                    return Err(unsigned_replacement());
                } else {
                    None
                };
                unpack_archive(archive, archive_dir, work, &target, tag, verified.as_ref())
            }
            // unpack 先写旁边的 .qj.part、校验过种类才改名换上；若远端包仍带旧头或旧后缀则统一为 YIMA/.ym
            Self::Qjz { dest, kind } => qjz::unpack(archive, &target, *kind)
                .map(|_| {
                    let legacy = target.with_extension(yiime_format::EXTENSION);
                    if target != legacy && legacy.is_file() {
                        let _ = std::fs::remove_file(&legacy);
                    }
                    if target.extension().and_then(|e| e.to_str()) == Some(yiime_format::EXTENSION)
                    {
                        let _ = yiime_format::upgrade_legacy_container(&target, *kind);
                    }
                    if let Err(error) =
                        crate::ledger::InstallLedger::record_file(downloads, dest, &target)
                    {
                        tracing::warn!(dest, %error, "failed to record qjz install in ledger");
                    }
                })
                .map_err(|error| DownloadError::UnpackFailed(error.to_string())),
            Self::DirectFile {
                dest,
                file,
                sha256,
                kind,
                ..
            } => {
                // 若命中的是知意备选 ZIP 源（如 zhiyi-ngram-zh-1017.zip），自动提取内部 .ngram 并原子落盘
                let mut magic = [0u8; 4];
                let is_zip = File::open(archive)
                    .and_then(|mut f| f.read_exact(&mut magic))
                    .is_ok()
                    && magic == *b"PK\x03\x04";
                let expected = sha256
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| DownloadError::BadChecksum { name: file.clone() })?;
                let staging = target.with_extension("part.install");
                if is_zip && *kind == Kind::TrigramModel {
                    // 外部兜底 ZIP：先解压出内部 .ngram，再对解压后的实际目标内容校验 SHA-256，
                    // 避免外层 ZIP 哈希与内层 .ngram SHA-256 永不匹配。
                    let file_in = File::open(archive)
                        .map_err(|error| DownloadError::CantOpen(error.to_string()))?;
                    let mut zip = ZipArchive::new(BufReader::new(file_in))
                        .map_err(|error| DownloadError::UnpackFailed(error.to_string()))?;
                    let mut extracted = false;
                    let mut inner_hash = String::new();
                    for idx in 0..zip.len() {
                        let mut entry = zip
                            .by_index(idx)
                            .map_err(|error| DownloadError::UnpackFailed(error.to_string()))?;
                        if entry.name().is_ok_and(|n| n.ends_with(".ngram")) {
                            let mut out = File::create(&staging)
                                .map_err(|error| DownloadError::CantWrite(error.to_string()))?;
                            let mut hasher = Sha256::new();
                            let mut buf = vec![0u8; 64 * 1024];
                            let mut written: u64 = 0;
                            loop {
                                let n = entry.read(&mut buf).map_err(|error| {
                                    DownloadError::UnpackFailed(error.to_string())
                                })?;
                                if n == 0 {
                                    break;
                                }
                                written = written.saturating_add(n as u64);
                                if written > MAX_OFFLINE_UNPACK_BYTES {
                                    drop(out);
                                    let _ = std::fs::remove_file(&staging);
                                    return Err(DownloadError::UnpackFailed(
                                        "fallback zip exceeds maximum unpacked size".to_owned(),
                                    ));
                                }
                                hasher.update(&buf[..n]);
                                out.write_all(&buf[..n])
                                    .map_err(|error| DownloadError::CantWrite(error.to_string()))?;
                            }
                            let _ = out.sync_all();
                            inner_hash = crate::fetch::hex(&hasher.finalize());
                            extracted = true;
                            break;
                        }
                    }
                    if !extracted {
                        let _ = std::fs::remove_file(&staging);
                        return Err(DownloadError::UnpackFailed(
                            "fallback zip missing .ngram entry".to_owned(),
                        ));
                    }
                    if !inner_hash.eq_ignore_ascii_case(expected) {
                        let _ = std::fs::remove_file(&staging);
                        return Err(DownloadError::BadChecksum { name: file.clone() });
                    }
                } else {
                    {
                        let mut in_file = File::open(archive)
                            .map_err(|error| DownloadError::CantOpen(error.to_string()))?;
                        let mut hasher = Sha256::new();
                        let mut buf = vec![0u8; 64 * 1024];
                        loop {
                            let n = in_file
                                .read(&mut buf)
                                .map_err(|error| DownloadError::CantOpen(error.to_string()))?;
                            if n == 0 {
                                break;
                            }
                            hasher.update(&buf[..n]);
                        }
                        if !crate::fetch::hex(&hasher.finalize()).eq_ignore_ascii_case(expected) {
                            return Err(DownloadError::BadChecksum { name: file.clone() });
                        }
                    }
                    // 神经模型单文件 ZIP（如 assets-models-v1）：SHA-256 通过后安全解压并原子替换目录
                    if is_zip && *kind == Kind::Model {
                        let model_id = target
                            .file_name()
                            .and_then(|n| n.to_str())
                            .filter(|s| is_safe_name(s))
                            .ok_or_else(|| {
                                DownloadError::BadManifest("invalid model install dir".to_owned())
                            })?;
                        import_zip_inner(archive, work, downloads, Some(model_id), true)?;
                        let _ = write_release_meta(
                            &target,
                            tag,
                            version_from_filename(file),
                            sha256.as_deref(),
                        );
                        return Ok(());
                    }
                    // 直链文件若本身为 Gzip 压缩包（.yiz / .qjz），校验完 SHA-256 后自动流式解包、校验容器种类并归一魔数为 YIMA
                    if qjz::is_qjz(archive) {
                        qjz::unpack(archive, &target, *kind)
                            .map_err(|error| DownloadError::UnpackFailed(error.to_string()))?;
                        let legacy = target.with_extension(yiime_format::EXTENSION);
                        if target != legacy && legacy.is_file() {
                            let _ = std::fs::remove_file(&legacy);
                        }
                        if target.extension().and_then(|e| e.to_str())
                            == Some(yiime_format::EXTENSION)
                        {
                            let _ = yiime_format::upgrade_legacy_container(&target, *kind);
                        }
                        write_version_sidecar(&target, file);
                        if let Err(error) =
                            crate::ledger::InstallLedger::record_file(downloads, dest, &target)
                        {
                            tracing::warn!(dest, %error, "failed to record direct yiz install in ledger");
                        }
                        return Ok(());
                    }
                    if std::fs::rename(archive, &staging).is_err() {
                        std::fs::copy(archive, &staging)
                            .map_err(|error| DownloadError::CantWrite(error.to_string()))?;
                        if let Ok(f) = std::fs::OpenOptions::new().write(true).open(&staging) {
                            let _ = f.sync_all();
                        }
                    }
                }
                let backup = target.with_extension("bak.install");
                let had_target = target.exists();
                if had_target {
                    let _ = std::fs::remove_file(&backup);
                    std::fs::rename(&target, &backup)
                        .map_err(|error| DownloadError::CantInstall(error.to_string()))?;
                }
                if let Err(error) = std::fs::rename(&staging, &target) {
                    if had_target {
                        let _ = std::fs::rename(&backup, &target);
                    }
                    let _ = std::fs::remove_file(&staging);
                    return Err(DownloadError::CantInstall(error.to_string()));
                }
                if had_target {
                    let _ = std::fs::remove_file(&backup);
                }
                write_version_sidecar(&target, file);
                if *kind == Kind::TrigramModel {
                    let _ = write_release_meta(
                        &target,
                        tag,
                        version_from_filename(file),
                        sha256.as_deref(),
                    );
                } else if *kind == Kind::Model {
                    // 单文件模型（如 msime 的 sentence-model.safetensors）把 .release-meta 写到父目录 models/<id>/
                    if let Some(parent) = target.parent() {
                        let _ = write_release_meta(
                            parent,
                            tag,
                            version_from_filename(file),
                            sha256.as_deref(),
                        );
                    }
                }
                if let Err(error) =
                    crate::ledger::InstallLedger::record_file(downloads, dest, &target)
                {
                    tracing::warn!(dest, %error, "failed to record direct install in ledger");
                }
                Ok(())
            }
        }
    }
}

/// 从文件名（如 `component-reverse-v1.0.0.yirev`）提取版本号并写入 `<target>.version` sidecar，
/// 供设置页识别反查库等非 `.yi` 容器是否需要更新。
fn write_version_sidecar(target: &Path, filename: &str) {
    let Some(version) = version_from_filename(filename) else {
        return;
    };
    let sidecar = target.with_extension(format!(
        "{}.version",
        target
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or("bin")
    ));
    let _ = std::fs::write(sidecar, version);
}

fn version_from_filename(filename: &str) -> Option<&str> {
    let stem = filename.rsplit_once('.').map_or(filename, |(stem, _)| stem);
    if let Some((_, ver)) = stem.rsplit_once("-v")
        && ver
            .split('.')
            .all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    {
        return Some(ver);
    }
    // 纯 Rust 模型用 YYYY-MM-DD，既有 ZIP 无 v 前缀。
    let date = stem.get(stem.len().checked_sub(10)?..)?;
    let prefix = stem.strip_suffix(date)?;
    if !prefix.ends_with('-') && !prefix.ends_with("-v") {
        return None;
    }
    date.bytes()
        .enumerate()
        .all(|(i, b)| match i {
            4 | 7 => b == b'-',
            _ => b.is_ascii_digit(),
        })
        .then_some(date)
}

#[cfg(test)]
mod version_parse_tests {
    use super::version_from_filename;

    #[test]
    fn parses_semver_and_date_versions() {
        assert_eq!(
            version_from_filename("component-reverse-v1.0.0.yirev"),
            Some("1.0.0")
        );
        assert_eq!(
            version_from_filename("zhiyi-flash-2026-11-30.zip"),
            Some("2026-11-30")
        );
        assert_eq!(
            version_from_filename("msime-reranker-4m-sentence-model.safetensors"),
            None
        );
    }
}

/// 解到临时目录，写入 Release 标签后再把旧的模型目录换掉。
fn unpack_archive(
    archive: &Path,
    archive_dir: &str,
    work: &Path,
    target: &Path,
    tag: &str,
    verified: Option<&(String, Vec<u8>)>,
) -> Result<(), DownloadError> {
    let extracted = work.join("extracted");
    if extracted.exists() {
        std::fs::remove_dir_all(&extracted)
            .map_err(|error| DownloadError::CantWrite(error.to_string()))?;
    }
    let mut file =
        File::open(archive).map_err(|error| DownloadError::CantOpen(error.to_string()))?;
    if let Some((expected_digest, _)) = verified {
        let mut digest = Sha256::new();
        let mut buffer = vec![0u8; 64 * 1024];
        loop {
            let n = file
                .read(&mut buffer)
                .map_err(|error| DownloadError::CantOpen(error.to_string()))?;
            if n == 0 {
                break;
            }
            digest.update(&buffer[..n]);
        }
        if crate::fetch::hex(&digest.finalize()) != *expected_digest {
            return Err(DownloadError::BadArchive);
        }
        file.rewind()
            .map_err(|error| DownloadError::CantOpen(error.to_string()))?;
    }
    unpack_model_tar(file, &extracted)?;

    let source = extracted.join(archive_dir);
    if !source.is_dir() {
        return Err(DownloadError::NoArchiveDir);
    }
    reject_supplied_proof(&source)?;
    let _ = write_release_meta(&source, tag, None, None);
    std::fs::write(source.join(RELEASE_TAG_FILE), tag)
        .map_err(|error| DownloadError::CantWrite(error.to_string()))?;
    if let Some((_, record)) = verified {
        // 证明必须在模型目录切换前就存在，不能在新模型公开后才补记。
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(source.join(PROOF_FILE))
            .map_err(|error| DownloadError::CantWrite(error.to_string()))?;
        file.write_all(record)
            .and_then(|()| file.sync_all())
            .map_err(|error| DownloadError::CantWrite(error.to_string()))?;
    }
    replace_dir_under_lock(&source, work, target)
}

/// 在同一安装锁下切换目录；失败时回滚，并保留上一版的相邻恢复目录。
fn replace_dir(source: &Path, work: &Path, target: &Path) -> Result<(), DownloadError> {
    let _lock = crate::install_lock::acquire(target)?;
    replace_dir_checked_under_lock(source, work, target)
}

/// 调用方已持有 `target` 安装锁时执行校验并原子切换目录（避免同路径递归加锁）。
fn replace_dir_checked_under_lock(
    source: &Path,
    work: &Path,
    target: &Path,
) -> Result<(), DownloadError> {
    recover_previous(target)?;
    if release_auth::installed(target)?.is_some() {
        return Err(unsigned_replacement());
    }
    reject_supplied_proof(source)?;
    replace_dir_under_lock(source, work, target)
}

fn unsigned_replacement() -> DownloadError {
    DownloadError::BadManifest("unsigned package cannot replace a signed model".into())
}

fn reject_supplied_proof(source: &Path) -> Result<(), DownloadError> {
    let entries = match std::fs::read_dir(source) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(DownloadError::CantOpen(error.to_string())),
    };
    for entry in entries {
        let entry = entry.map_err(|error| DownloadError::CantOpen(error.to_string()))?;
        if entry
            .file_name()
            .to_string_lossy()
            .eq_ignore_ascii_case(PROOF_FILE)
        {
            return Err(DownloadError::BadManifest(
                "model package carries a reserved proof record".into(),
            ));
        }
    }
    Ok(())
}

fn unpack_model_tar(file: File, target: &Path) -> Result<(), DownloadError> {
    let unpack_error = |error: std::io::Error| DownloadError::UnpackFailed(error.to_string());
    std::fs::create_dir_all(target)
        .map_err(|error| DownloadError::CantCreateInstallDir(error.to_string()))?;
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(BufReader::new(file)));
    let mut total = 0u64;
    for (index, entry) in archive.entries().map_err(unpack_error)?.enumerate() {
        if index >= MAX_OFFLINE_ENTRIES {
            return Err(DownloadError::TooLarge);
        }
        let mut entry = entry.map_err(unpack_error)?;
        let kind = entry.header().entry_type();
        if !kind.is_file() && !kind.is_dir() {
            return Err(DownloadError::UnpackFailed(
                "links and special tar entries are not supported".into(),
            ));
        }
        let raw = entry.path_bytes();
        let raw = std::str::from_utf8(&raw)
            .map_err(|_| DownloadError::UnpackFailed("model path is not UTF-8".into()))?;
        let raw = raw.trim_end_matches('/');
        let raw = raw.strip_prefix("./").unwrap_or(raw);
        if raw == "." && kind.is_dir() {
            continue;
        }
        if validate_archive_rel_path(raw)?
            .iter()
            .any(|piece| piece.eq_ignore_ascii_case(PROOF_FILE))
        {
            return Err(DownloadError::BadManifest(
                "model package carries a reserved proof record".into(),
            ));
        }
        total = total
            .checked_add(entry.size())
            .filter(|size| *size <= MAX_OFFLINE_UNPACK_BYTES)
            .ok_or(DownloadError::TooLarge)?;
        if !entry.unpack_in(target).map_err(unpack_error)? {
            return Err(DownloadError::UnpackFailed(
                "model path does not stay inside staging".into(),
            ));
        }
    }
    Ok(())
}

fn replace_dir_under_lock(source: &Path, _work: &Path, target: &Path) -> Result<(), DownloadError> {
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| DownloadError::CantCreateInstallDir(error.to_string()))?;
    }
    let old = backup_path(target)?;
    recover_previous(target)?;
    if target.exists() {
        if old.exists() {
            std::fs::remove_dir_all(&old)
                .map_err(|error| DownloadError::CantMoveOld(error.to_string()))?;
        }
        rename_dir(target, &old).map_err(|error| DownloadError::CantMoveOld(error.to_string()))?;
    }
    if let Err(error) = std::fs::rename(source, target) {
        if old.exists()
            && let Err(restore) = rename_dir(&old, target)
        {
            return Err(DownloadError::CantInstall(format!(
                "{error}; previous installation retained at {0}: {restore}",
                old.display()
            )));
        }
        return Err(DownloadError::CantInstall(error.to_string()));
    }
    Ok(())
}

fn backup_path(target: &Path) -> Result<PathBuf, DownloadError> {
    let mut name = std::ffi::OsString::from(".");
    name.push(target.file_name().ok_or_else(|| {
        DownloadError::CantInstall("installation target is missing a file name".into())
    })?);
    name.push(".previous");
    Ok(target.with_file_name(name))
}

/// 在获得目标锁后恢复上次可能停在两次目录改名之间的安装。
pub(crate) fn recover_previous(target: &Path) -> Result<(), DownloadError> {
    let old = backup_path(target)?;
    if old.is_symlink() || target.is_symlink() {
        return Err(DownloadError::CantMoveOld(
            "model path must not be a symlink".into(),
        ));
    }
    if old.exists() && !target.exists() {
        rename_dir(&old, target).map_err(|error| DownloadError::CantMoveOld(error.to_string()))?;
    }
    Ok(())
}

mod offline;
pub use offline::import_offline_model;
use offline::{import_zip_inner, rename_dir, validate_archive_rel_path};

#[cfg(test)]
mod tests;
