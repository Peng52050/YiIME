//! 主题自定义（Theme Studio）非破坏式 AST 回写与通用 JSONC 字节区间无损补丁器（`WBJ.1`）。

use serde_json::{Map, Value, json};

use super::super::jsonc;
use super::model::{
    IndicatorPos, StudioAdaptiveColor, StudioAppearance, StudioMaterial, ThemeStudioModel,
};

/// JSONC 语法校验错误（带精确 1-based 行列号）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsoncSyntaxError {
    pub line: usize,
    pub column: usize,
    pub message: String,
}

/// 校验 JSONC 语法并返回解析后的 `Value` 或精确行列号错误。
pub fn validate_jsonc_syntax(src: &str) -> Result<Value, JsoncSyntaxError> {
    jsonc::parse(src).map_err(|e| JsoncSyntaxError {
        line: e.line(),
        column: e.column(),
        message: e.to_string(),
    })
}

/// 将 `ThemeStudioModel` 非破坏式地回写进 `base` JSON AST：
/// 仅更新模型托管的字段与匹配到的 `highlight`/`hl_indicator` 节点，其余自定义节点 100% 原样保留。
pub fn apply_model_to_value(base: &Value, model: &ThemeStudioModel) -> Value {
    let mut root = base.clone();
    if !root.is_object() {
        root = json!({});
    }
    let obj = root.as_object_mut().unwrap();

    // 1. Meta
    let meta = ensure_obj(obj, "meta");
    meta.insert("id".to_owned(), json!(model.meta.id));
    meta.insert("name".to_owned(), json!(model.meta.name));
    meta.insert("author".to_owned(), json!(model.meta.author));
    meta.insert("license".to_owned(), json!(model.meta.license));
    match model.meta.appearance {
        StudioAppearance::Adaptive => {
            meta.remove("appearance");
        }
        StudioAppearance::Light => {
            meta.insert("appearance".to_owned(), json!("light"));
        }
        StudioAppearance::Dark => {
            meta.insert("appearance".to_owned(), json!("dark"));
        }
    }

    // 2. Material
    match &model.material {
        StudioMaterial::Opaque => {
            obj.remove("material");
        }
        StudioMaterial::Glass { tint, appearance } => {
            obj.insert(
                "material".to_owned(),
                json!({
                    "kind": "glass",
                    "tint": tint,
                    "appearance": appearance
                }),
            );
        }
        StudioMaterial::Image { path, nine_slice } => {
            obj.insert(
                "material".to_owned(),
                json!({
                    "kind": "image",
                    "path": path,
                    "nine_slice": nine_slice
                }),
            );
        }
    }

    // 3. Variables
    let vars = ensure_obj(obj, "variables");
    vars.retain(|k, _| model.variables.contains_key(k));
    for (k, v) in &model.variables {
        let jv = match v {
            StudioAdaptiveColor::Same(s) => json!(s),
            StudioAdaptiveColor::Pair { light, dark } => {
                json!({ "light": light, "dark": dark })
            }
        };
        vars.insert(k.clone(), jv);
    }

    // 4. Text
    let text = ensure_obj(obj, "text");
    if (model.text.gamma_light - model.text.gamma_dark).abs() < 0.001 {
        text.insert("gamma".to_owned(), json!(round2(model.text.gamma_light)));
    } else {
        text.insert(
            "gamma".to_owned(),
            json!({
                "light": round2(model.text.gamma_light),
                "dark": round2(model.text.gamma_dark),
            }),
        );
    }
    if model.text.families.is_empty() {
        text.remove("family");
    } else if model.text.families.len() == 1 {
        text.insert("family".to_owned(), json!(model.text.families[0]));
    } else {
        text.insert("family".to_owned(), json!(model.text.families));
    }
    let styles = ensure_obj(text, "styles");
    for (name, st) in &model.text.styles {
        let entry = ensure_obj(styles, name);
        entry.insert("size".to_owned(), json!(round1(st.size)));
        entry.insert("line_height".to_owned(), json!(round1(st.line_height)));
        entry.insert("weight".to_owned(), json!(weight_to_name(st.weight)));
    }

    // 5. Top-level presets
    obj.insert(
        "squeeze_highlight".to_owned(),
        json!(model.geometry.squeeze_highlight),
    );
    obj.insert(
        "cells_vertical".to_owned(),
        json!(model.geometry.cells_vertical),
    );

    // 6. Geometry (windows + components non-destructive patch)
    apply_geometry(obj, model);

    // 7. Companions
    apply_companions(obj, model);

    root
}

