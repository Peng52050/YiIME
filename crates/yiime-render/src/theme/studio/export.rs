//! 主题自定义（Theme Studio）语义分组、主题 ID 规范化、空白模板与目录原子落盘（`WBJ.1`）。

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// 返回某个目标文件对应的 `.bak`（上次撤销）与 `.orig`（初始基线）双备份路径。
pub fn backup_paths(path: &Path) -> (PathBuf, PathBuf) {
    let name = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_owned());
    let bak = path.with_file_name(format!("{name}.bak"));
    let orig = path.with_file_name(format!("{name}.orig"));
    (bak, orig)
}

/// 将 `bytes` 原子写入临时文件、`sync_all` 落盘，再原子重命名覆盖目标；
/// 覆盖既有文件前维护 `.orig`（仅首次创建，保留初始基线）与 `.bak`（每次更新，用于撤销上次）双备份。
pub(crate) fn atomic_write_with_backups(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;

    if path.exists() {
        let existing = fs::read(path).map_err(|e| e.to_string())?;
        let (bak_path, orig_path) = backup_paths(path);
        if !orig_path.exists() {
            atomic_replace(&orig_path, &existing)?;
        }
        atomic_replace(&bak_path, &existing)?;
    }

    atomic_replace(path, bytes)
}

fn atomic_replace(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let fname = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_owned());
    let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let tmp_path = parent.join(format!(".{fname}.{pid}.{seq}.tmp"));

    let write_res = (|| -> Result<(), String> {
        let mut file = File::create(&tmp_path).map_err(|e| e.to_string())?;
        file.write_all(bytes).map_err(|e| e.to_string())?;
        file.sync_all().map_err(|e| e.to_string())?;
        drop(file);
        fs::rename(&tmp_path, path).map_err(|e| e.to_string())
    })();

    if write_res.is_err() {
        let _ = fs::remove_file(&tmp_path);
    }
    write_res
}

/// 单组语义色彩通道定义。
#[derive(Debug, Clone, Copy)]
pub struct StudioColorGroup {
    pub id: &'static str,
    pub label_key: &'static str,
    pub vars: &'static [&'static str],
}

/// 6 大标准语义色彩分组（32+ 核心通道，覆盖 HTML 工具 27 通道及 v1.4/v1.5 新增特效色）。
pub const STUDIO_COLOR_GROUPS: &[StudioColorGroup] = &[
    StudioColorGroup {
        id: "common",
        label_key: "appearance.studio_group_common",
        vars: &[
            "hl_text",
            "hl_bg_top",
            "hl_bg_bottom",
            "surface",
            "text",
            "hl_border",
        ],
    },
    StudioColorGroup {
        id: "hl_bg",
        label_key: "appearance.studio_group_hl_bg",
        vars: &[
            "accent",
            "hl_bg_top",
            "hl_bg_bottom",
            "hl_border",
            "hl_shine",
            "hl_glow",
            "hl_indicator",
        ],
    },
    StudioColorGroup {
        id: "hl_text",
        label_key: "appearance.studio_group_hl_text",
        vars: &[
            "hl_text",
            "hl_text_stroke",
            "hl_text_glow",
            "hl_faint",
            "hl_gloss",
            "hl_fresh",
            "hl_cloud",
            "hl_diff",
        ],
    },
    StudioColorGroup {
        id: "normal_text",
        label_key: "appearance.studio_group_normal_text",
        vars: &[
            "text",
            "faint",
            "gloss",
            "fresh",
            "cloud",
            "diff",
            "preedit_typed",
        ],
    },
    StudioColorGroup {
        id: "window",
        label_key: "appearance.studio_group_window",
        vars: &[
            "surface",
            "edge",
            "divider",
            "rim_light",
            "shadow_ambient",
            "shadow_contact",
            "menu_bg",
            "menu_hover",
        ],
    },
    StudioColorGroup {
        id: "status_key",
        label_key: "appearance.studio_group_status_key",
        vars: &["status_accent", "caret_accent", "dim", "key"],
    },
];

