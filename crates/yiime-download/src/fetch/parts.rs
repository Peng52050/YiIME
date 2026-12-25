//! 分块校验、断点续传与摘要辅助（自 `fetch.rs` 拆分，`WBG.2`）。

use super::*;

pub(super) fn has_valid_part(
    path: &Path,
    expected_bytes: u64,
    expected_sha256: &str,
    buf: &mut [u8],
) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    meta.is_file()
        && meta.len() == expected_bytes
        && sha256_file(path, buf).is_ok_and(|hash| hash == expected_sha256)
}

/// 检查已有 `.part`：不启用续传或体积超限直接清理；恰好等长且校验通过则直接改名为最终分片。
pub(super) fn prepare_partial(
    partial_path: &Path,
    cached_path: &Path,
    part: &Part,
    resume_enabled: bool,
    buf: &mut [u8],
) -> Result<(), DownloadError> {
    if !resume_enabled {
        let _ = std::fs::remove_file(partial_path);
        return Ok(());
    }
    let Ok(meta) = std::fs::metadata(partial_path) else {
        return Ok(());
    };
    if meta.len() > part.bytes {
        let _ = std::fs::remove_file(partial_path);
    } else if meta.len() == part.bytes {
        if sha256_file(partial_path, buf).is_ok_and(|hash| hash == part.sha256) {
            std::fs::rename(partial_path, cached_path)
                .map_err(|error| DownloadError::CantWrite(error.to_string()))?;
        } else {
            let _ = std::fs::remove_file(partial_path);
        }
    }
    Ok(())
}

/// 清单的标签与大小要对得上。
pub(super) fn check_manifest(bytes: &[u8], tag: &str) -> Result<Manifest, DownloadError> {
    match serde_json::from_slice::<Manifest>(bytes) {
        Ok(manifest) if manifest.tag != tag || manifest.parts.is_empty() => {
            Err(DownloadError::WrongManifest)
        }
        // 分块名会拼进 URL，也可能是本地存档的一部分：只认单段名字
        Ok(manifest) if !manifest.parts.iter().all(|part| is_safe_name(&part.name)) => Err(
            DownloadError::BadManifest("part name is not a plain file name".to_owned()),
        ),
        Ok(manifest) => {
            check_sizes(&manifest)?;
            Ok(manifest)
        }
        Err(error) => Err(DownloadError::BadManifest(error.to_string())),
    }
}

/// 清单里的尺寸来自远端，不能直接当分配量用：单个分块与整包各有上限，求和也不许溢出。
pub(super) fn check_sizes(manifest: &Manifest) -> Result<(), DownloadError> {
    let mut sum: u64 = 0;
    for part in &manifest.parts {
        if part.bytes == 0 || part.bytes > MAX_PART_BYTES {
            return Err(DownloadError::BadManifest(format!(
                "part {} is {} bytes, outside 1..={MAX_PART_BYTES}",
                part.name, part.bytes
            )));
        }
        sum = sum
            .checked_add(part.bytes)
            .ok_or_else(|| DownloadError::BadManifest("part sizes overflow".to_owned()))?;
    }
    if sum != manifest.archive.bytes {
        return Err(DownloadError::ManifestSize);
    }
    if manifest.archive.bytes > MAX_ARCHIVE_BYTES {
        return Err(DownloadError::BadManifest(format!(
            "archive is {} bytes, over the {MAX_ARCHIVE_BYTES} limit",
            manifest.archive.bytes
        )));
    }
    let digest_ok = |value: &str| {
        value.len() == 64
            && value
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    };
    let mut names = std::collections::HashSet::new();
    if manifest.parts.len() > 512
        || !digest_ok(&manifest.archive.sha256)
        || manifest
            .parts
            .iter()
            .any(|part| !digest_ok(&part.sha256) || !names.insert(part.name.to_ascii_lowercase()))
    {
        return Err(DownloadError::BadManifest(
            "invalid digest, duplicate part or too many parts".into(),
        ));
    }
    Ok(())
}

