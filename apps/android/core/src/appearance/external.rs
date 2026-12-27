//! 外部主题包导入与校验、用户色彩覆写（`ThemeColorOverrides`）持久化及密度预设（`DensityPreset::UltraCompact`）。
//! 均采用纯 JSON 存储在 `user/themes/` 与 `user/theme-overrides/`，不引入额外 TOML/ZIP crate 依赖。

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use yiime_render::{DensityPreset, Theme, ThemeColorOverrides};

use super::ThemeEntry;

/// 外部主题包最多允许的条目数与解压总大小上限（16 MiB），防御 zip bomb。
pub const MAX_THEME_ZIP_ENTRIES: usize = 128;
pub const MAX_THEME_ZIP_TOTAL_BYTES: u64 = 16 * 1024 * 1024;
pub const MAX_THEME_JSON_BYTES: usize = 2 * 1024 * 1024;

/// 校验并归一化主题 id（仅允许 ASCII 字母/数字/`-`/`_`）。
pub fn sanitize_theme_id(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 64 {
        return Err("主题标识长度需在 1～64 之间".to_owned());
    }
    if trimmed.contains("..")
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err("主题标识只能包含字母、数字、下划线或连字符".to_owned());
    }
    Ok(trimmed.to_ascii_lowercase())
}

/// 将字符串解析为渲染密度预设（`comfortable` / `compact` / `ultra_compact`）。
pub fn parse_density(raw: &str) -> DensityPreset {
    match raw.trim().to_ascii_lowercase().as_str() {
        "compact" => DensityPreset::Compact,
        "ultra_compact" | "ultracompact" | "ultra" => DensityPreset::UltraCompact,
        _ => DensityPreset::Comfortable,
    }
}

/// 校验外部 `.zip` 主题包的条目路径与解压大小，拒绝路径穿越、绝对路径、反斜杠、空字节与炸弹。
/// 通过时返回包内 `theme.json` 的相对条目路径。
pub fn validate_theme_zip_entries(entries: &[(String, u64)]) -> Result<String, String> {
    if entries.is_empty() {
        return Err("主题包为空".to_owned());
    }
    if entries.len() > MAX_THEME_ZIP_ENTRIES {
        return Err("主题包文件数量超过上限".to_owned());
    }
    let mut total = 0u64;
    let mut theme_json = None;
    for (name, size) in entries {
        if name.is_empty() || name.contains('\0') || name.contains('\\') {
            return Err(format!("非法主题包路径：{name}"));
        }
        if name.starts_with('/') || name.contains(':') {
            return Err(format!("拒绝绝对路径或盘符：{name}"));
        }
        let path = Path::new(name);
        for component in path.components() {
            match component {
                Component::Normal(_) => {}
                Component::CurDir => {}
                Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                    return Err(format!("拒绝路径穿越条目：{name}"));
                }
            }
        }
        total = total
            .checked_add(*size)
            .ok_or_else(|| "主题包体积溢出".to_owned())?;
        if total > MAX_THEME_ZIP_TOTAL_BYTES {
            return Err("主题包解压总大小超过 16 MiB 上限".to_owned());
        }
        let file_name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        if file_name.eq_ignore_ascii_case("theme.json") {
            let depth = path.components().count();
            if depth <= 2 && theme_json.is_none() {
                theme_json = Some(name.clone());
            }
        }
    }
    theme_json.ok_or_else(|| "主题包缺少 theme.json".to_owned())
}

/// 外部主题目录：`user/themes/`。
pub fn user_themes_dir(user_dir: &Path) -> PathBuf {
    user_dir.join("themes")
}

/// 校验并保存外部 `theme.json` 至 `user/themes/<safe_id>/theme.json`。
pub fn import_theme_json(user_dir: &Path, id: &str, json: &str) -> Result<ThemeEntry, String> {
    if json.len() > MAX_THEME_JSON_BYTES {
        return Err("theme.json 超过 2 MiB 上限".to_owned());
    }
    let parsed = Theme::from_json(json, false).map_err(|e| format!("主题解析失败：{e}"))?;
    let candidate_id = if id.trim().is_empty() {
        parsed.id()
    } else {
        id
    };
    let safe_id = sanitize_theme_id(candidate_id)?;
    let dir = user_themes_dir(user_dir).join(&safe_id);
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建主题目录失败：{e}"))?;
    std::fs::write(dir.join("theme.json"), json).map_err(|e| format!("保存主题失败：{e}"))?;
    Ok(ThemeEntry::new(&parsed))
}

/// 列出内置主题 + 用户导入主题（按 id 去重）。
pub fn themes_with_user(user_dir: &Path) -> Vec<ThemeEntry> {
    let mut list: Vec<ThemeEntry> = Theme::builtins().iter().map(ThemeEntry::new).collect();
    let Ok(rd) = std::fs::read_dir(user_themes_dir(user_dir)) else {
        return list;
    };
    let mut custom_ids: Vec<PathBuf> = rd
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    custom_ids.sort();
    for dir in custom_ids {
        let json_path = dir.join("theme.json");
        let Ok(raw) = std::fs::read_to_string(&json_path) else {
            continue;
        };
        let Ok(theme) = Theme::from_json(&raw, false) else {
            continue;
        };
        let entry = ThemeEntry::new(&theme);
        if !list.iter().any(|existing| existing.id == entry.id) {
            list.push(entry);
        }
    }
    list
}

