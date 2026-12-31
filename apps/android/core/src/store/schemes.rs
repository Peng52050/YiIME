//! 输入方案与形码生态（`WBO.6`）：内置形码方案（`wubi86` / `yima` / `yima_easy` / `yima_yi`）、
//! 用户自定义 `schemes/` 导入与删除、方案简码表持久化，以及净室局域网方案包校验/落盘钩子（`WBO.7`）。

use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use yiime_core::ShortcodeTable;
use yiime_dictionary::CodeTable;

/// 单包最大允许大小（16 MiB），防止恶意包耗尽磁盘或内存。
pub const MAX_SCHEME_BYTES: u64 = 16 * 1024 * 1024;

/// 局域网导入包最大 JSON 字节数（4 MiB）。
pub const MAX_LAN_PAYLOAD_BYTES: usize = 4 * 1024 * 1024;

/// 供设置页与键盘展示的方案条目。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SchemeEntry {
    pub id: String,
    pub name: String,
    /// `wubi86` / `yima` / `yima_easy` / `yima_yi` / `custom`。
    pub kind: String,
    /// `auto` / `fixed_3` / `fixed_4` / `ding_set`。
    pub ding_mode: String,
    pub has_table: bool,
    pub is_custom: bool,
    pub shortcodes_count: usize,
    pub aux_code_enabled: bool,
    pub reverse_prefix: String,
}

/// 方案级 `[scheme.overlay]` 与导入元信息清单（纯 JSON，无额外 TOML 依赖）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SchemeManifest {
    pub id: String,
    pub name: String,
    #[serde(default = "default_custom_kind")]
    pub kind: String,
    #[serde(default = "default_auto_mode")]
    pub input_mode: String,
    #[serde(default)]
    pub ding_pattern: Option<String>,
    #[serde(default)]
    pub table_file: Option<String>,
    #[serde(default)]
    pub wubi_phrases: bool,
    #[serde(default)]
    pub auto_commit: Option<bool>,
    #[serde(default)]
    pub top: Option<bool>,
    #[serde(default)]
    pub clear_on_empty: bool,
    #[serde(default)]
    pub aux_enabled: Option<bool>,
    #[serde(default)]
    pub auto_frequency: Option<bool>,
    #[serde(default)]
    pub learn_records: Option<bool>,
    #[serde(default)]
    pub sentence_input: Option<bool>,
    #[serde(default)]
    pub reverse_prefix: Option<String>,
    #[serde(default)]
    pub shortcodes: Option<String>,
}

/// 局域网导入方案包载荷（净室接口：仅接受经校验的 JSON 载荷，零 GPL 外部代码拷贝）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanSchemePayload {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    #[serde(default = "default_auto_mode")]
    pub input_mode: String,
    #[serde(default)]
    pub table_format: Option<String>,
    #[serde(default)]
    pub table_content: Option<String>,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub shortcodes: Option<String>,
    #[serde(default)]
    pub overlay: Option<LanSchemeOverlay>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanSchemeOverlay {
    pub aux_enabled: Option<bool>,
    pub auto_frequency: Option<bool>,
    pub learn_records: Option<bool>,
    pub sentence_input: Option<bool>,
    pub auto_commit: Option<bool>,
    pub top: Option<bool>,
    pub clear_on_empty: Option<bool>,
    pub reverse_prefix: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SchemeOpResult {
    pub ok: bool,
    pub id: String,
    pub message: String,
}

fn default_custom_kind() -> String {
    "custom".to_owned()
}

fn default_auto_mode() -> String {
    "auto".to_owned()
}

/// 用户自定义方案根目录：`user/schemes/`。
pub fn schemes_dir(user_dir: &Path) -> PathBuf {
    user_dir.join("schemes")
}

/// 校验并归一化方案 id：只允许 ASCII 字母/数字/`-`/`_`，禁止路径分隔符与 `.`/`..`。
pub fn sanitize_scheme_id(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 48 {
        return Err("方案标识长度需在 1～48 之间".to_owned());
    }
    if trimmed.contains("..")
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Err("方案标识只能包含字母、数字、下划线或连字符".to_owned());
    }
    Ok(trimmed.to_ascii_lowercase())
}

/// 检查相对文件名不包含路径穿越、盘符、分隔符或空字节。
fn is_safe_filename(name: &str) -> bool {
    if name.is_empty() || name.contains('\0') || name.contains('/') || name.contains('\\') {
        return false;
    }
    let path = Path::new(name);
    let mut comps = path.components();
    matches!(comps.next(), Some(Component::Normal(_))) && comps.next().is_none()
}

