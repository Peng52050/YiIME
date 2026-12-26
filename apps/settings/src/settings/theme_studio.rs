//! 原生「主题自定义（Theme Studio）」状态管理与业务处理（`WBJ.3`–`WBJ.7`）。
//! 支持沙盒草稿防误改、120 步拖拽合批 Undo/Redo、轻量覆写保存、派生独立主题、
//! 无损 `theme.json` 导出、`.zip` 主题包打包与批量导入，并即时热推 `YiIMEServer`。

use std::{collections::HashMap, fs, io::Write, path::Path};

use bamboo_slip::{Color, DragPhase, TextEdit};
use yiime_render::{
    JsoncSyntaxError, STUDIO_COLOR_GROUPS, StudioAdaptiveColor, StudioMaterial,
    ThemeColorOverrides, ThemeLibrary, ThemeStudioModel, WCAG_AA_CONTRAST, auto_fix_contrast,
    blank_theme_jsonc, calibrate_glass_alpha, gradient_worst_case_contrast, parse_hex_color,
    save_user_theme_dir, slugify_theme_id, validate_jsonc_syntax,
};

use super::Settings;
use crate::i18n::{tr, tr_args};
use crate::message::studio::{
    StudioBackdrop, StudioCompanionEdit, StudioGeometryEdit, StudioMaterialKind, StudioMessage,
    StudioMetaEdit, StudioPaletteMode, StudioPreviewView, StudioTab, StudioTextEdit,
};
use crate::system::paths;
use crate::view::pages::appearance::studio::history::StudioHistory;
const SLOT: &str = "studio";

pub struct ThemeStudioState {
    pub open: bool,
    pub tab: StudioTab,
    pub preview_view: StudioPreviewView,
    pub backdrop: StudioBackdrop,
    pub split_light_dark: bool,
    pub compare_original: bool,
    pub sample_index: usize,
    pub selected_candidate: usize,
    pub palette_mode: StudioPaletteMode,
    pub expanded_picker: Option<String>,
    pub model: Option<ThemeStudioModel>,
    pub baseline: Option<ThemeStudioModel>,
    pub history: StudioHistory,
    pub hex_edits: HashMap<String, TextEdit>,
    pub meta_id_edit: TextEdit,
    pub meta_name_edit: TextEdit,
    pub meta_author_edit: TextEdit,
    pub meta_license_edit: TextEdit,
    pub family_edit: TextEdit,
    pub custom_var_edit: TextEdit,
    pub source_edit: TextEdit,
    pub source_error: Option<JsoncSyntaxError>,
    pub dirty: bool,
    pub extra_assets: Vec<(String, Vec<u8>)>,
    pub status_msg: Option<String>,
}

impl Default for ThemeStudioState {
    fn default() -> Self {
        Self {
            open: false,
            tab: StudioTab::Colors,
            preview_view: StudioPreviewView::CandidateVertical,
            backdrop: StudioBackdrop::Mountain,
            split_light_dark: false,
            compare_original: false,
            sample_index: 0,
            selected_candidate: 0,
            palette_mode: StudioPaletteMode::Light,
            expanded_picker: None,
            model: None,
            baseline: None,
            history: StudioHistory::new(),
            hex_edits: HashMap::new(),
            meta_id_edit: TextEdit::new(""),
            meta_name_edit: TextEdit::new(""),
            meta_author_edit: TextEdit::new(""),
            meta_license_edit: TextEdit::new(""),
            family_edit: TextEdit::new(""),
            custom_var_edit: TextEdit::new(""),
            source_edit: TextEdit::multiline(""),
            source_error: None,
            dirty: false,
            extra_assets: Vec::new(),
            status_msg: None,
        }
    }
}

