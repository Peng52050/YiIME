//! 原生非破坏性主题配色覆写、WCAG 对比度仪与无损 JSONC 定点补丁导出（`WBH.5`）。
//! 覆写文件独立存放于 `user/theme-overrides/<theme_id>.toml`，绝不篡改原始主题包。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use bamboo_slip::Color;
use serde::{Deserialize, Serialize};

use super::Theme;
use super::file::{Adaptive, ColorValue};

/// 智能毛玻璃 Alpha 上限门禁（`<= 236`）。
pub const GLASS_ALPHA_MAX: u8 = 236;

/// WCAG 正文对比度建议阈值。
pub const WCAG_AA_CONTRAST: f32 = 4.5;

/// 单套主题的可视化关键色彩通道覆写表（键如 `surface`、`border`、`text`、`accent`、`highlight`、`highlight_text`）。
/// 使用稀疏差分存储并保留未知顶层键，兼容未来扩展版本。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ThemeColorOverrides {
    pub colors: BTreeMap<String, String>,
    /// 保留未知顶层键，防止保存时丢失前向兼容字段。
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, toml::Value>,
}

impl ThemeColorOverrides {
    pub fn file_path(user_dir: &Path, theme_id: &str) -> PathBuf {
        let safe: String = theme_id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
            .collect();
        user_dir.join("theme-overrides").join(format!(
            "{}.toml",
            if safe.is_empty() { "default" } else { &safe }
        ))
    }

    pub fn load_for_theme(user_dir: &Path, theme_id: &str) -> Self {
        let path = Self::file_path(user_dir, theme_id);
        let Ok(raw) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        toml::from_str(&raw).unwrap_or_default()
    }

    /// 仅保留与 `defaults` 存在差异的颜色键（稀疏差分），同时保留未知顶层键。
    pub fn diff_against(&self, defaults: &BTreeMap<String, String>) -> Self {
        let colors = self
            .colors
            .iter()
            .filter(|(k, v)| match defaults.get(*k) {
                Some(def) => !def.eq_ignore_ascii_case(v),
                None => true,
            })
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        Self {
            colors,
            extra: self.extra.clone(),
        }
    }

    /// 以稀疏差分保存覆写表（剔除与 `defaults` 相同的键），使用原子写 + `.bak`/`.orig` 双备份。
    pub fn save_for_theme_sparse(
        &self,
        user_dir: &Path,
        theme_id: &str,
        defaults: &BTreeMap<String, String>,
    ) -> Result<PathBuf, String> {
        let sparse = self.diff_against(defaults);
        sparse.save_for_theme(user_dir, theme_id)
    }

    /// 原子保存覆写表（临时文件 + `sync_all` + 重命名 + `.bak`/`.orig` 双备份），
    /// 并自动保留磁盘既有文件中的未知顶层键。
    pub fn save_for_theme(&self, user_dir: &Path, theme_id: &str) -> Result<PathBuf, String> {
        let path = Self::file_path(user_dir, theme_id);
        let mut to_save = self.clone();
        if path.exists() {
            let existing = Self::load_for_theme(user_dir, theme_id);
            for (k, v) in existing.extra {
                to_save.extra.entry(k).or_insert(v);
            }
        }
        let body = toml::to_string_pretty(&to_save).map_err(|e| e.to_string())?;
        super::studio::export::atomic_write_with_backups(&path, body.as_bytes())?;
        Ok(path)
    }

    /// 撤销上一次保存（从 `.bak` 恢复并原子写回）。
    pub fn restore_last_backup(user_dir: &Path, theme_id: &str) -> Result<PathBuf, String> {
        let path = Self::file_path(user_dir, theme_id);
        let (bak_path, _) = super::studio::export::backup_paths(&path);
        let bytes = std::fs::read(&bak_path).map_err(|e| e.to_string())?;
        super::studio::export::atomic_write_with_backups(&path, &bytes)?;
        Ok(path)
    }

