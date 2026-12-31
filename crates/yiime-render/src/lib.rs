//! 自绘渲染器：把候选窗的一帧（拼音行、候选行、页脚）按主题画成一张位图，各平台壳只负责把位图贴到窗口上。
//!
//! 画在 `bamboo-slip` 上：这里只管候选窗自己的事——帧数据、主题格式、按主题模板建场景树、点击区域与状态条；
//! 栅格、文字、字体、布局与动画都在引擎里。所有尺寸以「点」为单位写在 [`Theme`] 里，[`Renderer`] 按缩放倍数换成像素。
//!
//! 设计与验收见 `docs/design/rendering.md`。

#![forbid(unsafe_code)]

mod frame;
mod icon;
mod keyboard;
mod layout;
mod material;
mod panel;
pub mod preview;
mod renderer;
pub mod sample;
mod theme;

/// Windows 的字体登记：按字族名找文件、列字族名（设置页用）。
#[cfg(target_os = "windows")]
pub use bamboo_slip::system_fonts;
pub use bamboo_slip::{Color, FontLibrary, FontSpec, Pixmap, RenderError, UiFont, tiny_skia};
pub use frame::{
    Frame, MarkerPosition, MarkerStyle, Mode, Preedit, PreeditSegment, PreeditStyle, Row,
    RowMarker, Tone,
};
pub use keyboard::{Keyboard, Keycap, KeycapState, Root};
pub use layout::Layout;
pub use material::{Material, MaterialBacking};
pub use panel::{PanelCell, PanelFrame, PanelTranslate};
pub use renderer::status::mode_icon::{CN_MODE_ICON_PNG, EN_MODE_ICON_PNG, tint_png_alpha};
pub use renderer::{
    CharacterCue, HitRegion, HitTarget, MenuStyle, PanelHit, PreeditHit, Rendered, RenderedStatus,
    Renderer, StatusCell,
};
pub use theme::PanelCorners;
pub use theme::{
    CaretOverlapMode, DensityPreset, GLASS_ALPHA_MAX, GLASS_ALPHA_RECOMMENDED_DARK,
    GLASS_ALPHA_RECOMMENDED_LIGHT, GRADIENT_SAMPLE_STEPS, GradientContrastReport, IndicatorPos,
    JsoncSyntaxError, KeyboardColors, STUDIO_COLOR_GROUPS, StudioAdaptiveColor, StudioAppearance,
    StudioColorGroup, StudioCompanions, StudioFontStyle, StudioGeometry, StudioKeyboard,
    StudioMaterial, StudioMenu, StudioMeta, StudioPanel, StudioStatus, StudioText, TextSizes,
    Theme, ThemeColorOverrides, ThemeError, ThemeIndex, ThemeLibrary, ThemeMeta, ThemeStudioModel,
    WCAG_AA_CONTRAST, ZhiyiExpandedSpec, ZhiyiSkinManifest, apply_model_to_value,
    auto_fix_contrast, blank_theme_jsonc, calibrate_glass_alpha, check_theme_min_version,
    format_hex_color, glass_alpha_ok, gradient_worst_case_contrast, is_safe_skin_rel_path,
    is_standard_color_var, jpeg_exif_orientation, parse_hex_color, patch_jsonc_lossless,
    patch_theme_jsonc_variables, resolve_follow_system_skin, save_user_theme_dir, slugify_theme_id,
    theme_wcag_pairs, validate_jsonc_syntax, validate_skin_image_bytes, worst_case_contrast,
};