impl ThemeStudioState {
    pub fn load_model(&mut self, model: ThemeStudioModel, dark_default: bool) {
        self.palette_mode = if dark_default {
            StudioPaletteMode::Dark
        } else {
            StudioPaletteMode::Light
        };
        self.meta_id_edit = TextEdit::new(&model.meta.id);
        self.meta_name_edit = TextEdit::new(&model.meta.name);
        self.meta_author_edit = TextEdit::new(&model.meta.author);
        self.meta_license_edit = TextEdit::new(&model.meta.license);
        self.family_edit = TextEdit::new(&model.text.families.join(", "));
        self.source_edit = TextEdit::multiline(model.to_jsonc());
        self.source_error = None;
        self.hex_edits.clear();
        self.expanded_picker = None;
        self.history.clear();
        self.extra_assets.clear();
        self.dirty = false;
        self.baseline = Some(model.clone());
        self.model = Some(model);
        self.status_msg = None;
    }

    pub fn editing_dark(&self) -> bool {
        matches!(self.palette_mode, StudioPaletteMode::Dark)
    }

    pub fn sync_both(&self) -> bool {
        matches!(self.palette_mode, StudioPaletteMode::SyncBoth)
    }

    pub fn refresh_source_text(&mut self) {
        if let Some(m) = &self.model {
            self.source_edit = TextEdit::multiline(m.to_jsonc());
            self.source_error = None;
        }
    }

    pub fn is_var_modified(&self, name: &str) -> bool {
        let (Some(m), Some(base)) = (&self.model, &self.baseline) else {
            return false;
        };
        m.variables.get(name) != base.variables.get(name)
    }

    pub fn current_hex_text(&self, name: &str) -> String {
        if let Some(edit) = self.hex_edits.get(name) {
            return edit.text().to_owned();
        }
        let dark = self.editing_dark();
        self.model
            .as_ref()
            .and_then(|m| m.variables.get(name))
            .map(|v| v.get(dark).to_owned())
            .unwrap_or_default()
    }

    pub fn active_contrast_report(&self) -> Option<yiime_render::GradientContrastReport> {
        let m = self.model.as_ref()?;
        let dark = self.editing_dark();
        let fg = m.var_color("hl_text", dark, Color::rgb(12, 44, 4));
        let surface = m.var_color(
            "surface",
            dark,
            if dark {
                Color::rgb(30, 30, 30)
            } else {
                Color::rgb(255, 255, 255)
            },
        );
        let top = m.var_color("hl_bg_top", dark, surface);
        let bottom = m.var_color("hl_bg_bottom", dark, top);
        Some(gradient_worst_case_contrast(fg, surface, top, bottom))
    }

    pub fn active_surface_color(&self) -> Color {
        let dark = self.editing_dark();
        self.model
            .as_ref()
            .map(|m| {
                m.var_color(
                    "surface",
                    dark,
                    if dark {
                        Color::rgb(30, 30, 30)
                    } else {
                        Color::rgb(255, 255, 255)
                    },
                )
            })
            .unwrap_or(Color::rgb(255, 255, 255))
    }
}

