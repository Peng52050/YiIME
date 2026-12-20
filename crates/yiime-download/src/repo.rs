//! 从哪个仓库下：模型仓库、词库仓库还是方案仓库。统一归口至 `Peng52050/YiIME` 官方 GitHub 源，支持自定义镜像与环境变量覆盖。

use yiime_platform::{DownloadConfig, DownloadMirror};

/// 设了它就只从这个地址下（本机起个静态文件服务测下载用）：Release 附件是 `<地址>/<标签>/<文件>`，仓库里的文件是 `<地址>/<路径>`。
const MIRROR_ENV: &str = "YIMA_DOWNLOAD_MIRROR";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Repo {
    Models,
    Dicts,
    Schemes,
    Themes,
}

impl Repo {
    fn catalog_domain(self) -> &'static str {
        match self {
            Self::Models => "models",
            Self::Dicts => "dicts",
            Self::Schemes => "schemes",
            Self::Themes => "themes",
        }
    }

    fn yima_raw_path(self) -> &'static str {
        match self {
            Self::Models => "YiIME/main/assets/catalog/models",
            Self::Dicts => "YiIME/main/assets/catalog/dicts",
            Self::Schemes => "YiIME/main/assets/catalog/schemes",
            Self::Themes => "YiIME/main/assets/catalog/themes",
        }
    }

    fn yima_release_repo(self) -> &'static str {
        "YiIME"
    }

    /// Release 附件的地址前缀，后面接 `/<标签>/<文件>`。按缺省 `[download]` 配置解析。
    pub fn release_hosts(self) -> Vec<String> {
        self.release_hosts_for(&DownloadConfig::default())
    }

    /// Release 附件的地址前缀，按 `[download]` 配置解析镜像顺序。
    pub fn release_hosts_for(self, config: &DownloadConfig) -> Vec<String> {
        self.resolve_release_hosts(config, mirror().as_deref())
    }

    /// 仓库 main 分支里文件的地址前缀，后面接 `/<路径>`。按缺省 `[download]` 配置解析。
    pub fn raw_hosts(self) -> Vec<String> {
        self.raw_hosts_for(&DownloadConfig::default())
    }

    /// 仓库里文件的地址前缀，按 `[download]` 配置解析镜像顺序。
    pub fn raw_hosts_for(self, config: &DownloadConfig) -> Vec<String> {
        self.resolve_raw_hosts(config, mirror().as_deref())
    }

    fn resolve_release_hosts(
        self,
        config: &DownloadConfig,
        env_mirror: Option<&str>,
    ) -> Vec<String> {
        if let Some(mirror) = env_mirror {
            return vec![mirror.to_owned()];
        }
        match config.mirror {
            DownloadMirror::Custom => {
                if let Some(custom) = config.normalized_custom_mirror() {
                    vec![custom.to_owned()]
                } else {
                    self.auto_release_hosts()
                }
            }
            DownloadMirror::Modelscope => {
                let mut hosts = vec![format!(
                    "https://www.modelscope.cn/models/Peng52050/yima_packages/resolve/master/releases"
                )];
                hosts.extend(self.auto_release_hosts());
                hosts
            }
            DownloadMirror::Auto => {
                let mut hosts = self.auto_release_hosts();
                hosts.push(
                    "https://www.modelscope.cn/models/Peng52050/yima_packages/resolve/master/releases"
                        .to_owned(),
                );
                hosts
            }
            DownloadMirror::Gitee | DownloadMirror::Github => self.auto_release_hosts(),
        }
    }

    fn auto_release_hosts(self) -> Vec<String> {
        vec![format!(
            "https://github.com/Peng52050/{}/releases/download",
            self.yima_release_repo()
        )]
    }

    fn resolve_raw_hosts(self, config: &DownloadConfig, env_mirror: Option<&str>) -> Vec<String> {
        if let Some(mirror) = env_mirror {
            return vec![mirror.to_owned()];
        }
        match config.mirror {
            DownloadMirror::Custom => {
                if let Some(custom) = config.normalized_custom_mirror() {
                    vec![custom.to_owned()]
                } else {
                    self.auto_raw_hosts()
                }
            }
            DownloadMirror::Modelscope => {
                let mut hosts = vec![format!(
                    "https://www.modelscope.cn/models/Peng52050/yima_packages/resolve/master/catalog/{}",
                    self.catalog_domain()
                )];
                hosts.extend(self.auto_raw_hosts());
                hosts
            }
            DownloadMirror::Auto => {
                let mut hosts = self.auto_raw_hosts();
                hosts.push(format!(
                    "https://www.modelscope.cn/models/Peng52050/yima_packages/resolve/master/catalog/{}",
                    self.catalog_domain()
                ));
                hosts
            }
            DownloadMirror::Gitee | DownloadMirror::Github => self.auto_raw_hosts(),
        }
    }

    fn auto_raw_hosts(self) -> Vec<String> {
        vec![format!(
            "https://raw.githubusercontent.com/Peng52050/{}",
            self.yima_raw_path()
        )]
    }
}

fn mirror() -> Option<String> {
    std::env::var(MIRROR_ENV)
        .ok()
        .map(|value| value.trim_end_matches('/').to_owned())
        .filter(|value| !value.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_mirror_uses_peng52050_yima_without_legacy_qingjian_fallback() {
        let cfg = DownloadConfig::default();
        assert_eq!(
            Repo::Models.resolve_release_hosts(&cfg, None),
            vec![
                "https://github.com/Peng52050/YiIME/releases/download",
                "https://www.modelscope.cn/models/Peng52050/yima_packages/resolve/master/releases",
            ]
        );
        assert_eq!(
            Repo::Dicts.resolve_raw_hosts(&cfg, None),
            vec![
                "https://raw.githubusercontent.com/Peng52050/YiIME/main/assets/catalog/dicts",
                "https://www.modelscope.cn/models/Peng52050/yima_packages/resolve/master/catalog/dicts",
            ]
        );
        assert_eq!(
            Repo::Schemes.resolve_raw_hosts(&cfg, None),
            vec![
                "https://raw.githubusercontent.com/Peng52050/YiIME/main/assets/catalog/schemes",
                "https://www.modelscope.cn/models/Peng52050/yima_packages/resolve/master/catalog/schemes",
            ]
        );
        assert_eq!(
            Repo::Themes.resolve_raw_hosts(&cfg, None),
            vec![
                "https://raw.githubusercontent.com/Peng52050/YiIME/main/assets/catalog/themes",
                "https://www.modelscope.cn/models/Peng52050/yima_packages/resolve/master/catalog/themes",
            ]
        );
        assert_eq!(
            Repo::Schemes.resolve_release_hosts(&cfg, None),
            vec![
                "https://github.com/Peng52050/YiIME/releases/download",
                "https://www.modelscope.cn/models/Peng52050/yima_packages/resolve/master/releases",
            ]
        );
    }

    #[test]
    fn custom_mirror_and_env_override_work() {
        let cfg = DownloadConfig {
            mirror: DownloadMirror::Custom,
            custom_mirror_url: "https://cdn.example.com/yima///".to_owned(),
            ..DownloadConfig::default()
        };
        assert_eq!(
            Repo::Dicts.resolve_release_hosts(&cfg, None),
            vec!["https://cdn.example.com/yima"]
        );
        assert_eq!(
            Repo::Schemes.resolve_raw_hosts(&cfg, None),
            vec!["https://cdn.example.com/yima"]
        );
        assert_eq!(
            Repo::Dicts.resolve_release_hosts(&cfg, Some("http://127.0.0.1:9000")),
            vec!["http://127.0.0.1:9000"]
        );
    }
}
