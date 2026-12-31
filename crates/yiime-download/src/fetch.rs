//! 下载，跑在下载线程里：清单 → 逐块流式写入 `.part` 临时文件并增量校验 → 拼成 `archive.download` 并核对整包 → 交给 [`Install`] 装。
//! 取小文件的 [`fetch_small`] / [`fetch_small_with`] 也给取仓库清单用。

use std::fs::{File, OpenOptions};
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};
use yiime_platform::DownloadConfig;

use crate::http::{client_with, pinned_client_with};
use crate::manifest::{Manifest, Part};
use crate::release_auth::{self, ModelRelease, Proof};
use crate::shared::Shared;
use crate::{DownloadError, Stage, Target, path::is_safe_name};

/// 进度最多这么久报一次，免得每个数据块都重画界面。
const REPORT_EVERY: Duration = Duration::from_millis(100);

/// 流式读写与增量 SHA-256 缓冲区大小（64 KB），保证峰值内存增量远小于 5 MB。
const IO_BUF_BYTES: usize = 64 * 1024;

/// 清单与 `index.json` 最多这么大；词库清单一条几百字节，留得下几百本。
const MAX_SMALL_BYTES: usize = 512 * 1024;

/// 单个分块最多这么大：模型仓库 `pack.sh` 按 95 MB 切块（Gitee 附件上限 100 MB），留足余量。
const MAX_PART_BYTES: u64 = 256 * 1024 * 1024;

/// 整包最多这么大：知意高精等模型包已超过 200 MB，留足后续增长空间。
const MAX_ARCHIVE_BYTES: u64 = 2 * 1024 * 1024 * 1024;

#[allow(dead_code)]
pub(crate) fn run(target: &Target, downloads: &Path, shared: &Shared) -> Result<(), DownloadError> {
    run_with(target, downloads, shared, &DownloadConfig::default())
}

pub(crate) fn run_with(
    target: &Target,
    downloads: &Path,
    shared: &Shared,
    config: &DownloadConfig,
) -> Result<(), DownloadError> {
    // 拼路径之前就把清单里的落点校验掉
    target.install.check()?;
    let destination = target.install.target(downloads);
    let _lock = crate::install_lock::acquire(&destination)?;
    if !is_safe_name(&target.tag) {
        return Err(DownloadError::WrongManifest);
    }
    let proof = if matches!(&target.install, crate::Install::Archive { .. }) {
        crate::install::recover_previous(&destination)?;
        release_auth::installed(&destination)?
    } else {
        None
    };
    let enforce = matches!(&target.install, crate::Install::Archive { .. })
        && (config.require_signed_models || proof.is_some());
    let auth = if enforce {
        let crate::Item::Model(model_id) = &target.item else {
            return Err(DownloadError::WrongManifest);
        };
        if !is_safe_name(model_id) || destination != downloads.join("models").join(model_id) {
            return Err(DownloadError::WrongManifest);
        }
        Some((model_id.as_str(), proof.as_ref()))
    } else {
        None
    };
    let runtime = runtime()?;
    let work = target.work_dir(downloads);
    // 保留已校验的持久化分片与未完 `.part` 文件，支持断点续传（仅在安装成功后清理 work 目录）
    std::fs::create_dir_all(&work)
        .map_err(|error| DownloadError::CantCreateDir(error.to_string()))?;
    let result = runtime.block_on(download(target, downloads, &work, shared, config, auth));
    let result = result.and_then(|(archive, proof)| {
        if shared.cancelled() {
            return Err(DownloadError::Cancelled);
        }
        shared.set(Stage::Installing);
        target
            .install
            .run_under_lock(&archive, &work, downloads, &target.tag, proof.as_ref())
    });
    if result.is_ok() {
        let _ = std::fs::remove_dir_all(&work);
    }
    result
}

/// 几个地址同时取一个小文件，先取到且 `parse` 通过的用，全都失败时报最后一个错；同步的，取清单的线程用。
pub fn fetch_small<T>(
    urls: Vec<String>,
    parse: impl Fn(&[u8]) -> Result<T, DownloadError>,
) -> Result<T, DownloadError> {
    fetch_small_with(urls, &DownloadConfig::default(), parse)
}

/// 带 `[download]` 配置取小文件（代理与超时跟配置走）。
pub fn fetch_small_with<T>(
    urls: Vec<String>,
    config: &DownloadConfig,
    parse: impl Fn(&[u8]) -> Result<T, DownloadError>,
) -> Result<T, DownloadError> {
    let client = client_with(config)?;
    runtime()?
        .block_on(first_ok(&client, urls, parse))
        .map(|(value, _)| value)
}