/// 判断变量名是否属于 6 大标准分组。
pub fn is_standard_color_var(name: &str) -> bool {
    STUDIO_COLOR_GROUPS
        .iter()
        .any(|group| group.vars.contains(&name))
}

/// 将任意主题名称规范化为安全的主题 slug ID（ASCII 小写字母/数字/短横线/下划线）。
pub fn slugify_theme_id(raw: &str) -> String {
    let mut slug = String::new();
    let mut prev_dash = false;
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if matches!(ch, '-' | '_') {
            if !slug.is_empty() && !prev_dash {
                slug.push(ch);
                prev_dash = ch == '-';
            }
        } else if ch.is_whitespace() && !slug.is_empty() && !prev_dash {
            slug.push('-');
            prev_dash = true;
        }
    }
    let trimmed = slug.trim_matches(['-', '_']).to_owned();
    let candidate = if trimmed.is_empty() {
        "custom-theme".to_owned()
    } else {
        trimmed
    };
    if matches!(candidate.as_str(), "system" | "light" | "dark") {
        format!("{candidate}-custom")
    } else {
        candidate
    }
}

/// 生成一套完整、可独立加载的空白标准主题 JSONC（继承 `yima` 组件骨架并完整写出可调色槽）。
pub fn blank_theme_jsonc(slug: &str, name: &str) -> String {
    let safe_id = slugify_theme_id(slug);
    let safe_name = if name.trim().is_empty() {
        safe_id.as_str()
    } else {
        name.trim()
    };
    let mut json = serde_json::json!({
        "schema": 1,
        "extends": "yima",
        "meta": {
            "id": safe_id,
            "name": safe_name,
            "author": "YiIME Studio",
            "license": "GPL-3.0-or-later"
        },
        "variables": {
            "text": { "light": "#000000d8", "dark": "#ffffffd8" },
            "gloss": { "light": "#000000ad", "dark": "#ffffffba" },
            "faint": { "light": "#0000008c", "dark": "#ffffff8c" },
            "fresh": { "light": "#b55d00", "dark": "#ff9230" },
            "cloud": { "light": "#00818a", "dark": "#00d2e0" },
            "status_accent": { "light": "#00818a", "dark": "#00d2e0" },
            "caret_accent": { "light": "#00818a", "dark": "#00d2e0" },
            "diff": { "light": "#d63941", "dark": "#ff6b6b" },
            "surface": { "light": "#ffffff", "dark": "#1e1e1e" },
            "edge": { "light": "#c6d1c2", "dark": "#ffffff28" },
            "rim_light": { "light": "#ffffffc0", "dark": "#ffffff18" },
            "shadow_ambient": { "light": "#00000024", "dark": "#00000066" },
            "shadow_contact": { "light": "#00000018", "dark": "#00000044" },
            "accent": { "light": "#2d6f15", "dark": "#3f7d40" },
            "hl_bg_top": { "light": "#e9f6dc", "dark": "#2a4c2b" },
            "hl_bg_bottom": { "light": "#dcf0c8", "dark": "#203d21" },
            "hl_border": { "light": "#528a26", "dark": "#5ec462cc" },
            "hl_shine": { "light": "#ffffffd0", "dark": "#a6f59e30" },
            "hl_glow": { "light": "#528a2630", "dark": "#5ec46244" },
            "hl_indicator": { "light": "#2d6f15", "dark": "#96f08e" },
            "preedit_typed": { "light": "#1e3b17", "dark": "#d7e8d6" },
            "menu_bg": { "light": "#ffffff", "dark": "#1e1e1e" },
            "menu_hover": { "light": "#edf5e6", "dark": "#2b362b" },
            "key": { "light": "#0000000d", "dark": "#ffffff14" },
            "dim": { "light": "#0000002e", "dark": "#ffffff2e" },
            "divider": { "light": "#0000001a", "dark": "#ffffff22" },
            "hl_text": { "light": "#0c2c04", "dark": "#a6f59e" },
            "hl_text_stroke": { "light": "#ffffffa0", "dark": "#102111b8" },
            "hl_text_glow": { "light": "#ffffff99", "dark": "#a6f59e38" },
            "hl_gloss": { "light": "#18460b", "dark": "#d8f5d5" },
            "hl_faint": { "light": "#235415", "dark": "#c2ecc0" },
            "hl_fresh": { "light": "#8a4200", "dark": "#ffd8a8" },
            "hl_cloud": { "light": "#005e66", "dark": "#9ff4ff" },
            "hl_diff": { "light": "#a80d22", "dark": "#ffc8c4" }
        },
        "text": {
            "gamma": { "light": 0.85, "dark": 0.75 },
            "styles": {
                "candidate": { "size": 18.0, "line_height": 23.0 },
                "annotation": { "size": 13.5, "line_height": 18.0 },
                "index": { "size": 14.5, "line_height": 19.0 }
            }
        }
    });
    if let Some(obj) = json.as_object_mut() {
        obj.insert("squeeze_highlight".to_owned(), serde_json::json!(false));
        obj.insert("cells_vertical".to_owned(), serde_json::json!(false));
    }
    let body = serde_json::to_string_pretty(&json).unwrap_or_default();
    format!("// YiIME Theme Studio 生成的标准主题定义\n{body}\n")
}