fn apply_geometry(obj: &mut Map<String, Value>, model: &ThemeStudioModel) {
    let g = &model.geometry;
    if let Some(windows) = obj.get_mut("windows").and_then(Value::as_object_mut) {
        for key in ["vertical", "horizontal"] {
            if let Some(win) = windows.get_mut(key).and_then(Value::as_object_mut) {
                win.insert("padding".to_owned(), json!(g.window_padding.map(round1)));
                win.insert("radius".to_owned(), json!(round1(g.window_radius)));
                if g.window_border_width > 0.05 {
                    let b = ensure_obj(win, "border");
                    b.insert("width".to_owned(), json!(round1(g.window_border_width)));
                    b.entry("color".to_owned())
                        .or_insert_with(|| json!("@edge"));
                } else {
                    win.remove("border");
                }
                let mut effects = Vec::new();
                if g.rim_light {
                    effects.push(json!({
                        "type": "inner-shadow", "x": 0, "y": 1, "blur": 0, "color": "@rim_light"
                    }));
                }
                if g.shadow_blur > 0.05 {
                    effects.push(json!({
                        "type": "drop-shadow",
                        "x": 0,
                        "y": round1(g.shadow_y),
                        "blur": round1(g.shadow_blur),
                        "color": "#00000050"
                    }));
                }
                if !effects.is_empty() {
                    win.insert("effects".to_owned(), Value::Array(effects));
                }
                if key == "vertical"
                    && let Some(children) = win.get_mut("children").and_then(Value::as_array_mut)
                {
                    for child in children {
                        if let Some(table) = child.get_mut("table").and_then(Value::as_object_mut) {
                            table.insert("row_height".to_owned(), json!(round1(g.row_height)));
                        }
                    }
                }
                if key == "horizontal"
                    && let Some(children) = win.get_mut("children").and_then(Value::as_array_mut)
                {
                    for child in children {
                        if child.get("when").and_then(Value::as_str) == Some("candidates")
                            && let Some(cobj) = child.as_object_mut()
                        {
                            cobj.insert("gap".to_owned(), json!(round1(g.item_gap)));
                        }
                    }
                }
            }
        }
    }

    if let Some(components) = obj.get_mut("components").and_then(Value::as_object_mut) {
        for comp_name in ["row", "item"] {
            if let Some(comp) = components.get_mut(comp_name) {
                patch_highlight_node(comp, g);
                patch_indicator_node(comp, g);
            }
        }
        if let Some(word) = components.get_mut("word") {
            patch_word_hl_text(
                word,
                model.text.hl_bold,
                model.text.hl_stroke_width,
                model.text.hl_glow_blur,
            );
        }
    }
}

fn patch_highlight_node(node: &mut Value, g: &super::model::StudioGeometry) {
    if node.get("id").and_then(Value::as_str) == Some("highlight")
        && let Some(obj) = node.as_object_mut()
    {
        obj.insert("radius".to_owned(), json!(round1(g.hl_radius)));
        obj.insert("margin".to_owned(), json!(g.hl_margin.map(round1)));
        obj.insert(
            "fill".to_owned(),
            json!({
                "linear": round1(g.hl_gradient_angle),
                "stops": ["@hl_bg_top", "@hl_bg_bottom"]
            }),
        );
        if g.hl_border_width > 0.05 {
            obj.insert(
                "border".to_owned(),
                json!({ "width": round1(g.hl_border_width), "color": "@hl_border" }),
            );
        } else {
            obj.remove("border");
        }
        if g.hl_glow_blur > 0.05 {
            obj.insert(
                "effects".to_owned(),
                json!([
                    { "type": "inner-shadow", "x": 0, "y": 1, "blur": 0, "color": "@hl_shine" },
                    { "type": "drop-shadow", "x": 0, "y": 1.5, "blur": round1(g.hl_glow_blur), "color": "@hl_glow" }
                ]),
            );
        }
        return;
    }
    if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
        for child in children {
            patch_highlight_node(child, g);
        }
    }
}

