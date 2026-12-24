//! 并发 TCP 443 镜像嗅探与粘性快路径（吸收自 `ClaudyFlow/plum-next/src/mirror.rs`）：
//!
//! - 仅做 `1500 ms` TCP 建连测速（不发业务包），按「可达优先 + 延迟升序」排列候选镜像；
//! - 上次成功的镜像写入 `<downloads>/mirror.txt` 置于队首（零探测快路径），失败后自动切源并重嗅探；
//! - 与 `YiIME` 既有的 **Ed25519 签名索引 + SHA-256 载荷校验** 叠加，兼顾国内满速加速与零投毒风险。

use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

/// 单个镜像源探测超时（毫秒）。
pub const SNIFF_TIMEOUT_MS: u64 = 1500;

/// 一个 GitHub 下载镜像源。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mirror {
    pub id: String,
    pub label: String,
    /// Raw 文件地址前缀：`{raw}<owner>/<repo>/<branch>/<path>`。
    pub raw: String,
    /// Release / 归档下载前缀：`{release}https://github.com/...`（直连为空或 `https://github.com/`）。
    pub release: String,
}

impl Mirror {
    /// 把原始 `https://github.com/...` 或 `https://raw.githubusercontent.com/...` 链接改写为当前镜像地址。
    pub fn rewrite_url(&self, url: &str) -> String {
        if self.id == "github" {
            return url.to_owned();
        }
        if let Some(rest) = url.strip_prefix("https://raw.githubusercontent.com/") {
            return format!("{}{rest}", ensure_trailing_slash(&self.raw));
        }
        if url.starts_with("https://github.com/") {
            return format!("{}{url}", ensure_trailing_slash(&self.release));
        }
        url.to_owned()
    }

    fn probe_host(&self) -> Option<String> {
        let candidate = if self.raw.is_empty() {
            &self.release
        } else {
            &self.raw
        };
        let rest = candidate
            .strip_prefix("https://")
            .or_else(|| candidate.strip_prefix("http://"))?;
        let host_port = rest.split('/').next()?;
        if host_port.is_empty() {
            return None;
        }
        if host_port.contains(':') {
            Some(host_port.to_owned())
        } else {
            Some(format!("{host_port}:443"))
        }
    }
}

fn ensure_trailing_slash(s: &str) -> String {
    if s.ends_with('/') {
        s.to_owned()
    } else {
        format!("{s}/")
    }
}

/// 内置镜像列表（首项恒为 GitHub 官方直连基准）。
pub fn builtin_mirrors() -> Vec<Mirror> {
    vec![
        Mirror {
            id: "github".to_owned(),
            label: "GitHub 直连".to_owned(),
            raw: "https://raw.githubusercontent.com/".to_owned(),
            release: "https://github.com/".to_owned(),
        },
        Mirror {
            id: "gh-proxy".to_owned(),
            label: "gh-proxy.com".to_owned(),
            raw: "https://gh-proxy.com/https://raw.githubusercontent.com/".to_owned(),
            release: "https://gh-proxy.com/".to_owned(),
        },
        Mirror {
            id: "ghfast".to_owned(),
            label: "ghfast.top".to_owned(),
            raw: "https://ghfast.top/https://raw.githubusercontent.com/".to_owned(),
            release: "https://ghfast.top/".to_owned(),
        },
        Mirror {
            id: "gitmirror".to_owned(),
            label: "hub.gitmirror.com".to_owned(),
            raw: "https://hub.gitmirror.com/https://raw.githubusercontent.com/".to_owned(),
            release: "https://hub.gitmirror.com/".to_owned(),
        },
        Mirror {
            id: "ghproxy".to_owned(),
            label: "ghproxy.net".to_owned(),
            raw: "https://ghproxy.net/https://raw.githubusercontent.com/".to_owned(),
            release: "https://ghproxy.net/".to_owned(),
        },
    ]
}

/// 用户自定义镜像文件路径：`<user_dir>/mirrors.txt`（每行 `id|release前缀|raw前缀`）。
pub fn user_mirrors_path(user_dir: &Path) -> PathBuf {
    user_dir.join("mirrors.txt")
}

/// 粘性成功源记录文件路径：`<downloads_dir>/mirror.txt`。
pub fn sticky_mirror_path(downloads_dir: &Path) -> PathBuf {
    downloads_dir.join("mirror.txt")
}

