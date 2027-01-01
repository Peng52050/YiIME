use serde::{Deserialize, Serialize};
use yiime_core::ReverseSettings;

/// `[reverse_lookup]` 分节：万象式统一多路反查配置（拆字/笔画/形码/拼音反查/Unicode + 双向编码回显）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReverseLookupConfig {
    /// 是否启用多路反查（缺省开；总开关关闭时联动禁用 `?` 问字与 `R/U/N/V` 引导）。
    pub enabled: bool,

    /// 总引导符（默认 `` "`" ``）：修改一处可同步替换拆字/笔画/形码/独立拼音 4 路前缀的基础引导符。
    #[serde(default = "default_master_prefix")]
    pub master_prefix: String,

    /// 是否启用部件拆字 / 构字部件反查（缺省开）。
    #[serde(default = "default_true")]
    pub chaizi_enabled: bool,

    /// 部件拆字 / 构字部件反查前缀（默认 `` "`" ``）。
    pub chaizi_prefix: String,

    /// 是否启用独立笔画反查（缺省开）。
    #[serde(default = "default_true")]
    pub stroke_enabled: bool,

    /// 独立笔画反查前缀（默认 `` "`b" ``）。
    pub stroke_prefix: String,

    /// 是否启用通用形码反查（缺省开）。
    #[serde(default = "default_true")]
    pub shape_enabled: bool,

    /// 通用形码（如 `AEIOUV` 段）反查前缀（默认 `` "`x" ``）。
    pub shape_prefix: String,

    /// 是否启用独立拼音反查（缺省开）。
    #[serde(default = "default_true")]
    pub standalone_pinyin_enabled: bool,

    /// 独立拼音反查前缀（默认 `` "`y" ``，全拼+组字反查）。
    #[serde(default = "default_standalone_pinyin_prefix")]
    pub standalone_pinyin_prefix: String,

    /// 是否启用形码主方案下的临时拼音反查（缺省开）。
    #[serde(default = "default_true")]
    pub pinyin_enabled: bool,

    /// 形码主方案下的临时拼音反查前缀（默认 `"z"`）。
    pub pinyin_prefix: String,

    /// 反查（`z` / `` `y ``）所采用的常用音码方案键（默认 `"pinyin"`，可从用户常用/已启用音码方案中选择，对齐 `WAX.3`）。
    #[serde(default = "default_pinyin_scheme")]
    pub pinyin_scheme: String,

    /// 指定额外加载的 `user/reverse/<name>.ymrev` 共享反查库列表；为空时自动加载。
    pub tables: Vec<String>,

    /// 反查候选中同步回显当前主方案的形码全码 / 辅码（缺省开）。
    pub show_main_code: bool,

    /// 反查候选中同步回显带调拼音（缺省开）。
    pub show_toned_pinyin: bool,
}

fn default_true() -> bool {
    true
}

fn default_master_prefix() -> String {
    "`".to_owned()
}

fn default_standalone_pinyin_prefix() -> String {
    "`y".to_owned()
}

fn default_pinyin_scheme() -> String {
    "pinyin".to_owned()
}

impl Default for ReverseLookupConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            master_prefix: default_master_prefix(),
            chaizi_enabled: true,
            chaizi_prefix: "`".to_owned(),
            stroke_enabled: false,
            stroke_prefix: String::new(),
            shape_enabled: false,
            shape_prefix: String::new(),
            standalone_pinyin_enabled: false,
            standalone_pinyin_prefix: String::new(),
            pinyin_enabled: true,
            pinyin_prefix: "z".to_owned(),
            pinyin_scheme: default_pinyin_scheme(),
            tables: Vec::new(),
            show_main_code: true,
            show_toned_pinyin: true,
        }
    }
}

