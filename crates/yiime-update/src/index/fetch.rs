//! 下载并验签版本索引；磁盘缓存始终保留原始字节和签名。

use std::time::Duration;

use reqwest::{Client, StatusCode, header};

use super::{Index, signature};
use crate::UpdateError;

/// 软件更新索引主源（`WBC.8`）：优先 GitHub Release 固定附件入口（CDN 一致性强、不受 raw 缓存滞后影响），
/// 再回退 `main` 分支 `releases.json`（带小时级 cache-bust 参数），最后回退 Releases Atom 弱提示。
const RELEASES_LATEST_INDEX_URL: &str =
    "https://github.com/Peng52050/YiIME/releases/latest/download/releases.json";
const INDEX_URL: &str =
    "https://raw.githubusercontent.com/Peng52050/YiIME/main/assets/catalog/releases.json";
const RELEASES_ATOM_URL: &str = "https://github.com/Peng52050/YiIME/releases.atom";
pub(super) const MAX_INDEX_BYTES: usize = 2 * 1024 * 1024;
pub(super) const MAX_SIGNATURE_BYTES: usize = 1024;
const TIMEOUT: Duration = Duration::from_secs(20);

/// 请求只带产品版本，没有账号、设备标识或输入；尊重环境代理（`HTTPS_PROXY` / `HTTP_PROXY` / `ALL_PROXY`）与 `YIMA_UPDATE_PROXY`。
pub(crate) fn fetch_index(current_version: &str) -> Result<(Index, Vec<u8>), UpdateError> {
    let custom_url = std::env::var("YIMA_UPDATE_INDEX").ok();
    let url = custom_url.clone().unwrap_or_else(|| INDEX_URL.to_owned());
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async {
        let mut builder = Client::builder()
            .timeout(TIMEOUT)
            .user_agent(format!("yima/{current_version}"));
        if let Ok(proxy_url) = std::env::var("YIMA_UPDATE_PROXY")
            && !proxy_url.trim().is_empty()
            && let Ok(proxy) = reqwest::Proxy::all(proxy_url.trim())
        {
            builder = builder.proxy(proxy);
        }
        let client = builder.build()?;
        if custom_url.is_some() {
            return fetch_from(&client, &url, signature::verify).await;
        }
        // 优先拉取 GitHub Release 固定入口（避免 raw CDN 缓存滞后），再回退带小时级 cache-bust 的 raw 源；
        // 两者均不可达时再回退 releases.atom 弱提示（不伪造平台资产，不锁 24h checked_at）。
        let hour_bucket = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() / 3600);
        let raw_with_bust = format!("{INDEX_URL}?t={hour_bucket}");
        match fetch_from(&client, RELEASES_LATEST_INDEX_URL, signature::verify).await {
            Ok(signed) => Ok(signed),
            Err(_) => match fetch_from(&client, &raw_with_bust, signature::verify).await {
                Ok(signed) => Ok(signed),
                Err(_) => fetch_github_releases_atom(&client, RELEASES_ATOM_URL).await,
            },
        }
    })
}

async fn fetch_github_releases_atom(
    client: &Client,
    url: &str,
) -> Result<(Index, Vec<u8>), UpdateError> {
    let bytes = download(client, url, Payload::Atom).await?;
    let xml = std::str::from_utf8(&bytes).map_err(|_| UpdateError::MalformedSignature)?;
    let releases = parse_releases_atom(xml);
    Ok((
        Index {
            schema_version: crate::SCHEMA_VERSION,
            releases,
        },
        Vec::new(),
    ))
}

/// Atom 回退仅作未验签的新版本 tag 弱提示，绝不伪造可下载平台 `assets`。
fn parse_releases_atom(xml: &str) -> Vec<super::Release> {
    let mut releases = Vec::new();
    let mut rest = xml;
    while let Some(start) = rest.find("<entry>") {
        rest = &rest[start + "<entry>".len()..];
        let Some(end) = rest.find("</entry>") else {
            break;
        };
        let entry = &rest[..end];
        rest = &rest[end + "</entry>".len()..];

        let raw_tag = extract_tag_from_link(entry)
            .or_else(|| extract_xml_tag(entry, "id").and_then(|id| id.rsplit('/').next()));
        let Some(tag) = raw_tag else {
            continue;
        };
        let version = tag.trim().trim_start_matches(['v', 'V']).to_owned();
        if crate::Version::parse(&version).is_none() {
            continue;
        }
        let lower = version.to_ascii_lowercase();
        let channel = if lower.contains("-alpha") {
            "alpha"
        } else if lower.contains("-beta") {
            "beta"
        } else if lower.contains("-rc") {
            "rc"
        } else {
            "stable"
        }
        .to_owned();
        let date = extract_xml_tag(entry, "updated")
            .map(|s| s.trim().chars().take(10).collect::<String>())
            .unwrap_or_default();
        let notes = extract_xml_tag(entry, "title")
            .map(|t| format!("[未验签提示] {}", t.trim()))
            .filter(|t| t.len() > "[未验签提示] ".len())
            .into_iter()
            .collect();
        releases.push(super::Release {
            version,
            channel,
            date,
            notes,
            assets: Vec::new(),
            unverified_hint: true,
        });
    }
    releases
}

