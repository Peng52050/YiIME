//! `[transient_popup]` 独立鼠标旁双切换提示配置（对齐 `05/05` / `WBY.5`）。
//!
//! 彻底与 `status_bar.enabled`（常驻悬浮状态条）解耦。

use serde::{Deserialize, Serialize};

pub const DEFAULT_ICON_DURATION_MS: u32 = 800;
pub const DEFAULT_SCHEME_DURATION_MS: u32 = 1800;

fn default_true() -> bool {
    true
}

fn default_icon_duration_ms() -> u32 {
    DEFAULT_ICON_DURATION_MS
}

fn default_scheme_duration_ms() -> u32 {
    DEFAULT_SCHEME_DURATION_MS
}

/// 瞬态切换提示显示位置。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ToastPosition {
    /// 鼠标旁（默认）。
    #[default]
    Cursor,
    /// 输入光标旁。
    Caret,
}

impl ToastPosition {
    pub const ALL: [Self; 2] = [Self::Cursor, Self::Caret];

    pub const fn key(self) -> &'static str {
        match self {
            Self::Cursor => "cursor",
            Self::Caret => "caret",
        }
    }

    pub fn from_key(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "caret" => Self::Caret,
            _ => Self::Cursor,
        }
    }
}

/// 瞬态中英文图标风格。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PopupIconStyle {
    /// 原始图标（默认）。
    #[default]
    Original,
    /// 随主题着色。
    ThemeTint,
    /// 主题文字。
    ThemeText,
}

impl PopupIconStyle {
    pub const ALL: [Self; 3] = [Self::Original, Self::ThemeTint, Self::ThemeText];

    pub const fn key(self) -> &'static str {
        match self {
            Self::Original => "original",
            Self::ThemeTint => "theme_tint",
            Self::ThemeText => "theme_text",
        }
    }

    pub fn from_key(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "theme_tint" => Self::ThemeTint,
            "theme_text" => Self::ThemeText,
            _ => Self::Original,
        }
    }
}

/// `[transient_popup]` 独立配置节。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TransientPopupConfig {
    /// 切换中英文时显示瞬态图标（默认开）。
    #[serde(default = "default_true")]
    pub show_mode_icon: bool,
    /// 切换方案时显示方案名称与类型胶囊（默认开）。
    #[serde(default = "default_true")]
    pub show_scheme_toast: bool,
    /// 中英文图标显示时长（毫秒，默认 800）。
    #[serde(default = "default_icon_duration_ms")]
    pub icon_duration_ms: u32,
    /// 方案提示胶囊显示时长（毫秒，默认 1800）。
    #[serde(default = "default_scheme_duration_ms")]
    pub scheme_duration_ms: u32,
    /// 提示显示位置（鼠标旁 / 输入光标旁）。
    #[serde(default)]
    pub toast_position: ToastPosition,
    /// 图标样式（原始图标 / 随主题着色 / 主题文字）。
    #[serde(default)]
    pub icon_style: PopupIconStyle,
    /// 减少动画。
    #[serde(default)]
    pub reduce_motion: bool,
}

impl Default for TransientPopupConfig {
    fn default() -> Self {
        Self {
            show_mode_icon: true,
            show_scheme_toast: true,
            icon_duration_ms: DEFAULT_ICON_DURATION_MS,
            scheme_duration_ms: DEFAULT_SCHEME_DURATION_MS,
            toast_position: ToastPosition::Cursor,
            icon_style: PopupIconStyle::Original,
            reduce_motion: false,
        }
    }
}

impl TransientPopupConfig {
    pub fn clamped_icon_duration_ms(&self) -> u32 {
        self.icon_duration_ms.clamp(200, 5000)
    }

    pub fn clamped_scheme_duration_ms(&self) -> u32 {
        self.scheme_duration_ms.clamp(400, 8000)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_toml_roundtrip() {
        let def = TransientPopupConfig::default();
        assert!(def.show_mode_icon);
        assert!(def.show_scheme_toast);
        assert_eq!(def.icon_duration_ms, 800);
        assert_eq!(def.scheme_duration_ms, 1800);
        assert_eq!(def.toast_position, ToastPosition::Cursor);
        assert_eq!(def.icon_style, PopupIconStyle::Original);
        assert!(!def.reduce_motion);

        let raw = r#"
show_mode_icon = true
show_scheme_toast = false
icon_duration_ms = 50
scheme_duration_ms = 99999
toast_position = "caret"
icon_style = "theme_tint"
reduce_motion = true
"#;
        let parsed: TransientPopupConfig = toml::from_str(raw).unwrap();
        assert_eq!(parsed.clamped_icon_duration_ms(), 200);
        assert_eq!(parsed.clamped_scheme_duration_ms(), 8000);
        assert_eq!(parsed.toast_position, ToastPosition::Caret);
        assert_eq!(parsed.icon_style, PopupIconStyle::ThemeTint);
        assert!(parsed.reduce_motion);
    }
}
