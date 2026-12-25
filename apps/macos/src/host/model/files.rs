//! 本地神经模型三级路径解析：用户手放（`models/`）> 设置下载（`downloads/models/`）> 随包（`Resources/models/`）。
//! 同时支持知意 safetensors、微擎 4M / 25M（`chinese-ime-lm` 单文件）与含章·通变。

use std::path::PathBuf;

use yiime_platform::{LocalModel, LocalModelConfig, ModelFilesStamp, model_dir_stamp};

/// 三个模型搜索根。
#[derive(Debug, Clone, Default)]
pub struct ModelDirs {
    /// 用户手放模型目录（`~/Library/Application Support/Yima/models`），优先级最高。
    pub user_models: Option<PathBuf>,

    /// 设置页下载的模型目录（`~/Library/Application Support/Yima/downloads/models`）。
    pub downloaded: Option<PathBuf>,

    /// 随包模型目录（`Yima.app/Contents/Resources/models`）。
    pub bundled: Option<PathBuf>,
}

/// 解析出的可加载模型文件。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelFiles {
    /// 含章·通变 / 知微：`.qjm` / `.yim` 或三件套目录。
    Sentence(PathBuf),

    /// 水杉 `chinese-ime-lm` 单文件 INT8 safetensors 版（微擎 4M / 25M）。
    Msime { file: PathBuf },

    /// 知意 safetensors 版（Metal / CPU SIMD）。
    Zhiyi { dir: PathBuf },
}

impl ModelDirs {
    /// 按配置查找对应模型文件；未下载返回 `None`，不擅自换成别的模型。
    pub fn resolve(&self, wanted: &LocalModelConfig) -> Option<ModelFiles> {
        match wanted.name {
            LocalModel::Zhiyi => self.resolve_zhiyi(wanted),
            #[cfg(feature = "yima-micro")]
            LocalModel::YimaMicro => {
                let fallback = self.find_sentence_model();
                tracing::warn!(
                    available = fallback.is_some(),
                    "yima-micro is experimental; falling back to hanzhang-tongbian if available"
                );
                fallback.map(ModelFiles::Sentence)
            }
            LocalModel::Tongbian => {
                let found = self.find_sentence_model();
                if found.is_none() {
                    tracing::warn!("hanzhang-tongbian selected but not downloaded");
                }
                found.map(ModelFiles::Sentence)
            }
        }
    }

    /// 当前启用模型目录的一级文件快照（静默检查，不打日志），用于检测原地更新。
    pub fn stamp(&self, wanted: &LocalModelConfig) -> ModelFilesStamp {
        if !wanted.enabled {
            return Vec::new();
        }
        match wanted.name {
            LocalModel::Zhiyi => self
                .tier_roots()
                .into_iter()
                .map(|base| wanted.zhiyi_dir(&base))
                .find(|dir| dir.is_dir())
                .map(|dir| model_dir_stamp(&dir))
                .unwrap_or_default(),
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

    fn tier_roots(&self) -> Vec<PathBuf> {
        let mut roots: Vec<PathBuf> = [
            self.user_models.as_ref(),
            self.downloaded.as_ref(),
            self.bundled.as_ref(),
        ]
        .into_iter()
        .flatten()
        .cloned()
        .collect();
        roots.dedup();
        roots
    }

    fn find_sentence_model(&self) -> Option<PathBuf> {
        self.tier_roots()
            .into_iter()
            .find_map(|base| yiime_neural::find_model(&base.join("hanzhang-tongbian")))
    }

    fn resolve_zhiyi(&self, wanted: &LocalModelConfig) -> Option<ModelFiles> {
        for base in self.tier_roots() {
            let dir = wanted.zhiyi_dir(&base);
            let msime_file = dir.join("sentence-model.safetensors");
            if msime_file.is_file() {
                return Some(ModelFiles::Msime { file: msime_file });
            }
            if dir.join("model.safetensors").is_file() {
                return Some(ModelFiles::Zhiyi { dir });
            }
        }
        tracing::warn!(
            model = %wanted.zhiyi_model,
            "choice model selected but not downloaded; running without neural reranking"
        );
        None
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::{ModelDirs, ModelFiles};
    use yiime_platform::{LocalModel, LocalModelConfig};

    #[test]
    fn resolves_msime_and_zhiyi_across_three_tiers() {
        let root =
            std::env::temp_dir().join(format!("yiime-macos-models-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let user = root.join("user");
        let downloaded = root.join("downloaded");
        let bundled = root.join("bundled");

        for dir in [
            user.join("zhiyi-flash"),
            downloaded.join("zhiyi-flash"),
            bundled.join("zhiyi-flash"),
        ] {
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("model.safetensors"), b"").unwrap();
        }
        let msime_dir = downloaded.join("msime-4m");
        fs::create_dir_all(&msime_dir).unwrap();
        fs::write(msime_dir.join("sentence-model.safetensors"), b"").unwrap();

        let dirs = ModelDirs {
            user_models: Some(user.clone()),
            downloaded: Some(downloaded.clone()),
            bundled: Some(bundled.clone()),
        };

        let mut cfg = LocalModelConfig {
            name: LocalModel::Zhiyi,
            zhiyi_model: "zhiyi-flash".to_owned(),
            ..LocalModelConfig::default()
        };
        assert_eq!(
            dirs.resolve(&cfg),
            Some(ModelFiles::Zhiyi {
                dir: user.join("zhiyi-flash")
            })
        );

        let no_user = ModelDirs {
            user_models: None,
            downloaded: Some(downloaded.clone()),
            bundled: Some(bundled.clone()),
        };
        assert_eq!(
            no_user.resolve(&cfg),
            Some(ModelFiles::Zhiyi {
                dir: downloaded.join("zhiyi-flash")
            })
        );

        let bundled_only = ModelDirs {
            user_models: None,
            downloaded: None,
            bundled: Some(bundled.clone()),
        };
        assert_eq!(
            bundled_only.resolve(&cfg),
            Some(ModelFiles::Zhiyi {
                dir: bundled.join("zhiyi-flash")
            })
        );

        cfg.zhiyi_model = "msime-4m".to_owned();
        assert_eq!(
            dirs.resolve(&cfg),
            Some(ModelFiles::Msime {
                file: msime_dir.join("sentence-model.safetensors")
            })
        );

        let _ = fs::remove_dir_all(&root);
    }
}
