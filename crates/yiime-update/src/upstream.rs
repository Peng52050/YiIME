//! 上游参考项目（知意输入法）Release 更新检查：
//! 读取 GitHub Releases Atom 订阅源（无 API 频率限制、无账号/设备标识、仅作版本提示）。

use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use reqwest::Client;
use serde::{Deserialize, Serialize};

use crate::index::fetch::{extract_tag_from_link, extract_xml_tag};
use crate::{UpdateError, Version};

/// 知意输入法官方仓库主页。
pub const ZHIYI_REPO_URL: &str = "https://github.com/dd1000001000/zhiyi_ime";
/// 知意输入法最新发布页。
pub const ZHIYI_RELEASES_URL: &str = "https://github.com/dd1000001000/zhiyi_ime/releases/latest";
/// 知意输入法 Releases Atom 订阅源。
pub const ZHIYI_RELEASES_ATOM_URL: &str = "https://github.com/dd1000001000/zhiyi_ime/releases.atom";
/// 知意输入法 ModelScope 国内备用镜像页。
pub const ZHIYI_MODELSCOPE_URL: &str =
    "https://www.modelscope.cn/models/dd1000001000/zhiyi_packages/files";
/// 本仓库核心资产 Release 页面（预转换的 `general.yi` / `zhangju-full.yim` / `component.yirev`）。
pub const YIIME_ASSETS_RELEASE_URL: &str =
    "https://github.com/Peng52050/YiIME/releases/tag/assets-core-v1";
/// 本仓库自动同步知意上游资源的 GitHub Actions 工作流页。
pub const YIIME_SYNC_WORKFLOW_URL: &str =
    "https://github.com/Peng52050/YiIME/actions/workflows/sync-zhiyi-assets.yml";
/// 当前逸码已对齐分析的知意输入法本地基线版本（与 `zhiyi_ime/VERSION` 一致）。
pub const ZHIYI_BASELINE_VERSION: &str = "1.9.0";

/// 从知意 `scripts/deps.lock.json` 解析出的关键上游资产摘要（供差异比较与备选源直连）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ZhiyiLockSummary {
    pub tag: String,
    pub ngram_url: Option<String>,
    pub ngram_sha256: Option<String>,
    pub laya_url_base: Option<String>,
    pub dict_url: Option<String>,
}

/// 解析知意 `scripts/deps.lock.json` JSON 文本。
pub fn parse_zhiyi_deps_lock(tag: &str, bytes: &[u8]) -> Option<ZhiyiLockSummary> {
    let root: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    let items = root.get("items")?.as_array()?;
    let mut summary = ZhiyiLockSummary {
        tag: tag.to_owned(),
        dict_url: Some(format!(
            "https://raw.githubusercontent.com/dd1000001000/zhiyi_ime/{tag}/data/pinyin.dict.db.zip"
        )),
        ..Default::default()
    };
    for item in items {
        let name = item.get("name").and_then(|v| v.as_str()).unwrap_or("");
        match name {
            "ngram" => {
                summary.ngram_url = item.get("url").and_then(|v| v.as_str()).map(str::to_owned);
                summary.ngram_sha256 = item
                    .get("extract")
                    .and_then(|v| v.as_array())
                    .and_then(|arr| arr.first())
                    .and_then(|m| m.get("sha256"))
                    .and_then(|v| v.as_str())
                    .map(str::to_owned);
            }
            "laya-model" => {
                summary.laya_url_base = item
                    .get("url_base")
                    .and_then(|v| v.as_str())
                    .map(str::to_owned);
            }
            _ => {}
        }
    }
    Some(summary)
}