impl ReverseLookupConfig {
    /// 批量替换 4 路基础引导符（保持各自第二位区分符不变，如 `` `b `` → `\b`）。
    pub fn apply_master_prefix(&mut self, raw: &str) -> Result<String, &'static str> {
        let trimmed = raw.trim();
        let mut chars = trimmed.chars();
        let Some(base) = chars.next() else {
            return Err("empty");
        };
        if chars.next().is_some() || !base.is_ascii_graphic() {
            return Err("invalid");
        }
        let base_str = base.to_string();
        let swap_head = |cur: &str| -> String {
            if cur.trim().is_empty() {
                return String::new();
            }
            match cur.trim().chars().nth(1) {
                Some(tail) => format!("{base_str}{tail}"),
                None => base_str.clone(),
            }
        };
        self.master_prefix = base_str.clone();
        self.chaizi_prefix = base_str.clone();
        self.stroke_prefix = swap_head(&self.stroke_prefix);
        self.shape_prefix = swap_head(&self.shape_prefix);
        self.standalone_pinyin_prefix = swap_head(&self.standalone_pinyin_prefix);
        Ok(base_str)
    }

    pub fn to_core_settings(&self) -> ReverseSettings {
        ReverseSettings {
            enabled: self.enabled,
            chaizi_prefix: if self.chaizi_enabled {
                normalize_prefix(&self.chaizi_prefix)
            } else {
                String::new()
            },
            stroke_prefix: if self.stroke_enabled {
                normalize_prefix(&self.stroke_prefix)
            } else {
                String::new()
            },
            shape_prefix: if self.shape_enabled {
                normalize_prefix(&self.shape_prefix)
            } else {
                String::new()
            },
            standalone_pinyin_prefix: if self.standalone_pinyin_enabled {
                normalize_prefix(&self.standalone_pinyin_prefix)
            } else {
                String::new()
            },
            pinyin_prefix: if self.pinyin_enabled {
                normalize_prefix(&self.pinyin_prefix)
            } else {
                String::new()
            },
            pinyin_scheme: {
                let s = self.pinyin_scheme.trim().to_ascii_lowercase();
                if s.is_empty() { "pinyin".to_owned() } else { s }
            },
            show_main_code: self.show_main_code,
            show_toned_pinyin: self.show_toned_pinyin,
        }
    }
}

fn normalize_prefix(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() || !trimmed.chars().all(|c| c.is_ascii_graphic()) {
        return String::new();
    }
    trimmed.chars().take(2).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reverse_lookup_defaults_match_core() {
        let cfg = ReverseLookupConfig::default();
        let core = cfg.to_core_settings();
        assert!(core.enabled);
        assert_eq!(core.chaizi_prefix, "`");
        assert!(core.stroke_prefix.is_empty());
        assert!(core.shape_prefix.is_empty());
        assert!(core.standalone_pinyin_prefix.is_empty());
        assert_eq!(core.pinyin_prefix, "z");
        assert!(core.show_main_code && core.show_toned_pinyin);

        let mut moved = ReverseLookupConfig::default();
        assert_eq!(moved.apply_master_prefix(r"\"), Ok(r"\".to_owned()));
        assert_eq!(moved.chaizi_prefix, r"\");
        assert!(moved.stroke_prefix.is_empty());
        assert!(moved.shape_prefix.is_empty());
        assert!(moved.standalone_pinyin_prefix.is_empty());
        assert!(moved.apply_master_prefix("ab").is_err());
        assert!(moved.apply_master_prefix(" ").is_err());

        let disabled_single = ReverseLookupConfig {
            chaizi_prefix: "".to_owned(),
            stroke_prefix: "  ".to_owned(),
            ..cfg.clone()
        }
        .to_core_settings();
        assert!(disabled_single.chaizi_prefix.is_empty());
        assert!(disabled_single.stroke_prefix.is_empty());

        let toggled_off = ReverseLookupConfig {
            chaizi_enabled: false,
            shape_enabled: false,
            pinyin_enabled: false,
            stroke_enabled: true,
            stroke_prefix: "`b".to_owned(),
            standalone_pinyin_enabled: true,
            standalone_pinyin_prefix: "`y".to_owned(),
            ..cfg
        };
        let core_off = toggled_off.to_core_settings();
        assert!(core_off.chaizi_prefix.is_empty());
        assert_eq!(core_off.stroke_prefix, "`b");
        assert!(core_off.shape_prefix.is_empty());
        assert_eq!(core_off.standalone_pinyin_prefix, "`y");
        assert!(core_off.pinyin_prefix.is_empty());
        assert_eq!(toggled_off.chaizi_prefix, "`");
    }
}
