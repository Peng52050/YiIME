//! 外观的出口：主题列表、键盘配色、设置页的主题预览（都不要句柄），以及给候选条画笔换主题与字号档。

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

use ::jni::JNIEnv;
use ::jni::objects::{JObject, JString};
use ::jni::sys::{JNI_TRUE, jboolean, jbyteArray, jfloat, jlong, jstring};

use crate::appearance;
use crate::handle::Handle;

/// [`crate::appearance::ThemeEntry`] 列表的 JSON，按 PC 设置程序的顺序。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_yima_inputmethod_core_Native_themes<'local>(
    env: JNIEnv<'local>,
    _this: JObject<'local>,
) -> jstring {
    let Ok(themes) = catch_unwind(appearance::themes) else {
        tracing::error!("列主题时 panic");
        return std::ptr::null_mut();
    };
    string(env, serde_json::to_string(&themes).ok())
}

/// 主题在 `dark` 外观下的键盘配色（[`crate::appearance::KeyboardPalette`] 的 JSON）；没有这个主题时给缺省主题的。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_yima_inputmethod_core_Native_keyboardPalette<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    theme: JString<'local>,
    dark: jboolean,
) -> jstring {
    let Ok(theme) = env.get_string(&theme).map(String::from) else {
        return std::ptr::null_mut();
    };
    let Ok(palette) = catch_unwind(|| appearance::palette(&theme, dark == JNI_TRUE)) else {
        tracing::error!("推键盘配色时 panic");
        return std::ptr::null_mut();
    };
    string(env, serde_json::to_string(&palette).ok())
}

/// 主题预览：前 8 个字节是宽、高（大端 u32），后面是预乘 RGBA 像素（`Bitmap.copyPixelsFromBuffer` 直接吃）。画不出返回 null。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_yima_inputmethod_core_Native_themePreview<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    theme: JString<'local>,
    dark: jboolean,
    scale: jfloat,
    text_scale: jfloat,
) -> jbyteArray {
    let Ok(theme) = env.get_string(&theme).map(String::from) else {
        return std::ptr::null_mut();
    };
    let painted = catch_unwind(|| appearance::preview(&theme, dark == JNI_TRUE, scale, text_scale));
    let Ok(Some(pixmap)) = painted else {
        return std::ptr::null_mut();
    };
    let mut bytes = Vec::with_capacity(8 + pixmap.data().len());
    bytes.extend_from_slice(&pixmap.width().to_be_bytes());
    bytes.extend_from_slice(&pixmap.height().to_be_bytes());
    bytes.extend_from_slice(pixmap.data());
    env.byte_array_from_slice(&bytes)
        .map(|array| array.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

/// 候选条换主题与字号档（`text_scale` 是候选字与译文一起的倍数）；壳在键盘建起和设置改了时交。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_yima_inputmethod_core_Native_setAppearance<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    theme: JString<'local>,
    text_scale: jfloat,
) {
    if handle == 0 {
        return;
    }
    let Ok(theme) = env.get_string(&theme).map(String::from) else {
        return;
    };
    // SAFETY: 同 `super::frame`。
    let handle = unsafe { &mut *(handle as *mut Handle) };
    if let Some(strip) = &mut handle.strip {
        let _ = catch_unwind(AssertUnwindSafe(|| {
            strip.set_appearance(&theme, text_scale)
        }));
    }
}

/// 候选条换主题（含 `user/themes/` 外部主题与 `ThemeColorOverrides`）、字号档与密度预设（`comfortable` / `compact` / `ultra_compact`）。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_yima_inputmethod_core_Native_setAppearanceEx<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    user_dir: JString<'local>,
    theme: JString<'local>,
    text_scale: jfloat,
    density: JString<'local>,
) {
    if handle == 0 {
        return;
    }
    let (Ok(user_dir), Ok(theme), Ok(density)) = (
        env.get_string(&user_dir).map(String::from),
        env.get_string(&theme).map(String::from),
        env.get_string(&density).map(String::from),
    ) else {
        return;
    };
    // SAFETY: 同 `super::frame`。
    let handle = unsafe { &mut *(handle as *mut Handle) };
    if let Some(strip) = &mut handle.strip {
        let dir = (!user_dir.is_empty()).then(|| Path::new(&user_dir));
        let _ = catch_unwind(AssertUnwindSafe(|| {
            strip.set_appearance_ex(dir, &theme, text_scale, &density)
        }));
    }
}