pub(crate) fn extract_tag_from_link(entry: &str) -> Option<&str> {
    let marker = "/releases/tag/";
    let pos = entry.find(marker)?;
    let tail = &entry[pos + marker.len()..];
    let end = tail.find(['"', '\'', '<', '&', ' '])?;
    let tag = &tail[..end];
    (!tag.is_empty()).then_some(tag)
}

pub(crate) fn extract_xml_tag<'a>(entry: &'a str, tag: &str) -> Option<&'a str> {
    let prefix = format!("<{tag}");
    let mut rest = entry;
    while let Some(pos) = rest.find(&prefix) {
        let after = &rest[pos + prefix.len()..];
        let next = after.as_bytes().first().copied();
        if matches!(next, Some(b'>' | b' ' | b'\t' | b'\r' | b'\n')) {
            let gt = after.find('>')?;
            let content = &after[gt + 1..];
            let close = format!("</{tag}>");
            let end = content.find(&close)?;
            return Some(&content[..end]);
        }
        rest = after;
    }
    None
}

async fn fetch_from(
    client: &Client,
    url: &str,
    verify: impl Fn(&[u8], &str) -> Result<(), UpdateError>,
) -> Result<(Index, Vec<u8>), UpdateError> {
    let index = download(client, url, Payload::Index).await?;
    let sig_url = match url.split_once('?') {
        Some((base, query)) => format!("{base}.sig?{query}"),
        None => format!("{url}.sig"),
    };
    let sig = download(client, &sig_url, Payload::Signature).await?;
    let normalized = std::str::from_utf8(&sig)
        .map_err(|_| UpdateError::MalformedSignature)?
        .trim();
    verify(&index, normalized)?;
    let parsed = Index::parse(&index)?;
    let mut signed = Vec::with_capacity(normalized.len() + 1 + index.len());
    signed.extend_from_slice(normalized.as_bytes());
    signed.push(b'\n');
    signed.extend_from_slice(&index);
    Ok((parsed, signed))
}

#[derive(Clone, Copy)]
enum Payload {
    Index,
    Signature,
    Atom,
}

impl Payload {
    fn maximum(self) -> usize {
        match self {
            Self::Index | Self::Atom => MAX_INDEX_BYTES,
            Self::Signature => MAX_SIGNATURE_BYTES,
        }
    }

    fn accepts(self, value: &str) -> bool {
        let typ = value.split(';').next().unwrap_or("").trim();
        typ.is_empty()
            || typ.eq_ignore_ascii_case("application/octet-stream")
            || typ.eq_ignore_ascii_case("application/x-binary")
            || typ.eq_ignore_ascii_case("text/plain")
            || matches!(self, Self::Index) && typ.eq_ignore_ascii_case("application/json")
            || matches!(self, Self::Atom)
                && (typ.eq_ignore_ascii_case("application/atom+xml")
                    || typ.eq_ignore_ascii_case("application/xml")
                    || typ.eq_ignore_ascii_case("text/xml"))
    }
}

async fn download(client: &Client, url: &str, payload: Payload) -> Result<Vec<u8>, UpdateError> {
    let mut response = client.get(url).send().await?;
    if response.status() != StatusCode::OK {
        return Err(UpdateError::UnexpectedStatus(response.status()));
    }
    if let Some(content_type) = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        && !payload.accepts(content_type)
    {
        return Err(UpdateError::UnexpectedContentType);
    }

    let limit = payload.maximum();
    if response
        .content_length()
        .is_some_and(|len| len > limit as u64)
    {
        return Err(UpdateError::TooLarge(limit));
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        if chunk.len() > limit - bytes.len() {
            return Err(UpdateError::TooLarge(limit));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

#[cfg(test)]
#[path = "fetch_tests.rs"]
mod tests;
