//! `WCA.5`: 自定义顶功预设模板库（`user/templates/ding/*.toml`）。
//!
//! 提供模板 CRUD、字段级 `Before → After` Diff 审计、26 字母缺键检测与
//! 「另存为独立自定义方案 `user/schemes/<new_id>/scheme.toml`」导出能力。

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use yiime_core::storage::write_atomic_strict;

/// 单个顶功预设模板（可序列化至 `user/templates/ding/<id>.toml`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DingTemplate {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub mode: String,
    pub ding_category: String,
    pub ding_major_keys: String,
    pub ding_minor_keys: String,
    pub ding_pattern: String,
    #[serde(default = "default_true")]
    pub top: bool,
    #[serde(default)]
    pub auto_commit: bool,
    #[serde(default)]
    pub unique_auto_commit_len: usize,
    #[serde(default)]
    pub no_conflict_top: bool,
    #[serde(default)]
    pub forbid_minor_start: bool,
    #[serde(default = "default_keep")]
    pub empty_action: String,
}

fn default_true() -> bool {
    true
}

fn default_keep() -> String {
    "keep".to_owned()
}

/// 字段级变更明细，供应用模板前向用户展示 `Before → After`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DingFieldDiff {
    pub field: &'static str,
    pub before: String,
    pub after: String,
}

/// 模板目录根路径（`<user_root>/templates/ding`）。
pub fn templates_dir(user_root: &Path) -> PathBuf {
    user_root.join("templates").join("ding")
}

/// 合法模板 ID 校验：非空且仅含 ASCII 字母、数字、`_`、`-`。
pub fn is_valid_template_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// 读取用户全部自定义顶功模板（损坏文件跳过并保留不删）。
pub fn list_templates(user_root: &Path) -> Vec<DingTemplate> {
    let dir = templates_dir(user_root);
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("toml") {
            continue;
        }
        if let Ok(raw) = fs::read_to_string(&path)
            && let Ok(tpl) = toml::from_str::<DingTemplate>(&raw)
            && is_valid_template_id(&tpl.id)
        {
            out.push(tpl);
        }
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

/// 保存（新增或更新）自定义顶功模板至 `user/templates/ding/<id>.toml`。
pub fn save_template(user_root: &Path, tpl: &DingTemplate) -> io::Result<PathBuf> {
    if !is_valid_template_id(&tpl.id) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("invalid ding template id: {}", tpl.id),
        ));
    }
    let dir = templates_dir(user_root);
    fs::create_dir_all(&dir)?;
    let path = dir.join(format!("{}.toml", tpl.id));
    let raw =
        toml::to_string_pretty(tpl).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    write_atomic_strict(&path, |f| std::io::Write::write_all(f, raw.as_bytes()))?;
    Ok(path)
}

/// 删除自定义顶功模板；不存在时返回 `Ok(false)`。
pub fn delete_template(user_root: &Path, id: &str) -> io::Result<bool> {
    if !is_valid_template_id(id) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("invalid ding template id: {id}"),
        ));
    }
    let path = templates_dir(user_root).join(format!("{id}.toml"));
    match fs::remove_file(path) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

/// 审计模板在 26 个 ASCII 字母上的覆盖情况，返回漏键与同时出现在大小码集合中的冲突键。
pub fn audit_template_keys(tpl: &DingTemplate) -> (Vec<char>, Vec<char>) {
    let major: BTreeSet<char> = tpl
        .ding_major_keys
        .to_ascii_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphabetic())
        .collect();
    let minor: BTreeSet<char> = tpl
        .ding_minor_keys
        .to_ascii_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphabetic())
        .collect();
    let mut missing = Vec::new();
    let mut conflicts = Vec::new();
    for c in 'a'..='z' {
        match (major.contains(&c), minor.contains(&c)) {
            (false, false) => missing.push(c),
            (true, true) => conflicts.push(c),
            _ => {}
        }
    }
    (missing, conflicts)
}

/// 生成应用模板前后的字段级 Diff 列表（仅返回发生变化项）。
pub fn diff_template(current: &DingTemplate, next: &DingTemplate) -> Vec<DingFieldDiff> {
    let mut diffs = Vec::new();
    let mut push = |field: &'static str, before: String, after: String| {
        if before != after {
            diffs.push(DingFieldDiff {
                field,
                before,
                after,
            });
        }
    };
    push("mode", current.mode.clone(), next.mode.clone());
    push(
        "ding_category",
        current.ding_category.clone(),
        next.ding_category.clone(),
    );
    push(
        "ding_major_keys",
        current.ding_major_keys.clone(),
        next.ding_major_keys.clone(),
    );
    push(
        "ding_minor_keys",
        current.ding_minor_keys.clone(),
        next.ding_minor_keys.clone(),
    );
    push(
        "ding_pattern",
        current.ding_pattern.clone(),
        next.ding_pattern.clone(),
    );
    push("top", current.top.to_string(), next.top.to_string());
    push(
        "auto_commit",
        current.auto_commit.to_string(),
        next.auto_commit.to_string(),
    );
    push(
        "unique_auto_commit_len",
        current.unique_auto_commit_len.to_string(),
        next.unique_auto_commit_len.to_string(),
    );
    push(
        "no_conflict_top",
        current.no_conflict_top.to_string(),
        next.no_conflict_top.to_string(),
    );
    push(
        "forbid_minor_start",
        current.forbid_minor_start.to_string(),
        next.forbid_minor_start.to_string(),
    );
    push(
        "empty_action",
        current.empty_action.clone(),
        next.empty_action.clone(),
    );
    diffs
}

