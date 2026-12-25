//! 清单里的一个模型：卡片上写什么，各运行方式的包从哪个 Release 取，装到哪。

use std::path::{Path, PathBuf};

use serde::Deserialize;
use yiime_download::dicts::Author;
use yiime_download::{Install, Item, Repo, Target};
use yiime_platform::LocalModel;

use crate::i18n::{tr, tr_args};
use crate::jobs::download::downloads_dir;

/// 跑模型的那套代码。认不得的（以后的新引擎）不列出来。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Engine {
    Zhiyi,
    Hanzhang,
    Msime,
    #[serde(rename = "static_lm")]
    StaticLm,
    #[serde(other)]
    Unknown,
}

impl Engine {
    /// 这一版输入法认得的最新模型格式；清单里写得更大的列出来但不给下，提示先更新输入法。
    fn supported_format(self) -> u16 {
        match self {
            // 1 是 1.4V2-Long-L12，2 是 zhen-feather（候选紧凑排、前缀掩码、选词整句共用一个头），
            // 3 是带 Unigram 分词 / Q4_0 嵌入 / PQ16 n-gram 表 / 256 上文的统一模型，4 是单图扩展格式
            Self::Zhiyi => 4,
            // 1 是旧版通变（无前文），2 是带 p2c-context-v1 左文与四模式条件 token 的新版通变
            Self::Hanzhang => 2,
            // 水杉 chinese-ime-lm 单文件 INT8 safetensors（4M / 25M）
            Self::Msime => 1,
            // 静态 n-gram 语言模型（`zhangju-full.yim`）
            Self::StaticLm => 1,
            Self::Unknown => 0,
        }
    }

    /// 配置文件 `[model] name` 里对应的那个。
    pub fn local_model(self) -> Option<LocalModel> {
        match self {
            Self::Zhiyi | Self::Msime => Some(LocalModel::Zhiyi),
            Self::Hanzhang => Some(LocalModel::Tongbian),
            Self::StaticLm | Self::Unknown => None,
        }
    }
}

/// 模型包是给哪种运行方式的。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Runtime {
    /// safetensors 与 `.qjm`，candle 跑。
    Candle,

    /// ONNX Runtime 跑。
    Onnx,

    /// 静态 n-gram 模型单文件（`.yim` / `.ymm`）。
    Static,

    #[serde(other)]
    Unknown,
}