pub(super) async fn cancellable<T>(
    shared: &Shared,
    future: impl std::future::Future<Output = Result<T, DownloadError>>,
) -> Result<T, DownloadError> {
    let mut future = std::pin::pin!(future);
    loop {
        if shared.cancelled() {
            return Err(DownloadError::Cancelled);
        }
        if let Ok(result) = tokio::time::timeout(REPORT_EVERY, future.as_mut()).await {
            return result;
        }
    }
}

/// 几个地址同时取一个小文件，返回第一个取到且 `parse` 通过的结果与它是第几个地址；全都失败时报最后一个错。
pub(super) async fn first_ok<T>(
    client: &reqwest::Client,
    urls: Vec<String>,
    parse: impl Fn(&[u8]) -> Result<T, DownloadError>,
) -> Result<(T, usize), DownloadError> {
    let mut pending = tokio::task::JoinSet::new();
    for (index, url) in urls.into_iter().enumerate() {
        let client = client.clone();
        pending.spawn(async move { (index, get_small(&client, &url).await, url) });
    }
    let mut last_error = DownloadError::Unreachable;
    while let Some(joined) = pending.join_next().await {
        let Ok((index, result, url)) = joined else {
            continue;
        };
        match result.and_then(|bytes| parse(&bytes)) {
            Ok(value) => return Ok((value, index)),
            Err(error) => {
                tracing::warn!(url, %error, "small file not fetched");
                last_error = error;
            }
        }
    }
    Err(last_error)
}

