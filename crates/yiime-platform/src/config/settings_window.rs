//! 设置窗口玻璃态材质与色调配置类型（`[general]` 下，对齐 `WBZ.2`）。

use serde::{Deserialize, Serialize};

pub const MIN_SETTINGS_OPACITY: u8 = 35;
pub const MAX_SETTINGS_OPACITY: u8 = 100;
pub const DEFAULT_SETTINGS_OPACITY: u8 = 78;
pub const DEFAULT_SETTINGS_OPACITY_DARK: u8 = 76;
pub const DEFAULT_SETTINGS_OPACITY_LIGHT: u8 = 84;

/// 设置窗口背景材质（`[general] settings_backdrop`）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SettingsBackdrop {
    /// 亚克力毛玻璃（默认推荐）。
    #[default]
    Acrylic,
    /// 云母柔光。
    Mica,
    /// 纯透琉璃（无系统材质依赖）。
    Translucent,
    /// 经典实心（高对比度与 RDP 自动回退）。
    Solid,
}

impl SettingsBackdrop {
    pub const ALL: [Self; 4] = [Self::Acrylic, Self::Mica, Self::Translucent, Self::Solid];

    pub const fn key(self) -> &'static str {
        match self {
            Self::Acrylic => "acrylic",
            Self::Mica => "mica",
            Self::Translucent => "translucent",
            Self::Solid => "solid",
        }
    }

    pub fn from_key(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "mica" => Self::Mica,
            "translucent" => Self::Translucent,
            "solid" => Self::Solid,
            _ => Self::Acrylic,
        }
    }
}

/// 设置窗口色调（`[general] settings_tint`）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SettingsTint {
    /// 竹青翡翠玻璃（默认）。
    #[default]
    JadeGlass,
    /// 跟随系统强调色。
    SystemAccent,
}

impl SettingsTint {
    pub const ALL: [Self; 2] = [Self::JadeGlass, Self::SystemAccent];

    pub const fn key(self) -> &'static str {
        match self {
            Self::JadeGlass => "jade_glass",
            Self::SystemAccent => "system_accent",
        }
    }

    pub fn from_key(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "system_accent" | "accent" => Self::SystemAccent,
            _ => Self::JadeGlass,
        }
    }
}

/// 给定深浅主题下的默认设置窗不透明度（深色 `76%` / 浅色 `84%`）。
pub const fn settings_opacity_default_for(dark: bool) -> u8 {
    if dark {
        DEFAULT_SETTINGS_OPACITY_DARK
    } else {
        DEFAULT_SETTINGS_OPACITY_LIGHT
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backdrop_and_tint_roundtrip_with_safe_fallbacks() {
        for mode in SettingsBackdrop::ALL {
            assert_eq!(SettingsBackdrop::from_key(mode.key()), mode);
        }
        assert_eq!(
            SettingsBackdrop::from_key("unknown"),
            SettingsBackdrop::Acrylic
        );
        for tint in SettingsTint::ALL {
            assert_eq!(SettingsTint::from_key(tint.key()), tint);
        }
        assert_eq!(SettingsTint::from_key("unknown"), SettingsTint::JadeGlass);
        assert_eq!(settings_opacity_default_for(true), 76);
        assert_eq!(settings_opacity_default_for(false), 84);
    }
}