/// 将主题 JSONC 原子写入 `<themes_dir>/<slug>/theme.json`（含 `sync_all` 与 `.bak`/`.orig` 双备份），
/// 并可选拷贝附加字体或贴图文件。
pub fn save_user_theme_dir(
    themes_dir: &Path,
    slug: &str,
    theme_jsonc: &str,
    extra_assets: &[(&str, &[u8])],
) -> Result<PathBuf, String> {
    let safe = slugify_theme_id(slug);
    let target_dir = themes_dir.join(&safe);
    fs::create_dir_all(&target_dir).map_err(|e| e.to_string())?;

    let final_path = target_dir.join("theme.json");
    atomic_write_with_backups(&final_path, theme_jsonc.as_bytes())?;

    for (rel, bytes) in extra_assets {
        let rel_path = Path::new(rel);
        if rel_path.is_absolute()
            || rel_path
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            return Err(format!("invalid asset relative path: {rel}"));
        }
        let dest = target_dir.join(rel_path);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        atomic_write_with_backups(&dest, bytes)?;
    }

    Ok(target_dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugify_normalizes_and_avoids_reserved_ids() {
        assert_eq!(slugify_theme_id("My Cool Theme!"), "my-cool-theme");
        assert_eq!(slugify_theme_id("light"), "light-custom");
        assert_eq!(slugify_theme_id("   "), "custom-theme");
    }

    #[test]
    fn blank_template_parses_into_valid_theme() {
        let raw = blank_theme_jsonc("studio-test", "测试主题");
        let theme = crate::Theme::from_json(&raw, false).expect("blank template should compile");
        assert_eq!(theme.id(), "studio-test");
        assert_eq!(theme.name(), "测试主题");
    }

    #[test]
    fn save_user_theme_dir_writes_atomically_with_bak_and_orig_backups() {
        let base =
            std::env::temp_dir().join(format!("yiime-export-backup-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let dir = save_user_theme_dir(&base, "demo", "v1", &[]).unwrap();
        let tf = dir.join("theme.json");
        let (bak, orig) = backup_paths(&tf);
        assert_eq!(fs::read_to_string(&tf).unwrap(), "v1");
        assert!(!bak.exists());
        assert!(!orig.exists());

        save_user_theme_dir(&base, "demo", "v2", &[]).unwrap();
        assert_eq!(fs::read_to_string(&tf).unwrap(), "v2");
        assert_eq!(fs::read_to_string(&bak).unwrap(), "v1");
        assert_eq!(fs::read_to_string(&orig).unwrap(), "v1");

        save_user_theme_dir(&base, "demo", "v3", &[]).unwrap();
        assert_eq!(fs::read_to_string(&tf).unwrap(), "v3");
        assert_eq!(fs::read_to_string(&bak).unwrap(), "v2");
        assert_eq!(fs::read_to_string(&orig).unwrap(), "v1");

        let _ = fs::remove_dir_all(&base);
    }
}