/// 复用单个 `reqwest::Client` 与 `tokio::runtime::Runtime` 顺序抓取镜像 `index.json` 与 `.sig` 并验签（`PF-08`）。
pub(crate) fn fetch_verified_index<T>(
    urls: &[String],
    config: &DownloadConfig,
    parse: impl Fn(&[u8]) -> Result<T, DownloadError>,
) -> Result<(T, Vec<u8>, Vec<u8>), DownloadError> {
    let client = client_with(config)?;
    let rt = runtime()?;
    rt.block_on(async {
        let mut last_err = None;
        for url in urls {
            let sig_url = format!("{url}.sig");
            let bytes = match first_ok(&client, vec![url.clone()], |b| Ok(b.to_vec())).await {
                Ok((b, _)) => b,
                Err(err) => {
                    last_err = Some(err);
                    continue;
                }
            };
            let sig = match first_ok(&client, vec![sig_url], |s| Ok(s.to_vec())).await {
                Ok((s, _)) => s,
                Err(err) => {
                    last_err = Some(err);
                    continue;
                }
            };
            if let Err(err) = crate::release_auth::verify_catalog_signature(&bytes, &sig) {
                last_err = Some(err);
                continue;
            }
            match parse(&bytes) {
                Ok(items) => return Ok((items, bytes, sig)),
                Err(err) => last_err = Some(err),
            }
        }
        Err(last_err.unwrap_or_else(|| {
            DownloadError::BadIndex("no verified remote index source succeeded".to_owned())
        }))
    })
}

fn runtime() -> Result<tokio::runtime::Runtime, DownloadError> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| DownloadError::CantStart(error.to_string()))
}

/// 从一个来源取签名、元数据和清单；任何一步失败时可以改选另一个来源，但不能混用。
async fn signed_manifest(
    client: &reqwest::Client,
    hosts: &[String],
    model_id: &str,
    tag: &str,
    installed: Option<&ModelRelease>,
) -> Result<(Manifest, String, Proof), DownloadError> {
    let mut last = DownloadError::Unreachable;
    for host in hosts {
        let result = async {
            let root = format!("{host}/{tag}");
            let payload = get_small(client, &format!("{root}/release-auth.json")).await?;
            let signature = get_small(client, &format!("{root}/release-auth.sig")).await?;
            let proof = Proof::parse(&payload, &signature)?;
            let metadata = proof.verify()?;
            metadata.check(model_id, tag, installed)?;
            let raw = get_small(client, &format!("{root}/manifest.json")).await?;
            let manifest = check_manifest(&raw, tag)?;
            if !metadata.binds(&raw, &manifest.archive.sha256) {
                return Err(DownloadError::BadManifest(
                    "manifest or archive does not match its signed release".into(),
                ));
            }
            Ok((manifest, host.clone(), proof))
        }
        .await;
        match result {
            Ok(value) => return Ok(value),
            Err(error) => last = error,
        }
    }
    Err(last)
}