    /// 恢复用户初始基线（从 `.orig` 恢复并原子写回）。
    pub fn restore_initial_backup(user_dir: &Path, theme_id: &str) -> Result<PathBuf, String> {
        let path = Self::file_path(user_dir, theme_id);
        let (_, orig_path) = super::studio::export::backup_paths(&path);
        let bytes = std::fs::read(&orig_path).map_err(|e| e.to_string())?;
        super::studio::export::atomic_write_with_backups(&path, &bytes)?;
        Ok(path)
    }

    pub fn clear_for_theme(user_dir: &Path, theme_id: &str) -> Result<(), String> {
        let path = Self::file_path(user_dir, theme_id);
        if path.exists() {
            std::fs::remove_file(path).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn set(&mut self, key: impl Into<String>, hex: impl Into<String>) {
        let val = hex.into().trim().to_owned();
        if parse_hex_color(&val).is_some() {
            self.colors.insert(key.into(), val);
        }
    }

    pub fn reset_key(&mut self, key: &str) {
        self.colors.remove(key);
    }

    pub fn is_empty(&self) -> bool {
        self.colors.is_empty()
    }
}

/// 解析 `#rrggbb` 或 `#rrggbbaa` 十六进制色值。
pub fn parse_hex_color(raw: &str) -> Option<Color> {
    let s = raw.trim().strip_prefix('#')?;
    match s.len() {
        6 => {
            let r = u8::from_str_radix(&s[0..2], 16).ok()?;
            let g = u8::from_str_radix(&s[2..4], 16).ok()?;
            let b = u8::from_str_radix(&s[4..6], 16).ok()?;
            Some(Color::rgb(r, g, b))
        }
        8 => {
            let r = u8::from_str_radix(&s[0..2], 16).ok()?;
            let g = u8::from_str_radix(&s[2..4], 16).ok()?;
            let b = u8::from_str_radix(&s[4..6], 16).ok()?;
            let a = u8::from_str_radix(&s[6..8], 16).ok()?;
            Some(Color::rgba(r, g, b, a))
        }
        _ => None,
    }
}

pub fn format_hex_color(c: Color) -> String {
    if c.a == 255 {
        format!("#{:02X}{:02X}{:02X}", c.r, c.g, c.b)
    } else {
        format!("#{:02X}{:02X}{:02X}{:02X}", c.r, c.g, c.b, c.a)
    }
}

/// 智能毛玻璃 Alpha 门禁（`<= 236` 避免底色不透光失效）。
pub fn glass_alpha_ok(surface: Color) -> bool {
    surface.a <= GLASS_ALPHA_MAX
}

fn srgb_luminance(c: Color) -> f32 {
    let lin = |u: u8| {
        let s = f32::from(u) / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)
}

fn composite_over(fg: Color, bg: Color) -> Color {
    let a = f32::from(fg.a) / 255.0;
    let blend = |f: u8, b: u8| {
        (f32::from(f) * a + f32::from(b) * (1.0 - a))
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Color::rgb(blend(fg.r, bg.r), blend(fg.g, bg.g), blend(fg.b, bg.b))
}

/// 计算前景文字在半透明底色叠加「纯黑桌面」与「纯白桌面」两种最坏情形下的最低 WCAG 对比度。
pub fn worst_case_contrast(fg: Color, bg: Color) -> f32 {
    let ratio = |c1: Color, c2: Color| {
        let l1 = srgb_luminance(c1);
        let l2 = srgb_luminance(c2);
        let (hi, lo) = if l1 > l2 { (l1, l2) } else { (l2, l1) };
        (hi + 0.05) / (lo + 0.05)
    };
    let on_black = composite_over(bg, Color::rgb(0, 0, 0));
    let on_white = composite_over(bg, Color::rgb(255, 255, 255));
    ratio(fg, on_black).min(ratio(fg, on_white))
}

/// 实算主题三组关键 WCAG 对比度（`WCE.8`）：`(正文 text/surface, 非高亮辅助 gloss/surface, 高亮 hl_text/hl)`。
pub fn theme_wcag_pairs(theme: &super::Theme, dark: bool) -> (f32, f32, f32) {
    let themed = theme.with_dark(dark);
    let pick = |names: &[&str], fallback: Color| {
        names
            .iter()
            .map(|n| themed.color(&super::file::ColorRef::Variable((*n).to_owned())))
            .find(|c| c.a > 0)
            .unwrap_or(fallback)
    };
    let [surface, hl_fallback, accent, text] = themed.swatch_colors(dark);
    let gloss = pick(&["gloss", "secondary", "faint"], text);
    let text_hl = themed.color(&super::file::ColorRef::Variable("text_hl".to_owned()));
    let (hl_fg, hl_bg) = if text_hl.a > 0 {
        (text_hl, surface)
    } else if matches!(theme.id(), "bocchi" | "dafeiyu" | "miku") {
        (text, surface)
    } else {
        let fg = pick(
            &["hl_text"],
            if dark {
                Color::rgb(16, 20, 24)
            } else {
                Color::rgb(255, 255, 255)
            },
        );
        let bg = if theme.id().starts_with("high-contrast") {
            accent
        } else {
            pick(
                &["hl_bg_mid", "hl_bg_top", "highlight", "accent"],
                hl_fallback,
            )
        };
        (fg, if bg.a == 0 { accent } else { bg })
    };
    (
        worst_case_contrast(text, surface),
        worst_case_contrast(gloss, surface),
        worst_case_contrast(hl_fg, hl_bg),
    )
}

/// 无损 JSONC 定点补丁导出：仅替换 `"variables"` 块内已有颜色字面量值，100% 保留注释、字体栈与组件布局。
pub fn patch_theme_jsonc_variables(raw_jsonc: &str, overrides: &ThemeColorOverrides) -> String {
    if overrides.is_empty() {
        return raw_jsonc.to_owned();
    }
    let mut out = raw_jsonc.to_owned();
    for (name, hex) in &overrides.colors {
        let needle = format!("\"{name}\"");
        let mut search_from = 0;
        while let Some(rel) = out[search_from..].find(&needle) {
            let key_pos = search_from + rel;
            let after_key = key_pos + needle.len();
            let rest = &out[after_key..];
            let ws_len = rest.len() - rest.trim_start().len();
            let after_ws = after_key + ws_len;
            if out.as_bytes().get(after_ws) == Some(&b':') {
                let val_rest = &out[after_ws + 1..];
                let val_ws = val_rest.len() - val_rest.trim_start().len();
                let q_start = after_ws + 1 + val_ws;
                if out.as_bytes().get(q_start) == Some(&b'"')
                    && let Some(q_rel_end) = out[q_start + 1..].find('"')
                {
                    let q_end = q_start + 1 + q_rel_end;
                    if out[q_start + 1..q_end].starts_with('#') {
                        out.replace_range(q_start + 1..q_end, hex);
                        break;
                    }
                }
            }
            search_from = after_key;
        }
    }
    out
}

impl Theme {
    /// 非破坏性应用色彩覆写，返回新 `Theme` 实例（不修改内置或原始主题文件）。
    pub fn with_color_overrides(&self, overrides: &ThemeColorOverrides) -> Theme {
        if overrides.is_empty() {
            return self.clone();
        }
        let mut cloned = self.clone();
        let mut file = (*cloned.file).clone();
        for (name, hex) in &overrides.colors {
            if let Some(color) = parse_hex_color(hex) {
                file.variables
                    .insert(name.clone(), Adaptive::Same(ColorValue(color)));
            }
        }
        cloned.file = std::sync::Arc::new(file);
        cloned.file_rev = super::next_theme_rev();
        cloned
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contrast_and_glass_gate_work_accurately() {
        assert!(worst_case_contrast(Color::rgb(255, 255, 255), Color::rgb(0, 0, 0)) > 20.0);
        assert!(
            worst_case_contrast(Color::rgb(128, 128, 128), Color::rgba(255, 255, 255, 128))
                < WCAG_AA_CONTRAST
        );
        assert!(glass_alpha_ok(Color::rgba(30, 30, 30, 0xD8)));
        assert!(!glass_alpha_ok(Color::rgba(30, 30, 30, 0xFF)));
    }

    #[test]
    fn jsonc_patch_preserves_comments_and_fonts() {
        let raw = r##"{
  // 保留注释
  "fonts": ["Maple Mono", "PingFang SC"],
  "variables": {
    "surface": "#1E222AD8",
    "accent": "#4DA3FF"
  }
}"##;
        let mut ov = ThemeColorOverrides::default();
        ov.set("accent", "#FF6B6B");
        let patched = patch_theme_jsonc_variables(raw, &ov);
        assert!(patched.contains("// 保留注释"));
        assert!(patched.contains("\"Maple Mono\""));
        assert!(patched.contains("\"accent\": \"#FF6B6B\""));
        assert!(patched.contains("\"surface\": \"#1E222AD8\""));
    }

    #[test]
    fn with_color_overrides_updates_variable_without_mutating_original() {
        let base = Theme::default_builtin().clone();
        let orig = base.variable("accent");
        let mut ov = ThemeColorOverrides::default();
        ov.set("accent", "#FF3366");
        let tuned = base.with_color_overrides(&ov);
        assert_eq!(tuned.variable("accent"), Some(Color::rgb(0xFF, 0x33, 0x66)));
        assert_eq!(base.variable("accent"), orig);
    }

    #[test]
    fn sparse_diff_preserves_unknown_top_level_keys_and_dual_backups() {
        let user_dir = std::env::temp_dir().join(format!(
            "yiime-overrides-sparse-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&user_dir);
        let path = ThemeColorOverrides::file_path(&user_dir, "demo");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            &path,
            "future_flag = true\nfuture_ver = 9\n\n[colors]\naccent = \"#112233\"\n",
        )
        .unwrap();

        let mut defaults = BTreeMap::new();
        defaults.insert("surface".to_owned(), "#FFFFFF".to_owned());
        defaults.insert("accent".to_owned(), "#000000".to_owned());

        let mut ov = ThemeColorOverrides::default();
        ov.set("surface", "#ffffff");
        ov.set("accent", "#445566");
        ov.save_for_theme_sparse(&user_dir, "demo", &defaults)
            .unwrap();

        let loaded = ThemeColorOverrides::load_for_theme(&user_dir, "demo");
        assert!(!loaded.colors.contains_key("surface"));
        assert_eq!(
            loaded.colors.get("accent").map(String::as_str),
            Some("#445566")
        );
        assert_eq!(
            loaded.extra.get("future_flag"),
            Some(&toml::Value::Boolean(true))
        );
        assert_eq!(
            loaded.extra.get("future_ver"),
            Some(&toml::Value::Integer(9))
        );

        ov.set("accent", "#778899");
        ov.save_for_theme_sparse(&user_dir, "demo", &defaults)
            .unwrap();
        ThemeColorOverrides::restore_last_backup(&user_dir, "demo").unwrap();
        assert_eq!(
            ThemeColorOverrides::load_for_theme(&user_dir, "demo")
                .colors
                .get("accent")
                .map(String::as_str),
            Some("#445566")
        );
        ThemeColorOverrides::restore_initial_backup(&user_dir, "demo").unwrap();
        assert_eq!(
            ThemeColorOverrides::load_for_theme(&user_dir, "demo")
                .colors
                .get("accent")
                .map(String::as_str),
            Some("#112233")
        );

        let _ = std::fs::remove_dir_all(&user_dir);
    }

    #[test]
    fn wce8_all_builtin_themes_expose_readable_wcag_pairs() {
        for theme in super::super::Theme::builtins() {
            let modes: &[bool] = match theme.locked_dark() {
                Some(d) => {
                    if d {
                        &[true]
                    } else {
                        &[false]
                    }
                }
                None => &[false, true],
            };
            for &dark in modes {
                let (t, g, h) = theme_wcag_pairs(theme, dark);
                assert!(
                    t >= 4.5 && g >= 4.0 && h >= 4.5,
                    "theme {} (dark={dark}) invalid wcag pairs: text={t:.2} gloss={g:.2} hl={h:.2}",
                    theme.id()
                );
            }
        }
    }
}