impl Settings {
    pub(super) fn handle_studio_message(&mut self, msg: StudioMessage) {
        match msg {
            StudioMessage::ToggleOpen => {
                self.studio.open = !self.studio.open;
                if self.studio.open && self.studio.model.is_none() {
                    self.load_active_theme_into_studio();
                }
            }
            StudioMessage::LoadFromActive => self.load_active_theme_into_studio(),
            StudioMessage::SelectTab(tab) => {
                if tab == StudioTab::Source {
                    self.studio.refresh_source_text();
                }
                self.studio.tab = tab;
            }
            StudioMessage::SelectView(view) => self.studio.preview_view = view,
            StudioMessage::SelectBackdrop(bg) => self.studio.backdrop = bg,
            StudioMessage::ToggleSplit => {
                self.studio.split_light_dark = !self.studio.split_light_dark;
            }
            StudioMessage::ToggleCompareOriginal => {
                self.studio.compare_original = !self.studio.compare_original;
            }
            StudioMessage::SelectSample(idx) => self.studio.sample_index = idx % 5,
            StudioMessage::SelectCandidate(idx) => self.studio.selected_candidate = idx.min(4),
            StudioMessage::PaletteMode(mode) => {
                self.studio.palette_mode = mode;
                self.studio.hex_edits.clear();
            }
            StudioMessage::ToggleColorPicker(name) => {
                self.studio.expanded_picker =
                    if self.studio.expanded_picker.as_deref() == Some(&name) {
                        None
                    } else {
                        Some(name)
                    };
            }
            StudioMessage::ColorDrag(name, color, phase) => {
                let dark = self.studio.editing_dark();
                let sync = self.studio.sync_both();
                if let Some(m) = &mut self.studio.model {
                    match phase {
                        DragPhase::Start => self.studio.history.begin_drag(m),
                        DragPhase::End => self.studio.history.end_drag(),
                        DragPhase::Move => {}
                    }
                    m.set_var_color(&name, dark, color, sync);
                    self.studio.hex_edits.remove(&name);
                    self.studio.dirty = true;
                }
            }
            StudioMessage::EditHex(name, edit) => {
                let cur = self.studio.current_hex_text(&name);
                let field = self
                    .studio
                    .hex_edits
                    .entry(name)
                    .or_insert_with(|| TextEdit::new(&cur));
                field.apply(&edit);
            }
            StudioMessage::CommitHex(name) => {
                let text = self.studio.current_hex_text(&name);
                if let Some(c) = parse_hex_color(&text) {
                    let dark = self.studio.editing_dark();
                    let sync = self.studio.sync_both();
                    if let Some(m) = &mut self.studio.model {
                        self.studio.history.record_snapshot(m);
                        m.set_var_color(&name, dark, c, sync);
                        self.studio.dirty = true;
                    }
                }
                self.studio.hex_edits.remove(&name);
            }
            StudioMessage::ResetColor(name) => {
                if let (Some(m), Some(base)) = (&mut self.studio.model, &self.studio.baseline) {
                    self.studio.history.record_snapshot(m);
                    if let Some(orig) = base.variables.get(&name) {
                        m.variables.insert(name.clone(), orig.clone());
                    } else {
                        m.variables.remove(&name);
                    }
                    self.studio.hex_edits.remove(&name);
                    self.studio.dirty = true;
                }
            }
            StudioMessage::CopyColor(name) => {
                let hex = self.studio.current_hex_text(&name);
                let _ = bamboo_slip::try_set_clipboard(&hex);
                self.studio.status_msg =
                    Some(tr_args("appearance.studio_copied", &[("val", &hex)]));
            }
            StudioMessage::FillAccentEnds => {
                let dark = self.studio.editing_dark();
                let sync = self.studio.sync_both();
                if let Some(m) = &mut self.studio.model {
                    let accent = m.var_color("accent", dark, Color::rgb(0x2D, 0x6F, 0x15));
                    self.studio.history.record_snapshot(m);
                    m.set_var_color("hl_bg_top", dark, accent, sync);
                    m.set_var_color("hl_bg_bottom", dark, accent, sync);
                    self.studio.hex_edits.remove("hl_bg_top");
                    self.studio.hex_edits.remove("hl_bg_bottom");
                    self.studio.dirty = true;
                }
            }
            StudioMessage::EditCustomVarName(edit) => {
                drop(self.studio.custom_var_edit.apply(&edit))
            }
            StudioMessage::AddCustomVar => {
                let name = slugify_theme_id(self.studio.custom_var_edit.text()).replace('-', "_");
                if !name.is_empty()
                    && let Some(m) = &mut self.studio.model
                    && !m.variables.contains_key(&name)
                {
                    self.studio.history.record_snapshot(m);
                    m.variables.insert(
                        name,
                        StudioAdaptiveColor::Pair {
                            light: "#336699".to_owned(),
                            dark: "#6699cc".to_owned(),
                        },
                    );
                    m.mark_structure_dirty();
                    self.studio.custom_var_edit = TextEdit::new("");
                    self.studio.dirty = true;
                }
            }
            StudioMessage::RemoveCustomVar(name) => {
                if let Some(m) = &mut self.studio.model {
                    self.studio.history.record_snapshot(m);
                    m.variables.remove(&name);
                    m.mark_structure_dirty();
                    self.studio.dirty = true;
                }
            }
            StudioMessage::Meta(edit) => self.apply_studio_meta(edit),
            StudioMessage::SetMaterialKind(kind) => self.apply_studio_material_kind(kind),
            StudioMessage::ToggleNineSlice => {
                if let Some(m) = &mut self.studio.model
                    && matches!(m.material, StudioMaterial::Image { .. })
                {
                    self.studio.history.record_snapshot(m);
                    if let StudioMaterial::Image { nine_slice, .. } = &mut m.material {
                        *nine_slice = !*nine_slice;
                    }
                    m.mark_structure_dirty();
                    self.studio.dirty = true;
                }
            }
            StudioMessage::CalibrateGlass => {
                let dark = self.studio.editing_dark();
                let sync = self.studio.sync_both();
                if let Some(m) = &mut self.studio.model {
                    let cur = m.var_color("surface", dark, Color::rgb(255, 255, 255));
                    let next = calibrate_glass_alpha(cur, dark);
                    self.studio.history.record_snapshot(m);
                    m.set_var_color("surface", dark, next, sync);
                    self.studio.hex_edits.remove("surface");
                    self.studio.dirty = true;
                }
            }
            StudioMessage::AutoFixContrast => {
                let dark = self.studio.editing_dark();
                let sync = self.studio.sync_both();
                if let Some(m) = &mut self.studio.model {
                    let fg = m.var_color("hl_text", dark, Color::rgb(12, 44, 4));
                    let surface = m.var_color("surface", dark, Color::rgb(255, 255, 255));
                    let top = m.var_color("hl_bg_top", dark, surface);
                    let bottom = m.var_color("hl_bg_bottom", dark, top);
                    let fixed = auto_fix_contrast(fg, surface, top, bottom, WCAG_AA_CONTRAST);
                    self.studio.history.record_snapshot(m);
                    m.set_var_color("hl_text", dark, fixed, sync);
                    self.studio.hex_edits.remove("hl_text");
                    self.studio.dirty = true;
                }
            }
            StudioMessage::ImportAssetImage => self.studio_import_asset("images"),
            StudioMessage::ImportBundledFont => self.studio_import_asset("fonts"),
            StudioMessage::Text(edit) => self.apply_studio_text(edit),
            StudioMessage::Geometry(edit) => self.apply_studio_geometry(edit),
            StudioMessage::Companion(edit) => self.apply_studio_companion(edit),
            StudioMessage::EditSource(edit) => drop(self.studio.source_edit.apply(&edit)),
            StudioMessage::ApplySource => {
                let raw = self.studio.source_edit.text().to_owned();
                match validate_jsonc_syntax(&raw) {
                    Ok(_) => match ThemeStudioModel::from_jsonc(&raw) {
                        Ok(next) => {
                            if let Some(cur) = &self.studio.model {
                                self.studio.history.record_snapshot(cur);
                            }
                            self.studio.model = Some(next);
                            self.studio.source_error = None;
                            self.studio.dirty = true;
                        }
                        Err(e) => {
                            self.studio.source_error = Some(JsoncSyntaxError {
                                line: 1,
                                column: 1,
                                message: e.to_string(),
                            })
                        }
                    },
                    Err(err) => self.studio.source_error = Some(err),
                }
            }
            StudioMessage::CopySource => {
                let raw = self
                    .studio
                    .model
                    .as_ref()
                    .map(ThemeStudioModel::to_jsonc)
                    .unwrap_or_default();
                let _ = bamboo_slip::try_set_clipboard(&raw);
                self.studio.status_msg = Some(tr("appearance.studio_source_copied").to_owned());
            }
            StudioMessage::Undo => {
                if let Some(cur) = self.studio.model.clone()
                    && let Some(prev) = self.studio.history.undo(&cur)
                {
                    self.studio.model = Some(prev);
                    self.studio.hex_edits.clear();
                    self.studio.refresh_source_text();
                    self.studio.dirty = true;
                }
            }
            StudioMessage::Redo => {
                if let Some(cur) = self.studio.model.clone()
                    && let Some(next) = self.studio.history.redo(&cur)
                {
                    self.studio.model = Some(next);
                    self.studio.hex_edits.clear();
                    self.studio.refresh_source_text();
                    self.studio.dirty = true;
                }
            }
            StudioMessage::ResetAll => {
                if let (Some(cur), Some(base)) =
                    (self.studio.model.clone(), self.studio.baseline.clone())
                {
                    self.studio.history.record_snapshot(&cur);
                    self.studio.model = Some(base);
                    self.studio.hex_edits.clear();
                    self.studio.refresh_source_text();
                    self.studio.dirty = false;
                }
            }
            StudioMessage::SaveOverride => self.studio_save_override(),
            StudioMessage::SaveAsNew => self.studio_save_as_new(),
            StudioMessage::CreateBlank => {
                let raw = blank_theme_jsonc("custom-theme", tr("appearance.studio_blank_name"));
                if let Ok(model) = ThemeStudioModel::from_jsonc(&raw) {
                    self.studio.load_model(model, self.candidate_dark());
                    self.studio.dirty = true;
                }
            }
            StudioMessage::CloneCurrent => {
                if let Some(m) = &mut self.studio.model {
                    self.studio.history.record_snapshot(m);
                    let id = format!("{}-custom", slugify_theme_id(&m.meta.id));
                    m.meta.id = id.clone();
                    m.meta.name = format!("{} (Custom)", m.meta.name);
                    m.mark_structure_dirty();
                    self.studio.meta_id_edit = TextEdit::new(&m.meta.id);
                    self.studio.meta_name_edit = TextEdit::new(&m.meta.name);
                    self.studio.dirty = true;
                }
            }
            StudioMessage::ExportJson => self.studio_export_json(),
            StudioMessage::ExportZip => self.studio_export_zip(),
            StudioMessage::BatchImport => self.import_theme(),
        }
    }

