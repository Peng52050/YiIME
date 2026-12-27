//! 候选窗口主题：字体、颜色、间距。所有可视参数集中在这里，方便以后从配置文件读。
//!
//! 视觉层级（产品决定）：候选词最深，译文稍浅，词性最浅，序号弱化。

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use objc2::rc::Retained;
use objc2_app_kit::{NSColor, NSFont};
use yiime_platform::MAX_PAGE_SIZE;
use yiime_render::{DensityPreset, ThemeColorOverrides};

/// `theme-overrides/<theme_id>.toml` 文件快照（路径、修改时间、字节数），供 `Host::tick` 低开销检测热更新。
pub type ThemeOverrideStamp = (PathBuf, Option<SystemTime>, u64);

/// 根据 `[general] compact_panel` 与覆写表 `extra.density` 解析渲染密度预设（`WBM.4`）。
///
/// 在跨平台 `GeneralConfig` 新增独立 `density` 字段前，允许用户在
/// `theme-overrides/<theme_id>.toml` 顶层写 `density = "ultra_compact"`（或 `"compact"` / `"comfortable"`）
/// 启用 [`DensityPreset::UltraCompact`]，未指定时回退到 `compact_panel` 布尔开关。
pub fn resolve_density_preset(
    compact_panel: bool,
    overrides: &ThemeColorOverrides,
) -> DensityPreset {
    if let Some(raw) = overrides
        .extra
        .get("density")
        .and_then(|value| value.as_str())
    {
        match raw.trim().to_ascii_lowercase().as_str() {
            "ultra_compact" | "ultra-compact" | "ultracompact" => {
                return DensityPreset::UltraCompact;
            }
            "compact" => return DensityPreset::Compact,
            "comfortable" | "default" => return DensityPreset::Comfortable,
            _ => {}
        }
    }
    if compact_panel {
        DensityPreset::Compact
    } else {
        DensityPreset::Comfortable
    }
}

/// 将密度预设与 `ThemeColorOverrides` 非破坏性地叠加到渲染主题上。
pub fn apply_render_overrides(
    base: yiime_render::Theme,
    compact_panel: bool,
    overrides: &ThemeColorOverrides,
) -> yiime_render::Theme {
    let density = resolve_density_preset(compact_panel, overrides);
    base.with_density(density).with_color_overrides(overrides)
}

/// 计算指定主题配色覆写文件的文件系统快照（不存在时 mtime 为 `None`、长度为 `0`）。
pub fn theme_overrides_stamp(user_dir: &Path, theme_id: &str) -> ThemeOverrideStamp {
    let path = ThemeColorOverrides::file_path(user_dir, theme_id);
    let meta = std::fs::metadata(&path).ok();
    let modified = meta.as_ref().and_then(|m| m.modified().ok());
    let len = meta.map_or(0, |m| m.len());
    (path, modified, len)
}

pub struct Theme {
    /// 候选词字体。
    pub text_font: Retained<NSFont>,

    /// 译文与词性字体。
    pub annotation_font: Retained<NSFont>,

    /// 序号字体。
    pub index_font: Retained<NSFont>,

    /// 候选词颜色。
    pub text_color: Retained<NSColor>,

    /// 译文颜色。
    pub gloss_color: Retained<NSColor>,

    /// 词性颜色，比译文更浅。
    pub pos_color: Retained<NSColor>,

    /// 生词译文的颜色：比普通译文醒目，提醒「这个词你还没见过几次」，看熟了就回到译文色。
    pub fresh_color: Retained<NSColor>,

    /// 序号颜色。
    pub index_color: Retained<NSColor>,

    /// 云联想的云朵与文字颜色：比译文醒目一点，但仍不抢候选词。
    pub cloud_color: Retained<NSColor>,

    /// 窗口背景。
    pub background: Retained<NSColor>,

    /// 当前候选的高亮底色。
    pub highlight: Retained<NSColor>,

    /// 窗口内边距。
    pub padding: f64,

    /// 行内上下留白。
    pub row_padding: f64,

    /// 序号与候选词、候选词与译文之间的间距。
    pub column_gap: f64,

    /// 窗口与高亮条的圆角。
    pub corner_radius: f64,

    /// 最多显示几行（每页候选数取配置与它的较小者）。
    pub max_rows: usize,
}

impl Theme {
    /// 系统默认外观。只能在主线程调用（NSFont / NSColor 不跨线程）。
    pub fn system_default() -> Self {
        Self {
            text_font: NSFont::systemFontOfSize(16.0),
            annotation_font: NSFont::systemFontOfSize(12.0),
            index_font: NSFont::systemFontOfSize(11.0),
            text_color: NSColor::labelColor(),
            gloss_color: NSColor::secondaryLabelColor(),
            pos_color: NSColor::tertiaryLabelColor(),
            fresh_color: NSColor::systemOrangeColor(),
            index_color: NSColor::tertiaryLabelColor(),
            cloud_color: NSColor::systemTealColor(),
            background: NSColor::windowBackgroundColor(),
            highlight: NSColor::colorWithSRGBRed_green_blue_alpha(0.0, 0.48, 1.0, 0.16),
            padding: 8.0,
            row_padding: 4.0,
            column_gap: 8.0,
            corner_radius: 8.0,
            max_rows: MAX_PAGE_SIZE,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        DensityPreset, ThemeColorOverrides, resolve_density_preset, theme_overrides_stamp,
    };

    #[test]
    fn resolve_density_preset_and_stamp_work_with_theme_override_file() {
        let root =
            std::env::temp_dir().join(format!("yiime-macos-override-stamp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);

        let before = theme_overrides_stamp(&root, "demo");
        assert_eq!(before.1, None);
        assert_eq!(before.2, 0);

        let defaults = ThemeColorOverrides::default();
        assert_eq!(
            resolve_density_preset(false, &defaults),
            DensityPreset::Comfortable
        );
        assert_eq!(
            resolve_density_preset(true, &defaults),
            DensityPreset::Compact
        );

        std::fs::create_dir_all(before.0.parent().unwrap()).unwrap();
        std::fs::write(&before.0, "density = \"ultra_compact\"\n").unwrap();
        let after = theme_overrides_stamp(&root, "demo");
        assert!(after.1.is_some());
        assert!(after.2 > 0);
        assert_ne!(before, after);

        let ultra = ThemeColorOverrides::load_for_theme(&root, "demo");
        assert_eq!(
            resolve_density_preset(false, &ultra),
            DensityPreset::UltraCompact
        );

        std::fs::write(&before.0, "density = \"comfortable\"\n").unwrap();
        let comfortable = ThemeColorOverrides::load_for_theme(&root, "demo");
        assert_eq!(
            resolve_density_preset(true, &comfortable),
            DensityPreset::Comfortable
        );

        std::fs::write(&before.0, "density = \"compact\"\n").unwrap();
        let compact = ThemeColorOverrides::load_for_theme(&root, "demo");
        assert_eq!(
            resolve_density_preset(false, &compact),
            DensityPreset::Compact
        );

        let _ = std::fs::remove_dir_all(&root);
    }
}