/// 下载全部分块拼成一个文件，携带已验证的 Release 证明。
async fn download(
    target: &Target,
    downloads_dir: &Path,
    work: &Path,
    shared: &Shared,
    config: &DownloadConfig,
    trust: Option<(&str, Option<&ModelRelease>)>,
) -> Result<(PathBuf, Option<Proof>), DownloadError> {
    let client = if trust.is_some() {
        pinned_client_with(config)?
    } else {
        client_with(config)?
    };
    let mut hosts = target.repo.release_hosts_for(config);
    let allow_archive_mirrors = config.mirror == yiime_platform::DownloadMirror::Auto
        && std::env::var_os("YIMA_DOWNLOAD_MIRROR").is_none_or(|v| v.is_empty());
    if allow_archive_mirrors && !matches!(&target.install, crate::Install::DirectFile { .. }) {
        let mut mirrors = crate::mirror::load_mirrors(downloads_dir.parent());
        crate::mirror::prioritize_sticky(&mut mirrors, downloads_dir);
        let mut expanded = Vec::new();
        for mirror in &mirrors {
            for host in &hosts {
                let rewritten = mirror.rewrite_url(host);
                if !expanded.contains(&rewritten) {
                    expanded.push(rewritten);
                }
            }
        }
        if !expanded.is_empty() {
            hosts = expanded;
        }
    }
    if let crate::Install::DirectFile {
        file,
        sha256,
        fallback_urls,
        ..
    } = &target.install
    {
        // 方案 B：仓库 `assets/dicts/` 与 `assets/glossaries/` 的 raw 直链优先于 Release 附件，
        // 叠加 `mirror.rs` 粘性镜像快路径与全镜像主包 SHA-256 强制校验。
        let mut primary_urls: Vec<String> = Vec::new();
        for url in fallback_urls
            .iter()
            .map(|u| u.trim())
            .filter(|u| u.starts_with("https://raw.githubusercontent.com/Peng52050/YiIME/"))
        {
            primary_urls.push(url.to_owned());
        }
        primary_urls.extend(
            hosts
                .iter()
                .map(|host| format!("{host}/{}/{file}", target.tag)),
        );
        let external_urls: Vec<String> = fallback_urls
            .iter()
            .map(|u| u.trim())
            .filter(|u| {
                (u.starts_with("https://") || u.starts_with("http://"))
                    && !u.starts_with("https://raw.githubusercontent.com/Peng52050/YiIME/")
            })
            .map(str::to_owned)
            .collect();
        let allow_mirrors = config.mirror == yiime_platform::DownloadMirror::Auto
            && std::env::var_os("YIMA_DOWNLOAD_MIRROR").is_none_or(|v| v.is_empty());
        if allow_mirrors
            && primary_urls.iter().any(|u| {
                u.starts_with("https://github.com/")
                    || u.starts_with("https://raw.githubusercontent.com/")
            })
        {
            let dl_dir = downloads_dir.to_path_buf();
            let user_dir = downloads_dir.parent().map(Path::to_path_buf);
            let _ = tokio::task::spawn_blocking(move || {
                crate::mirror::ensure_sticky_mirror(
                    &dl_dir,
                    user_dir.as_deref(),
                    std::time::Duration::from_millis(crate::mirror::SNIFF_TIMEOUT_MS),
                )
            })
            .await;
        }
        let candidates = crate::mirror::expand_direct_candidates(
            &primary_urls,
            &external_urls,
            Some(downloads_dir),
            allow_mirrors,
        );
        let archive_path = cancellable(
            shared,
            download_direct_file(
                &client,
                &candidates,
                downloads_dir,
                work,
                file,
                sha256.as_deref(),
                config,
                shared,
            ),
        )
        .await?;
        return Ok((archive_path, None));
    }
    let (manifest, order, proof) = if let Some((model_id, installed)) = trust {
        let (manifest, selected_host, proof) = cancellable(
            shared,
            signed_manifest(&client, &hosts, model_id, &target.tag, installed),
        )
        .await?;
        (manifest, vec![selected_host], Some(proof))
    } else {
        let urls = hosts
            .iter()
            .map(|host| format!("{host}/{}/manifest.json", target.tag))
            .collect();
        let (manifest, first) = cancellable(
            shared,
            first_ok(&client, urls, |bytes| check_manifest(bytes, &target.tag)),
        )
        .await?;
        hosts.rotate_left(first);
        (manifest, hosts, None)
    };
    // 已签任务还按通过验证的来源分隔断点：切源后不能继续旧来源的分片。
    let work = if proof.is_some() {
        work.join("signed")
            .join(hex(&Sha256::digest(order[0].as_bytes())))
            .join(&manifest.archive.sha256)
    } else {
        work.join(&manifest.archive.sha256)
    };
    std::fs::create_dir_all(&work)
        .map_err(|error| DownloadError::CantCreateDir(error.to_string()))?;
    let archive_path = work.join("archive.download");
    let mut cached_parts = Vec::with_capacity(manifest.parts.len());
    let mut buf = vec![0u8; IO_BUF_BYTES];
    // 清单校验过：分块加起来就等于整包，直接用它，不再自己求和（那一步在 u64 上会溢出）
    let total = manifest.archive.bytes;
    let mut done = 0;
    shared.set(Stage::Downloading { done, total });
    let max_attempts = config.effective_max_retries().saturating_add(1);
    for part in &manifest.parts {
        if shared.cancelled() {
            return Err(DownloadError::Cancelled);
        }
        let cached_part = work.join(format!("part-{}", part.name));
        let partial_part = work.join(format!("part-{}.part", part.name));
        if !has_valid_part(&cached_part, part.bytes, &part.sha256, &mut buf) {
            let _ = std::fs::remove_file(&cached_part);
            prepare_partial(
                &partial_part,
                &cached_part,
                part,
                config.resume_enabled,
                &mut buf,
            )?;
            if !has_valid_part(&cached_part, part.bytes, &part.sha256, &mut buf) {
                let mut last_error = DownloadError::Unreachable;
                'hosts: for host in &order {
                    let url = format!("{host}/{}/{}", target.tag, part.name);
                    for attempt in 0..max_attempts {
                        if shared.cancelled() {
                            return Err(DownloadError::Cancelled);
                        }
                        match fetch_part_to_disk(
                            &client,
                            &url,
                            &partial_part,
                            &cached_part,
                            part,
                            done,
                            total,
                            config.resume_enabled,
                            shared,
                            &mut buf,
                        )
                        .await
                        {
                            Ok(()) => break 'hosts,
                            Err(DownloadError::Cancelled) => return Err(DownloadError::Cancelled),
                            Err(error) => last_error = error,
                        }
                        if shared.cancelled() {
                            return Err(DownloadError::Cancelled);
                        }
                        if attempt + 1 < max_attempts {
                            cancellable(shared, async {
                                tokio::time::sleep(Duration::from_millis(600)).await;
                                Ok(())
                            })
                            .await?;
                        }
                    }
                    tracing::warn!(url, error = %last_error, "part failed, trying the next host");
                }
                if !cached_part.is_file() {
                    return Err(last_error);
                }
            }
        }
        cached_parts.push((cached_part, part.bytes));
        done += part.bytes;
        shared.set(Stage::Downloading { done, total });
    }
    let archive_file =
        File::create(&archive_path).map_err(|error| DownloadError::CantWrite(error.to_string()))?;
    let mut archive = BufWriter::with_capacity(IO_BUF_BYTES, archive_file);
    let mut whole = Sha256::new();
    for (cached_part, expected_bytes) in cached_parts {
        append_part_to_archive(
            &cached_part,
            expected_bytes,
            &mut archive,
            &mut whole,
            &mut buf,
        )?;
        let _ = std::fs::remove_file(&cached_part);
    }
    archive
        .flush()
        .map_err(|error| DownloadError::CantWrite(error.to_string()))?;
    if hex(&whole.finalize()) != manifest.archive.sha256 {
        return Err(DownloadError::BadArchive);
    }
    Ok((archive_path, proof))
}