    fn load_active_theme_into_studio(&mut self) {
        let id = self
            .theme_preview_id
            .clone()
            .unwrap_or_else(|| self.config.general.theme_id().to_owned());
        let theme = self.theme(&id);
        match theme.studio_model() {
            Ok(model) => self.studio.load_model(model, self.candidate_dark()),
            Err(err) => {
                self.studio.status_msg = Some(err.to_string());
            }
        }
    }

    fn apply_studio_meta(&mut self, edit: StudioMetaEdit) {
        let Some(m) = &mut self.studio.model else {
            return;
        };
        match edit {
            StudioMetaEdit::Id(e) => {
                self.studio.meta_id_edit.apply(&e);
                m.meta.id = slugify_theme_id(self.studio.meta_id_edit.text());
                m.mark_structure_dirty();
                self.studio.dirty = true;
            }
            StudioMetaEdit::Name(e) => {
                self.studio.meta_name_edit.apply(&e);
                m.meta.name = self.studio.meta_name_edit.text().to_owned();
                m.mark_structure_dirty();
                self.studio.dirty = true;
            }
            StudioMetaEdit::Author(e) => {
                self.studio.meta_author_edit.apply(&e);
                m.meta.author = self.studio.meta_author_edit.text().to_owned();
                m.mark_structure_dirty();
                self.studio.dirty = true;
            }
            StudioMetaEdit::License(e) => {
                self.studio.meta_license_edit.apply(&e);
                m.meta.license = self.studio.meta_license_edit.text().to_owned();
                m.mark_structure_dirty();
                self.studio.dirty = true;
            }
            StudioMetaEdit::Appearance(app) => {
                self.studio.history.record_snapshot(m);
                m.meta.appearance = app;
                m.mark_structure_dirty();
                self.studio.dirty = true;
            }
        }
    }

