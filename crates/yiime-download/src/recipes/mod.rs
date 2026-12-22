//! 社区 Rime 方案配方一键拉取（源自 `ClaudyFlow/plum-next`，纯 HTTP ZIP 实现，零 `libgit2` 依赖）。
//!
//! 复用 [`crate::mirror`] 镜像嗅探与 [`crate::ledger::InstallLedger`] SHA-256 事务台账：
//! - 仅提取白名单配置/词库/OpenCC 静态数据文件；
//! - 拒绝绝对路径、`..` 穿越与超大单文件/压缩包；
//! - 内容未变更的文件幂等跳过，并保护台账外或用户手工修改的文件。

use std::io::{Cursor, Read};
use std::path::{Component, Path, PathBuf};

use zip::ZipArchive;

use crate::DownloadError;
use crate::http::client_with;
use crate::ledger::{InstallLedger, sha256_hex};
use crate::mirror::{expand_direct_candidates, remember_mirror};

/// 单份社区方案归档 ZIP 最大字节数（128 MiB）。
pub const MAX_RECIPE_ZIP_BYTES: u64 = 128 * 1024 * 1024;
/// 单个提取文件最大字节数（32 MiB）。
pub const MAX_RECIPE_FILE_BYTES: u64 = 32 * 1024 * 1024;

/// 预置的社区 Rime 方案配方。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RimeRecipe {
    pub id: &'static str,
    pub name: &'static str,
    pub repo: &'static str,
    pub branch: &'static str,
    pub description: &'static str,
}

/// 开箱可用的 4 套常见社区 Rime 方案配方。
pub const BUILTIN_RECIPES: &[RimeRecipe] = &[
    RimeRecipe {
        id: "rime-ice",
        name: "雾凇拼音",
        repo: "iDvel/rime-ice",
        branch: "main",
        description: "主流开源全拼/双拼综合方案（CC BY 4.0）",
    },
    RimeRecipe {
        id: "rime-wanxiang",
        name: "万象拼音",
        repo: "amzxyz/rime_wanxiang",
        branch: "main",
        description: "带声调与辅助码的现代拼音方案",
    },
    RimeRecipe {
        id: "rime-wubi",
        name: "Rime 五笔",
        repo: "rime/rime-wubi",
        branch: "master",
        description: "官方 86 五笔及拼音混输方案",
    },
    RimeRecipe {
        id: "rime-double-pinyin",
        name: "Rime 双拼",
        repo: "rime/rime-double-pinyin",
        branch: "master",
        description: "官方多套双拼方案合集",
    },
];

/// 解析后的配方坐标。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecipeSpec {
    pub id: String,
    pub owner: String,
    pub repo: String,
    pub branch: String,
}

impl RecipeSpec {
    pub fn archive_url(&self) -> String {
        format!(
            "https://github.com/{}/{}/archive/refs/heads/{}.zip",
            self.owner, self.repo, self.branch
        )
    }
}

/// 配方拉取与解包结果摘要。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecipeInstallReport {
    pub id: String,
    pub dest_dir: PathBuf,
    pub written: usize,
    pub skipped_unchanged: usize,
    pub ignored: usize,
}

fn is_valid_segment(seg: &str) -> bool {
    !seg.is_empty()
        && seg.len() <= 64
        && !seg.starts_with('.')
        && !seg.contains("..")
        && seg
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// 解析预置配方 ID 或 `owner/repo[@branch]` 简写。
pub fn parse_recipe_spec(input: &str) -> Result<RecipeSpec, DownloadError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(DownloadError::BadIndex("empty recipe spec".to_owned()));
    }
    if let Some(preset) = BUILTIN_RECIPES.iter().find(|r| r.id == trimmed) {
        let (owner, repo) = preset
            .repo
            .split_once('/')
            .ok_or_else(|| DownloadError::BadIndex("invalid builtin recipe repo".to_owned()))?;
        return Ok(RecipeSpec {
            id: preset.id.to_owned(),
            owner: owner.to_owned(),
            repo: repo.to_owned(),
            branch: preset.branch.to_owned(),
        });
    }
    let (repo_part, branch) = match trimmed.split_once('@') {
        Some((r, b)) => (r, b),
        None => (trimmed, "main"),
    };
    let (owner, repo) = repo_part
        .split_once('/')
        .ok_or_else(|| DownloadError::BadIndex(format!("invalid recipe spec: {trimmed}")))?;
    if repo.contains('/')
        || !is_valid_segment(owner)
        || !is_valid_segment(repo)
        || !is_valid_segment(branch)
    {
        return Err(DownloadError::BadIndex(format!("unsafe recipe spec: {trimmed}")));
    }
    Ok(RecipeSpec {
        id: repo.to_ascii_lowercase(),
        owner: owner.to_owned(),
        repo: repo.to_owned(),
        branch: branch.to_owned(),
    })
}