fn patch_indicator_node(node: &mut Value, g: &super::model::StudioGeometry) {
    if node.get("id").and_then(Value::as_str) == Some("hl_indicator")
        && let Some(obj) = node.as_object_mut()
    {
        if !g.hl_indicator_enabled {
            obj.insert("when".to_owned(), json!("never"));
            return;
        }
        obj.insert("when".to_owned(), json!("highlighted"));
        obj.insert("radius".to_owned(), json!(round1(g.hl_indicator_radius)));
        let inset = round1(g.hl_indicator_inset);
        let thick = round1(g.hl_indicator_thickness);
        match g.hl_indicator_position {
            IndicatorPos::Left => {
                obj.insert("inset".to_owned(), json!([inset, "auto", inset, 2.5]));
                obj.insert("width".to_owned(), json!(thick));
                obj.remove("height");
            }
            IndicatorPos::Right => {
                obj.insert("inset".to_owned(), json!([inset, 2.5, inset, "auto"]));
                obj.insert("width".to_owned(), json!(thick));
                obj.remove("height");
            }
            IndicatorPos::Bottom => {
                obj.insert("inset".to_owned(), json!(["auto", inset, 1.0, inset]));
                obj.insert("height".to_owned(), json!(thick));
                obj.remove("width");
            }
        }
        return;
    }
    if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
        for child in children {
            patch_indicator_node(child, g);
        }
    }
}

fn patch_word_hl_text(node: &mut Value, bold: bool, stroke: f32, glow: f32) {
    if node.get("type").and_then(Value::as_str) == Some("text")
        && node.get("bind").and_then(Value::as_str) == Some("text")
        && node.get("when").and_then(Value::as_str) == Some("highlighted")
        && let Some(obj) = node.as_object_mut()
    {
        obj.insert(
            "font".to_owned(),
            if bold {
                json!({ "base": "candidate", "weight": "semibold" })
            } else {
                json!("candidate")
            },
        );
        if stroke > 0.02 {
            obj.insert(
                "stroke".to_owned(),
                json!({ "width": round2(stroke), "color": "@hl_text_stroke" }),
            );
        } else {
            obj.remove("stroke");
        }
        if glow > 0.05 {
            obj.insert(
                "effects".to_owned(),
                json!([{ "type": "drop-shadow", "x": 0, "y": 0, "blur": round1(glow), "color": "@hl_text_glow" }]),
            );
        } else {
            obj.remove("effects");
        }
    }
    if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
        for child in children {
            patch_word_hl_text(child, bold, stroke, glow);
        }
    }
}

