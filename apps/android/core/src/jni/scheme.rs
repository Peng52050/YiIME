//! 方案、形码、`[scheme.overlay]`、简码、辅码、反查与局域网导入的 JNI 出口（`WBO.6` / `WBO.7`）。

use std::panic::catch_unwind;
use std::path::Path;

use ::jni::JNIEnv;
use ::jni::objects::{JObject, JString};
use ::jni::sys::{JNI_FALSE, jboolean, jchar, jint, jlong, jstring};

use super::{frame, with_session};
use crate::session::SchemeOverlayFlags;
use crate::store;

fn to_jstring<'local>(env: JNIEnv<'local>, json: String) -> jstring {
    env.new_string(json)
        .map(JString::into_raw)
        .unwrap_or(std::ptr::null_mut())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_yima_inputmethod_core_Native_applySchemeOverlay<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    overlay_json: JString<'local>,
) -> jstring {
    let Ok(json) = env.get_string(&overlay_json).map(String::from) else {
        return std::ptr::null_mut();
    };
    let flags: SchemeOverlayFlags = match serde_json::from_str(&json) {
        Ok(flags) => flags,
        Err(error) => {
            tracing::warn!(%error, "方案 overlay JSON 解不开");
            return std::ptr::null_mut();
        }
    };
    frame(env, handle, |session| session.apply_scheme_overlay(&flags))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_yima_inputmethod_core_Native_setShapeScheme<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    id: JString<'local>,
    mixed: jboolean,
    clear_on_empty: jboolean,
    ding_mode: JString<'local>,
) -> jstring {
    let (Ok(id), Ok(ding_mode)) = (
        env.get_string(&id).map(String::from),
        env.get_string(&ding_mode).map(String::from),
    ) else {
        return std::ptr::null_mut();
    };
    frame(env, handle, |session| {
        session.set_shape_scheme(
            &id,
            mixed != JNI_FALSE,
            clear_on_empty != JNI_FALSE,
            &ding_mode,
        )
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_yima_inputmethod_core_Native_toggleDingMode<'local>(
    env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
) -> jstring {
    frame(env, handle, |session| session.toggle_ding_mode())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_yima_inputmethod_core_Native_setSchemeShortcodes<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    table_text: JString<'local>,
) -> jint {
    let Ok(text) = env.get_string(&table_text).map(String::from) else {
        return -1;
    };
    with_session(handle, |session| session.set_scheme_shortcodes(&text))
        .and_then(|n| jint::try_from(n).ok())
        .unwrap_or(-1)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_yima_inputmethod_core_Native_setAuxConfig<'local>(
    env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    enabled: jboolean,
    trigger_key: jchar,
) -> jstring {
    let key = char::from_u32(u32::from(trigger_key)).unwrap_or(';');
    frame(env, handle, |session| {
        session.set_aux_config(enabled != JNI_FALSE, key)
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_yima_inputmethod_core_Native_setReverseLookup<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    enabled: jboolean,
    shape_prefix: JString<'local>,
    pinyin_prefix: JString<'local>,
    show_main_code: jboolean,
    show_toned_pinyin: jboolean,
) -> jstring {
    let (Ok(shape_prefix), Ok(pinyin_prefix)) = (
        env.get_string(&shape_prefix).map(String::from),
        env.get_string(&pinyin_prefix).map(String::from),
    ) else {
        return std::ptr::null_mut();
    };
    frame(env, handle, |session| {
        session.set_reverse_lookup(
            enabled != JNI_FALSE,
            &shape_prefix,
            &pinyin_prefix,
            show_main_code != JNI_FALSE,
            show_toned_pinyin != JNI_FALSE,
        )
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_yima_inputmethod_core_Native_schemes<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    data_dir: JString<'local>,
    user_dir: JString<'local>,
) -> jstring {
    let (Ok(data_dir), Ok(user_dir)) = (
        env.get_string(&data_dir).map(String::from),
        env.get_string(&user_dir).map(String::from),
    ) else {
        return std::ptr::null_mut();
    };
    let Ok(list) = catch_unwind(|| store::list_schemes(Path::new(&data_dir), Path::new(&user_dir)))
    else {
        return std::ptr::null_mut();
    };
    serde_json::to_string(&list)
        .ok()
        .map_or(std::ptr::null_mut(), |json| to_jstring(env, json))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_yima_inputmethod_core_Native_importScheme<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    user_dir: JString<'local>,
    source_path: JString<'local>,
) -> jstring {
    let (Ok(user_dir), Ok(source_path)) = (
        env.get_string(&user_dir).map(String::from),
        env.get_string(&source_path).map(String::from),
    ) else {
        return std::ptr::null_mut();
    };
    let Ok(result) =
        catch_unwind(|| store::import_scheme_file(Path::new(&source_path), Path::new(&user_dir)))
    else {
        return std::ptr::null_mut();
    };
    serde_json::to_string(&result)
        .ok()
        .map_or(std::ptr::null_mut(), |json| to_jstring(env, json))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_yima_inputmethod_core_Native_removeScheme<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    user_dir: JString<'local>,
    id: JString<'local>,
) -> jstring {
    let (Ok(user_dir), Ok(id)) = (
        env.get_string(&user_dir).map(String::from),
        env.get_string(&id).map(String::from),
    ) else {
        return std::ptr::null_mut();
    };
    let Ok(result) = catch_unwind(|| store::remove_scheme(Path::new(&user_dir), &id)) else {
        return std::ptr::null_mut();
    };
    serde_json::to_string(&result)
        .ok()
        .map_or(std::ptr::null_mut(), |json| to_jstring(env, json))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_yima_inputmethod_core_Native_importLanScheme<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    user_dir: JString<'local>,
    payload_json: JString<'local>,
) -> jstring {
    let (Ok(user_dir), Ok(payload_json)) = (
        env.get_string(&user_dir).map(String::from),
        env.get_string(&payload_json).map(String::from),
    ) else {
        return std::ptr::null_mut();
    };
    let Ok(result) =
        catch_unwind(|| store::import_lan_scheme_payload(Path::new(&user_dir), &payload_json))
    else {
        return std::ptr::null_mut();
    };
    serde_json::to_string(&result)
        .ok()
        .map_or(std::ptr::null_mut(), |json| to_jstring(env, json))
}
