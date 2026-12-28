use serde::{Deserialize, Serialize};

/// 候选窗口排布。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LayoutMode {
    #[default]
    Vertical,
    Horizontal,
}

impl LayoutMode {
    pub const ALL: [Self; 2] = [Self::Vertical, Self::Horizontal];

    pub const fn key(self) -> &'static str {
        match self {
            Self::Vertical => "vertical",
            Self::Horizontal => "horizontal",
        }
    }

    pub const fn label_key(self) -> &'static str {
        match self {
            Self::Vertical => "layout.vertical",
            Self::Horizontal => "layout.horizontal",
        }
    }
}

/// 三档候选窗密度（`WBR.7` / `U01`）：兼容既有 `compact_panel: bool` 映射。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PanelDensity {
    Comfortable,
    #[default]
    Compact,
    UltraCompact,
}

impl PanelDensity {
    pub const ALL: [Self; 3] = [Self::Comfortable, Self::Compact, Self::UltraCompact];

    pub const fn from_legacy_compact(compact: bool) -> Self {
        if compact {
            Self::Compact
        } else {
            Self::Comfortable
        }
    }

    pub const fn key(self) -> &'static str {
        match self {
            Self::Comfortable => "comfortable",
            Self::Compact => "compact",
            Self::UltraCompact => "ultra_compact",
        }
    }

    /// 供主/回退渲染器共用的水平与垂直内边距系数。
    pub const fn padding_scale(self) -> f32 {
        match self {
            Self::Comfortable => 1.0,
            Self::Compact => 0.72,
            Self::UltraCompact => 0.45,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wbr7_u01_panel_density_maps_legacy_bool_and_scales_monotonically() {
        assert_eq!(
            PanelDensity::from_legacy_compact(false),
            PanelDensity::Comfortable
        );
        assert_eq!(
            PanelDensity::from_legacy_compact(true),
            PanelDensity::Compact
        );
        assert!(PanelDensity::Comfortable.padding_scale() > PanelDensity::Compact.padding_scale());
        assert!(PanelDensity::Compact.padding_scale() > PanelDensity::UltraCompact.padding_scale());
        assert_eq!(PanelDensity::UltraCompact.key(), "ultra_compact");
    }
}