/// 查找内置或用户自定义方案对应的码表文件。
pub fn find_scheme_table(data_dir: &Path, user_dir: &Path, id: &str) -> Option<PathBuf> {
    let safe_id = sanitize_scheme_id(id).ok()?;
    let candidates = match safe_id.as_str() {
        "wubi86" | "wubi" => vec![data_dir.join("wubi86.qj"), data_dir.join("wubi86.tsv")],
        "yima" => vec![
            data_dir.join("schemes/yima/yima.qj"),
            data_dir.join("yima.qj"),
            data_dir.join("yima.tsv"),
        ],
        "yima_easy" => vec![
            data_dir.join("schemes/yima_easy/yima_easy.qj"),
            data_dir.join("yima_easy.qj"),
            data_dir.join("yima_easy.tsv"),
        ],
        "yima_easy_fixed3" => vec![
            data_dir.join("schemes/yima_easy_fixed3/yima_easy_fixed3.qj"),
            data_dir.join("schemes/yima_easy_fixed3/table.tsv"),
            data_dir.join("yima_easy_fixed3.tsv"),
        ],
        "yima_yi" => vec![
            data_dir.join("schemes/yima_yi/yima_yi.qj"),
            data_dir.join("yima_yi.qj"),
            data_dir.join("yima_yi.tsv"),
        ],
        "yima_yi_fixed3" => vec![
            data_dir.join("schemes/yima_yi_fixed3/yima_yi_fixed3.qj"),
            data_dir.join("schemes/yima_yi_fixed3/table.tsv"),
            data_dir.join("yima_yi_fixed3.tsv"),
        ],
        _ => Vec::new(),
    };
    for path in candidates {
        if let Some(compat) = yiime_format::find_compatible_file(&path)
            && compat.is_file()
        {
            return Some(compat);
        }
        if path.is_file() {
            return Some(path);
        }
    }
    let dir = schemes_dir(user_dir).join(&safe_id);
    if !dir.is_dir() {
        return None;
    }
    if let Some(manifest) = load_scheme_manifest(user_dir, &safe_id)
        && let Some(file) = manifest.table_file
        && is_safe_filename(&file)
    {
        let p = dir.join(file);
        if p.is_file() {
            return Some(p);
        }
    }
    for name in ["table.qj", "table.yi", "table.tsv", "table.txt"] {
        let p = dir.join(name);
        if p.is_file() {
            return Some(p);
        }
    }
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return None;
    };
    for entry in rd.filter_map(Result::ok) {
        let p = entry.path();
        if p.is_file()
            && p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|ext| matches!(ext, "qj" | "yi" | "tsv" | "txt"))
        {
            return Some(p);
        }
    }
    None
}

/// 读取用户自定义方案的 `scheme.json`。
pub fn load_scheme_manifest(user_dir: &Path, id: &str) -> Option<SchemeManifest> {
    let safe = sanitize_scheme_id(id).ok()?;
    let path = schemes_dir(user_dir).join(safe).join("scheme.json");
    let raw = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

/// 列出内置方案与用户 `schemes/` 下的自定义方案。
pub fn list_schemes(data_dir: &Path, user_dir: &Path) -> Vec<SchemeEntry> {
    let builtins = [
        ("wubi86", "五笔 86", "fixed_4"),
        ("yima", "逸码 V20", "ding_set"),
        ("yima_easy", "易码 42 顶", "ding_set"),
        ("yima_easy_fixed3", "易码（三定）", "fixed_3"),
        ("yima_yi", "奕码（42顶）", "ding_set"),
        ("yima_yi_fixed3", "奕码（三定）", "fixed_3"),
    ];
    let mut entries: Vec<SchemeEntry> = builtins
        .into_iter()
        .map(|(id, name, ding_mode)| {
            let shortcodes_count = load_scheme_shortcodes(user_dir, id).len();
            SchemeEntry {
                id: id.to_owned(),
                name: name.to_owned(),
                kind: id.to_owned(),
                ding_mode: ding_mode.to_owned(),
                has_table: find_scheme_table(data_dir, user_dir, id).is_some(),
                is_custom: false,
                shortcodes_count,
                aux_code_enabled: true,
                reverse_prefix: "z".to_owned(),
            }
        })
        .collect();

    let Ok(rd) = std::fs::read_dir(schemes_dir(user_dir)) else {
        return entries;
    };
    let mut custom_ids: Vec<String> = rd
        .filter_map(Result::ok)
        .filter(|e| e.path().is_dir())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|name| sanitize_scheme_id(name).is_ok())
        .collect();
    custom_ids.sort();
    for id in custom_ids {
        let manifest = load_scheme_manifest(user_dir, &id);
        let shortcodes_count = load_scheme_shortcodes(user_dir, &id).len();
        entries.push(SchemeEntry {
            name: manifest
                .as_ref()
                .map(|m| m.name.clone())
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| id.clone()),
            kind: manifest
                .as_ref()
                .map(|m| m.kind.clone())
                .unwrap_or_else(default_custom_kind),
            ding_mode: manifest
                .as_ref()
                .map(|m| m.input_mode.clone())
                .unwrap_or_else(default_auto_mode),
            has_table: find_scheme_table(data_dir, user_dir, &id).is_some(),
            is_custom: true,
            shortcodes_count,
            aux_code_enabled: manifest
                .as_ref()
                .and_then(|m| m.aux_enabled)
                .unwrap_or(true),
            reverse_prefix: manifest
                .as_ref()
                .and_then(|m| m.reverse_prefix.clone())
                .unwrap_or_else(|| "z".to_owned()),
            id,
        });
    }
    entries
}