fn apply_companions(obj: &mut Map<String, Value>, model: &ThemeStudioModel) {
    let c = &model.companions;
    if let Some(st) = obj.get_mut("status").and_then(Value::as_object_mut) {
        st.insert("padding".to_owned(), json!(round1(c.status.padding)));
        st.insert("radius".to_owned(), json!(round1(c.status.radius)));
        st.insert(
            "separator_width".to_owned(),
            json!(round1(c.status.separator_width)),
        );
        st.insert("gear_size".to_owned(), json!(round1(c.status.gear_size)));
        st.insert("background".to_owned(), json!(c.status.background));
        st.insert("normal".to_owned(), json!(c.status.normal));
        st.insert("emphasized".to_owned(), json!(c.status.emphasized));
        st.insert("separator".to_owned(), json!(c.status.separator));
        st.insert("gear".to_owned(), json!(c.status.gear));
    }
    if let Some(pn) = obj.get_mut("panel").and_then(Value::as_object_mut) {
        pn.insert("padding".to_owned(), json!(round1(c.panel.padding)));
        pn.insert("radius".to_owned(), json!(round1(c.panel.radius)));
        pn.insert("cell".to_owned(), json!(round1(c.panel.cell)));
        pn.insert("cell_gap".to_owned(), json!(round1(c.panel.cell_gap)));
        pn.insert("cell_radius".to_owned(), json!(round1(c.panel.cell_radius)));
        pn.insert(
            "pill_padding_x".to_owned(),
            json!(round1(c.panel.pill_padding_x)),
        );
        pn.insert(
            "pill_padding_y".to_owned(),
            json!(round1(c.panel.pill_padding_y)),
        );
        pn.insert("background".to_owned(), json!(c.panel.background));
        pn.insert("pill_fill".to_owned(), json!(c.panel.pill_fill));
        pn.insert("highlight".to_owned(), json!(c.panel.highlight));
    }
    if let Some(kb) = obj.get_mut("keyboard").and_then(Value::as_object_mut) {
        kb.insert("key_width".to_owned(), json!(round1(c.keyboard.key_width)));
        kb.insert(
            "key_height".to_owned(),
            json!(round1(c.keyboard.key_height)),
        );
        kb.insert(
            "root_key_width".to_owned(),
            json!(round1(c.keyboard.root_key_width)),
        );
        kb.insert(
            "root_key_height".to_owned(),
            json!(round1(c.keyboard.root_key_height)),
        );
        kb.insert("gap".to_owned(), json!(round1(c.keyboard.gap)));
        kb.insert("padding".to_owned(), json!(round1(c.keyboard.padding)));
        kb.insert("radius".to_owned(), json!(round1(c.keyboard.radius)));
        kb.insert(
            "key_radius".to_owned(),
            json!(round1(c.keyboard.key_radius)),
        );
    }
    let mn = ensure_obj(obj, "menu");
    mn.insert(
        "border_width".to_owned(),
        json!(round1(c.menu.border_width)),
    );
    mn.insert("radius".to_owned(), json!(round1(c.menu.radius)));
    mn.insert("background".to_owned(), json!(c.menu.background));
    mn.insert("hover".to_owned(), json!(c.menu.hover));
    mn.insert("text".to_owned(), json!(c.menu.text));
    mn.insert("line".to_owned(), json!(c.menu.line));
}

/// 无损 JSONC 补丁器：纯变量改色时在原文件字节区间原位替换（含双态 `{ light, dark }` 与单态），
/// 100% 保留全部 `//` / `/* */` 注释与缩进；涉及结构改动时导出完整合并 JSON 并保留文件头注释。
pub fn patch_jsonc_lossless(raw_jsonc: &str, model: &ThemeStudioModel) -> String {
    if !model.structure_dirty {
        let mut out = raw_jsonc.to_owned();
        if let Some(vars_span) = find_object_span(&out, "variables") {
            let mut slice = out[vars_span.0..vars_span.1].to_owned();
            let mut patched_all = true;
            for (name, val) in &model.variables {
                if !patch_variable_entry(&mut slice, name, val) {
                    patched_all = false;
                }
            }
            if patched_all {
                out.replace_range(vars_span.0..vars_span.1, &slice);
                return out;
            }
        }
    }

    let leading_end = skip_ws_and_comments(raw_jsonc.as_bytes(), 0);
    let leading_comments = &raw_jsonc[..leading_end];
    let merged = apply_model_to_value(&model.base_value, model);
    let body = serde_json::to_string_pretty(&merged).unwrap_or_default();
    if leading_comments.is_empty() {
        format!("{body}\n")
    } else if leading_comments.ends_with('\n') {
        format!("{leading_comments}{body}\n")
    } else {
        format!("{leading_comments}\n{body}\n")
    }
}

/// 跳过空白、`//` 行注释与 `/* */` 块注释，返回下一个有效词法字节下标。
fn skip_ws_and_comments(bytes: &[u8], mut i: usize) -> usize {
    while i < bytes.len() {
        match bytes[i] {
            b' ' | b'\t' | b'\r' | b'\n' => i += 1,
            b'/' if i + 1 < bytes.len() && bytes[i + 1] == b'/' => {
                i += 2;
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            b'/' if i + 1 < bytes.len() && bytes[i + 1] == b'*' => {
                i += 2;
                let mut closed = false;
                while i + 1 < bytes.len() {
                    if bytes[i] == b'*' && bytes[i + 1] == b'/' {
                        i += 2;
                        closed = true;
                        break;
                    }
                    i += 1;
                }
                if !closed {
                    return bytes.len();
                }
            }
            _ => break,
        }
    }
    i
}

/// 跳过一个 JSON 字符串字面量（`bytes[start] == b'"'`），正确处理 `\"`、`\\` 等转义。
/// 返回闭合引号后的字节下标，以及引号内部内容区间 `(inner_start, inner_end)`。
fn scan_string(bytes: &[u8], start: usize) -> Option<(usize, usize, usize)> {
    if bytes.get(start) != Some(&b'"') {
        return None;
    }
    let inner_start = start + 1;
    let mut i = inner_start;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => {
                i = (i + 2).min(bytes.len());
            }
            b'"' => {
                return Some((i + 1, inner_start, i));
            }
            _ => i += 1,
        }
    }
    None
}