/// 拉取指定知意 tag 对应的 `scripts/deps.lock.json` 摘要。
pub fn fetch_zhiyi_deps_lock(
    current_version: &str,
    tag: &str,
) -> Result<ZhiyiLockSummary, UpdateError> {
    let url = format!(
        "https://raw.githubusercontent.com/dd1000001000/zhiyi_ime/{tag}/scripts/deps.lock.json"
    );
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let bytes = runtime.block_on(async {
        let mut builder = Client::builder()
            .timeout(TIMEOUT)
            .user_agent(format!("YiIME/{current_version}"));
        if let Ok(proxy_url) = std::env::var("YIMA_UPDATE_PROXY")
            && !proxy_url.trim().is_empty()
            && let Ok(proxy) = reqwest::Proxy::all(proxy_url.trim())
        {
            builder = builder.proxy(proxy);
        }
        let client = builder.build()?;
        let response = client.get(&url).send().await?;
        let status = response.status();
        if !status.is_success() {
            return Err(UpdateError::UnexpectedStatus(status));
        }
        let body = response.bytes().await?;
        if body.len() > MAX_ATOM_BYTES {
            return Err(UpdateError::TooLarge(body.len()));
        }
        Ok::<Vec<u8>, UpdateError>(body.to_vec())
    })?;
    parse_zhiyi_deps_lock(tag, &bytes).ok_or(UpdateError::MalformedSignature)
}

const MAX_ATOM_BYTES: usize = 2 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(12);

/// 上游仓库检测到的一条正式/预发布版本记录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpstreamRelease {
    pub tag: String,
    pub version: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub date: String,
    pub url: String,
}

/// 缓存在 `cache/zhiyi_update.json` 的上游检查状态。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UpstreamState {
    pub checked_at: u64,
    pub latest: Option<UpstreamRelease>,
    pub dismissed_tag: Option<String>,
}

impl UpstreamState {
    pub fn load(path: &Path) -> Self {
        std::fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> Result<(), UpdateError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let bytes = serde_json::to_vec_pretty(self).map_err(|_| UpdateError::MalformedSignature)?;
        let temp = path.with_extension("json.tmp");
        std::fs::write(&temp, bytes)?;
        std::fs::rename(&temp, path)?;
        Ok(())
    }

    /// 当远端最新版本高于 `baseline` 且未被用户忽略时返回该版本信息。
    pub fn available(&self, baseline: &str) -> Option<&UpstreamRelease> {
        let latest = self.latest.as_ref()?;
        if self.dismissed_tag.as_deref() == Some(latest.tag.as_str()) {
            return None;
        }
        let base = Version::parse(baseline)?;
        let remote = Version::parse(&latest.version)?;
        (remote > base).then_some(latest)
    }

    /// 忽略当前最新 tag（不再在「关于」页高亮提示，下次出现更高 tag 时自动恢复）。
    pub fn dismiss_latest(&mut self, path: &Path) {
        if let Some(latest) = &self.latest {
            self.dismissed_tag = Some(latest.tag.clone());
            let _ = self.save(path);
        }
    }
}

/// 从 GitHub Releases Atom XML 中挑选版本号最高的一条记录。
pub fn parse_upstream_atom(xml: &str) -> Option<UpstreamRelease> {
    let mut best: Option<(Version, UpstreamRelease)> = None;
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
        let Some(tag) = raw_tag.map(str::trim).filter(|t| !t.is_empty()) else {
            continue;
        };
        let version_text = tag.trim_start_matches(['v', 'V']);
        let Some(parsed_version) = Version::parse(version_text) else {
            continue;
        };
        let date = extract_xml_tag(entry, "updated")
            .map(|s| s.trim().chars().take(10).collect::<String>())
            .unwrap_or_default();
        let title = extract_xml_tag(entry, "title")
            .map(str::trim)
            .unwrap_or(tag)
            .to_owned();
        let url = format!("{ZHIYI_REPO_URL}/releases/tag/{tag}");
        let candidate = UpstreamRelease {
            tag: tag.to_owned(),
            version: version_text.to_owned(),
            title,
            date,
            url,
        };
        let replace = match &best {
            None => true,
            Some((current, _)) => parsed_version > *current,
        };
        if replace {
            best = Some((parsed_version, candidate));
        }
    }
    best.map(|(_, rel)| rel)
}

