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
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ThemeColorOverrides {
    pub colors: BTreeMap<String, String>,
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

    pub fn save_for_theme(&self, user_dir: &Path, theme_id: &str) -> Result<PathBuf, String> {
        let path = Self::file_path(user_dir, theme_id);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let body = toml::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(&path, body).map_err(|e| e.to_string())?;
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
}