/// 从 SAF 拷贝来的本地文件导入自定义方案（支持 `.json` 清单或 `.tsv`/`.txt`/`.qj`/`.yi` 码表）。
pub fn import_scheme_file(source: &Path, user_dir: &Path) -> SchemeOpResult {
    let fail = |msg: String| SchemeOpResult {
        ok: false,
        id: String::new(),
        message: msg,
    };
    let meta = match std::fs::metadata(source) {
        Ok(m) if m.is_file() => m,
        _ => return fail("方案文件不存在".to_owned()),
    };
    if meta.len() > MAX_SCHEME_BYTES {
        return fail("方案文件超过 16 MiB 上限".to_owned());
    }
    let ext = source
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    if ext == "json" {
        let raw = match std::fs::read_to_string(source) {
            Ok(s) => s,
            Err(e) => return fail(format!("读取方案清单失败：{e}")),
        };
        let manifest: SchemeManifest = match serde_json::from_str(&raw) {
            Ok(m) => m,
            Err(e) => return fail(format!("方案清单格式无效：{e}")),
        };
        let id = match sanitize_scheme_id(&manifest.id) {
            Ok(id) => id,
            Err(e) => return fail(e),
        };
        let dir = schemes_dir(user_dir).join(&id);
        if let Err(e) = std::fs::create_dir_all(&dir) {
            return fail(format!("创建方案目录失败：{e}"));
        }
        if let Some(sc) = &manifest.shortcodes
            && let Err(e) = save_scheme_shortcodes(user_dir, &id, sc)
        {
            return fail(e);
        }
        let body = serde_json::to_string_pretty(&manifest).unwrap_or(raw);
        if let Err(e) = std::fs::write(dir.join("scheme.json"), body) {
            return fail(format!("写入方案清单失败：{e}"));
        }
        return SchemeOpResult {
            ok: true,
            id: id.clone(),
            message: format!("已导入方案「{}」", manifest.name),
        };
    }

    if !matches!(ext.as_str(), "tsv" | "txt" | "qj" | "yi") {
        return fail("仅支持 .tsv / .txt / .qj / .yi / .json 方案文件".to_owned());
    }
    let stem = source
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("custom");
    let id = match sanitize_scheme_id(stem) {
        Ok(id) => id,
        Err(e) => return fail(e),
    };
    let dir = schemes_dir(user_dir).join(&id);
    if let Err(e) = std::fs::create_dir_all(&dir) {
        return fail(format!("创建方案目录失败：{e}"));
    }
    let dst_name = format!("table.{ext}");
    let dst = dir.join(&dst_name);
    if let Err(e) = std::fs::copy(source, &dst) {
        return fail(format!("复制码表失败：{e}"));
    }
    if CodeTable::from_path(&dst).is_err() {
        let _ = std::fs::remove_dir_all(&dir);
        return fail("码表解析失败，请确认格式为「词\\t编码」".to_owned());
    }
    let manifest = SchemeManifest {
        id: id.clone(),
        name: stem.to_owned(),
        kind: default_custom_kind(),
        input_mode: default_auto_mode(),
        table_file: Some(dst_name),
        ..SchemeManifest::default()
    };
    let _ = std::fs::write(
        dir.join("scheme.json"),
        serde_json::to_string_pretty(&manifest).unwrap_or_default(),
    );
    SchemeOpResult {
        ok: true,
        id: id.clone(),
        message: format!("已导入自定义方案「{stem}」"),
    }
}

