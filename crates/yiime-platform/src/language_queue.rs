//! 有序多语言输入队列（`zh-Hans` / `en` / `zh-Hant` / `yue` / `vi`）：
//! 支撑轻按 `Shift` 在勾选的语言间有序轮换，并为每种语言独立记忆上次使用的输入方案。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// 支持的输入语言标识。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum InputLanguage {
    ZhHans,
    En,
    ZhHant,
    Yue,
    Vi,
}

impl InputLanguage {
    pub const ALL: [Self; 5] = [
        Self::ZhHans,
        Self::En,
        Self::ZhHant,
        Self::Yue,
        Self::Vi,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::ZhHans => "zh-Hans",
            Self::En => "en",
            Self::ZhHant => "zh-Hant",
            Self::Yue => "yue",
            Self::Vi => "vi",
        }
    }

    pub fn default_badge(self) -> &'static str {
        match self {
            Self::ZhHans => "中",
            Self::En => "EN",
            Self::ZhHant => "繁",
            Self::Yue => "粵",
            Self::Vi => "VI",
        }
    }
}

/// 繁體字形与地区惯用词变体。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HantVariant {
    #[default]
    Taiwan,
    HongKong,
}

/// 语言队列配置：勾选顺序决定轻按 `Shift` 轮换顺序。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LanguageQueue {
    /// 按轮换顺序排列的已勾选语言（至少保留 1 项）。
    pub enabled: Vec<InputLanguage>,
    /// 每种语言记住的上次使用方案 ID。
    pub last_scheme: BTreeMap<String, String>,
    /// 繁體字形变体。
    pub hant_variant: HantVariant,
}

impl Default for LanguageQueue {
    fn default() -> Self {
        Self {
            enabled: vec![InputLanguage::ZhHans, InputLanguage::En],
            last_scheme: BTreeMap::new(),
            hant_variant: HantVariant::default(),
        }
    }
}

impl LanguageQueue {
    /// 计算轻按 `Shift` 后的下一个语言（按勾选顺序循环）。
    pub fn next_after(&self, current: InputLanguage) -> InputLanguage {
        if self.enabled.is_empty() {
            return current;
        }
        match self.enabled.iter().position(|&l| l == current) {
            Some(idx) => self.enabled[(idx + 1) % self.enabled.len()],
            None => self.enabled[0],
        }
    }

    /// 拖动调整语言顺序（`from` → `to`）。
    pub fn reorder(&mut self, from: usize, to: usize) {
        if from >= self.enabled.len() || to >= self.enabled.len() || from == to {
            return;
        }
        let item = self.enabled.remove(from);
        self.enabled.insert(to, item);
    }

    /// 记住某语言当前使用的方案。
    pub fn remember_scheme(&mut self, lang: InputLanguage, scheme_id: impl Into<String>) {
        self.last_scheme.insert(lang.key().to_owned(), scheme_id.into());
    }

    pub fn remembered_scheme(&self, lang: InputLanguage) -> Option<&str> {
        self.last_scheme.get(lang.key()).map(String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cycles_languages_in_user_order_and_remembers_schemes() {
        let mut q = LanguageQueue {
            enabled: vec![
                InputLanguage::ZhHans,
                InputLanguage::ZhHant,
                InputLanguage::Yue,
                InputLanguage::En,
            ],
            ..Default::default()
        };
        assert_eq!(q.next_after(InputLanguage::ZhHans), InputLanguage::ZhHant);
        assert_eq!(q.next_after(InputLanguage::En), InputLanguage::ZhHans);
        q.reorder(3, 0);
        assert_eq!(q.enabled[0], InputLanguage::En);
        assert_eq!(q.next_after(InputLanguage::En), InputLanguage::ZhHans);
        q.remember_scheme(InputLanguage::ZhHant, "zhuyin");
        assert_eq!(q.remembered_scheme(InputLanguage::ZhHant), Some("zhuyin"));
    }
}