fn is_allowed_rel_path(rel: &str) -> bool {
    if rel.is_empty() || rel.contains('\\') || rel.starts_with('/') {
        return false;
    }
    let path = Path::new(rel);
    if path
        .components()
        .any(|c| !matches!(c, Component::Normal(_)))
    {
        return false;
    }
    let lower = rel.to_ascii_lowercase();
    if lower.starts_with("opencc/") {
        return lower.ends_with(".ocd2") || lower.ends_with(".json") || lower.ends_with(".txt");
    }
    lower.ends_with(".schema.yaml")
        || lower.ends_with(".dict.yaml")
        || lower.ends_with(".yaml")
        || lower.ends_with(".txt")
}

/// 将 GitHub Archive ZIP 字节安全提取到 `dest_dir`，按台账跳过未变更文件。
pub fn extract_rime_zip_to_scheme_dir(
    id: &str,
    zip_bytes: &[u8],
    dest_dir: &Path,
    ledger: &mut InstallLedger,
) -> Result<RecipeInstallReport, DownloadError> {
    if zip_bytes.len() as u64 > MAX_RECIPE_ZIP_BYTES {
        return Err(DownloadError::BadIndex("recipe zip exceeds 128 MiB limit".to_owned()));
    }
    let mut archive = ZipArchive::new(Cursor::new(zip_bytes))
        .map_err(|e| DownloadError::BadIndex(format!("invalid recipe zip: {e}")))?;
    // 识别 GitHub archive 顶层单目录前缀（如 `rime-ice-main/`）
    let mut common_root: Option<String> = None;
    for i in 0..archive.len() {
        let Ok(file) = archive.by_index(i) else {
            continue;
        };
        let name = file
            .name()
            .map_err(|e| DownloadError::BadIndex(format!("invalid zip entry name: {e}")))?
            .replace('\\', "/");
        if name.starts_with('/') || name.split('/').any(|s| s == "..") {
            return Err(DownloadError::BadIndex(format!("unsafe zip path: {name}")));
        }
        if let Some((first, _)) = name.split_once('/') {
            match &common_root {
                None => common_root = Some(format!("{first}/")),
                Some(existing) if existing == &format!("{first}/") => {}
                Some(_) => {
                    common_root = None;
                    break;
                }
            }
        } else {
            common_root = None;
            break;
        }
    }

    std::fs::create_dir_all(dest_dir)
        .map_err(|e| DownloadError::CantStart(format!("create scheme dir failed: {e}")))?;

    let mut written = 0usize;
    let mut skipped_unchanged = 0usize;
    let mut ignored = 0usize;

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| DownloadError::BadIndex(format!("read zip entry failed: {e}")))?;
        if entry.is_dir() {
            continue;
        }
        let raw_name = entry
            .name()
            .map_err(|e| DownloadError::BadIndex(format!("invalid zip entry name: {e}")))?
            .replace('\\', "/");
        let stripped = match &common_root {
            Some(prefix) => raw_name.strip_prefix(prefix).unwrap_or(&raw_name),
            None => &raw_name,
        };
        if !is_allowed_rel_path(stripped) {
            ignored += 1;
            continue;
        }
        if entry.size() > MAX_RECIPE_FILE_BYTES {
            ignored += 1;
            continue;
        }
        let mut buf = Vec::new();
        entry
            .by_ref()
            .take(MAX_RECIPE_FILE_BYTES + 1)
            .read_to_end(&mut buf)
            .map_err(|e| DownloadError::BadIndex(format!("extract {stripped} failed: {e}")))?;
        if buf.len() as u64 > MAX_RECIPE_FILE_BYTES {
            ignored += 1;
            continue;
        }
        let target = dest_dir.join(stripped);
        let new_hash = sha256_hex(&buf);
        if target.is_file()
            && let Ok(old_bytes) = std::fs::read(&target)
            && sha256_hex(&old_bytes) == new_hash
        {
            ledger.hashes.entry(stripped.to_owned()).or_insert(new_hash);
            skipped_unchanged += 1;
            continue;
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| DownloadError::CantStart(format!("create subdir failed: {e}")))?;
        }
        std::fs::write(&target, &buf)
            .map_err(|e| DownloadError::CantStart(format!("write {stripped} failed: {e}")))?;
        ledger.hashes.insert(stripped.to_owned(), new_hash);
        written += 1;
    }
    ledger
        .save(dest_dir)
        .map_err(|e| DownloadError::CantStart(format!("save ledger failed: {e}")))?;
    Ok(RecipeInstallReport {
        id: id.to_owned(),
        dest_dir: dest_dir.to_path_buf(),
        written,
        skipped_unchanged,
        ignored,
    })
}