impl Engine {
    /// 这台机器上这套代码用哪种包：静态模型走 Static，其余统一走纯 Rust Candle（`WBC.9`）。
    fn runtime(self) -> Runtime {
        if self == Self::StaticLm {
            Runtime::Static
        } else {
            Runtime::Candle
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
struct Variant {
    runtime: Runtime,

    /// 模型仓库的 Release 标签。
    tag: String,

    /// 压缩包里那一层目录。
    archive_dir: String,

    /// 拼好的整个压缩包的大小。
    bytes: u64,

    /// 单文件直下附件名（如 `zhangju-full-v1.0.0.yim`）。
    #[serde(default)]
    file: Option<String>,

    /// 单文件直下 SHA-256 校验值。
    #[serde(default)]
    sha256: Option<String>,

    /// 核心权重文件 SHA-256（`model.safetensors` / `*.qjm` / `*.yim`，供双哈希直判更新，`WBC.9`）。
    #[serde(default)]
    weights_sha256: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ModelEntry {
    /// 装到下载目录的 `models/<id>/`，知意的配置 `[model] zhiyi_model` 也记它。
    pub id: String,

    /// 卡片标题：上游的型号原文。
    pub name: String,

    pub engine: Engine,

    engine_format: u16,

    pub version: String,

    #[serde(default)]
    pub description: String,

    pub license: String,

    #[serde(default)]
    pub author: Author,

    /// 卡片上标「推荐」；只是标签，不替用户换模型。
    #[serde(default)]
    pub recommended: bool,

    /// 弃用了：不再给下载，装了的照样能用。
    #[serde(default)]
    pub deprecated: bool,

    /// 备选外链直下地址（如 HuggingFace / 知意镜像）。
    #[serde(default)]
    pub external_urls: Vec<String>,

    variants: Vec<Variant>,
}

impl ModelEntry {
    /// 这一版输入法能不能列出它：引擎认得、id 能当目录名，且有本机可跑的包（或格式更新需要提示升级输入法）。
    pub(super) fn listed(&self) -> bool {
        (self.engine.local_model().is_some() || self.engine == Engine::StaticLm)
            && plain_id(&self.id)
            && (self.variant().is_some()
                || (self.needs_newer_app()
                    && (!self.variants.is_empty() || !self.external_urls.is_empty())))
    }

    /// 格式比这一版输入法新：列出来但不能下，提示先更新输入法。
    pub fn needs_newer_app(&self) -> bool {
        self.engine_format > self.engine.supported_format()
    }

    pub(super) fn engine_format(&self) -> u16 {
        self.engine_format
    }

    fn variant(&self) -> Option<&Variant> {
        let preferred = self.engine.runtime();
        self.variants
            .iter()
            .find(|variant| variant.runtime == preferred)
            .or_else(|| {
                // Windows 也支持直接跑纯 Rust safetensors 包；仅有 candle 变体的新代知意模型同样可供下载
                (cfg!(windows) && self.engine == Engine::Zhiyi)
                    .then(|| self.variants.iter().find(|v| v.runtime == Runtime::Candle))
                    .flatten()
            })
    }

    /// 这台机器要下的包有多大；需要更新输入法且暂无本机变体时回退首个变体的体积供展示。
    pub fn bytes(&self) -> u64 {
        self.variant()
            .or_else(|| {
                self.needs_newer_app()
                    .then(|| self.variants.first())
                    .flatten()
            })
            .map_or(0, |variant| variant.bytes)
    }

    pub fn target(&self) -> Option<Target> {
        let variant = self.variant()?;
        let install = if let Some(file) = &variant.file {
            if self.engine == Engine::StaticLm {
                Install::DirectFile {
                    dest: format!("models/{}.yim", self.id),
                    kind: yiime_format::Kind::TrigramModel,
                    file: file.clone(),
                    sha256: variant.sha256.clone(),
                    fallback_urls: self.external_urls.clone(),
                }
            } else if self.engine == Engine::Msime {
                Install::DirectFile {
                    dest: format!("models/{}/sentence-model.safetensors", self.id),
                    kind: yiime_format::Kind::Model,
                    file: file.clone(),
                    sha256: variant.sha256.clone(),
                    fallback_urls: self.external_urls.clone(),
                }
            } else {
                Install::DirectFile {
                    dest: format!("models/{}", self.id),
                    kind: yiime_format::Kind::Model,
                    file: file.clone(),
                    sha256: variant.sha256.clone(),
                    fallback_urls: self.external_urls.clone(),
                }
            }
        } else {
            Install::Archive {
                archive_dir: variant.archive_dir.clone(),
                install_dir: format!("models/{}", self.id),
            }
        };
        Some(Target {
            item: Item::Model(self.id.clone()),
            repo: Repo::Models,
            tag: variant.tag.clone(),
            install,
        })
    }

    /// 装在下载目录 `downloads` 下的哪里，与输入法读的位置一致。
    pub fn install_path(&self, downloads: &Path) -> PathBuf {
        if self.engine == Engine::StaticLm {
            downloads.join("models").join(format!("{}.yim", self.id))
        } else {
            downloads.join("models").join(&self.id)
        }
    }

    /// 装好了没有：统一按 `user/models > downloads/models > 随包 data/models` 三级路径探测（静态模型兼查 `data/generated/`）。
    pub fn installed(&self) -> bool {
        let exe_root = std::env::current_exe().ok().and_then(|e| {
            let dir = e.parent()?;
            let root = if dir
                .file_name()
                .is_some_and(|n| n.eq_ignore_ascii_case("bin"))
            {
                dir.parent()?
            } else {
                dir
            };
            Some(root.to_path_buf())
        });
        let user_models = crate::system::paths::user_dir().map(|dir| dir.join("models"));
        let is_static_file = |p: &Path| p.is_file() && p.metadata().is_ok_and(|m| m.len() > 0);
        if self.engine == Engine::StaticLm {
            let user_hit = user_models.as_ref().is_some_and(|dir| {
                is_static_file(&dir.join(format!("{}.yim", self.id)))
                    || is_static_file(&dir.join(format!("{}.ymm", self.id)))
                    || is_static_file(&dir.join(format!("{}.qjm", self.id)))
            });
            if user_hit {
                return true;
            }
            let bundled = exe_root.as_ref().is_some_and(|root| {
                let g = root.join("data/generated");
                is_static_file(&g.join(format!("{}.yim", self.id)))
                    || is_static_file(&g.join(format!("{}.ymm", self.id)))
                    || is_static_file(&g.join(format!("{}.qjm", self.id)))
            });
            if bundled {
                return true;
            }
            return downloads_dir().is_some_and(|dir| {
                is_static_file(&dir.join("models").join(format!("{}.yim", self.id)))
                    || is_static_file(&dir.join("models").join(format!("{}.ymm", self.id)))
                    || is_static_file(&dir.join("models").join(format!("{}.qjm", self.id)))
                    || is_static_file(
                        &dir.join("models")
                            .join(&self.id)
                            .join(format!("{}.yim", self.id)),
                    )
                    || is_static_file(
                        &dir.join("models")
                            .join(&self.id)
                            .join(format!("{}.qjm", self.id)),
                    )
            });
        }
        let has_model_weights = |dir: &Path| -> bool {
            let Ok(entries) = std::fs::read_dir(dir) else {
                return false;
            };
            entries.filter_map(Result::ok).any(|e| {
                let p = e.path();
                p.is_file()
                    && p.extension()
                        .and_then(|ext| ext.to_str())
                        .is_some_and(|ext| {
                            matches!(
                                ext.to_ascii_lowercase().as_str(),
                                "safetensors" | "onnx" | "bin" | "gguf" | "yim" | "ymm" | "qjm"
                            )
                        })
            })
        };
        user_models.is_some_and(|dir| has_model_weights(&dir.join(&self.id)))
            || downloads_dir().is_some_and(|dir| has_model_weights(&self.install_path(&dir)))
            || exe_root
                .is_some_and(|root| has_model_weights(&root.join("data/models").join(&self.id)))
    }

    /// 已装到本地的模型是不是比清单里的旧（`WBC.9`：统一扫描 `user/models > downloads/models > data/{models,generated}` 三级目录，支持 `weights_sha256` 懒缓存比对）。
    /// 弃用模型不再提示更新。
    pub fn outdated(&self) -> bool {
        let dl_outdated = downloads_dir().is_some_and(|dir| self.outdated_in(&dir));
        if dl_outdated {
            return true;
        }
        if downloads_dir().is_some_and(|dir| self.install_path(&dir).exists()) {
            return false;
        }
        if let Some(user_root) = crate::system::paths::user_dir() {
            let user_path = user_root
                .join("models")
                .join(if self.engine == Engine::StaticLm {
                    format!("{}.yim", self.id)
                } else {
                    self.id.clone()
                });
            if user_path.exists() {
                return self.outdated_at_path(&user_path);
            }
        }
        // 第三级：随包内置 `data/models/<id>` 或 `data/generated/<id>.yim`
        let exe_root = std::env::current_exe().ok().and_then(|e| {
            let dir = e.parent()?;
            let root = if dir
                .file_name()
                .is_some_and(|n| n.eq_ignore_ascii_case("bin"))
            {
                dir.parent()?
            } else {
                dir
            };
            Some(root.to_path_buf())
        });
        if let Some(root) = exe_root {
            let bundled = if self.engine == Engine::StaticLm {
                root.join("data/generated").join(format!("{}.yim", self.id))
            } else {
                root.join("data/models").join(&self.id)
            };
            if bundled.exists() {
                return self.outdated_at_path(&bundled);
            }
        }
        false
    }

    /// 卡片是否可直接点亮「更新」按钮（已安装、存在新版、未弃用且当前应用版本兼容，`WBC.9`）。
    pub fn can_update(&self) -> bool {
        self.installed() && self.outdated() && !self.deprecated && !self.needs_newer_app()
    }

    pub(super) fn outdated_in(&self, downloads: &Path) -> bool {
        let path = self.install_path(downloads);
        self.outdated_at_path(&path)
    }

    fn outdated_at_path(&self, path: &Path) -> bool {
        if self.deprecated {
            return false;
        }
        let exists = if self.engine == Engine::StaticLm {
            path.is_file()
        } else {
            path.is_dir()
        };
        if !exists {
            return false;
        }
        if self.needs_newer_app() {
            return true;
        }
        let Some(variant) = self.variant() else {
            return false;
        };
        // WBC.9：若清单携带 weights_sha256，优先比对本地权重文件的懒缓存哈希（`user/cache/model-hashes.json`）。
        if let Some(remote_wsha) = variant
            .weights_sha256
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let target_file = if self.engine == Engine::StaticLm {
                path.to_path_buf()
            } else {
                path.join("model.safetensors")
            };
            if target_file.is_file()
                && let Some(local_wsha) = cached_file_sha256(&target_file)
            {
                return !local_wsha.eq_ignore_ascii_case(remote_wsha);
            }
        }
        // 优先比对 `.release-meta`（sha256 > version > tag），兼容统一 Tag `assets-models-v1`；
        // 旧版仅有 `.release-tag` 时回退按 tag 比对。
        if let Some(meta) = yiime_download::read_release_meta(path) {
            if let Some(remote_sha) = variant
                .sha256
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                if let Some(local_sha) = meta.sha256.as_deref() {
                    return !local_sha.eq_ignore_ascii_case(remote_sha);
                }
                // 有远端 sha256 但本地 meta 缺 sha256 时，回退版本比较
                if let Some(local_ver) = meta.version.as_deref() {
                    return local_ver != self.version.trim();
                }
                return true;
            }
            if let Some(local_ver) = meta.version.as_deref() {
                return local_ver != self.version.trim();
            }
            return meta.tag != variant.tag;
        }
        if self.engine == Engine::StaticLm {
            // 兼容旧版单文件旁路 `<file>.version`
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("model.yim");
            let sidecar = path.with_file_name(format!("{name}.version"));
            return std::fs::read_to_string(sidecar)
                .map(|saved| {
                    saved.trim().trim_start_matches('v')
                        != self.version.trim().trim_start_matches('v')
                })
                .unwrap_or(true);
        }
        let tag_path = path.join(yiime_download::RELEASE_TAG_FILE);
        std::fs::read_to_string(tag_path)
            .map(|saved| saved.trim() != variant.tag)
            .unwrap_or(true)
    }

    pub fn remove(&self) -> Result<(), String> {
        let dl_dir = downloads_dir();
        let user_models = crate::system::paths::user_dir().map(|d| d.join("models"));
        let mut removed_any = false;
        let remove_static_in = |base: &Path, removed: &mut bool| -> Result<(), String> {
            for candidate in [
                base.join(format!("{}.yim", self.id)),
                base.join(format!("{}.ymm", self.id)),
                base.join(&self.id).join(format!("{}.yim", self.id)),
                base.join(&self.id).join(format!("{}.ymm", self.id)),
            ] {
                if candidate.is_file() {
                    std::fs::remove_file(&candidate)
                        .map_err(|error| tr_args("download.cant_remove", &[("error", &error)]))?;
                    let name = candidate
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("model.yim");
                    let _ = std::fs::remove_file(
                        candidate
                            .with_file_name(format!("{name}{}", yiime_download::RELEASE_META_FILE)),
                    );
                    let _ =
                        std::fs::remove_file(candidate.with_file_name(format!("{name}.version")));
                    *removed = true;
                }
            }
            Ok(())
        };
        let user_has_static = |base: &Path| {
            [
                base.join(format!("{}.yim", self.id)),
                base.join(format!("{}.ymm", self.id)),
                base.join(format!("{}.qjm", self.id)),
                base.join(&self.id).join(format!("{}.yim", self.id)),
                base.join(&self.id).join(format!("{}.ymm", self.id)),
                base.join(&self.id).join(format!("{}.qjm", self.id)),
            ]
            .iter()
            .any(|p| p.is_file())
        };
        if self.engine == Engine::StaticLm {
            // 仅移除下载器管理的 downloads/models 实例，严禁连带删除 user/models 下的个人副本。
            if let Some(dir) = &dl_dir {
                remove_static_in(&dir.join("models"), &mut removed_any)?;
            }
            if !removed_any {
                if user_models.as_ref().is_some_and(|d| user_has_static(d)) {
                    return Err(
                        "该模型位于个人目录 user/models，请前往个人模型目录手动移除。".to_owned(),
                    );
                }
                if self.installed() {
                    return Err("该模型为内置只读模型，请通过开关停用。".to_owned());
                }
                let _ = dl_dir.ok_or(tr("common.no_data_dir"))?;
            }
            return Ok(());
        }
        if let Some(dir) = &dl_dir {
            let target = self.install_path(dir);
            if target.exists() {
                remove_dir_all_retrying(&target)
                    .map_err(|error| tr_args("download.cant_remove", &[("error", &error)]))?;
                removed_any = true;
            }
        }
        if !removed_any {
            if user_models
                .as_ref()
                .is_some_and(|dir| dir.join(&self.id).exists())
            {
                return Err(
                    "该模型位于个人目录 user/models，请前往个人模型目录手动移除。".to_owned(),
                );
            }
            if self.installed() {
                return Err("该模型为内置只读模型，请通过开关停用。".to_owned());
            }
            let _ = dl_dir.ok_or(tr("common.no_data_dir"))?;
        }
        Ok(())
    }
}

/// Windows 下刚把模型关掉时，输入法后台最多需要 ~1 秒释放 mmap 权重句柄；
/// 先原子重命名为 `.removing-*`（防半删损坏目录），再放后台线程异步删除（不阻塞设置界面）。
fn remove_dir_all_retrying(path: &Path) -> std::io::Result<()> {
    if !path.exists() {
        return Ok(());
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("model");
    let staging = path.with_file_name(format!(".removing-{name}-{stamp}"));
    #[cfg(windows)]
    {
        for attempt in 0..16 {
            match std::fs::rename(path, &staging) {
                Ok(()) => {
                    std::thread::spawn(move || {
                        let _ = std::fs::remove_dir_all(&staging);
                    });
                    return Ok(());
                }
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
        std::fs::rename(path, &staging)?;
        std::thread::spawn(move || {
            let _ = std::fs::remove_dir_all(&staging);
        });
        Ok(())
    }
    #[cfg(not(windows))]
    {
        std::fs::rename(path, &staging)?;
        std::thread::spawn(move || {
            let _ = std::fs::remove_dir_all(&staging);
        });
        Ok(())
    }
}

/// 能直接当一段目录名：只有字母、数字与 `-_.`，不全是点。
fn plain_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        && id.chars().any(|c| c != '.')
}

/// 懒缓存计算本地权重文件 SHA-256（`user/cache/model-hashes.json`，按 `(路径, 大小, 修改秒)` 命中跳过重算，`WBC.9`）。
fn cached_file_sha256(path: &Path) -> Option<String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;

    let meta = std::fs::metadata(path).ok()?;
    let len = meta.len();
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    let key = path.to_string_lossy().into_owned();
    let cache_path = crate::system::paths::user_dirs().map(|d| d.cache().join("model-hashes.json"));
    let mut cache: serde_json::Map<String, serde_json::Value> = cache_path
        .as_ref()
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();

    if let Some(entry) = cache.get(&key).and_then(|v| v.as_object())
        && entry.get("len").and_then(|v| v.as_u64()) == Some(len)
        && entry.get("mtime").and_then(|v| v.as_u64()) == Some(mtime)
        && let Some(sha) = entry.get("sha256").and_then(|v| v.as_str())
    {
        return Some(sha.to_owned());
    }

    let mut file = std::fs::File::open(path).ok()?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = file.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let sha: String = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let mut rec = serde_json::Map::new();
    rec.insert("len".to_owned(), serde_json::json!(len));
    rec.insert("mtime".to_owned(), serde_json::json!(mtime));
    rec.insert("sha256".to_owned(), serde_json::json!(sha));
    cache.insert(key, serde_json::Value::Object(rec));
    if let Some(p) = cache_path {
        if let Some(parent) = p.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(bytes) = serde_json::to_vec_pretty(&serde_json::Value::Object(cache)) {
            let tmp = p.with_extension("json.tmp");
            if std::fs::write(&tmp, bytes).is_ok() {
                let _ = std::fs::rename(&tmp, &p);
            }
        }
    }
    Some(sha)
}