    fn apply_studio_material_kind(&mut self, kind: StudioMaterialKind) {
        let Some(m) = &mut self.studio.model else {
            return;
        };
        self.studio.history.record_snapshot(m);
        m.material = match kind {
            StudioMaterialKind::Opaque => StudioMaterial::Opaque,
            StudioMaterialKind::Glass => StudioMaterial::Glass {
                tint: "@surface".to_owned(),
                appearance: "auto".to_owned(),
            },
            StudioMaterialKind::Image => StudioMaterial::Image {
                path: String::new(),
                nine_slice: false,
            },
        };
        m.mark_structure_dirty();
        self.studio.dirty = true;
    }

    fn apply_studio_text(&mut self, edit: StudioTextEdit) {
        let Some(m) = &mut self.studio.model else {
            return;
        };
        match edit {
            StudioTextEdit::GammaLight(v) => m.text.gamma_light = v.clamp(0.5, 2.2),
            StudioTextEdit::GammaDark(v) => m.text.gamma_dark = v.clamp(0.5, 2.2),
            StudioTextEdit::StyleSize(name, v) => {
                if let Some(st) = m.text.styles.get_mut(&name) {
                    st.size = v.clamp(8.0, 48.0);
                }
            }
            StudioTextEdit::StyleLineHeight(name, v) => {
                if let Some(st) = m.text.styles.get_mut(&name) {
                    st.line_height = v.clamp(10.0, 64.0);
                }
            }
            StudioTextEdit::StyleWeight(name, v) => {
                if let Some(st) = m.text.styles.get_mut(&name) {
                    st.weight = v.clamp(100, 900);
                }
            }
            StudioTextEdit::HlBold(v) => m.text.hl_bold = v,
            StudioTextEdit::HlStrokeWidth(v) => m.text.hl_stroke_width = v.clamp(0.0, 1.5),
            StudioTextEdit::HlGlowBlur(v) => m.text.hl_glow_blur = v.clamp(0.0, 6.0),
            StudioTextEdit::FamilyText(e) => {
                self.studio.family_edit.apply(&e);
                return;
            }
            StudioTextEdit::CommitFamily => {
                m.text.families = self
                    .studio
                    .family_edit
                    .text()
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .collect();
            }
        }
        m.mark_structure_dirty();
        self.studio.dirty = true;
    }