/// 删除用户自定义方案。
pub fn remove_scheme(user_dir: &Path, id: &str) -> SchemeOpResult {
    let safe = match sanitize_scheme_id(id) {
        Ok(id) => id,
        Err(e) => {
            return SchemeOpResult {
                ok: false,
                id: id.to_owned(),
                message: e,
            };
        }
    };
    let dir = schemes_dir(user_dir).join(&safe);
    if !dir.exists() {
        return SchemeOpResult {
            ok: false,
            id: safe,
            message: "未找到该自定义方案".to_owned(),
        };
    }
    match std::fs::remove_dir_all(&dir) {
        Ok(()) => SchemeOpResult {
            ok: true,
            id: safe,
            message: "已删除自定义方案".to_owned(),
        },
        Err(e) => SchemeOpResult {
            ok: false,
            id: safe,
            message: format!("删除方案失败：{e}"),
        },
    }
}

/// 保存方案简码文本到 `user/schemes/<id>/shortcodes.tsv`。
pub fn save_scheme_shortcodes(user_dir: &Path, id: &str, raw: &str) -> Result<usize, String> {
    let safe = sanitize_scheme_id(id)?;
    let parsed = ShortcodeTable::parse_text(raw);
    let dir = schemes_dir(user_dir).join(safe);
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建简码目录失败：{e}"))?;
    std::fs::write(dir.join("shortcodes.tsv"), raw).map_err(|e| format!("写入简码失败：{e}"))?;
    Ok(parsed.len())
}

/// 读取方案简码表；不存在返回空表。
pub fn load_scheme_shortcodes(user_dir: &Path, id: &str) -> ShortcodeTable {
    let Ok(safe) = sanitize_scheme_id(id) else {
        return ShortcodeTable::default();
    };
    let path = schemes_dir(user_dir).join(safe).join("shortcodes.tsv");
    let Ok(raw) = std::fs::read_to_string(path) else {
        return ShortcodeTable::default();
    };
    ShortcodeTable::parse_text(&raw)
}