/// 跳过任意完整 JSONC 值（对象、数组、字符串或标量），返回该值结束后的字节下标。
fn skip_value(bytes: &[u8], start: usize) -> Option<usize> {
    let mut i = skip_ws_and_comments(bytes, start);
    let first = *bytes.get(i)?;
    match first {
        b'"' => scan_string(bytes, i).map(|(next, _, _)| next),
        b'{' | b'[' => {
            let mut stack = vec![first];
            i += 1;
            while i < bytes.len() {
                i = skip_ws_and_comments(bytes, i);
                if i >= bytes.len() {
                    return None;
                }
                match bytes[i] {
                    b'"' => {
                        let (next, _, _) = scan_string(bytes, i)?;
                        i = next;
                    }
                    b'{' | b'[' => {
                        stack.push(bytes[i]);
                        i += 1;
                    }
                    b'}' => {
                        if stack.pop() != Some(b'{') {
                            return None;
                        }
                        i += 1;
                        if stack.is_empty() {
                            return Some(i);
                        }
                    }
                    b']' => {
                        if stack.pop() != Some(b'[') {
                            return None;
                        }
                        i += 1;
                        if stack.is_empty() {
                            return Some(i);
                        }
                    }
                    _ => i += 1,
                }
            }
            None
        }
        _ => {
            while i < bytes.len() {
                match bytes[i] {
                    b',' | b'}' | b']' | b' ' | b'\t' | b'\r' | b'\n' => break,
                    b'/' if i + 1 < bytes.len() && matches!(bytes[i + 1], b'/' | b'*') => {
                        break;
                    }
                    _ => i += 1,
                }
            }
            Some(i)
        }
    }
}

/// 在 JSONC 对象 `obj_src`（必须以 `{` 开头，允许前导注释/空白）的直接键（depth=1）中查找 `key`，
/// 返回对应值起止字节区间 `(val_start, val_end)`；完全忽略注释与字符串中的伪匹配。
fn find_direct_member_value_span(obj_src: &str, key: &str) -> Option<(usize, usize)> {
    let bytes = obj_src.as_bytes();
    let mut i = skip_ws_and_comments(bytes, 0);
    if bytes.get(i) != Some(&b'{') {
        return None;
    }
    i += 1;
    loop {
        i = skip_ws_and_comments(bytes, i);
        match bytes.get(i).copied() {
            Some(b'}') | None => return None,
            Some(b',') => {
                i += 1;
                continue;
            }
            Some(b'"') => {
                let (after_key, k_start, k_end) = scan_string(bytes, i)?;
                let member_key = &obj_src[k_start..k_end];
                let colon_pos = skip_ws_and_comments(bytes, after_key);
                if bytes.get(colon_pos) != Some(&b':') {
                    return None;
                }
                let val_start = skip_ws_and_comments(bytes, colon_pos + 1);
                let val_end = skip_value(bytes, val_start)?;
                if member_key == key {
                    return Some((val_start, val_end));
                }
                i = val_end;
            }
            _ => return None,
        }
    }
}

fn find_object_span(src: &str, key: &str) -> Option<(usize, usize)> {
    let (val_start, val_end) = find_direct_member_value_span(src, key)?;
    if src.as_bytes().get(val_start) == Some(&b'{') {
        Some((val_start, val_end))
    } else {
        None
    }
}