/// 解析用户自定义镜像文件（格式：`id|release前缀|raw前缀`；坏行与 `#` 注释自动忽略）。
pub fn parse_user_mirrors(text: &str) -> Vec<Mirror> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.splitn(3, '|');
        let Some(id) = parts.next().map(str::trim).filter(|s| !s.is_empty()) else {
            continue;
        };
        let Some(release) = parts.next().map(str::trim).filter(|s| !s.is_empty()) else {
            continue;
        };
        let raw = parts
            .next()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map_or_else(
                || {
                    format!(
                        "{}https://raw.githubusercontent.com/",
                        ensure_trailing_slash(release)
                    )
                },
                ensure_trailing_slash,
            );
        out.push(Mirror {
            id: id.to_owned(),
            label: id.to_owned(),
            raw,
            release: ensure_trailing_slash(release),
        });
    }
    out
}

/// 合并内置镜像与用户自定义镜像（同 `id` 以用户配置为准）。
pub fn load_mirrors(user_dir: Option<&Path>) -> Vec<Mirror> {
    let mut list = builtin_mirrors();
    if let Some(dir) = user_dir
        && let Ok(text) = std::fs::read_to_string(user_mirrors_path(dir))
    {
        for custom in parse_user_mirrors(&text) {
            if let Some(slot) = list.iter_mut().find(|m| m.id == custom.id) {
                *slot = custom;
            } else {
                list.push(custom);
            }
        }
    }
    list
}

/// 探测单个镜像的 TCP 443 建连延迟（失败返回 `None`）。
pub fn probe_tcp(mirror: &Mirror, timeout: Duration) -> Option<Duration> {
    let host = mirror.probe_host()?;
    let addr = host.to_socket_addrs().ok()?.next()?;
    let started = Instant::now();
    TcpStream::connect_timeout(&addr, timeout).ok()?;
    Some(started.elapsed())
}

/// 并发嗅探全部镜像，按「可达优先 + 延迟升序」排序返回 `(Mirror, Option<Duration>)`。
pub fn sniff_ranked(mirrors: Vec<Mirror>, timeout: Duration) -> Vec<(Mirror, Option<Duration>)> {
    let handles: Vec<_> = mirrors
        .into_iter()
        .map(|m| {
            thread::spawn(move || {
                let rtt = probe_tcp(&m, timeout);
                (m, rtt)
            })
        })
        .collect();
    let mut results: Vec<(Mirror, Option<Duration>)> =
        handles.into_iter().filter_map(|h| h.join().ok()).collect();
    results.sort_by(|a, b| match (a.1, b.1) {
        (Some(da), Some(db)) => da.cmp(&db),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
    });
    results
}

/// 读取上次成功记录的镜像 id，若存在则将其提到队首（粘性快路径）。
pub fn prioritize_sticky(mirrors: &mut Vec<Mirror>, downloads_dir: &Path) {
    let Ok(id) = std::fs::read_to_string(sticky_mirror_path(downloads_dir)) else {
        return;
    };
    let id = id.trim();
    if let Some(pos) = mirrors.iter().position(|m| m.id == id)
        && pos > 0
    {
        let chosen = mirrors.remove(pos);
        mirrors.insert(0, chosen);
    }
}

/// 记录本次成功下载的镜像 id 供下次快路径复用。
pub fn remember_mirror(downloads_dir: &Path, id: &str) {
    let _ = std::fs::create_dir_all(downloads_dir);
    let _ = std::fs::write(sticky_mirror_path(downloads_dir), format!("{id}\n"));
}

/// 冷启动粘性镜像测速：若 `<downloads>/mirror.txt` 尚不存在，则并发 TCP 443 嗅探并持久化最快可达源。
pub fn ensure_sticky_mirror(
    downloads_dir: &Path,
    user_dir: Option<&Path>,
    timeout: Duration,
) -> Option<String> {
    if let Ok(existing) = std::fs::read_to_string(sticky_mirror_path(downloads_dir)) {
        let id = existing.trim();
        if !id.is_empty() {
            return Some(id.to_owned());
        }
    }
    let ranked = sniff_ranked(load_mirrors(user_dir), timeout);
    let (best, rtt) = ranked.into_iter().next()?;
    rtt?;
    remember_mirror(downloads_dir, &best.id);
    Some(best.id)
}

/// 单文件直下候选：保留主源镜像改写时的 SHA-256 校验标记，防止镜像投毒。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectCandidate {
    pub url: String,
    /// 命中的内置或用户镜像 id；成功后写入 `<downloads>/mirror.txt`。
    pub mirror_id: Option<String>,
    /// 主制品（含其所有镜像改写与 Release 回退）强制校验主包 SHA-256；
    /// 仅异构外部备选包（如上游 ZIP）设为 `false`（由安装阶段校验）。
    pub verify_primary_sha: bool,
}