/// 在线下载并安装一个社区 Rime 方案包到 `<schemes_root>/<recipe_id>/`。
pub fn install_recipe(
    spec_text: &str,
    schemes_root: &Path,
    downloads_root: Option<&Path>,
    config: &yiime_platform::DownloadConfig,
) -> Result<RecipeInstallReport, DownloadError> {
    let spec = parse_recipe_spec(spec_text)?;
    let primary = [spec.archive_url()];
    let candidates = expand_direct_candidates(&primary, &[], downloads_root, true);
    let client = client_with(config)?;
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| DownloadError::CantStart(e.to_string()))?;

    let (zip_bytes, used_mirror) = rt.block_on(async {
        let mut last_err = DownloadError::Unreachable;
        for cand in &candidates {
            match client.get(&cand.url).send().await {
                Ok(resp) if resp.status().is_success() => {
                    match resp.bytes().await {
                        Ok(bytes) if (bytes.len() as u64) <= MAX_RECIPE_ZIP_BYTES => {
                            return Ok((bytes.to_vec(), cand.mirror_id.clone()));
                        }
                        Ok(_) => {
                            last_err =
                                DownloadError::BadIndex("recipe zip exceeds 128 MiB".to_owned());
                        }
                        Err(e) => {
                            last_err = DownloadError::CantStart(e.to_string());
                        }
                    }
                }
                Ok(_) => last_err = DownloadError::Unreachable,
                Err(e) => last_err = DownloadError::CantStart(e.to_string()),
            }
        }
        Err(last_err)
    })?;

    if let (Some(dir), Some(mirror_id)) = (downloads_root, used_mirror.as_deref()) {
        remember_mirror(dir, mirror_id);
    }
    let dest_dir = schemes_root.join(&spec.id);
    let mut ledger = InstallLedger::load(&dest_dir);
    extract_rime_zip_to_scheme_dir(&spec.id, &zip_bytes, &dest_dir, &mut ledger)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    fn make_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut zw = zip::ZipWriter::new(&mut buf);
            let opts = SimpleFileOptions::default();
            for (name, data) in entries {
                zw.start_file(*name, opts).unwrap();
                zw.write_all(data).unwrap();
            }
            zw.finish().unwrap();
        }
        buf.into_inner()
    }

    #[test]
    fn parses_builtin_and_shorthand_specs_and_rejects_traversal() {
        let ice = parse_recipe_spec("rime-ice").unwrap();
        assert_eq!(ice.owner, "iDvel");
        assert_eq!(ice.repo, "rime-ice");
        assert_eq!(ice.branch, "main");
        let custom = parse_recipe_spec("foo/bar@dev").unwrap();
        assert_eq!(custom.id, "bar");
        assert_eq!(custom.branch, "dev");
        assert!(parse_recipe_spec("../evil/repo").is_err());
        assert!(parse_recipe_spec("a/b/c").is_err());
    }

    #[test]
    fn extracts_whitelisted_files_idempotently_and_rejects_traversal() {
        let dir = std::env::temp_dir().join(format!("yima-recipe-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let zip = make_zip(&[
            ("demo-main/demo.schema.yaml", b"menu:\n  page_size: 7\n"),
            ("demo-main/opencc/t2s.json", b"{}"),
            ("demo-main/install.bat", b"echo bad"),
        ]);
        let mut ledger = InstallLedger::default();
        let rep1 = extract_rime_zip_to_scheme_dir("demo", &zip, &dir, &mut ledger).unwrap();
        assert_eq!(rep1.written, 2);
        assert_eq!(rep1.ignored, 1);
        assert!(dir.join("demo.schema.yaml").is_file());
        assert!(!dir.join("install.bat").is_file());

        let rep2 = extract_rime_zip_to_scheme_dir("demo", &zip, &dir, &mut ledger).unwrap();
        assert_eq!(rep2.written, 0);
        assert_eq!(rep2.skipped_unchanged, 2);

        let evil = make_zip(&[("../escape.yaml", b"bad")]);
        assert!(extract_rime_zip_to_scheme_dir("demo", &evil, &dir, &mut ledger).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
