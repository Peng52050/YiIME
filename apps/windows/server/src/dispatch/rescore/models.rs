//! 去哪找本地模型：设置里下载的在 `%LOCALAPPDATA%\Yima\downloads\models`，随包的在安装目录。每次加载时现找，下载完不用重启。

use std::path::{Path, PathBuf};

use yiime_platform::{LocalModel, LocalModelConfig, ModelFilesStamp, model_dir_stamp};

/// 下载的模型目录、用户手放目录与随包根。
#[derive(Debug, Clone, Default)]
pub struct ModelDirs {
    /// 用户手放模型目录（`<user>/models`），优先级最高。
    pub user_models: Option<PathBuf>,

    /// 下载的模型，一个模型一个子目录。
    pub downloaded: Option<PathBuf>,

    pub bundled_root: PathBuf,
}

/// 这次要加载的模型。
pub(super) enum ModelFiles {
    /// 含章：`.qjm` 或三件套目录。
    Sentence(PathBuf),

    /// 水杉 `chinese-ime-lm` 单文件 INT8 safetensors 版（4M / 25M）。
    Msime { file: PathBuf },

    /// 知意 safetensors 版：纯 Rust SIMD 推理（不依赖 `onnxruntime.dll`）。
    Zhiyi { dir: PathBuf },

    /// 知意的 int8 ONNX 旧版：模型目录与 ONNX Runtime 动态库。
    ZhiyiOnnx { dir: PathBuf, runtime: PathBuf },
}

impl ModelDirs {
    /// 选的模型还没下载（或旧 ONNX 版缺运行库）为 `None`：不用模型，不再换成另一个。
    pub(super) fn resolve(&self, wanted: &LocalModelConfig) -> Option<ModelFiles> {
        match wanted.name {
            LocalModel::Zhiyi => self.resolve_zhiyi(wanted),
            #[cfg(feature = "yima-micro")]
            LocalModel::YimaMicro => {
                let fallback = self.find_sentence_model();
                tracing::warn!(
                    available = fallback.is_some(),
                    "Yima Micro is experimental; using the previous Tongbian fallback if available"
                );
                fallback.map(ModelFiles::Sentence)
            }
            LocalModel::Tongbian => {
                let found = self.find_sentence_model();
                if found.is_none() {
                    tracing::warn!("选了含章·通变但没下载，不用模型");
                }
                found.map(ModelFiles::Sentence)
            }
        }
    }

    fn find_sentence_model(&self) -> Option<PathBuf> {
        let candidates = [
            self.user_models
                .as_deref()
                .map(|dir| dir.join("hanzhang-tongbian")),
            self.downloaded
                .as_deref()
                .map(|dir| dir.join("hanzhang-tongbian")),
            Some(self.bundled_root.join("data/models/hanzhang-tongbian")),
        ];
        candidates
            .into_iter()
            .flatten()
            .find_map(|dir| yiime_neural::find_model(&dir))
    }

    /// 配置里选的那一版知意，`models/<id>/`：统一按 `user/models > downloads/models > data/models` 解析，
    /// 优先走纯 Rust safetensors，旧包兼容 ONNX。
    fn resolve_zhiyi(&self, wanted: &LocalModelConfig) -> Option<ModelFiles> {
        let bundled_models = self.bundled_root.join("data/models");
        let mut dirs_to_check: Vec<PathBuf> = [
            self.user_models.as_deref(),
            self.downloaded.as_deref(),
            Some(bundled_models.as_path()),
        ]
        .into_iter()
        .flatten()
        .map(|base| wanted.zhiyi_dir(base))
        .collect();
        dirs_to_check.dedup();
        let mut saw_onnx_without_runtime = false;
        for dir in dirs_to_check {
            let msime_file = dir.join("sentence-model.safetensors");
            if msime_file.is_file() {
                return Some(ModelFiles::Msime { file: msime_file });
            }
            if dir.join("model.safetensors").is_file() {
                return Some(ModelFiles::Zhiyi { dir });
            }
            if dir.join("laya.int8g.onnx").is_file() {
                match self.onnx_runtime() {
                    Some(runtime) => return Some(ModelFiles::ZhiyiOnnx { dir, runtime }),
                    None => {
                        saw_onnx_without_runtime = true;
                    }
                }
            }
        }
        if saw_onnx_without_runtime {
            tracing::warn!(
                "onnxruntime.dll not found; legacy ONNX zhiyi unavailable, running without the model"
            );
        } else {
            tracing::warn!("zhiyi selected but not downloaded; running without the model");
        }
        None
    }

    /// 当前启用模型目录的一级文件快照（静默检查，不打日志），用于检测原地更新。
    pub(super) fn stamp(&self, wanted: &LocalModelConfig) -> ModelFilesStamp {
        if !wanted.enabled {
            return Vec::new();
        }
        match wanted.name {
            LocalModel::Zhiyi => {
                let bundled_models = self.bundled_root.join("data/models");
                [
                    self.user_models.as_deref(),
                    self.downloaded.as_deref(),
                    Some(bundled_models.as_path()),
                ]
                .into_iter()
                .flatten()
                .map(|base| wanted.zhiyi_dir(base))
                .find(|dir| dir.is_dir())
                .map(|dir| model_dir_stamp(&dir))
                .unwrap_or_default()
            }
            #[cfg(feature = "yima-micro")]
            LocalModel::YimaMicro | LocalModel::Tongbian => self
                .find_sentence_model()
                .map(|path| model_dir_stamp(&path))
                .unwrap_or_default(),
            #[cfg(not(feature = "yima-micro"))]
            LocalModel::Tongbian => self
                .find_sentence_model()
                .map(|path| model_dir_stamp(&path))
                .unwrap_or_default(),
        }
    }