/// 按粘性镜像快路径与内置/用户镜像列表展开直下候选列表。
///
/// - `allow_mirrors == false`（如设了 `YIMA_DOWNLOAD_MIRROR`、`Custom` 或 `Modelscope`）时原样保留顺序；
/// - `allow_mirrors == true` 时对 `github.com/` 与 `raw.githubusercontent.com/` URL 依次按粘性源优先展开，
///   且所有主制品镜像候选均保留 `verify_primary_sha = true`。
pub fn expand_direct_candidates(
    primary_urls: &[String],
    external_urls: &[String],
    downloads_dir: Option<&Path>,
    allow_mirrors: bool,
) -> Vec<DirectCandidate> {
    let mut out = Vec::new();
    let mut push_unique = |url: String, mirror_id: Option<String>, verify_primary_sha: bool| {
        if !out.iter().any(|c: &DirectCandidate| c.url == url) {
            out.push(DirectCandidate {
                url,
                mirror_id,
                verify_primary_sha,
            });
        }
    };
    if !allow_mirrors {
        for url in primary_urls {
            push_unique(url.clone(), None, true);
        }
        for url in external_urls {
            push_unique(url.clone(), None, false);
        }
        return out;
    }
    let user_dir = downloads_dir.and_then(Path::parent);
    let mut mirrors = load_mirrors(user_dir);
    if let Some(dir) = downloads_dir {
        prioritize_sticky(&mut mirrors, dir);
    }
    for mirror in &mirrors {
        for url in primary_urls {
            let rewritten = mirror.rewrite_url(url);
            let is_github_url = url.starts_with("https://raw.githubusercontent.com/")
                || url.starts_with("https://github.com/");
            let mirror_id = is_github_url.then(|| mirror.id.clone());
            push_unique(rewritten, mirror_id, true);
        }
    }
    for url in external_urls {
        push_unique(url.clone(), None, false);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewrites_github_and_raw_urls_cleanly() {
        let mirrors = builtin_mirrors();
        let gh = &mirrors[0];
        let fast = mirrors.iter().find(|m| m.id == "ghfast").unwrap();
        let raw_url =
            "https://raw.githubusercontent.com/Peng52050/YiIME/main/assets/dicts/index.json";
        let rel_url =
            "https://github.com/Peng52050/YiIME/releases/download/assets-core-v1/general.yi";
        assert_eq!(gh.rewrite_url(raw_url), raw_url);
        assert_eq!(
            fast.rewrite_url(raw_url),
            "https://ghfast.top/https://raw.githubusercontent.com/Peng52050/YiIME/main/assets/dicts/index.json"
        );
        assert_eq!(
            fast.rewrite_url(rel_url),
            "https://ghfast.top/https://github.com/Peng52050/YiIME/releases/download/assets-core-v1/general.yi"
        );
    }

    #[test]
    fn parses_user_mirrors_and_skips_bad_lines() {
        let input = "\
# comment
custom|https://mirror.example.com
bad_line_without_pipe
custom2|https://m2.example.com/|https://r2.example.com/
";
        let parsed = parse_user_mirrors(input);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].id, "custom");
        assert_eq!(
            parsed[0].raw,
            "https://mirror.example.com/https://raw.githubusercontent.com/"
        );
        assert_eq!(parsed[1].id, "custom2");
        assert_eq!(parsed[1].raw, "https://r2.example.com/");
    }

    #[test]
    fn expands_mirrors_with_sticky_priority_and_preserves_primary_sha_flag() {
        let dir = std::env::temp_dir().join(format!("yiime-mirror-test-{}", std::process::id()));
        let downloads = dir.join("downloads");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&downloads).unwrap();
        remember_mirror(&downloads, "ghfast");

        let primary = vec![
            "https://raw.githubusercontent.com/Peng52050/YiIME/main/assets/dicts/base-v1.0.1.yiz"
                .to_owned(),
            "https://github.com/Peng52050/YiIME/releases/download/assets-core-v1/general-v1.0.1.yi"
                .to_owned(),
        ];
        let external = vec!["https://example.com/fallback.zip".to_owned()];
        let expanded = expand_direct_candidates(&primary, &external, Some(&downloads), true);
        assert_eq!(expanded[0].mirror_id.as_deref(), Some("ghfast"));
        assert!(expanded[0].url.starts_with("https://ghfast.top/"));
        assert!(expanded[0].verify_primary_sha);
        assert!(
            expanded
                .iter()
                .any(|c| c.url == primary[0] && c.verify_primary_sha)
        );
        let ext = expanded.last().unwrap();
        assert_eq!(ext.url, external[0]);
        assert!(!ext.verify_primary_sha);
        assert!(ext.mirror_id.is_none());

        // Non-GitHub mock URLs stay untouched when allow_mirrors = false
        let local = vec!["http://127.0.0.1:8080/dict.yi".to_owned()];
        let plain = expand_direct_candidates(&local, &[], Some(&downloads), false);
        assert_eq!(plain.len(), 1);
        assert_eq!(plain[0].url, local[0]);
        assert!(plain[0].verify_primary_sha);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