    fn apply_studio_geometry(&mut self, edit: StudioGeometryEdit) {
        let Some(m) = &mut self.studio.model else {
            return;
        };
        let g = &mut m.geometry;
        match edit {
            StudioGeometryEdit::WindowPad(idx, v) => {
                if let Some(slot) = g.window_padding.get_mut(idx) {
                    *slot = v.clamp(0.0, 32.0);
                }
            }
            StudioGeometryEdit::WindowRadius(v) => g.window_radius = v.clamp(0.0, 24.0),
            StudioGeometryEdit::WindowBorderWidth(v) => g.window_border_width = v.clamp(0.0, 4.0),
            StudioGeometryEdit::ShadowBlur(v) => g.shadow_blur = v.clamp(0.0, 24.0),
            StudioGeometryEdit::ShadowY(v) => g.shadow_y = v.clamp(0.0, 16.0),
            StudioGeometryEdit::RimLight(v) => g.rim_light = v,
            StudioGeometryEdit::RowHeight(v) => g.row_height = v.clamp(20.0, 56.0),
            StudioGeometryEdit::ItemGap(v) => g.item_gap = v.clamp(0.0, 20.0),
            StudioGeometryEdit::HlRadius(v) => g.hl_radius = v.clamp(0.0, 20.0),
            StudioGeometryEdit::HlGradientAngle(v) => g.hl_gradient_angle = v.rem_euclid(360.0),
            StudioGeometryEdit::HlBorderWidth(v) => g.hl_border_width = v.clamp(0.0, 4.0),
            StudioGeometryEdit::HlGlowBlur(v) => g.hl_glow_blur = v.clamp(0.0, 12.0),
            StudioGeometryEdit::HlIndicatorEnabled(v) => g.hl_indicator_enabled = v,
            StudioGeometryEdit::HlIndicatorPos(v) => g.hl_indicator_position = v,
            StudioGeometryEdit::HlIndicatorThickness(v) => {
                g.hl_indicator_thickness = v.clamp(1.5, 6.0);
            }
            StudioGeometryEdit::HlIndicatorInset(v) => g.hl_indicator_inset = v.clamp(0.0, 12.0),
            StudioGeometryEdit::HlIndicatorRadius(v) => g.hl_indicator_radius = v.clamp(0.0, 6.0),
            StudioGeometryEdit::SqueezeHighlight(v) => g.squeeze_highlight = v,
            StudioGeometryEdit::CellsVertical(v) => g.cells_vertical = v,
        }
        m.mark_structure_dirty();
        self.studio.dirty = true;
    }

