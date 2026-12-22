//! 清单里的一本词库，字段由词库仓库的 `tools/index.py` 按各本 `dict.toml` 与打好的 `.qjz` 写出。

use serde::Deserialize;
use yiime_core::Language;
use yiime_format::{FORMAT_VERSION, Kind};
use yiime_translate::DOWNLOADED_DIR;

use super::{Author, DictKind};
use crate::{Install, Item, Repo, Target, is_safe_name};

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct DictEntry {
    pub id: String,

    pub name: String,

    /// 能下载的是附加词库与释义表。
    pub kind: DictKind,

    /// 释义表的语言代码（`ja`），别的种类没有。
    #[serde(default)]
    pub language: Option<String>,

    pub version: String,

    /// Release 标签，`<id>-v<版本>`。
    pub tag: String,

    /// `.qjz` 的大小。
    pub bytes: u64,

    /// 解出来的 `.qj` 的格式版本。
    pub qj_format: u16,

    pub license: String,

    #[serde(default)]
    pub description: String,

    /// 做这本的人或团队；上游与外部贡献者的署名在 `.qj` 元数据里，这里不带。
    #[serde(default)]
    pub author: Author,

    /// 是不是逸码维护的（`official/`），第三方的是 `false`。
    #[serde(default)]
    pub official: bool,

    /// 单文件直下附件名（如 `general-v1.0.1.yi`）；存在时走 `Install::DirectFile`。
    #[serde(default)]
    pub file: Option<String>,

    /// 单文件直下的 SHA-256 校验值。
    #[serde(default)]
    pub sha256: Option<String>,

    /// 仓库内相对路径（方案 B：中小型 `.yiz` 存在 `assets/dicts/` 或 `assets/glossaries/`）。
    /// 存在时优先从 `raw.githubusercontent.com/Peng52050/YiIME/main/{raw_path}` 直拉，失败再回退 Release。
    #[serde(default)]
    pub raw_path: Option<String>,

    /// 备选外链直下地址（如上游镜像）。
    #[serde(default)]
    pub external_urls: Vec<String>,
}

impl DictEntry {
    /// 这一版输入法能不能显示它：附加词库，或语言认得的释义表。
    ///
    /// `id` 与 `tag` 会拼进本地路径，不成名字的一律不列出来（清单是远端仓库给的）。
    pub fn listed(&self) -> bool {
        let known = matches!(
            self.kind,
            DictKind::Base | DictKind::Extra | DictKind::Reverse
        ) || self.glossary_language().is_some();
        known
            && self.qj_format >= FORMAT_VERSION
            && is_safe_name(&self.id)
            && is_safe_name(&self.tag)
    }

    /// 格式比这一版输入法新：列出来但不能下，提示先更新输入法。
    pub fn needs_newer_app(&self) -> bool {
        self.qj_format > FORMAT_VERSION
    }

    /// 释义表的语言；不是释义表或语言不认得为 `None`。
    pub fn glossary_language(&self) -> Option<Language> {
        if self.kind != DictKind::Glossary {
            return None;
        }
        self.language.as_deref()?.parse().ok()
    }

    /// 装好后的文件名主干：附加词库在 `downloads/dicts/` 里与导入的同一套开关，释义表在 `downloads/glossaries/` 里是 `glossary-<语言>`。
    pub fn stem(&self) -> String {
        match self.glossary_language() {
            Some(language) => format!("glossary-{}", language.code()),
            None => self.id.clone(),
        }
    }

    pub fn target(&self) -> Target {
        let (dest, kind) = if self.kind == DictKind::Reverse {
            let stem = self.id.strip_suffix("-reverse").unwrap_or(&self.id);
            (format!("reverse/{stem}.yirev"), Kind::Dictionary)
        } else {
            match self.glossary_language() {
                Some(_) => (
                    format!("{DOWNLOADED_DIR}/{}.yi", self.stem()),
                    Kind::Glossary,
                ),
                None => (format!("dicts/{}.yi", self.id), Kind::Dictionary),
            }
        };
        let install = if let Some(file) = &self.file {
            let mut fallback_urls = Vec::new();
            if let Some(raw) = self
                .raw_path
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty() && !s.contains("..") && !s.starts_with('/'))
            {
                fallback_urls.push(format!(
                    "https://raw.githubusercontent.com/Peng52050/YiIME/main/{}",
                    raw.trim_start_matches('/')
                ));
            }
            fallback_urls.extend(self.external_urls.iter().cloned());
            Install::DirectFile {
                dest,
                kind,
                file: file.clone(),
                sha256: self.sha256.clone(),
                fallback_urls,
            }
        } else {
            Install::Qjz { dest, kind }
        };
        Target {
            item: Item::Dict(self.id.clone()),
            repo: Repo::Dicts,
            tag: self.tag.clone(),
            install,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reverse_and_extra_dict_targets_match_loader_paths() {
        let rev = DictEntry {
            id: "component-reverse".into(),
            name: "构字部件".into(),
            kind: DictKind::Reverse,
            language: Some("zh".into()),
            version: "1.0.0".into(),
            tag: "assets-core-v1".into(),
            bytes: 0,
            qj_format: 1,
            license: "GPL-3.0-or-later".into(),
            description: String::new(),
            author: Author {
                name: "逸码".into(),
                url: Some("https://github.com/Peng52050/YiIME".into()),
            },
            official: true,
            file: None,
            sha256: None,
            raw_path: None,
            external_urls: Vec::new(),
        };
        assert_eq!(
            rev.target().install,
            Install::Qjz {
                dest: "reverse/component.yirev".into(),
                kind: Kind::Dictionary,
            }
        );
        let general = DictEntry {
            id: "general".into(),
            kind: DictKind::Extra,
            ..rev
        };
        assert_eq!(
            general.target().install,
            Install::Qjz {
                dest: "dicts/general.yi".into(),
                kind: Kind::Dictionary,
            }
        );
    }
}
