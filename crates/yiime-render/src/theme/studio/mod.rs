//! 主题自定义（Theme Studio）核心引擎模块（`WBJ.1`）。
//! 统一导出双向全定义投影模型、非破坏式探针、通用 JSONC 无损补丁、129 点对比度仪与目录导出能力。

mod contrast;
pub(super) mod export;
mod model;
mod patcher;

pub use contrast::{
    GLASS_ALPHA_RECOMMENDED_DARK, GLASS_ALPHA_RECOMMENDED_LIGHT, GRADIENT_SAMPLE_STEPS,
    GradientContrastReport, auto_fix_contrast, calibrate_glass_alpha, gradient_worst_case_contrast,
};
pub use export::{
    STUDIO_COLOR_GROUPS, StudioColorGroup, blank_theme_jsonc, is_standard_color_var,
    save_user_theme_dir, slugify_theme_id,
};
pub use model::{
    IndicatorPos, StudioAdaptiveColor, StudioAppearance, StudioCompanions, StudioFontStyle,
    StudioGeometry, StudioKeyboard, StudioMaterial, StudioMenu, StudioMeta, StudioPanel,
    StudioStatus, StudioText, ThemeStudioModel,
};
pub use patcher::{
    JsoncSyntaxError, apply_model_to_value, patch_jsonc_lossless, validate_jsonc_syntax,
};

impl super::Theme {
    /// 获取主题原始 `theme.json` 源码（内置主题取自 `BUILTINS`，用户主题读取 `assets_dir/theme.json`）。
    pub fn raw_json_source(&self) -> Option<String> {
        if let Some(dir) = &self.assets_dir {
            let p = dir.join(super::surface_files::THEME_FILE);
            if let Ok(raw) = std::fs::read_to_string(p) {
                return Some(raw);
            }
        }
        super::builtin_source(self.id()).map(str::to_owned)
    }

    /// 构造非破坏式的全定义投影模型；若无原始源码则从当前内置/默认模板构造。
    pub fn studio_model(&self) -> Result<ThemeStudioModel, super::ThemeError> {
        if let Some(raw) = self.raw_json_source() {
            return ThemeStudioModel::from_jsonc(&raw);
        }
        let fallback = blank_theme_jsonc(self.id(), self.name());
        ThemeStudioModel::from_jsonc(&fallback)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Theme;
    use bamboo_slip::Color;

    #[test]
    fn non_destructive_lens_preserves_unknown_custom_components() {
        let raw = r##"// 头部注释必须保留
{
  "schema": 1,
  "extends": "yima",
  "meta": { "id": "custom-lens", "name": "探针测试" },
  "variables": {
    "accent": { "light": "#226622", "dark": "#66aa66" },
    "surface": "#ffffff"
  },
  "components": {
    "my_custom_badge": {
      "type": "frame",
      "radius": 9,
      "children": [{ "type": "text", "bind": "text", "color": "@accent" }]
    }
  }
}"##;
        let mut model = ThemeStudioModel::from_jsonc(raw).expect("parse custom theme");
        assert!(model.variables.contains_key("accent"));
        model.set_var_color("accent", false, Color::rgb(0x11, 0x44, 0x88), false);

        // 纯变量修改：原文件注释与未知自定义组件均保留
        let patched = model.to_jsonc();
        assert!(patched.contains("// 头部注释必须保留"));
        assert!(patched.contains("#114488"));
        assert!(patched.contains("my_custom_badge"));

        // 结构修改：AST 合并后未知自定义组件仍保留
        model.geometry.window_radius = 12.0;
        model.mark_structure_dirty();
        let merged = model.to_value();
        assert!(merged["components"].get("my_custom_badge").is_some());
    }

    #[test]
    fn builtin_yima_roundtrips_and_compiles_theme() {
        let base = Theme::builtin("yima", false).expect("yima builtin exists");
        let mut model = base.studio_model().expect("studio model builds");
        model.set_var_color("hl_bg_top", false, Color::rgb(0xE0, 0xF0, 0xFF), false);
        model.geometry.hl_radius = 8.0;
        model.geometry.hl_indicator_enabled = true;
        model.geometry.hl_indicator_position = IndicatorPos::Right;
        model.mark_structure_dirty();

        let compiled = model.compile_theme(false).expect("recompiled theme valid");
        assert_eq!(compiled.id(), "yima");
    }

    #[test]
    fn jsonc_syntax_error_reports_line_and_column() {
        let bad = "{\n  // comment\n  \"a\": 1,\n  \"b\": nope\n}";
        let err = validate_jsonc_syntax(bad).expect_err("should fail");
        assert_eq!(err.line, 4);
        assert!(err.column >= 7);
    }
}