/// 列出内置主题与用户 `themes/` 下的外部主题。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_yima_inputmethod_core_Native_themesWithUser<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    user_dir: JString<'local>,
) -> jstring {
    let Ok(user_dir) = env.get_string(&user_dir).map(String::from) else {
        return std::ptr::null_mut();
    };
    let Ok(list) = catch_unwind(|| appearance::themes_with_user(Path::new(&user_dir))) else {
        return std::ptr::null_mut();
    };
    string(env, serde_json::to_string(&list).ok())
}

/// 校验外部 `.zip` 主题包条目清单（JSON：`[{"name":"...","size":123}]`），防路径穿越与 zip bomb；
/// 通过返回 `{"ok":true,"entry":"theme.json"}`，失败返回 `{"ok":false,"message":"..."}`。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_yima_inputmethod_core_Native_validateThemeArchive<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    entries_json: JString<'local>,
) -> jstring {
    #[derive(serde::Deserialize)]
    struct ZipEntryMeta {
        name: String,
        size: u64,
    }
    let Ok(raw) = env.get_string(&entries_json).map(String::from) else {
        return std::ptr::null_mut();
    };
    let Ok(parsed) = serde_json::from_str::<Vec<ZipEntryMeta>>(&raw) else {
        return string(
            env,
            Some(r#"{"ok":false,"message":"主题包条目清单无效"}"#.to_owned()),
        );
    };
    let pairs: Vec<(String, u64)> = parsed.into_iter().map(|e| (e.name, e.size)).collect();
    let result = match appearance::validate_theme_zip_entries(&pairs) {
        Ok(entry) => serde_json::json!({"ok": true, "entry": entry}),
        Err(msg) => serde_json::json!({"ok": false, "message": msg}),
    };
    string(env, Some(result.to_string()))
}

/// 导入外部 `theme.json` 字符串至 `user/themes/<id>/theme.json`。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_yima_inputmethod_core_Native_importThemeJson<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    user_dir: JString<'local>,
    id: JString<'local>,
    json: JString<'local>,
) -> jstring {
    let (Ok(user_dir), Ok(id), Ok(json)) = (
        env.get_string(&user_dir).map(String::from),
        env.get_string(&id).map(String::from),
        env.get_string(&json).map(String::from),
    ) else {
        return std::ptr::null_mut();
    };
    let result = match appearance::import_theme_json(Path::new(&user_dir), &id, &json) {
        Ok(entry) => serde_json::json!({"ok": true, "id": entry.id, "name": entry.name}),
        Err(msg) => serde_json::json!({"ok": false, "message": msg}),
    };
    string(env, Some(result.to_string()))
}

/// 保存单套主题的色彩微调（`ThemeColorOverrides` JSON：`{"colors":{"accent":"#..."}}`）。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_yima_inputmethod_core_Native_saveThemeOverrides<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    user_dir: JString<'local>,
    theme_id: JString<'local>,
    json: JString<'local>,
) -> jstring {
    let (Ok(user_dir), Ok(theme_id), Ok(json)) = (
        env.get_string(&user_dir).map(String::from),
        env.get_string(&theme_id).map(String::from),
        env.get_string(&json).map(String::from),
    ) else {
        return std::ptr::null_mut();
    };
    let result = match appearance::save_overrides(Path::new(&user_dir), &theme_id, &json) {
        Ok(saved) => serde_json::json!({"ok": true, "colors": saved.colors}),
        Err(msg) => serde_json::json!({"ok": false, "message": msg}),
    };
    string(env, Some(result.to_string()))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_yima_inputmethod_core_Native_loadThemeOverrides<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    user_dir: JString<'local>,
    theme_id: JString<'local>,
) -> jstring {
    let (Ok(user_dir), Ok(theme_id)) = (
        env.get_string(&user_dir).map(String::from),
        env.get_string(&theme_id).map(String::from),
    ) else {
        return std::ptr::null_mut();
    };
    let loaded = appearance::load_overrides(Path::new(&user_dir), &theme_id);
    string(env, serde_json::to_string(&loaded).ok())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_yima_inputmethod_core_Native_clearThemeOverrides<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    user_dir: JString<'local>,
    theme_id: JString<'local>,
) -> jboolean {
    let (Ok(user_dir), Ok(theme_id)) = (
        env.get_string(&user_dir).map(String::from),
        env.get_string(&theme_id).map(String::from),
    ) else {
        return 0;
    };
    if appearance::clear_overrides(Path::new(&user_dir), &theme_id).is_ok() {
        JNI_TRUE
    } else {
        0
    }
}

fn string(env: JNIEnv<'_>, json: Option<String>) -> jstring {
    json.and_then(|json| env.new_string(json).ok())
        .map(JString::into_raw)
        .unwrap_or(std::ptr::null_mut())
}