pub(super) async fn get_small(
    client: &reqwest::Client,
    url: &str,
) -> Result<Vec<u8>, DownloadError> {
    let mut response = client
        .get(url)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(describe)?;
    if !response.status().is_success() {
        return Err(DownloadError::Status(response.status().as_u16()));
    }
    // 先看头，明显超了就一个字节都不读；没有长度的边读边卡，不攒一整个大响应再判
    if response
        .content_length()
        .is_some_and(|length| length > MAX_SMALL_BYTES as u64)
    {
        return Err(DownloadError::ManifestTooLarge);
    }
    let mut bytes: Vec<u8> = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(describe)? {
        if bytes.len() + chunk.len() > MAX_SMALL_BYTES {
            return Err(DownloadError::ManifestTooLarge);
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

pub(super) async fn send_part_request(
    client: &reqwest::Client,
    url: &str,
    resume_from: u64,
) -> Result<reqwest::Response, DownloadError> {
    let mut req = client.get(url);
    if resume_from > 0 {
        req = req.header(reqwest::header::RANGE, format!("bytes={resume_from}-"));
    }
    req.send().await.map_err(describe)
}

pub(super) fn accepts_ranges(headers: &reqwest::header::HeaderMap) -> Option<bool> {
    let val = headers.get(reqwest::header::ACCEPT_RANGES)?.to_str().ok()?;
    if val.eq_ignore_ascii_case("bytes") {
        Some(true)
    } else if val.eq_ignore_ascii_case("none") {
        Some(false)
    } else {
        None
    }
}

pub(super) fn content_range_matches(
    headers: &reqwest::header::HeaderMap,
    from: u64,
    bytes: u64,
) -> bool {
    let parse = || {
        let value = headers.get(reqwest::header::CONTENT_RANGE)?.to_str().ok()?;
        let (span, total) = value.strip_prefix("bytes ")?.split_once('/')?;
        let (start, end) = span.split_once('-')?;
        Some((
            start.parse::<u64>().ok()?,
            end.parse::<u64>().ok()?,
            total.parse::<u64>().ok()?,
        ))
    };
    bytes > from && parse() == Some((from, bytes - 1, bytes))
}

/// 64KB 流式写入 `part-<name>.part` 并增量计算 SHA-256；支持 HTTP `Range` 续传，校验通过后原子改名为 `part-<name>`。
#[allow(clippy::too_many_arguments)]
pub(super) async fn fetch_part_to_disk(
    client: &reqwest::Client,
    url: &str,
    partial_path: &Path,
    cached_path: &Path,
    part: &Part,
    before: u64,
    total: u64,
    resume_enabled: bool,
    shared: &Shared,
    buf: &mut [u8],
) -> Result<(), DownloadError> {
    let mut resume_from = if resume_enabled {
        match std::fs::metadata(partial_path) {
            Ok(meta) if meta.len() > 0 && meta.len() < part.bytes => meta.len(),
            Ok(_) => {
                let _ = std::fs::remove_file(partial_path);
                0
            }
            Err(_) => 0,
        }
    } else {
        let _ = std::fs::remove_file(partial_path);
        0
    };

    let mut response = cancellable(shared, send_part_request(client, url, resume_from)).await?;
    if resume_from > 0 && response.status() == reqwest::StatusCode::RANGE_NOT_SATISFIABLE {
        let _ = std::fs::remove_file(partial_path);
        resume_from = 0;
        response = cancellable(shared, send_part_request(client, url, 0)).await?;
    }
    let mut response = response.error_for_status().map_err(describe)?;

    let status = response.status();
    let accept_ranges = accepts_ranges(response.headers());
    let resuming = match status {
        reqwest::StatusCode::PARTIAL_CONTENT
            if resume_from > 0
                && content_range_matches(response.headers(), resume_from, part.bytes) =>
        {
            true
        }
        reqwest::StatusCode::OK => false, // 不支持 Range 时从头重下；绝不与旧字节拼接。
        _ => {
            let _ = std::fs::remove_file(partial_path);
            return Err(DownloadError::Network(
                "invalid HTTP status or Content-Range for part".into(),
            ));
        }
    };
    let expected_response = if resuming {
        part.bytes - resume_from
    } else {
        part.bytes
    };
    if response
        .content_length()
        .is_some_and(|length| length != expected_response)
    {
        return Err(DownloadError::Network(
            "part response length differs from manifest".into(),
        ));
    }

    let (mut writer, mut hasher, mut written) = if resuming {
        let mut reader =
            File::open(partial_path).map_err(|error| DownloadError::CantOpen(error.to_string()))?;
        let mut hasher = Sha256::new();
        let hashed = hash_prefix(&mut reader, resume_from, &mut hasher, buf)?;
        drop(reader);
        if hashed != resume_from {
            let _ = std::fs::remove_file(partial_path);
            return Err(DownloadError::CantWrite(
                "partial file shorter than expected offset".to_owned(),
            ));
        }
        let mut out = OpenOptions::new()
            .write(true)
            .open(partial_path)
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
        let out = File::create(partial_path)
            .map_err(|error| DownloadError::CantWrite(error.to_string()))?;
        (
            BufWriter::with_capacity(IO_BUF_BYTES, out),
            Sha256::new(),
            0,
        )
    };

    let can_keep_partial = resume_enabled && (resuming || accept_ranges == Some(true));
    let mut reported = Instant::now();
    if written > 0 {
        shared.set(Stage::Downloading {
            done: before + written,
            total,
        });
    }

    let stream_res: Result<(), DownloadError> = loop {
        match cancellable(shared, async { response.chunk().await.map_err(describe) }).await {
            Ok(Some(chunk)) => {
                if shared.cancelled() {
                    break Err(DownloadError::Cancelled);
                }
                let next = written.saturating_add(chunk.len() as u64);
                if next > part.bytes {
                    break Err(DownloadError::TooLarge);
                }
                if let Err(error) = writer.write_all(&chunk) {
                    break Err(DownloadError::CantWrite(error.to_string()));
                }
                hasher.update(&chunk);
                written = next;
                if reported.elapsed() >= REPORT_EVERY {
                    reported = Instant::now();
                    shared.set(Stage::Downloading {
                        done: before + written,
                        total,
                    });
                }
            }
            Ok(None) => break Ok(()),
            Err(error) => break Err(error),
        }
    };

    let flush_res = writer
        .flush()
        .and_then(|()| writer.get_ref().sync_all())
        .map_err(|error| DownloadError::CantWrite(error.to_string()));
    // Windows 上删除或重命名之前必须释放文件句柄
    drop(writer);

    if let Err(error) = stream_res {
        if !can_keep_partial || matches!(error, DownloadError::TooLarge) {
            let _ = std::fs::remove_file(partial_path);
        }
        return Err(error);
    }
    flush_res?;

    if written != part.bytes {
        if !can_keep_partial {
            let _ = std::fs::remove_file(partial_path);
        }
        return Err(DownloadError::Network(format!(
            "incomplete part {}: got {written} of {} bytes",
            part.name, part.bytes
        )));
    }

    if hex(&hasher.finalize()) != part.sha256 {
        let _ = std::fs::remove_file(partial_path);
        return Err(DownloadError::BadChecksum {
            name: part.name.clone(),
        });
    }

    std::fs::rename(partial_path, cached_path)
        .map_err(|error| DownloadError::CantWrite(error.to_string()))?;
    Ok(())
}

pub(super) fn hash_prefix(
    file: &mut File,
    limit: u64,
    hasher: &mut Sha256,
    buf: &mut [u8],
) -> Result<u64, DownloadError> {
    let mut remaining = limit;
    let mut total = 0u64;
    while remaining > 0 {
        let want = usize::try_from(remaining.min(buf.len() as u64)).unwrap_or(buf.len());
        let n = file
            .read(&mut buf[..want])
            .map_err(|error| DownloadError::CantOpen(error.to_string()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        total += n as u64;
        remaining -= n as u64;
    }
    Ok(total)
}

pub(super) fn sha256_file(path: &Path, buf: &mut [u8]) -> Result<String, DownloadError> {
    let mut file = File::open(path).map_err(|error| DownloadError::CantOpen(error.to_string()))?;
    let mut hasher = Sha256::new();
    loop {
        let n = file
            .read(buf)
            .map_err(|error| DownloadError::CantOpen(error.to_string()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex(&hasher.finalize()))
}

pub(super) fn append_part_to_archive(
    part_path: &Path,
    expected_bytes: u64,
    archive: &mut BufWriter<File>,
    whole: &mut Sha256,
    buf: &mut [u8],
) -> Result<(), DownloadError> {
    let mut file =
        File::open(part_path).map_err(|error| DownloadError::CantOpen(error.to_string()))?;
    let mut copied = 0u64;
    loop {
        let n = file
            .read(buf)
            .map_err(|error| DownloadError::CantOpen(error.to_string()))?;
        if n == 0 {
            break;
        }
        whole.update(&buf[..n]);
        archive
            .write_all(&buf[..n])
            .map_err(|error| DownloadError::CantWrite(error.to_string()))?;
        copied += n as u64;
    }
    if copied != expected_bytes {
        return Err(DownloadError::CantWrite(format!(
            "part size changed on disk: expected {expected_bytes}, read {copied}"
        )));
    }
    Ok(())
}

/// 分类会丢掉底层原因（TLS 握手、DNS、连接被拒都算连不上），先原样记一条 debug 日志好排查。
pub(super) fn describe(error: reqwest::Error) -> DownloadError {
    tracing::debug!(?error, "request failed");
    if error.is_timeout() {
        DownloadError::Timeout
    } else if let Some(status) = error.status() {
        DownloadError::Status(status.as_u16())
    } else if error.is_connect() {
        DownloadError::Unreachable
    } else {
        DownloadError::Network(error.to_string())
    }
}

#[cfg(test)]
pub(super) fn sha256(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
