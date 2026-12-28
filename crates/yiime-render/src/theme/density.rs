//! 渲染密度预设（`Comfortable` / `Compact` / `UltraCompact`）与主题缓存指纹（`WBM.4` / `WBL.3`）。

use std::collections::hash_map::DefaultHasher;
use std::fmt::{self, Write as _};
use std::hash::{Hash, Hasher};

use bamboo_slip::FontSpec;

use super::Theme;

/// 候选窗渲染密度预设。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum DensityPreset {
    /// 舒适（默认）：保持主题原始字高与留白。
    #[default]
    Comfortable,
    /// 紧凑：适度收紧行高与内外边距。
    Compact,
    /// 极紧凑：`text.styles.*.line_height` 同步等比缩至 `0.875x`（如 `24pt -> 21pt`）并进一步压缩留白。
    UltraCompact,
}

impl DensityPreset {
    /// `text.styles.*.line_height` 缩放比例。
    pub const fn line_height_scale(self) -> f32 {
        match self {
            Self::Comfortable => 1.0,
            Self::Compact => 0.92,
            Self::UltraCompact => 0.875,
        }
    }

    /// 紧凑缩放时允许的最小 `line_height / size` 比值，避免字形上下裁剪。
    pub const fn min_line_height_ratio(self) -> f32 {
        match self {
            Self::Comfortable => 1.0,
            Self::Compact => 1.08,
            Self::UltraCompact => 1.05,
        }
    }

    pub const fn is_compact(self) -> bool {
        !matches!(self, Self::Comfortable)
    }

    pub const fn is_ultra(self) -> bool {
        matches!(self, Self::UltraCompact)
    }
}

/// 按密度预设等比缩放字体行高（`Comfortable` 原样返回）。
pub(crate) fn scale_font_for_density(spec: FontSpec, density: DensityPreset) -> FontSpec {
    if density == DensityPreset::Comfortable {
        return spec;
    }
    let scaled = spec.line_height * density.line_height_scale();
    let floor = spec.size * density.min_line_height_ratio();
    FontSpec {
        line_height: scaled.max(floor).min(spec.line_height),
        ..spec
    }
}

struct HasherFmt<'a>(&'a mut DefaultHasher);

impl fmt::Write for HasherFmt<'_> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        s.hash(&mut *self.0);
        Ok(())
    }
}

impl Theme {
    /// 切换渲染密度预设（`Comfortable` / `Compact` / `UltraCompact`）。
    pub fn with_density(&self, density: DensityPreset) -> Self {
        Self {
            density,
            ..self.clone()
        }
    }

    /// 当前渲染密度预设。
    pub fn density(&self) -> DensityPreset {
        self.density
    }

    /// 计算当前主题视觉状态的 64 位缓存指纹，供共享渲染 LRU 缓存区分 Theme Studio 实时编辑后的不同帧。
    pub fn cache_fingerprint(&self) -> u64 {
        let mut h = DefaultHasher::new();
        self.dark.hash(&mut h);
        self.density.hash(&mut h);
        self.corner_radius.map(f32::to_bits).hash(&mut h);
        self.panel_opacity.hash(&mut h);
        self.animations.hash(&mut h);
        self.sizes.candidate.map(f32::to_bits).hash(&mut h);
        self.sizes.annotation.map(f32::to_bits).hash(&mut h);
        self.candidate_weight.map(|w| w.0).hash(&mut h);
        self.user_font.hash(&mut h);
        let _ = write!(HasherFmt(&mut h), "{:?}", *self.file);
        h.finish()
    }
}