    fn apply_studio_companion(&mut self, edit: StudioCompanionEdit) {
        let Some(m) = &mut self.studio.model else {
            return;
        };
        let c = &mut m.companions;
        match edit {
            StudioCompanionEdit::StatusPadding(v) => c.status.padding = v.clamp(2.0, 20.0),
            StudioCompanionEdit::StatusRadius(v) => c.status.radius = v.clamp(0.0, 20.0),
            StudioCompanionEdit::StatusSeparatorWidth(v) => {
                c.status.separator_width = v.clamp(0.0, 4.0);
            }
            StudioCompanionEdit::StatusGearSize(v) => c.status.gear_size = v.clamp(10.0, 24.0),
            StudioCompanionEdit::PanelPadding(v) => c.panel.padding = v.clamp(2.0, 24.0),
            StudioCompanionEdit::PanelRadius(v) => c.panel.radius = v.clamp(0.0, 24.0),
            StudioCompanionEdit::PanelCell(v) => c.panel.cell = v.clamp(32.0, 72.0),
            StudioCompanionEdit::PanelCellGap(v) => c.panel.cell_gap = v.clamp(0.0, 10.0),
            StudioCompanionEdit::PanelCellRadius(v) => c.panel.cell_radius = v.clamp(0.0, 16.0),
            StudioCompanionEdit::PanelPillPadX(v) => c.panel.pill_padding_x = v.clamp(4.0, 20.0),
            StudioCompanionEdit::PanelPillPadY(v) => c.panel.pill_padding_y = v.clamp(1.0, 12.0),
            StudioCompanionEdit::KbKeyWidth(v) => c.keyboard.key_width = v.clamp(28.0, 72.0),
            StudioCompanionEdit::KbKeyHeight(v) => c.keyboard.key_height = v.clamp(30.0, 76.0),
            StudioCompanionEdit::KbRootKeyWidth(v) => {
                c.keyboard.root_key_width = v.clamp(40.0, 96.0);
            }
            StudioCompanionEdit::KbRootKeyHeight(v) => {
                c.keyboard.root_key_height = v.clamp(40.0, 96.0);
            }
            StudioCompanionEdit::KbGap(v) => c.keyboard.gap = v.clamp(1.0, 12.0),
            StudioCompanionEdit::KbPadding(v) => c.keyboard.padding = v.clamp(2.0, 20.0),
            StudioCompanionEdit::KbRadius(v) => c.keyboard.radius = v.clamp(0.0, 24.0),
            StudioCompanionEdit::KbKeyRadius(v) => c.keyboard.key_radius = v.clamp(0.0, 16.0),
            StudioCompanionEdit::MenuBorderWidth(v) => c.menu.border_width = v.clamp(0.0, 4.0),
            StudioCompanionEdit::MenuRadius(v) => c.menu.radius = v.clamp(0.0, 20.0),
        }
        m.mark_structure_dirty();
        self.studio.dirty = true;
    }

    fn studio_import_asset(&mut self, subdir: &str) {
        let exts: &[&str] = if subdir == "fonts" {
            &["ttf", "otf"]
        } else {
            &["png", "svg", "webp", "jpg", "jpeg"]
        };
        let Some(path) = self.file_dialog().add_filter(subdir, exts).pick_file() else {
            return;
        };
        let Ok(bytes) = fs::read(&path) else {
            return;
        };
        let Some(file_name) = path.file_name().and_then(|s| s.to_str()) else {
            return;
        };
        let rel = format!("{subdir}/{file_name}");
        self.studio.extra_assets.push((rel.clone(), bytes));
        if let Some(m) = &mut self.studio.model {
            if subdir == "fonts" {
                if !m.text.bundled_fonts.contains(&rel) {
                    m.text.bundled_fonts.push(rel);
                }
            } else {
                m.material = StudioMaterial::Image {
                    path: rel,
                    nine_slice: false,
                };
            }
            m.mark_structure_dirty();
            self.studio.dirty = true;
        }
    }