/// 先查用户导入主题，再查内置主题，兜底缺省主题。
pub fn resolve_theme(user_dir: Option<&Path>, id: &str, dark: bool) -> Theme {
    if let Some(user_dir) = user_dir
        && let Ok(safe_id) = sanitize_theme_id(id)
    {
        let json_path = user_themes_dir(user_dir).join(safe_id).join("theme.json");
        if let Ok(raw) = std::fs::read_to_string(json_path)
            && let Ok(theme) = Theme::from_json(&raw, dark)
        {
            return theme;
        }
    }
    Theme::builtin(id, dark).unwrap_or_else(|| {
        tracing::warn!(id, "没有这个主题，用缺省主题");
        Theme::light().with_dark(dark)
    })
}

/// 面向 JNI 的 `ThemeColorOverrides` JSON 载体。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThemeOverridesJson {
    #[serde(default)]
    pub colors: BTreeMap<String, String>,
}

impl ThemeOverridesJson {
    pub fn to_render(&self) -> ThemeColorOverrides {
        let mut overrides = ThemeColorOverrides::default();
        for (key, value) in &self.colors {
            overrides.set(key.clone(), value.clone());
        }
        overrides
    }
}

/// 色彩覆写文件路径：`user/theme-overrides/<safe_id>.json`。
pub fn overrides_path(user_dir: &Path, theme_id: &str) -> PathBuf {
    let safe = sanitize_theme_id(theme_id).unwrap_or_else(|_| "default".to_owned());
    user_dir
        .join("theme-overrides")
        .join(format!("{safe}.json"))
}

pub fn load_overrides(user_dir: &Path, theme_id: &str) -> ThemeOverridesJson {
    let Ok(raw) = std::fs::read_to_string(overrides_path(user_dir, theme_id)) else {
        return ThemeOverridesJson::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn save_overrides(
    user_dir: &Path,
    theme_id: &str,
    json: &str,
) -> Result<ThemeOverridesJson, String> {
    let parsed: ThemeOverridesJson =
        serde_json::from_str(json).map_err(|e| format!("配色覆写 JSON 无效：{e}"))?;
    let path = overrides_path(user_dir, theme_id);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("创建配色覆写目录失败：{e}"))?;
    }
    let tmp = path.with_extension("json.tmp");
    let body = serde_json::to_string_pretty(&parsed).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, body).map_err(|e| format!("写入配色覆写失败：{e}"))?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("提交配色覆写失败：{e}"))?;
    Ok(parsed)
}

pub fn clear_overrides(user_dir: &Path, theme_id: &str) -> Result<(), String> {
    let path = overrides_path(user_dir, theme_id);
    if path.exists() {
        std::fs::remove_file(path).map_err(|e| format!("清除配色覆写失败：{e}"))?;
    }
    Ok(())
}

/// 将用户主题 + 色彩覆写 + 密度预设组合到最终 [`Theme`]。
pub fn apply_appearance_layers(
    base: Theme,
    density: DensityPreset,
    overrides: &ThemeColorOverrides,
) -> Theme {
    base.with_color_overrides(overrides).with_density(density)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("yiime-android-theme-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn zip_validator_blocks_traversal_and_bombs() {
        assert!(validate_theme_zip_entries(&[("../theme.json".to_owned(), 10)]).is_err());
        assert!(validate_theme_zip_entries(&[("/etc/passwd".to_owned(), 10)]).is_err());
        assert!(validate_theme_zip_entries(&[("sub\\theme.json".to_owned(), 10)]).is_err());
        assert!(validate_theme_zip_entries(&[("C:/theme.json".to_owned(), 10)]).is_err());
        assert!(
            validate_theme_zip_entries(&[("theme.json".to_owned(), MAX_THEME_ZIP_TOTAL_BYTES + 1)])
                .is_err()
        );
        assert!(validate_theme_zip_entries(&[("assets/bg.png".to_owned(), 10)]).is_err());
        assert_eq!(
            validate_theme_zip_entries(&[
                ("pack/theme.json".to_owned(), 120),
                ("pack/bg.png".to_owned(), 500),
            ])
            .unwrap(),
            "pack/theme.json"
        );
    }

    #[test]
    fn density_ultra_compact_and_overrides_apply() {
        let user = temp_dir("overrides");
        assert_eq!(parse_density("ultra_compact"), DensityPreset::UltraCompact);
        assert_eq!(parse_density("compact"), DensityPreset::Compact);
        assert_eq!(parse_density("unknown"), DensityPreset::Comfortable);

        let saved = save_overrides(&user, "yima", r##"{"colors":{"accent":"#FF5500"}}"##).unwrap();
        assert_eq!(
            saved.colors.get("accent").map(String::as_str),
            Some("#FF5500")
        );
        let loaded = load_overrides(&user, "yima");
        assert_eq!(loaded, saved);

        let theme = apply_appearance_layers(
            Theme::light(),
            DensityPreset::UltraCompact,
            &loaded.to_render(),
        );
        assert_eq!(theme.density(), DensityPreset::UltraCompact);
        assert!(theme.density().is_ultra());

        clear_overrides(&user, "yima").unwrap();
        assert!(load_overrides(&user, "yima").colors.is_empty());
    }
}
