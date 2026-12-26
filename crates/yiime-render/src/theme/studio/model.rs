//! 主题自定义（Theme Studio）强类型投影模型与非破坏式探针（`WBJ.1`）。
//! 内部保留原始 `base_value` 与 `raw_jsonc`，未映射的声明式节点 100% 原样保留。

use std::collections::BTreeMap;

use bamboo_slip::Color;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::super::overrides::{format_hex_color, parse_hex_color};
use super::super::{Theme, ThemeError, jsonc};
use super::patcher::{apply_model_to_value, patch_jsonc_lossless};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StudioAppearance {
    #[default]
    Adaptive,
    Light,
    Dark,
}

impl StudioAppearance {
    pub const ALL: [Self; 3] = [Self::Adaptive, Self::Light, Self::Dark];
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudioMeta {
    pub id: String,
    pub name: String,
    pub author: String,
    pub license: String,
    pub appearance: StudioAppearance,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum StudioMaterial {
    Opaque,
    Glass { tint: String, appearance: String },
    Image { path: String, nine_slice: bool },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum StudioAdaptiveColor {
    Pair { light: String, dark: String },
    Same(String),
}

impl StudioAdaptiveColor {
    pub fn get(&self, dark: bool) -> &str {
        match self {
            Self::Pair { light, dark: d } => {
                if dark {
                    d
                } else {
                    light
                }
            }
            Self::Same(s) => s,
        }
    }

    pub fn get_color(&self, dark: bool) -> Option<Color> {
        parse_hex_color(self.get(dark))
    }

    pub fn set(&mut self, dark: bool, hex: String, sync_both: bool) {
        if sync_both {
            *self = Self::Same(hex);
            return;
        }
        match self {
            Self::Pair { light, dark: d } => {
                if dark {
                    *d = hex;
                } else {
                    *light = hex;
                }
            }
            Self::Same(old) => {
                let prev = old.clone();
                *self = if dark {
                    Self::Pair {
                        light: prev,
                        dark: hex,
                    }
                } else {
                    Self::Pair {
                        light: hex,
                        dark: prev,
                    }
                };
            }
        }
    }

    pub fn is_pair(&self) -> bool {
        matches!(self, Self::Pair { .. })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StudioFontStyle {
    pub size: f32,
    pub line_height: f32,
    pub weight: u16,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StudioText {
    pub families: Vec<String>,
    pub bundled_fonts: Vec<String>,
    pub gamma_light: f32,
    pub gamma_dark: f32,
    pub styles: BTreeMap<String, StudioFontStyle>,
    pub hl_bold: bool,
    pub hl_stroke_width: f32,
    pub hl_glow_blur: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IndicatorPos {
    #[default]
    Left,
    Right,
    Bottom,
}

impl IndicatorPos {
    pub const ALL: [Self; 3] = [Self::Left, Self::Right, Self::Bottom];
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StudioGeometry {
    pub window_padding: [f32; 4],
    pub window_radius: f32,
    pub window_border_width: f32,
    pub shadow_blur: f32,
    pub shadow_y: f32,
    pub rim_light: bool,
    pub row_height: f32,
    pub item_gap: f32,
    pub hl_radius: f32,
    pub hl_gradient_angle: f32,
    pub hl_border_width: f32,
    pub hl_glow_blur: f32,
    pub hl_margin: [f32; 4],
    pub hl_indicator_enabled: bool,
    pub hl_indicator_position: IndicatorPos,
    pub hl_indicator_thickness: f32,
    pub hl_indicator_inset: f32,
    pub hl_indicator_radius: f32,
    pub squeeze_highlight: bool,
    pub cells_vertical: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StudioStatus {
    pub padding: f32,
    pub radius: f32,
    pub separator_width: f32,
    pub gear_size: f32,
    pub background: String,
    pub normal: String,
    pub emphasized: String,
    pub separator: String,
    pub gear: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StudioPanel {
    pub padding: f32,
    pub radius: f32,
    pub cell: f32,
    pub cell_gap: f32,
    pub cell_radius: f32,
    pub pill_padding_x: f32,
    pub pill_padding_y: f32,
    pub background: String,
    pub pill_fill: String,
    pub highlight: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StudioKeyboard {
    pub key_width: f32,
    pub key_height: f32,
    pub root_key_width: f32,
    pub root_key_height: f32,
    pub gap: f32,
    pub padding: f32,
    pub radius: f32,
    pub key_radius: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StudioMenu {
    pub border_width: f32,
    pub radius: f32,
    pub background: String,
    pub hover: String,
    pub text: String,
    pub line: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StudioCompanions {
    pub status: StudioStatus,
    pub panel: StudioPanel,
    pub keyboard: StudioKeyboard,
    pub menu: StudioMenu,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThemeStudioModel {
    pub meta: StudioMeta,
    pub material: StudioMaterial,
    pub variables: BTreeMap<String, StudioAdaptiveColor>,
    pub text: StudioText,
    pub geometry: StudioGeometry,
    pub companions: StudioCompanions,
    #[serde(skip)]
    pub(crate) base_value: Value,
    #[serde(skip)]
    pub(crate) raw_jsonc: Option<String>,
    #[serde(skip)]
    pub(crate) structure_dirty: bool,
}

impl ThemeStudioModel {
    /// 从原始 JSONC 字符串解析出全定义投影模型，并保留完整 AST 以实现非破坏式回写。
    pub fn from_jsonc(raw: &str) -> Result<Self, ThemeError> {
        let value = jsonc::parse(raw).map_err(|source| ThemeError::Syntax {
            file: "theme.json".to_owned(),
            source,
        })?;
        Ok(Self::from_value(value, Some(raw.to_owned())))
    }

    pub fn from_value(base_value: Value, raw_jsonc: Option<String>) -> Self {
        let meta = extract_meta(&base_value);
        let material = extract_material(&base_value);
        let variables = extract_variables(&base_value);
        let text = extract_text(&base_value);
        let geometry = extract_geometry(&base_value);
        let companions = extract_companions(&base_value);
        Self {
            meta,
            material,
            variables,
            text,
            geometry,
            companions,
            base_value,
            raw_jsonc,
            structure_dirty: false,
        }
    }

    /// 标记结构参数已变更（导出时走 AST 完整生成）。
    pub fn mark_structure_dirty(&mut self) {
        self.structure_dirty = true;
    }

    /// 读取某个变量在指定明暗模式下的解析 `Color`（若不存在则回退默认色）。
    pub fn var_color(&self, name: &str, dark: bool, fallback: Color) -> Color {
        self.variables
            .get(name)
            .and_then(|v| v.get_color(dark))
            .unwrap_or(fallback)
    }

    /// 写入某个变量色值。
    pub fn set_var_color(&mut self, name: &str, dark: bool, color: Color, sync_both: bool) {
        let hex = format_hex_color(color);
        if let Some(entry) = self.variables.get_mut(name) {
            entry.set(dark, hex, sync_both);
        } else {
            let val = if sync_both {
                StudioAdaptiveColor::Same(hex)
            } else if dark {
                StudioAdaptiveColor::Pair {
                    light: format_hex_color(color),
                    dark: hex,
                }
            } else {
                StudioAdaptiveColor::Pair {
                    light: hex,
                    dark: format_hex_color(color),
                }
            };
            self.variables.insert(name.to_owned(), val);
        }
    }

    /// 应用到原始 AST 并编译为真实 `Theme`（用于 `yiime-render` 实时光栅化预览）。
    pub fn compile_theme(&self, dark: bool) -> Result<Theme, ThemeError> {
        let merged = apply_model_to_value(&self.base_value, self);
        Theme::from_value(merged, &[], dark)
    }

    /// 生成无损 JSONC 文本（仅改变量时保留全部原注释，含结构改动时更新对应字段）。
    pub fn to_jsonc(&self) -> String {
        if let Some(raw) = &self.raw_jsonc {
            patch_jsonc_lossless(raw, self)
        } else {
            let merged = apply_model_to_value(&self.base_value, self);
            serde_json::to_string_pretty(&merged).unwrap_or_default()
        }
    }

    /// 导出合并后的完整 `serde_json::Value`。
    pub fn to_value(&self) -> Value {
        apply_model_to_value(&self.base_value, self)
    }
}

fn as_f32(v: Option<&Value>, default: f32) -> f32 {
    v.and_then(Value::as_f64).map_or(default, |n| n as f32)
}

fn as_str(v: Option<&Value>, default: &str) -> String {
    v.and_then(Value::as_str).unwrap_or(default).to_owned()
}

fn read_edges(v: Option<&Value>, default: [f32; 4]) -> [f32; 4] {
    match v {
        Some(Value::Number(n)) => {
            let x = n.as_f64().unwrap_or(default[0] as f64) as f32;
            [x, x, x, x]
        }
        Some(Value::Array(arr)) if arr.len() == 2 => {
            let y = arr[0].as_f64().unwrap_or(default[0] as f64) as f32;
            let x = arr[1].as_f64().unwrap_or(default[1] as f64) as f32;
            [y, x, y, x]
        }
        Some(Value::Array(arr)) if arr.len() == 4 => [
            arr[0].as_f64().unwrap_or(default[0] as f64) as f32,
            arr[1].as_f64().unwrap_or(default[1] as f64) as f32,
            arr[2].as_f64().unwrap_or(default[2] as f64) as f32,
            arr[3].as_f64().unwrap_or(default[3] as f64) as f32,
        ],
        _ => default,
    }
}

fn extract_meta(root: &Value) -> StudioMeta {
    let m = root.get("meta");
    let appearance = match m.and_then(|x| x.get("appearance")).and_then(Value::as_str) {
        Some("light") => StudioAppearance::Light,
        Some("dark") => StudioAppearance::Dark,
        _ => StudioAppearance::Adaptive,
    };
    StudioMeta {
        id: as_str(m.and_then(|x| x.get("id")), "custom"),
        name: as_str(m.and_then(|x| x.get("name")), "Custom"),
        author: as_str(m.and_then(|x| x.get("author")), ""),
        license: as_str(m.and_then(|x| x.get("license")), "GPL-3.0-or-later"),
        appearance,
    }
}

fn extract_material(root: &Value) -> StudioMaterial {
    let Some(mat) = root.get("material").and_then(Value::as_object) else {
        return StudioMaterial::Opaque;
    };
    let kind = mat.get("kind").and_then(Value::as_str).unwrap_or("glass");
    if kind == "image" {
        return StudioMaterial::Image {
            path: as_str(mat.get("path"), ""),
            nine_slice: mat
                .get("nine_slice")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        };
    }
    StudioMaterial::Glass {
        tint: as_str(mat.get("tint"), "@surface"),
        appearance: as_str(mat.get("appearance"), "auto"),
    }
}

fn extract_variables(root: &Value) -> BTreeMap<String, StudioAdaptiveColor> {
    let mut map = BTreeMap::new();
    let Some(vars) = root.get("variables").and_then(Value::as_object) else {
        return map;
    };
    for (k, v) in vars {
        match v {
            Value::String(s) => {
                map.insert(k.clone(), StudioAdaptiveColor::Same(s.clone()));
            }
            Value::Object(obj) => {
                if let (Some(l), Some(d)) = (
                    obj.get("light").and_then(Value::as_str),
                    obj.get("dark").and_then(Value::as_str),
                ) {
                    map.insert(
                        k.clone(),
                        StudioAdaptiveColor::Pair {
                            light: l.to_owned(),
                            dark: d.to_owned(),
                        },
                    );
                }
            }
            _ => {}
        }
    }
    map
}

fn extract_text(root: &Value) -> StudioText {
    let t = root.get("text");
    let (gamma_light, gamma_dark) = match t.and_then(|x| x.get("gamma")) {
        Some(Value::Number(n)) => {
            let g = n.as_f64().unwrap_or(0.85) as f32;
            (g, g)
        }
        Some(Value::Object(obj)) => (
            as_f32(obj.get("light"), 0.85),
            as_f32(obj.get("dark"), 0.75),
        ),
        _ => (0.85, 0.75),
    };
    let families = match t.and_then(|x| x.get("family")) {
        Some(Value::String(s)) => vec![s.clone()],
        Some(Value::Array(arr)) => arr
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect(),
        _ => Vec::new(),
    };
    let bundled_fonts = root
        .get("fonts")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|f| f.get("file").and_then(Value::as_str).map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    let mut styles = BTreeMap::new();
    if let Some(obj) = t.and_then(|x| x.get("styles")).and_then(Value::as_object) {
        for (name, spec) in obj {
            let weight = match spec.get("weight") {
                Some(Value::Number(n)) => n.as_u64().unwrap_or(400) as u16,
                Some(Value::String(s)) => weight_name_to_u16(s),
                _ => 400,
            };
            styles.insert(
                name.clone(),
                StudioFontStyle {
                    size: as_f32(spec.get("size"), 16.0),
                    line_height: as_f32(spec.get("line_height"), 22.0),
                    weight,
                },
            );
        }
    }
    for (name, size, lh) in [
        ("candidate", 18.0, 23.0),
        ("annotation", 13.5, 18.0),
        ("index", 14.5, 19.0),
        ("preedit", 15.0, 20.0),
    ] {
        styles.entry(name.to_owned()).or_insert(StudioFontStyle {
            size,
            line_height: lh,
            weight: 400,
        });
    }

    let (hl_bold, hl_stroke_width, hl_glow_blur) = probe_word_hl_text(root);
    StudioText {
        families,
        bundled_fonts,
        gamma_light,
        gamma_dark,
        styles,
        hl_bold,
        hl_stroke_width,
        hl_glow_blur,
    }
}

fn weight_name_to_u16(name: &str) -> u16 {
    match name.to_ascii_lowercase().as_str() {
        "thin" => 100,
        "extralight" => 200,
        "light" => 300,
        "regular" | "normal" => 400,
        "medium" => 500,
        "semibold" => 600,
        "bold" => 700,
        "extrabold" => 800,
        "black" => 900,
        _ => 400,
    }
}

fn find_node_by_id<'a>(node: &'a Value, id: &str) -> Option<&'a Value> {
    if node.get("id").and_then(Value::as_str) == Some(id) {
        return Some(node);
    }
    for child in node.get("children")?.as_array()? {
        if let Some(found) = find_node_by_id(child, id) {
            return Some(found);
        }
    }
    None
}

fn probe_word_hl_text(root: &Value) -> (bool, f32, f32) {
    let mut bold = false;
    let mut stroke = 0.0;
    let mut glow = 0.0;
    if let Some(word) = root.get("components").and_then(|c| c.get("word")) {
        walk_highlighted_text(word, &mut |n| {
            if let Some(w) = n
                .get("font")
                .and_then(|f| f.get("weight"))
                .and_then(Value::as_str)
            {
                bold = weight_name_to_u16(w) >= 600;
            }
            if let Some(sw) = n.get("stroke").and_then(|s| s.get("width")) {
                stroke = as_f32(Some(sw), stroke);
            }
            if let Some(effs) = n.get("effects").and_then(Value::as_array) {
                for eff in effs {
                    if eff.get("type").and_then(Value::as_str) == Some("drop-shadow") {
                        glow = as_f32(eff.get("blur"), glow);
                    }
                }
            }
        });
    }
    (bold, stroke, glow)
}

fn walk_highlighted_text(node: &Value, f: &mut impl FnMut(&Value)) {
    if node.get("type").and_then(Value::as_str) == Some("text")
        && node.get("bind").and_then(Value::as_str) == Some("text")
        && node.get("when").and_then(Value::as_str) == Some("highlighted")
    {
        f(node);
    }
    if let Some(children) = node.get("children").and_then(Value::as_array) {
        for child in children {
            walk_highlighted_text(child, f);
        }
    }
}

fn extract_geometry(root: &Value) -> StudioGeometry {
    let vert = root.get("windows").and_then(|w| w.get("vertical"));
    let horiz = root.get("windows").and_then(|w| w.get("horizontal"));
    let window_padding = read_edges(vert.and_then(|v| v.get("padding")), [8.0, 8.0, 8.0, 8.0]);
    let window_radius = as_f32(vert.and_then(|v| v.get("radius")), 8.0);
    let window_border_width = as_f32(
        vert.and_then(|v| v.get("border"))
            .and_then(|b| b.get("width")),
        0.0,
    );
    let (mut shadow_blur, mut shadow_y, mut rim_light) = (10.0, 4.0, false);
    if let Some(effs) = vert
        .and_then(|v| v.get("effects"))
        .and_then(Value::as_array)
    {
        for eff in effs {
            match eff.get("type").and_then(Value::as_str) {
                Some("drop-shadow") => {
                    shadow_blur = as_f32(eff.get("blur"), shadow_blur);
                    shadow_y = as_f32(eff.get("y"), shadow_y);
                }
                Some("inner-shadow") => rim_light = true,
                _ => {}
            }
        }
    }

    let row_height = vert
        .and_then(|v| v.get("children"))
        .and_then(Value::as_array)
        .and_then(|arr| {
            arr.iter()
                .find_map(|c| c.get("table").and_then(|t| t.get("row_height")))
        })
        .map_or(28.0, |v| as_f32(Some(v), 28.0));

    let item_gap = horiz
        .and_then(|h| h.get("children"))
        .and_then(Value::as_array)
        .and_then(|arr| arr.iter().find_map(|c| c.get("gap")))
        .map_or(2.0, |v| as_f32(Some(v), 2.0));

    let row = root.get("components").and_then(|c| c.get("row"));
    let hl = row.and_then(|r| find_node_by_id(r, "highlight"));
    let hl_radius = as_f32(hl.and_then(|h| h.get("radius")), 6.0);
    let hl_gradient_angle = as_f32(
        hl.and_then(|h| h.get("fill")).and_then(|f| f.get("linear")),
        180.0,
    );
    let hl_border_width = as_f32(
        hl.and_then(|h| h.get("border"))
            .and_then(|b| b.get("width")),
        1.0,
    );
    let hl_glow_blur = hl
        .and_then(|h| h.get("effects"))
        .and_then(Value::as_array)
        .and_then(|arr| {
            arr.iter()
                .find(|e| e.get("type").and_then(Value::as_str) == Some("drop-shadow"))
        })
        .map_or(2.5, |e| as_f32(e.get("blur"), 2.5));
    let hl_margin = read_edges(hl.and_then(|h| h.get("margin")), [0.5, 1.5, 0.5, 1.5]);

    let ind = row.and_then(|r| find_node_by_id(r, "hl_indicator"));
    let (
        hl_indicator_enabled,
        hl_indicator_position,
        hl_indicator_thickness,
        hl_indicator_inset,
        hl_indicator_radius,
    ) = if let Some(ind) = ind {
        let inset_arr = ind.get("inset").and_then(Value::as_array);
        let is_right = inset_arr.and_then(|a| a.get(3)).and_then(Value::as_str) == Some("auto")
            && inset_arr
                .and_then(|a| a.get(1))
                .and_then(Value::as_f64)
                .is_some();
        let is_bottom = inset_arr.and_then(|a| a.first()).and_then(Value::as_str) == Some("auto")
            && ind.get("height").is_some();
        let pos = if is_bottom {
            IndicatorPos::Bottom
        } else if is_right {
            IndicatorPos::Right
        } else {
            IndicatorPos::Left
        };
        let thickness = if is_bottom {
            as_f32(ind.get("height"), 2.5)
        } else {
            as_f32(ind.get("width"), 3.0)
        };
        let inset = inset_arr
            .and_then(|a| a.first())
            .map_or(4.0, |v| as_f32(Some(v), 4.0));
        (true, pos, thickness, inset, as_f32(ind.get("radius"), 1.5))
    } else {
        (false, IndicatorPos::Left, 3.0, 4.0, 1.5)
    };

    StudioGeometry {
        window_padding,
        window_radius,
        window_border_width,
        shadow_blur,
        shadow_y,
        rim_light,
        row_height,
        item_gap,
        hl_radius,
        hl_gradient_angle,
        hl_border_width,
        hl_glow_blur,
        hl_margin,
        hl_indicator_enabled,
        hl_indicator_position,
        hl_indicator_thickness,
        hl_indicator_inset,
        hl_indicator_radius,
        squeeze_highlight: root
            .get("squeeze_highlight")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        cells_vertical: root
            .get("cells_vertical")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    }
}

fn extract_companions(root: &Value) -> StudioCompanions {
    let st = root.get("status");
    let status = StudioStatus {
        padding: as_f32(st.and_then(|x| x.get("padding")), 6.0),
        radius: as_f32(st.and_then(|x| x.get("radius")), 7.0),
        separator_width: as_f32(st.and_then(|x| x.get("separator_width")), 1.0),
        gear_size: as_f32(st.and_then(|x| x.get("gear_size")), 15.0),
        background: as_str(st.and_then(|x| x.get("background")), "@surface"),
        normal: as_str(st.and_then(|x| x.get("normal")), "@gloss"),
        emphasized: as_str(st.and_then(|x| x.get("emphasized")), "@status_accent"),
        separator: as_str(st.and_then(|x| x.get("separator")), "@dim"),
        gear: as_str(st.and_then(|x| x.get("gear")), "@gloss"),
    };
    let pn = root.get("panel");
    let panel = StudioPanel {
        padding: as_f32(pn.and_then(|x| x.get("padding")), 10.0),
        radius: as_f32(pn.and_then(|x| x.get("radius")), 10.0),
        cell: as_f32(pn.and_then(|x| x.get("cell")), 46.0),
        cell_gap: as_f32(pn.and_then(|x| x.get("cell_gap")), 2.0),
        cell_radius: as_f32(pn.and_then(|x| x.get("cell_radius")), 6.0),
        pill_padding_x: as_f32(pn.and_then(|x| x.get("pill_padding_x")), 9.0),
        pill_padding_y: as_f32(pn.and_then(|x| x.get("pill_padding_y")), 3.0),
        background: as_str(pn.and_then(|x| x.get("background")), "@surface"),
        pill_fill: as_str(pn.and_then(|x| x.get("pill_fill")), "@accent"),
        highlight: as_str(pn.and_then(|x| x.get("highlight")), "@accent"),
    };
    let kb = root.get("keyboard");
    let keyboard = StudioKeyboard {
        key_width: as_f32(kb.and_then(|x| x.get("key_width")), 42.0),
        key_height: as_f32(kb.and_then(|x| x.get("key_height")), 50.0),
        root_key_width: as_f32(kb.and_then(|x| x.get("root_key_width")), 62.0),
        root_key_height: as_f32(kb.and_then(|x| x.get("root_key_height")), 66.0),
        gap: as_f32(kb.and_then(|x| x.get("gap")), 4.0),
        padding: as_f32(kb.and_then(|x| x.get("padding")), 8.0),
        radius: as_f32(kb.and_then(|x| x.get("radius")), 10.0),
        key_radius: as_f32(kb.and_then(|x| x.get("key_radius")), 6.0),
    };
    let mn = root.get("menu");
    let menu = StudioMenu {
        border_width: as_f32(mn.and_then(|x| x.get("border_width")), 1.0),
        radius: as_f32(mn.and_then(|x| x.get("radius")), 8.0),
        background: as_str(mn.and_then(|x| x.get("background")), "@menu_bg"),
        hover: as_str(mn.and_then(|x| x.get("hover")), "@menu_hover"),
        text: as_str(mn.and_then(|x| x.get("text")), "@text"),
        line: as_str(mn.and_then(|x| x.get("line")), "@edge"),
    };
    StudioCompanions {
        status,
        panel,
        keyboard,
        menu,
    }
}