    /// 装机时与 exe 同级，开发时是 `build.ps1` 取下来的那份。
    fn onnx_runtime(&self) -> Option<PathBuf> {
        [
            self.bundled_root.join("onnxruntime.dll"),
            self.bundled_root
                .join("target/installer/onnxruntime/onnxruntime.dll"),
        ]
        .into_iter()
        .find(|path| path.is_file())
    }
}

/// 含章·通变：下载的（或自己放的）优先于随包的。含章·知微已下线，它的目录不再找。
pub fn find_model(downloaded: Option<&Path>, bundled_root: &Path) -> Option<PathBuf> {
    let candidates = [
        downloaded.map(|dir| dir.join("hanzhang-tongbian")),
        Some(bundled_root.join("data/models/hanzhang-tongbian")),
    ];
    candidates
        .into_iter()
        .flatten()
        .find_map(|dir| yiime_neural::find_model(&dir))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn resolves_safetensors_without_onnx_runtime_and_keeps_onnx_fallback() {
        let root =
            std::env::temp_dir().join(format!("yima-win-models-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let downloaded = root.join("models");
        let bundled = root.join("bundled");
        fs::create_dir_all(&bundled).unwrap();

        let st_dir = downloaded.join("zhiyi-flash");
        fs::create_dir_all(&st_dir).unwrap();
        fs::write(st_dir.join("model.safetensors"), b"").unwrap();

        let onnx_dir = downloaded.join("zhiyi-legacy");
        fs::create_dir_all(&onnx_dir).unwrap();
        fs::write(onnx_dir.join("laya.int8g.onnx"), b"").unwrap();

        let dirs = ModelDirs {
            user_models: None,
            downloaded: Some(downloaded),
            bundled_root: bundled.clone(),
        };

        // 1. safetensors 模型不依赖 onnxruntime.dll
        let mut cfg = LocalModelConfig {
            name: LocalModel::Zhiyi,
            zhiyi_model: "zhiyi-flash".to_owned(),
            ..LocalModelConfig::default()
        };
        assert!(matches!(
            dirs.resolve(&cfg),
            Some(ModelFiles::Zhiyi { ref dir }) if dir == &st_dir
        ));

        // 2. 旧 ONNX 模型缺少 onnxruntime.dll 时返回 None
        cfg.zhiyi_model = "zhiyi-legacy".to_owned();
        assert!(dirs.resolve(&cfg).is_none());

        // 3. 补上 onnxruntime.dll 后旧 ONNX 模型正常走 ZhiyiOnnx
        let dll = bundled.join("onnxruntime.dll");
        fs::write(&dll, b"").unwrap();
        assert!(matches!(
            dirs.resolve(&cfg),
            Some(ModelFiles::ZhiyiOnnx { ref dir, ref runtime }) if dir == &onnx_dir && runtime == &dll
        ));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn resolve_zhiyi_prefers_user_then_downloaded_then_bundled() {
        let root =
            std::env::temp_dir().join(format!("yima-win-models-tier-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let user_models = root.join("user_models");
        let downloaded = root.join("downloaded");
        let bundled = root.join("bundled");
        for dir in [
            user_models.join("zhiyi-flash"),
            downloaded.join("zhiyi-flash"),
            bundled.join("data/models/zhiyi-flash"),
        ] {
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("model.safetensors"), b"").unwrap();
        }
        let cfg = LocalModelConfig {
            name: LocalModel::Zhiyi,
            zhiyi_model: "zhiyi-flash".to_owned(),
            ..LocalModelConfig::default()
        };
        let dirs = ModelDirs {
            user_models: Some(user_models.clone()),
            downloaded: Some(downloaded.clone()),
            bundled_root: bundled.clone(),
        };
        assert!(matches!(
            dirs.resolve(&cfg),
            Some(ModelFiles::Zhiyi { ref dir }) if dir == &user_models.join("zhiyi-flash")
        ));
        let dirs_no_user = ModelDirs {
            user_models: None,
            downloaded: Some(downloaded.clone()),
            bundled_root: bundled.clone(),
        };
        assert!(matches!(
            dirs_no_user.resolve(&cfg),
            Some(ModelFiles::Zhiyi { ref dir }) if dir == &downloaded.join("zhiyi-flash")
        ));
        let dirs_bundled = ModelDirs {
            user_models: None,
            downloaded: None,
            bundled_root: bundled.clone(),
        };
        assert!(matches!(
            dirs_bundled.resolve(&cfg),
            Some(ModelFiles::Zhiyi { ref dir }) if dir == &bundled.join("data/models/zhiyi-flash")
        ));
        let _ = fs::remove_dir_all(&root);
    }
}