    fn studio_save_override(&mut self) {
        let (Some(m), Some(user_dir)) = (&self.studio.model, paths::user_dir()) else {
            return;
        };
        let mut overrides = ThemeColorOverrides::default();
        let dark = self.studio.editing_dark();
        for (name, val) in &m.variables {
            overrides.set(name.clone(), val.get(dark));
        }
        match overrides.save_for_theme(&user_dir, &m.meta.id) {
            Ok(_) => {
                self.previews.borrow_mut().clear_theme(&m.meta.id);
                self.notify_server_reload();
                self.studio.status_msg = Some(tr("appearance.studio_saved_override").to_owned());
                self.studio.dirty = false;
            }
            Err(err) => {
                self.notice = Some((SLOT, err));
            }
        }
    }

    fn studio_save_as_new(&mut self) {
        let (Some(m), Some(themes_dir)) = (&self.studio.model, paths::themes_dir()) else {
            return;
        };
        let slug = slugify_theme_id(&m.meta.id);
        let raw = m.to_jsonc();
        let theme_name = m.meta.name.clone();
        let assets: Vec<(&str, &[u8])> = self
            .studio
            .extra_assets
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_slice()))
            .collect();
        match save_user_theme_dir(&themes_dir, &slug, &raw, &assets) {
            Ok(_) => {
                self.themes = ThemeLibrary::load(Some(&themes_dir));
                self.previews.borrow_mut().clear_theme(&slug);
                self.write("general", "theme", slug.clone());
                self.notify_server_reload();
                self.studio.dirty = false;
                self.studio.status_msg = Some(tr_args(
                    "appearance.studio_saved_theme",
                    &[("name", &theme_name)],
                ));
            }
            Err(err) => {
                self.notice = Some((SLOT, err));
            }
        }
    }

    fn studio_export_json(&mut self) {
        let Some(m) = &self.studio.model else {
            return;
        };
        let Some(dest) = self
            .file_dialog()
            .set_file_name("theme.json")
            .add_filter("JSON / JSONC", &["json", "jsonc"])
            .save_file()
        else {
            return;
        };
        if let Err(err) = fs::write(&dest, m.to_jsonc()) {
            self.notice = Some((SLOT, err.to_string()));
        } else {
            self.studio.status_msg = Some(tr("appearance.studio_exported").to_owned());
        }
    }

    fn studio_export_zip(&mut self) {
        let Some(m) = &self.studio.model else {
            return;
        };
        let file_name = format!("{}.zip", slugify_theme_id(&m.meta.id));
        let Some(dest) = self
            .file_dialog()
            .set_file_name(&file_name)
            .add_filter("ZIP", &["zip"])
            .save_file()
        else {
            return;
        };
        let res = write_studio_zip(&dest, &m.meta.id, &m.to_jsonc(), &self.studio.extra_assets);
        match res {
            Ok(()) => self.studio.status_msg = Some(tr("appearance.studio_exported").to_owned()),
            Err(err) => self.notice = Some((SLOT, err)),
        }
    }
}

fn write_studio_zip(
    dest: &Path,
    theme_id: &str,
    theme_jsonc: &str,
    extra_assets: &[(String, Vec<u8>)],
) -> Result<(), String> {
    let file = fs::File::create(dest).map_err(|e| e.to_string())?;
    let mut writer = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let slug = slugify_theme_id(theme_id);
    writer
        .start_file(format!("{slug}/theme.json"), opts)
        .map_err(|e| e.to_string())?;
    writer
        .write_all(theme_jsonc.as_bytes())
        .map_err(|e| e.to_string())?;
    for (rel, bytes) in extra_assets {
        writer
            .start_file(format!("{slug}/{rel}"), opts)
            .map_err(|e| e.to_string())?;
        writer.write_all(bytes).map_err(|e| e.to_string())?;
    }
    writer.finish().map_err(|e| e.to_string())?;
    Ok(())
}

/// 辅助：返回 6 大语义分组列表（供 `tab_colors.rs` 复用）。
pub fn studio_color_groups() -> &'static [yiime_render::StudioColorGroup] {
    STUDIO_COLOR_GROUPS
}
