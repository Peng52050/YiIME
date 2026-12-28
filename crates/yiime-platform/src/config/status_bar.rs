use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// 悬浮状态条首格显示风格。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BadgeStyle {
    /// 极简短标（如 `逸`、`易`、`奕`、`EN`）。
    #[default]
    Minimal,
    /// 语言与方案组合（如 `中 · 逸`）。
    Combined,
}

/// 悬浮状态条首格「中/英」图标模式（默认 `Off` 保留主题矢量文字；`Tint` 为 Alpha 蒙版随主题着色；`Original` 为原色翠绿 PNG）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StatusModeIcon {
    #[default]
    Off,
    Tint,
    Original,
}

impl StatusModeIcon {
    pub const ALL: [Self; 3] = [Self::Off, Self::Tint, Self::Original];

    pub const fn key(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Tint => "tint",
            Self::Original => "original",
        }
    }
}

/// `[status_bar]` 分节：桌面上常驻、可拖动的悬浮状态条（显示当前中 / 英，可选双拼方案与自定义关键字）。
/// 与任务栏的中 / 英指示器（语言栏按钮）并存，各是一条。位置记在这里，重启后回到原处。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct StatusBarConfig {
    /// 是否显示悬浮状态条。缺省关。
    pub enabled: bool,

    /// 记住的屏幕横坐标（内容左上角物理像素）；没拖动过为 `None`，首次按屏幕右下角摆放。
    pub x: Option<i32>,

    /// 记住的屏幕纵坐标（内容左上角物理像素）。
    pub y: Option<i32>,

    /// 大小（百分比，60–150），见 [`Self::size`]。与候选字号无关。
    pub size: u8,

    /// 首格显示风格：极简短标或语言+方案组合。
    pub badge_style: BadgeStyle,

    /// 首格「中/英」图标模式（`off` 文字 / `tint` Alpha 蒙版随主题着色 / `original` 原始翠绿图标）。
    #[serde(default)]
    pub mode_icon: StatusModeIcon,

    /// 是否在系统任务栏通知区显示可交互的独立「逸」字主控图标（方案 2，缺省关；开启时按需懒创建，关闭时零句柄零内存占用）。
    #[serde(default)]
    pub tray_icon: bool,

    /// 是否在系统任务栏中/英模式按钮上动态显示当前方案 1 字短标（方案 1，缺省关；保持预烘焙「中/英」掩码零 GDI 开销）。
    #[serde(default)]
    pub taskbar_scheme_badge: bool,

    /// 是否在切换中英、标点、简繁时于光标旁轻闪 1 秒极简语义气泡（`WBH.3`，缺省关）。
    #[serde(default)]
    pub transient_mode_bubble: bool,

    /// 自定义状态关键字覆盖表（优先级最高）：键如 `"en"` / `"zh_hans"` / `"zh_hant"` / `"yue"` / `"scheme:xiaohe"`。
    /// 支持 1–4 个字符（中文、英文如 `EN`、符号或 Emoji）。
    pub badges: BTreeMap<String, String>,
}

impl Default for StatusBarConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            x: None,
            y: None,
            size: 100,
            badge_style: BadgeStyle::default(),
            mode_icon: StatusModeIcon::default(),
            tray_icon: false,
            taskbar_scheme_badge: false,
            transient_mode_bubble: false,
            badges: BTreeMap::new(),
        }
    }
}

impl StatusBarConfig {
    /// 缩放倍数，写出范围的收到 60%–150%。
    pub fn size(&self) -> f32 {
        f32::from(self.size.clamp(60, 150)) / 100.0
    }

    /// 裁剪自定义状态关键字（去首尾空白，最多保留 4 个 Unicode 字符）。
    pub fn clamp_badge(raw: &str) -> Option<String> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return None;
        }
        Some(trimmed.chars().take(4).collect())
    }

    /// 按三级优先级解析状态条关键字：`[status_bar.badges]` > `scheme.toml` `badge` > 默认短标。
    pub fn resolve_badge(
        &self,
        lang_key: &str,
        scheme_id: Option<&str>,
        scheme_toml_badge: Option<&str>,
        fallback: &str,
    ) -> String {
        if let Some(id) = scheme_id {
            let key = format!("scheme:{id}");
            if let Some(custom) = self.badges.get(&key).and_then(|v| Self::clamp_badge(v)) {
                return custom;
            }
        }
        if let Some(custom) = self.badges.get(lang_key).and_then(|v| Self::clamp_badge(v)) {
            return custom;
        }
        if let Some(from_scheme) = scheme_toml_badge.and_then(Self::clamp_badge) {
            return from_scheme;
        }
        fallback.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_icon_defaults_off_and_roundtrips_toml() {
        let def = StatusBarConfig::default();
        assert_eq!(def.mode_icon, StatusModeIcon::Off);
        for mode in StatusModeIcon::ALL {
            let parsed: StatusBarConfig =
                toml::from_str(&format!("mode_icon = \"{}\"", mode.key())).unwrap();
            assert_eq!(parsed.mode_icon, mode);
        }
    }

    #[test]
    fn resolves_three_tier_badges_and_clamps_to_four_chars() {
        let mut cfg = StatusBarConfig::default();
        assert_eq!(
            cfg.resolve_badge("zh_hans", Some("yima"), Some("逸码输入法"), "中"),
            "逸码输入"
        );
        cfg.badges.insert("zh_hans".into(), "拼".into());
        assert_eq!(
            cfg.resolve_badge("zh_hans", Some("yima"), Some("逸"), "中"),
            "拼"
        );
        cfg.badges.insert("scheme:yima".into(), "⚡逸".into());
        assert_eq!(
            cfg.resolve_badge("zh_hans", Some("yima"), Some("逸"), "中"),
            "⚡逸"
        );
        cfg.badges.insert("en".into(), "ABCDEF".into());
        assert_eq!(cfg.resolve_badge("en", None, None, "英"), "ABCD");
    }

    #[test]
    fn defaults_keep_tray_and_taskbar_badge_zero_overhead() {
        let cfg = StatusBarConfig::default();
        assert_eq!(cfg.badge_style, BadgeStyle::Minimal);
        assert!(!cfg.tray_icon);
        assert!(!cfg.taskbar_scheme_badge);
    }
}