fn patch_variable_entry(slice: &mut String, name: &str, val: &StudioAdaptiveColor) -> bool {
    let Some((val_start, val_end)) = find_direct_member_value_span(slice, name) else {
        return false;
    };
    let first = slice.as_bytes().get(val_start).copied();
    match (first, val) {
        (Some(b'"'), StudioAdaptiveColor::Same(hex)) => {
            if let Some((_, inner_start, inner_end)) = scan_string(slice.as_bytes(), val_start) {
                slice.replace_range(inner_start..inner_end, hex);
                return true;
            }
            false
        }
        (Some(b'{'), StudioAdaptiveColor::Pair { light, dark }) => {
            let mut sub = slice[val_start..val_end].to_owned();
            let ok_l = replace_quoted_field(&mut sub, "light", light);
            let ok_d = replace_quoted_field(&mut sub, "dark", dark);
            if ok_l && ok_d {
                slice.replace_range(val_start..val_end, &sub);
                true
            } else {
                false
            }
        }
        _ => false,
    }
}

fn replace_quoted_field(obj_slice: &mut String, field: &str, new_val: &str) -> bool {
    let Some((val_start, _)) = find_direct_member_value_span(obj_slice, field) else {
        return false;
    };
    let Some((_, inner_start, inner_end)) = scan_string(obj_slice.as_bytes(), val_start) else {
        return false;
    };
    obj_slice.replace_range(inner_start..inner_end, new_val);
    true
}

fn ensure_obj<'a>(parent: &'a mut Map<String, Value>, key: &str) -> &'a mut Map<String, Value> {
    if !parent.get(key).is_some_and(Value::is_object) {
        parent.insert(key.to_owned(), Value::Object(Map::new()));
    }
    parent.get_mut(key).unwrap().as_object_mut().unwrap()
}

fn round1(v: f32) -> f32 {
    (v * 10.0).round() / 10.0
}

fn round2(v: f32) -> f32 {
    (v * 100.0).round() / 100.0
}

fn weight_to_name(w: u16) -> &'static str {
    match w {
        0..=149 => "thin",
        150..=249 => "extralight",
        250..=349 => "light",
        350..=449 => "regular",
        450..=549 => "medium",
        550..=649 => "semibold",
        650..=749 => "bold",
        750..=849 => "extrabold",
        _ => "black",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lexical_patcher_ignores_comments_braces_and_escaped_strings() {
        let raw = r##"// "variables": { "accent": "#000000" }
/* 块注释中的假对象:
   "variables": { "accent": "#111111" }
*/
{
  "schema": 1,
  "meta": {
    "id": "lex-test",
    "name": "含 } 与 \" // /* 的名称"
  },
  "variables": {
    // 行注释里的 "accent": "#222222"
    /* 块注释里的 { "accent": "#333333", "light": "#444444" } */
    "accent": {
      // nested comment "light": "#555555"
      "light": "#2d52c9",
      "dark": "#415fcd"
    },
    "surface": "#ffffff"
  }
}"##;
        let mut model = ThemeStudioModel::from_jsonc(raw).unwrap();
        model.variables.insert(
            "accent".to_owned(),
            StudioAdaptiveColor::Pair {
                light: "#123456".to_owned(),
                dark: "#654321".to_owned(),
            },
        );
        let patched = patch_jsonc_lossless(raw, &model);
        assert!(patched.contains(r##"// "variables": { "accent": "#000000" }"##));
        assert!(patched.contains(r##"/* 块注释中的假对象:"##));
        assert!(patched.contains(r##"// 行注释里的 "accent": "#222222""##));
        assert!(
            patched.contains(r##"/* 块注释里的 { "accent": "#333333", "light": "#444444" } */"##)
        );
        assert!(patched.contains(r##"// nested comment "light": "#555555""##));
        assert!(patched.contains(r##""light": "#123456""##));
        assert!(patched.contains(r##""dark": "#654321""##));
        let reparsed = validate_jsonc_syntax(&patched).expect("patched jsonc must remain valid");
        assert_eq!(reparsed["variables"]["accent"]["light"], "#123456");
        assert_eq!(reparsed["variables"]["accent"]["dark"], "#654321");
        assert_eq!(reparsed["meta"]["name"], "含 } 与 \" // /* 的名称");
    }
}