/// 拉取知意输入法最新 Release（只读 GET，尊重系统代理与 `YIMA_UPDATE_PROXY`）。
pub fn fetch_zhiyi_latest(
    current_version: &str,
    path: &Path,
    prev: &UpstreamState,
) -> Result<UpstreamState, UpdateError> {
    let custom_url = std::env::var("YIMA_ZHIYI_ATOM_URL").ok();
    let url = custom_url.unwrap_or_else(|| ZHIYI_RELEASES_ATOM_URL.to_owned());
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let bytes = runtime.block_on(async {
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
        let response = client.get(&url).send().await?;
        let status = response.status();
        if !status.is_success() {
            return Err(UpdateError::UnexpectedStatus(status));
        }
        let body = response.bytes().await?;
        if body.len() > MAX_ATOM_BYTES {
            return Err(UpdateError::TooLarge(body.len()));
        }
        Ok::<Vec<u8>, UpdateError>(body.to_vec())
    })?;
    let xml = std::str::from_utf8(&bytes).map_err(|_| UpdateError::MalformedSignature)?;
    let latest = parse_upstream_atom(xml);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let state = UpstreamState {
        checked_at: now,
        latest,
        dismissed_tag: prev.dismissed_tag.clone(),
    };
    let _ = state.save(path);
    Ok(state)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_ATOM: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
  <entry>
    <id>tag:github.com,2008:Repository/1/v1.9.0</id>
    <updated>2026-12-10T08:00:00Z</updated>
    <link rel="alternate" type="text/html" href="https://github.com/dd1000001000/zhiyi_ime/releases/tag/v1.9.0"/>
    <title>v1.9.0</title>
  </entry>
  <entry>
    <id>tag:github.com,2008:Repository/1/v1.10.0</id>
    <updated>2026-12-20T09:00:00Z</updated>
    <link rel="alternate" type="text/html" href="https://github.com/dd1000001000/zhiyi_ime/releases/tag/v1.10.0"/>
    <title>Zhiyi IME 1.10.0</title>
  </entry>
</feed>"#;

    #[test]
    fn parses_highest_semver_release_and_respects_baseline_and_dismiss() {
        let rel = parse_upstream_atom(SAMPLE_ATOM).expect("must parse atom release");
        assert_eq!(rel.tag, "v1.10.0");
        assert_eq!(rel.version, "1.10.0");
        assert_eq!(rel.date, "2026-12-20");
        assert_eq!(
            rel.url,
            "https://github.com/dd1000001000/zhiyi_ime/releases/tag/v1.10.0"
        );

        let mut state = UpstreamState {
            checked_at: 100,
            latest: Some(rel),
            dismissed_tag: None,
        };
        assert!(state.available(ZHIYI_BASELINE_VERSION).is_some());
        assert!(state.available("1.10.0").is_none());
        assert!(state.available("1.11.0").is_none());

        state.dismissed_tag = Some("v1.10.0".to_owned());
        assert!(state.available(ZHIYI_BASELINE_VERSION).is_none());
    }

    #[test]
    fn parses_zhiyi_deps_lock_summary() {
        let json = br#"{
          "schema": 1,
          "items": [
            {"name": "laya-model", "url_base": "https://huggingface.co/zhiyi-ime/model/onnx/"},
            {"name": "ngram", "url": "https://github.com/dd1000001000/zhiyi_models/releases/download/ngram-zh-1017/zhiyi-ngram-zh-1017.zip",
             "extract": [{"member": "zh.ngram", "sha256": "abc123"}]}
          ]
        }"#;
        let summary = parse_zhiyi_deps_lock("v1.9.1", json).expect("lock summary");
        assert_eq!(summary.tag, "v1.9.1");
        assert_eq!(summary.ngram_sha256.as_deref(), Some("abc123"));
        assert!(
            summary
                .laya_url_base
                .as_deref()
                .unwrap()
                .contains("huggingface.co")
        );
        assert!(
            summary
                .dict_url
                .as_deref()
                .unwrap()
                .contains("/v1.9.1/data/pinyin.dict.db.zip")
        );
    }
}