/// 单文件直下：按主源（含镜像快路径）+ 异构备选 URL 顺序流式下载到 `work/<file>.part`，
/// 支持 Range 续传；所有主制品镜像候选强制校验主包 SHA-256，成功后记录粘性镜像。
#[allow(clippy::too_many_arguments)]
async fn download_direct_file(
    client: &reqwest::Client,
    candidates: &[crate::mirror::DirectCandidate],
    downloads_dir: &Path,
    work: &Path,
    file_name: &str,
    expected_sha256: Option<&str>,
    config: &DownloadConfig,
    shared: &Shared,
) -> Result<PathBuf, DownloadError> {
    if candidates.is_empty() {
        return Err(DownloadError::Unreachable);
    }
    let expected = expected_sha256
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase);
    let partial_path = work.join(format!("{file_name}.part"));
    let final_path = work.join("direct.download");
    let max_attempts = config.effective_max_retries().saturating_add(1);
    let mut last_error = DownloadError::Unreachable;
    let mut buf = vec![0u8; IO_BUF_BYTES];

    if let Some(exp) = expected.as_deref()
        && final_path.is_file()
        && sha256_file(&final_path, &mut buf).is_ok_and(|h| h == exp)
    {
        return Ok(final_path);
    }

    for (url_idx, candidate) in candidates.iter().enumerate() {
        let url = candidate.url.as_str();
        // 切换源时清理上一源的半截 .part；仅在非主制品（如知意 ZIP 备选源）豁免主源预编译文件哈希。
        if url_idx > 0 {
            let _ = std::fs::remove_file(&partial_path);
        }
        let check_sha = candidate
            .verify_primary_sha
            .then_some(())
            .and(expected.as_deref());
        for attempt in 0..max_attempts {
            if shared.cancelled() {
                return Err(DownloadError::Cancelled);
            }
            let resume_from = if config.resume_enabled {
                std::fs::metadata(&partial_path)
                    .ok()
                    .filter(|m| m.is_file() && m.len() > 0)
                    .map(|m| m.len())
                    .unwrap_or(0)
            } else {
                let _ = std::fs::remove_file(&partial_path);
                0
            };
            let result = async {
                let mut response = send_part_request(client, url, resume_from).await?;
                if resume_from > 0
                    && response.status() == reqwest::StatusCode::RANGE_NOT_SATISFIABLE
                {
                    let _ = std::fs::remove_file(&partial_path);
                    response = send_part_request(client, url, 0).await?;
                }
                let mut response = response.error_for_status().map_err(describe)?;
                let resuming =
                    resume_from > 0 && response.status() == reqwest::StatusCode::PARTIAL_CONTENT;
                let total = if resuming {
                    response
                        .headers()
                        .get(reqwest::header::CONTENT_RANGE)
                        .and_then(|v| v.to_str().ok())
                        .and_then(|v| v.rsplit_once('/'))
                        .and_then(|(_, tot)| tot.parse::<u64>().ok())
                        .or_else(|| response.content_length().map(|len| len + resume_from))
                        .unwrap_or(0)
                } else {
                    response.content_length().unwrap_or(0)
                };
                if total > MAX_ARCHIVE_BYTES {
                    return Err(DownloadError::TooLarge);
                }
                let (mut writer, mut hasher, mut written) = if resuming {
                    let mut reader = File::open(&partial_path)
                        .map_err(|error| DownloadError::CantOpen(error.to_string()))?;
                    let mut hasher = Sha256::new();
                    let hashed = hash_prefix(&mut reader, resume_from, &mut hasher, &mut buf)?;
                    drop(reader);
                    if hashed != resume_from {
                        let _ = std::fs::remove_file(&partial_path);
                        return Err(DownloadError::CantWrite(
                            "partial direct file shorter than expected offset".to_owned(),
                        ));
                    }
                    let mut out = OpenOptions::new()
                        .write(true)
                        .open(&partial_path)
                        .map_err(|error| DownloadError::CantWrite(error.to_string()))?;
                    out.set_len(resume_from)
                        .map_err(|error| DownloadError::CantWrite(error.to_string()))?;
                    out.seek(SeekFrom::Start(resume_from))
                        .map_err(|error| DownloadError::CantWrite(error.to_string()))?;
                    (
                        BufWriter::with_capacity(IO_BUF_BYTES, out),
                        hasher,
                        resume_from,
                    )
                } else {
                    let out = File::create(&partial_path)
                        .map_err(|error| DownloadError::CantWrite(error.to_string()))?;
                    (
                        BufWriter::with_capacity(IO_BUF_BYTES, out),
                        Sha256::new(),
                        0,
                    )
                };
                let mut reported = Instant::now();
                shared.set(Stage::Downloading {
                    done: written,
                    total,
                });
                while let Some(chunk) = response.chunk().await.map_err(describe)? {
                    if shared.cancelled() {
                        return Err(DownloadError::Cancelled);
                    }
                    let next = written.saturating_add(chunk.len() as u64);
                    if next > MAX_ARCHIVE_BYTES {
                        return Err(DownloadError::TooLarge);
                    }
                    writer
                        .write_all(&chunk)
                        .map_err(|error| DownloadError::CantWrite(error.to_string()))?;
                    hasher.update(&chunk);
                    written = next;
                    if reported.elapsed() >= REPORT_EVERY {
                        reported = Instant::now();
                        shared.set(Stage::Downloading {
                            done: written,
                            total,
                        });
                    }
                }
                writer
                    .flush()
                    .and_then(|()| writer.get_ref().sync_all())
                    .map_err(|error| DownloadError::CantWrite(error.to_string()))?;
                drop(writer);
                if total > 0 && written != total {
                    return Err(DownloadError::Network(format!(
                        "incomplete direct file {file_name}: got {written} of {total} bytes"
                    )));
                }
                if let Some(exp) = check_sha
                    && hex(&hasher.finalize()) != exp
                {
                    let _ = std::fs::remove_file(&partial_path);
                    return Err(DownloadError::BadChecksum {
                        name: file_name.to_owned(),
                    });
                }
                if final_path.exists() {
                    let _ = std::fs::remove_file(&final_path);
                }
                std::fs::rename(&partial_path, &final_path)
                    .map_err(|error| DownloadError::CantWrite(error.to_string()))?;
                Ok(final_path.clone())
            }
            .await;
            match result {
                Ok(path) => {
                    if let Some(mirror_id) = candidate.mirror_id.as_deref() {
                        crate::mirror::remember_mirror(downloads_dir, mirror_id);
                    }
                    return Ok(path);
                }
                Err(DownloadError::Cancelled) => return Err(DownloadError::Cancelled),
                Err(error) => {
                    last_error = error;
                    if attempt + 1 < max_attempts {
                        let backoff_ms = (800u64 << attempt.min(3)).min(4000);
                        tokio::time::sleep(Duration::from_millis(backoff_ms)).await;
                    }
                }
            }
        }
        tracing::warn!(url, error = %last_error, "direct download failed, trying next URL");
    }
    Err(last_error)
}

mod parts;
pub(crate) use parts::hex;
use parts::{
    append_part_to_archive, cancellable, check_manifest, describe, fetch_part_to_disk, first_ok,
    get_small, has_valid_part, hash_prefix, prepare_partial, send_part_request, sha256_file,
};
#[cfg(test)]
use parts::{content_range_matches, sha256};

#[cfg(test)]
mod tests;