/// 安全出口：把模板另存为独立自定义方案 `user/schemes/<new_id>/scheme.toml`（可同时复制源码表）。
pub fn export_template_as_scheme(
    user_root: &Path,
    new_id: &str,
    display_name: &str,
    tpl: &DingTemplate,
    source_table: Option<&Path>,
) -> io::Result<PathBuf> {
    if !is_valid_template_id(new_id) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("invalid scheme id: {new_id}"),
        ));
    }
    let scheme_dir = user_root.join("schemes").join(new_id);
    let out_path = scheme_dir.join("scheme.toml");
    if out_path.exists() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("scheme '{new_id}' already exists"),
        ));
    }
    let has_table = match source_table {
        Some(src) => {
            if !src.is_file() {
                return Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    format!("source table not found: {}", src.display()),
                ));
            }
            true
        }
        None => false,
    };
    fs::create_dir_all(&scheme_dir)?;
    if let Some(src) = source_table {
        let tmp_table = scheme_dir.join(format!("table.tsv.{}.tmp", std::process::id()));
        fs::copy(src, &tmp_table)?;
        fs::rename(&tmp_table, scheme_dir.join("table.tsv"))?;
    }
    let table_line = if has_table {
        "table = \"table.tsv\"\n"
    } else {
        "draft = true\n"
    };
    let toml_text = format!(
        "id = {id:?}\n\
         name = {name:?}\n\
         type = \"code\"\n\
         {table_line}\
         description = {desc:?}\n\
         mode = {mode:?}\n\
         ding_category = {cat:?}\n\
         ding_major_keys = {major:?}\n\
         ding_minor_keys = {minor:?}\n\
         ding_pattern = {pat:?}\n\
         top = {top}\n\
         auto_commit = {auto_commit}\n\
         unique_auto_commit_len = {uacl}\n\
         no_conflict_top = {nct}\n\
         forbid_minor_start = {fms}\n\
         empty_action = {empty:?}\n",
        id = new_id,
        name = display_name,
        desc = tpl.description,
        mode = tpl.mode,
        cat = tpl.ding_category,
        major = tpl.ding_major_keys,
        minor = tpl.ding_minor_keys,
        pat = tpl.ding_pattern,
        top = tpl.top,
        auto_commit = tpl.auto_commit,
        uacl = tpl.unique_auto_commit_len,
        nct = tpl.no_conflict_top,
        fms = tpl.forbid_minor_start,
        empty = tpl.empty_action,
    );
    let out_path = scheme_dir.join("scheme.toml");
    write_atomic_strict(&out_path, |f| {
        std::io::Write::write_all(f, toml_text.as_bytes())
    })?;
    Ok(out_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(id: &str) -> DingTemplate {
        DingTemplate {
            id: id.to_owned(),
            name: "测试两码顶".to_owned(),
            description: "自定义模板".to_owned(),
            mode: "ding_set".to_owned(),
            ding_category: "two_key".to_owned(),
            ding_major_keys: "bcdfghjklmnpqrstvwxyz".to_owned(),
            ding_minor_keys: "aeiou".to_owned(),
            ding_pattern: "AUB*".to_owned(),
            top: true,
            auto_commit: false,
            unique_auto_commit_len: 0,
            no_conflict_top: false,
            forbid_minor_start: true,
            empty_action: "keep".to_owned(),
        }
    }

    #[test]
    fn wca5_crud_audit_diff_and_export_roundtrip() {
        let dir = std::env::temp_dir().join(format!(
            "yiime_wca5_tpl_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let tpl = sample("my_two_key");
        save_template(&dir, &tpl).unwrap();
        let listed = list_templates(&dir);
        assert_eq!(listed, vec![tpl.clone()]);

        let (missing, conflicts) = audit_template_keys(&tpl);
        assert!(missing.is_empty());
        assert!(conflicts.is_empty());

        let mut edited = tpl.clone();
        edited.ding_major_keys = "bcdfghjklmnpqrstwxyza".to_owned(); // 缺 v 且 a 冲突
        edited.top = false;
        let (missing2, conflicts2) = audit_template_keys(&edited);
        assert_eq!(missing2, vec!['v']);
        assert_eq!(conflicts2, vec!['a']);
        let diffs = diff_template(&tpl, &edited);
        assert!(diffs.iter().any(|d| d.field == "top" && d.after == "false"));

        let out = export_template_as_scheme(&dir, "my_clone", "我的克隆", &tpl, None).unwrap();
        assert!(out.exists());
        let content = fs::read_to_string(&out).unwrap();
        assert!(content.contains("id = \"my_clone\""));
        assert!(content.contains("draft = true"));
        assert!(!content.contains("table = \"table.tsv\""));
        assert!(content.contains("ding_major_keys = \"bcdfghjklmnpqrstvwxyz\""));
        let dup_err = export_template_as_scheme(&dir, "my_clone", "重复", &tpl, None).unwrap_err();
        assert_eq!(dup_err.kind(), io::ErrorKind::AlreadyExists);

        assert!(delete_template(&dir, "my_two_key").unwrap());
        assert!(!delete_template(&dir, "my_two_key").unwrap());
        let _ = fs::remove_dir_all(&dir);
    }
}