/// 校验并落盘经局域网扫码/配对传入的方案包 JSON 载荷（净室接口）。
pub fn import_lan_scheme_payload(user_dir: &Path, payload_json: &str) -> SchemeOpResult {
    let fail = |id: String, message: String| SchemeOpResult {
        ok: false,
        id,
        message,
    };
    if payload_json.len() > MAX_LAN_PAYLOAD_BYTES {
        return fail(String::new(), "局域网方案包超出 4 MiB 上限".to_owned());
    }
    let payload: LanSchemePayload = match serde_json::from_str(payload_json) {
        Ok(p) => p,
        Err(e) => return fail(String::new(), format!("方案包 JSON 无法解析：{e}")),
    };
    if payload.schema_version != 1 {
        return fail(
            payload.id,
            format!("不支持的方案包版本：{}", payload.schema_version),
        );
    }
    let id = match sanitize_scheme_id(&payload.id) {
        Ok(id) => id,
        Err(e) => return fail(payload.id, e),
    };
    if payload.name.trim().is_empty() {
        return fail(id, "方案名称不能为空".to_owned());
    }
    if let Some(sha) = &payload.sha256 {
        let valid_hex = sha.len() == 64 && sha.bytes().all(|b| b.is_ascii_hexdigit());
        if !valid_hex {
            return fail(id, "方案包 SHA-256 校验值格式无效".to_owned());
        }
    }
    let dir = schemes_dir(user_dir).join(&id);
    if let Err(e) = std::fs::create_dir_all(&dir) {
        return fail(id, format!("创建方案目录失败：{e}"));
    }

    let mut table_file = None;
    if let Some(content) = &payload.table_content {
        let format = payload
            .table_format
            .as_deref()
            .unwrap_or("tsv")
            .to_ascii_lowercase();
        if !matches!(format.as_str(), "tsv" | "txt") {
            return fail(id, "局域网直传码表仅支持 tsv/txt 文本格式".to_owned());
        }
        let name = format!("table.{format}");
        let dst = dir.join(&name);
        if let Err(e) = std::fs::write(&dst, content) {
            return fail(id, format!("写入码表失败：{e}"));
        }
        if CodeTable::from_path(&dst).is_err() {
            let _ = std::fs::remove_dir_all(&dir);
            return fail(id, "码表内容校验失败".to_owned());
        }
        table_file = Some(name);
    }

    if let Some(sc) = &payload.shortcodes
        && let Err(e) = save_scheme_shortcodes(user_dir, &id, sc)
    {
        return fail(id, e);
    }

    let overlay = payload.overlay.unwrap_or_default();
    let manifest = SchemeManifest {
        id: id.clone(),
        name: payload.name.trim().to_owned(),
        kind: default_custom_kind(),
        input_mode: payload.input_mode,
        table_file,
        auto_commit: overlay.auto_commit,
        top: overlay.top,
        clear_on_empty: overlay.clear_on_empty.unwrap_or(false),
        aux_enabled: overlay.aux_enabled,
        auto_frequency: overlay.auto_frequency,
        learn_records: overlay.learn_records,
        sentence_input: overlay.sentence_input,
        reverse_prefix: overlay.reverse_prefix,
        shortcodes: None,
        ..SchemeManifest::default()
    };
    if let Err(e) = std::fs::write(
        dir.join("scheme.json"),
        serde_json::to_string_pretty(&manifest).unwrap_or_default(),
    ) {
        return fail(id, format!("保存方案清单失败：{e}"));
    }
    SchemeOpResult {
        ok: true,
        id,
        message: format!("已通过局域网导入方案「{}」", manifest.name),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "yiime-android-scheme-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn sanitize_rejects_path_traversal() {
        assert!(sanitize_scheme_id("../evil").is_err());
        assert!(sanitize_scheme_id("a/b").is_err());
        assert!(sanitize_scheme_id("a\\b").is_err());
        assert!(sanitize_scheme_id("").is_err());
        assert_eq!(sanitize_scheme_id("My_Scheme-1").unwrap(), "my_scheme-1");
    }

    #[test]
    fn import_list_and_remove_custom_scheme() {
        let data = temp_dir("list-data");
        let user = temp_dir("list-user");
        let src = temp_dir("list-src").join("demo_shape.tsv");
        std::fs::write(&src, "的\trqyy\n一\tggll\n").unwrap();

        let imported = import_scheme_file(&src, &user);
        assert!(imported.ok, "{}", imported.message);
        assert_eq!(imported.id, "demo_shape");

        let count = save_scheme_shortcodes(&user, "demo_shape", "a\t啊\n").unwrap();
        assert_eq!(count, 1);

        let all = list_schemes(&data, &user);
        assert!(all.iter().any(|s| s.id == "wubi86" && !s.is_custom));
        assert!(all.iter().any(|s| s.id == "yima" && !s.is_custom));
        assert!(all.iter().any(|s| s.id == "yima_easy" && !s.is_custom));
        let custom = all.iter().find(|s| s.id == "demo_shape").unwrap();
        assert!(custom.is_custom);
        assert!(custom.has_table);
        assert_eq!(custom.shortcodes_count, 1);

        let removed = remove_scheme(&user, "demo_shape");
        assert!(removed.ok, "{}", removed.message);
        assert!(
            !list_schemes(&data, &user)
                .iter()
                .any(|s| s.id == "demo_shape")
        );
    }

    #[test]
    fn lan_scheme_import_validates_and_persists() {
        let user = temp_dir("lan-user");
        let bad = r#"{"schema_version":1,"id":"../bad","name":"Evil"}"#;
        assert!(!import_lan_scheme_payload(&user, bad).ok);

        let bad_sha = r#"{"schema_version":1,"id":"good","name":"Good","sha256":"xyz"}"#;
        assert!(!import_lan_scheme_payload(&user, bad_sha).ok);

        let good = r#"{
            "schema_version": 1,
            "id": "lan_yima",
            "name": "局域网易码",
            "input_mode": "ding_set",
            "table_format": "tsv",
            "table_content": "我\tq\n你\tw\n",
            "sha256": "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
            "shortcodes": "e\t的\n",
            "overlay": {"aux_enabled": true, "top": true, "clear_on_empty": true}
        }"#;
        let res = import_lan_scheme_payload(&user, good);
        assert!(res.ok, "{}", res.message);
        assert_eq!(res.id, "lan_yima");
        assert_eq!(load_scheme_shortcodes(&user, "lan_yima").len(), 1);
        let manifest = load_scheme_manifest(&user, "lan_yima").unwrap();
        assert_eq!(manifest.top, Some(true));
        assert!(manifest.clear_on_empty);
    }
}
