//! 分号短语表与旧方案符号文件迁移辅助（自 `symbol_files.rs` 拆分，`WBG.2`）。

use super::*;

pub(in crate::engine) fn semicolon_global_read_path(dir: &Path) -> Option<PathBuf> {
    first_semicolon_file(&dir.join(SYMBOLS_SHARED_DIR)).or_else(|| first_semicolon_file(dir))
}

/// 当主分号短语文件解码失败或缺失时，按顺序尝试 `.previous` 备份恢复。
pub(in crate::engine) fn load_semicolon_backup(path: &Path) -> Option<SemicolonPhrases> {
    let mut candidates = vec![path.with_extension("yisym.previous")];
    if let Some(parent) = path.parent() {
        let legacy_bin = parent.join(USE_SYMBOLS_BACKUP_FILE);
        if !candidates.contains(&legacy_bin) {
            candidates.push(legacy_bin);
        }
        let legacy_txt = parent.join(SEMICOLON_BACKUP_FILE);
        if !candidates.contains(&legacy_txt) {
            candidates.push(legacy_txt);
        }
    }
    for backup in candidates {
        if backup == path || !backup.is_file() {
            continue;
        }
        let Ok(bytes) = std::fs::read(&backup) else {
            continue;
        };
        if let Some(decoded) = SemicolonPhrases::decode_bytes(&bytes) {
            tracing::info!(backup = %backup.display(), "分号短语已从 .previous 备份恢复");
            return Some(decoded);
        }
    }
    None
}

/// 双作用域合并：方案专用词条置前，全局非重复词条保留在后。
pub(in crate::engine) fn merge_semicolon_scheme_over_global(
    global: &mut std::collections::BTreeMap<String, Vec<String>>,
    scoped: std::collections::BTreeMap<String, Vec<String>>,
) {
    for (code, words) in scoped {
        match global.get_mut(&code) {
            Some(existing) => {
                let mut merged = words;
                for word in existing.drain(..) {
                    if !merged.contains(&word) {
                        merged.push(word);
                    }
                }
                *existing = merged;
            }
            None => {
                global.insert(code, words);
            }
        }
    }
}

/// 加载分号短语表，二进制/UTF-8 解码失败或文件缺失时回退 `.previous` 备份。
pub(in crate::engine) fn load_semicolon_phrases(path: &Path) -> SemicolonPhrases {
    let Ok(bytes) = std::fs::read(path) else {
        return load_semicolon_backup(path).unwrap_or_default();
    };
    if bytes.starts_with(super::super::slash_symbols::SYMBOLS_BIN_MAGIC) {
        return SemicolonPhrases::decode_bin(&bytes).unwrap_or_else(|| {
            tracing::warn!(path = %path.display(), "分号短语二进制解码失败，回退 .previous");
            load_semicolon_backup(path).unwrap_or_default()
        });
    }
    String::from_utf8(bytes)
        .map(|text| SemicolonPhrases::parse(&text))
        .unwrap_or_else(|_| {
            tracing::warn!(path = %path.display(), "分号短语 UTF-8 解码失败，回退 .previous");
            load_semicolon_backup(path).unwrap_or_default()
        })
}

/// 双作用域合并加载分号短语：全局打底，同键方案专用在前、全局非重复项保留在后。
pub(in crate::engine) fn load_semicolon_phrases_for_scheme(
    schemes_dir: &Path,
    scope: Option<&str>,
) -> SemicolonPhrases {
    let mut table = semicolon_global_read_path(schemes_dir)
        .as_deref()
        .map(load_semicolon_phrases)
        .unwrap_or_default();
    if let Some(id) = scope
        && super::super::ShortcodeTable::valid_scope(id)
        && !id.eq_ignore_ascii_case(SYMBOLS_SHARED_DIR)
        && let Some(path) = semicolon_scoped_read_path(schemes_dir, id)
    {
        merge_semicolon_scheme_over_global(
            &mut table.entries,
            load_semicolon_phrases(&path).entries,
        );
    }
    table
}

pub(super) fn semicolon_target_dir(schemes: &Path, scope: Option<&str>) -> io::Result<PathBuf> {
    match scope {
        Some(id) if !id.eq_ignore_ascii_case(SYMBOLS_SHARED_DIR) => {
            scheme_symbol_directory(schemes, id)
        }
        _ => Ok(schemes.join(SYMBOLS_SHARED_DIR)),
    }
}

pub fn semicolon_file_snapshot(schemes: &Path, scope: &str) -> SymbolFileSnapshot {
    let mut paths_to_watch = Vec::new();
    for name in [
        USE_SYMBOLS_BIN_FILE,
        LEGACY_GUIDE_BIN_FILE,
        USE_SYMBOLS_TXT_FILE,
        SEMICOLON_PHRASE_FILE,
    ] {
        paths_to_watch.push(schemes.join(SYMBOLS_SHARED_DIR).join(name));
        paths_to_watch.push(schemes.join(name));
        if let Ok(dir) = scheme_symbol_directory(schemes, scope) {
            paths_to_watch.push(dir.join(name));
        }
        if let Some(legacy) = scheme_legacy_symbol_directory(schemes, scope) {
            paths_to_watch.push(legacy.join(name));
        }
    }
    SymbolFileSnapshot(paths_to_watch.iter().map(|p| stamp(p)).collect())
}

pub fn symbol_file_digest_short(path: &Path) -> Option<String> {
    let bytes = read_bounded(path, MAX_BYTES).ok()?;
    let mut hasher = DefaultHasher::new();
    hasher.write(&bytes);
    Some(format!("{:012x}", hasher.finish() & 0x0000_FFFF_FFFF_FFFF))
}

pub fn direct_punctuation_status(schemes: &Path, scope: &str) -> (Option<PathBuf>, usize) {
    let mut candidates = Vec::new();
    if let Ok(dir) = scheme_symbol_directory(schemes, scope) {
        candidates.push(dir.join(PUNCTUATION_YAML));
    }
    if let Some(legacy) = scheme_legacy_symbol_directory(schemes, scope) {
        candidates.push(legacy.join(PUNCTUATION_YAML));
    }
    candidates.push(schemes.join(SYMBOLS_SHARED_DIR).join(PUNCTUATION_YAML));
    candidates.push(schemes.join(PUNCTUATION_YAML));
    for path in candidates {
        if let Ok(bytes) = read_bounded(&path, MAX_BYTES)
            && let Ok(text) = std::str::from_utf8(&bytes)
            && let Ok(table) = crate::punctuation::RimePunctuation::parse_live_file(text)
        {
            let (a, b, c) = table.counts();
            return (Some(path), a + b + c);
        }
    }
    (None, 0)
}

fn read_bounded(path: &Path, max_bytes: u64) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    File::open(path)?
        .take(max_bytes + 1)
        .read_to_end(&mut out)?;
    if out.len() as u64 > max_bytes {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "symbol file exceeds size limit",
        ));
    }
    Ok(out)
}

pub fn symbol_guide_status(schemes: &Path, scope: &str) -> SymbolGuideStatus {
    let active_path = readable_paths(schemes)
        .into_iter()
        .find_map(|(path, binary)| load_file(&path, binary).ok().flatten().map(|_| path));
    let global = load_dir(schemes);
    let mut scheme_path = None;
    let mut scheme_count = 0usize;
    let entry_count = if let Some(scoped) = load_scoped_for_scheme(schemes, scope) {
        scheme_count = scoped.len();
        scheme_path = scheme_symbol_directory(schemes, scope)
            .ok()
            .into_iter()
            .chain(scheme_legacy_symbol_directory(schemes, scope))
            .flat_map(|dir| paths(&dir))
            .find(|p| p.is_file());
        global.with_overrides(scoped).len()
    } else {
        global.len()
    };
    SymbolGuideStatus {
        is_builtin: active_path.is_none(),
        active_path,
        entry_count,
        scheme_path,
        scheme_count,
    }
}

pub fn semicolon_status(schemes: &Path, scope: &str) -> SemicolonStatus {
    let global_path = semicolon_global_read_path(schemes);
    let global_count = global_path
        .as_deref()
        .map(SemicolonPhrases::load)
        .map_or(0, |t| t.len());
    let has_global_backup = [USE_SYMBOLS_BACKUP_FILE, SEMICOLON_BACKUP_FILE]
        .iter()
        .any(|f| schemes.join(SYMBOLS_SHARED_DIR).join(f).is_file() || schemes.join(f).is_file());
    let scheme_path = semicolon_scoped_read_path(schemes, scope);
    let scheme_count = scheme_path
        .as_deref()
        .map(SemicolonPhrases::load)
        .map_or(0, |t| t.len());
    let has_scheme_backup = [USE_SYMBOLS_BACKUP_FILE, SEMICOLON_BACKUP_FILE]
        .iter()
        .any(|f| {
            scheme_symbol_directory(schemes, scope).is_ok_and(|dir| dir.join(f).is_file())
                || scheme_legacy_symbol_directory(schemes, scope)
                    .is_some_and(|dir| dir.join(f).is_file())
        });
    let merged_count = SemicolonPhrases::load_for_scheme(schemes, Some(scope)).len();
    SemicolonStatus {
        global_path,
        global_count,
        scheme_path,
        scheme_count,
        merged_count,
        has_global_backup,
        has_scheme_backup,
    }
}

/// 智能识别混合词库（如 `pinyin_phrase.txt`）：`;` 开头编码分流到分号引导表，纯字母编码分流到常规简码。
pub fn split_semicolon_and_shortcodes(raw: &str) -> SemicolonSplitPreview {
    let text = raw.trim_start_matches('\u{feff}');
    let mut in_body = !text.lines().any(|l| l.trim() == "...");
    let mut semi_lines = Vec::new();
    let mut short_lines = Vec::new();
    let mut semi_entries = SemicolonPhrases::default();

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if !in_body {
            if line == "..." {
                in_body = true;
            }
            continue;
        }
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let cols: Vec<&str> = if line.contains('\t') {
            line.split('\t')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .collect()
        } else {
            line.split_whitespace().collect()
        };
        if cols.len() < 2 {
            continue;
        }
        let (a, b) = (cols[0], cols[1]);
        if (b.starts_with(';') && b.len() >= 2 && !a.is_empty())
            || (a.starts_with(';') && a.len() >= 2 && !b.is_empty())
        {
            let (word, code) = if b.starts_with(';') { (a, b) } else { (b, a) };
            let parsed = SemicolonPhrases::parse(&format!("{word}\t{code}\n"));
            if !parsed.is_empty() {
                semi_entries.merge(parsed);
                if let Some(weight) = cols.get(2) {
                    semi_lines.push(format!("{word}\t{code}\t{weight}"));
                } else {
                    semi_lines.push(format!("{word}\t{code}"));
                }
            }
            continue;
        }
        // 非 `;` 行且含 ASCII 字母的视作常规简码候选项（显式排除 `/` 引导符号，避免误吞进简码表）
        if !a.starts_with('/')
            && !b.starts_with('/')
            && (a.bytes().any(|c| c.is_ascii_alphabetic())
                || b.bytes().any(|c| c.is_ascii_alphabetic()))
        {
            if let Some(weight) = cols.get(2) {
                short_lines.push(format!("{a}\t{b}\t{weight}"));
            } else {
                short_lines.push(format!("{a}\t{b}"));
            }
        }
    }

    SemicolonSplitPreview {
        semicolon_count: semi_entries.len(),
        semicolon_source: semi_lines.join("\n"),
        shortcode_count: short_lines.len(),
        shortcode_source: short_lines.join("\n"),
    }
}

pub(super) fn save_semicolon_table(
    schemes: &Path,
    scope: Option<&str>,
    incoming: SemicolonPhrases,
    merge: bool,
) -> io::Result<usize> {
    if incoming.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "no semicolon symbol entries",
        ));
    }
    let dir = semicolon_target_dir(schemes, scope)?;
    std::fs::create_dir_all(&dir)?;
    check_type(&dir, true)?;
    let dst = dir.join(USE_SYMBOLS_BIN_FILE);
    let backup = dir.join(USE_SYMBOLS_BACKUP_FILE);
    check_type(&dst, false)?;
    check_type(&backup, false)?;

    let existing_path = if let Some(id) = scope.filter(|s| *s != SYMBOLS_SHARED_DIR) {
        semicolon_scoped_read_path(schemes, id)
    } else {
        semicolon_global_read_path(schemes)
    };
    let next = if merge {
        let mut combined = existing_path
            .as_deref()
            .map(SemicolonPhrases::load)
            .unwrap_or_default();
        combined.merge(incoming);
        combined
    } else {
        incoming
    };
    let payload = next.encode_bin()?;
    if let Some(old_path) = if dst.is_file() {
        Some(dst.clone())
    } else {
        existing_path
    } && let Some(old) = read_optional(&old_path)?
        && old != payload
    {
        write_atomic(&backup, &old)?;
    }
    write_atomic(&dst, &payload)?;
    Ok(next.len())
}

/// 从混合文本智能提取 `;` 分号引导条目并原子写入紧凑二进制 `use_symbols.ymsym`（全局 `public/` 或方案 `<scope>/build/`）。
/// 返回 `(写入总条数, 同文件含有的常规简码行数)`。
pub fn import_semicolon_phrases(
    raw: &str,
    schemes: &Path,
    scope: Option<&str>,
    merge: bool,
) -> io::Result<(usize, usize)> {
    let split = split_semicolon_and_shortcodes(raw);
    if split.semicolon_count == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "no semicolon symbol entries",
        ));
    }
    let incoming = SemicolonPhrases::parse(&split.semicolon_source);
    let count = save_semicolon_table(schemes, scope, incoming, merge)?;
    Ok((count, split.shortcode_count))
}

pub fn restore_semicolon_phrases(schemes: &Path, scope: Option<&str>) -> io::Result<usize> {
    let dir = semicolon_target_dir(schemes, scope)?;
    let dst = dir.join(USE_SYMBOLS_BIN_FILE);
    let backup = dir.join(USE_SYMBOLS_BACKUP_FILE);
    let mut candidates = vec![backup.clone(), dir.join(SEMICOLON_BACKUP_FILE)];
    if scope.is_none() || scope == Some(SYMBOLS_SHARED_DIR) {
        candidates.push(schemes.join(USE_SYMBOLS_BACKUP_FILE));
        candidates.push(schemes.join(SEMICOLON_BACKUP_FILE));
    } else if let Some(id) = scope
        && let Some(legacy) = scheme_legacy_symbol_directory(schemes, id)
    {
        candidates.push(legacy.join(USE_SYMBOLS_BACKUP_FILE));
        candidates.push(legacy.join(SEMICOLON_BACKUP_FILE));
    }
    let Some(raw) = candidates
        .into_iter()
        .find_map(|p| read_optional(&p).ok().flatten())
    else {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "no semicolon phrase backup",
        ));
    };
    let Some(parsed) = SemicolonPhrases::decode_bytes(&raw) else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid semicolon phrase backup",
        ));
    };
    let payload = parsed.encode_bin()?;
    std::fs::create_dir_all(&dir)?;
    if let Some(current) = read_optional(&dst)?
        && current != payload
    {
        write_atomic(&backup, &current)?;
    }
    write_atomic(&dst, &payload)?;
    Ok(parsed.len())
}

pub fn clear_semicolon_phrases(schemes: &Path, scope: Option<&str>) -> io::Result<usize> {
    let is_global = scope.is_none() || scope == Some(SYMBOLS_SHARED_DIR);
    let dir = semicolon_target_dir(schemes, scope)?;
    let backup = dir.join(USE_SYMBOLS_BACKUP_FILE);
    let mut removed = 0usize;
    for name in [
        USE_SYMBOLS_BIN_FILE,
        LEGACY_GUIDE_BIN_FILE,
        USE_SYMBOLS_TXT_FILE,
        SEMICOLON_PHRASE_FILE,
    ] {
        let p = dir.join(name);
        if p.is_file() {
            if let Some(current) = read_optional(&p)?
                && !current.is_empty()
                && !backup.is_file()
            {
                std::fs::create_dir_all(&dir)?;
                let _ = write_atomic(&backup, &current);
            }
            if std::fs::remove_file(&p).is_ok() {
                removed += 1;
            }
        }
    }
    let mut legacy_dirs = Vec::new();
    if is_global {
        legacy_dirs.push(schemes.to_path_buf());
    } else if let Some(id) = scope
        && let Some(legacy) = scheme_legacy_symbol_directory(schemes, id)
    {
        legacy_dirs.push(legacy);
    }
    for legacy_dir in legacy_dirs {
        for name in [
            USE_SYMBOLS_BIN_FILE,
            LEGACY_GUIDE_BIN_FILE,
            USE_SYMBOLS_TXT_FILE,
            SEMICOLON_PHRASE_FILE,
        ] {
            let legacy = legacy_dir.join(name);
            if legacy.is_file() {
                if let Some(current) = read_optional(&legacy)?
                    && !current.is_empty()
                    && !backup.is_file()
                {
                    std::fs::create_dir_all(&dir)?;
                    let _ = write_atomic(&backup, &current);
                }
                if std::fs::remove_file(&legacy).is_ok() {
                    removed += 1;
                }
            }
        }
    }
    Ok(removed)
}

/// 一键把散落在 `user/schemes/` 根目录与方案根目录的源表与生成物分别归口到
/// `user/schemes/public/` 与 `user/schemes/<id>/build/`；
/// 保留 `schemes/scheme.toml`、`schemes/schemes.toml`、`<id>/scheme.toml` 与原生 `.schema.yaml` / `.dict.yaml`，
/// 目标已存在同名文件时跳过保留。
pub fn migrate_legacy_scheme_files(schemes: &Path) -> io::Result<usize> {
    let mut moved = 0usize;
    let public = schemes.join(SYMBOLS_SHARED_DIR);
    let global_files = [
        SYMBOLS_BIN_FILE,
        "symbols.ymsym.previous",
        YAML_FILE,
        YML_FILE,
        TXT_FILE,
        YAML_BACKUP,
        PUNCTUATION_YAML,
        USE_SYMBOLS_BIN_FILE,
        USE_SYMBOLS_TXT_FILE,
        USE_SYMBOLS_BACKUP_FILE,
        LEGACY_GUIDE_BIN_FILE,
        SEMICOLON_PHRASE_FILE,
        SEMICOLON_BACKUP_FILE,
        crate::TIPS_BIN_FILE,
        "tips.ymtip",
        "tips.tsv",
        "tips.txt",
        "public_simp.source",
        "public_simp.previous",
        "public_simp.yisc",
        "public_simp.ymsc",
        "shortcodes.source",
        "shortcodes.previous",
        "shortcodes.yisc",
        "shortcodes.ymsc",
    ];
    for name in global_files {
        let src = schemes.join(name);
        let dst = public.join(name);
        if src.is_file() && !dst.exists() {
            std::fs::create_dir_all(&public)?;
            if std::fs::rename(&src, &dst).is_ok() {
                moved += 1;
            }
        }
    }
    if let Ok(entries) = std::fs::read_dir(schemes) {
        for entry in entries.filter_map(Result::ok) {
            let p = entry.path();
            if p.is_file()
                && p.extension().is_some_and(|e| {
                    e.eq_ignore_ascii_case("yirev") || e.eq_ignore_ascii_case("ymrev")
                })
                && let Some(fname) = p.file_name()
            {
                let dst = public.join(fname);
                if !dst.exists() {
                    std::fs::create_dir_all(&public)?;
                    if std::fs::rename(&p, &dst).is_ok() {
                        moved += 1;
                    }
                }
            }
        }
    }
    if let Ok(entries) = std::fs::read_dir(schemes) {
        let scheme_static = [
            SYMBOLS_BIN_FILE,
            "symbols.ymsym.previous",
            YAML_FILE,
            YAML_BACKUP,
            PUNCTUATION_YAML,
            USE_SYMBOLS_BIN_FILE,
            USE_SYMBOLS_BACKUP_FILE,
            LEGACY_GUIDE_BIN_FILE,
            SEMICOLON_PHRASE_FILE,
            SEMICOLON_BACKUP_FILE,
            crate::TIPS_BIN_FILE,
            "tips.tsv",
            "tips.txt",
            "shortcodes.source",
            "shortcodes.previous",
            "shortcodes.ymsc",
        ];
        for entry in entries.filter_map(Result::ok) {
            let dir = entry.path();
            let Some(name) = dir.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if !dir.is_dir()
                || name.starts_with('.')
                || name.eq_ignore_ascii_case(SYMBOLS_SHARED_DIR)
                || !crate::ShortcodeTable::valid_scope(name)
            {
                continue;
            }
            let build = dir.join("build");
            let simp_src = format!("{name}_simp.source");
            let simp_prev = format!("{name}_simp.previous");
            let simp_bin = format!("{name}_simp.yisc");
            let simp_bin_old = format!("{name}_simp.ymsc");
            for file in scheme_static.iter().copied().chain([
                simp_src.as_str(),
                simp_prev.as_str(),
                simp_bin.as_str(),
                simp_bin_old.as_str(),
            ]) {
                let src = dir.join(file);
                let dst = build.join(file);
                if src.is_file() && !dst.exists() {
                    std::fs::create_dir_all(&build)?;
                    if std::fs::rename(&src, &dst).is_ok() {
                        moved += 1;
                    }
                }
            }
            if let Ok(sub_entries) = std::fs::read_dir(&dir) {
                for sub in sub_entries.filter_map(Result::ok) {
                    let p = sub.path();
                    if p.is_file()
                        && p.extension()
                            .is_some_and(|e| e.eq_ignore_ascii_case("ymrev"))
                        && let Some(fname) = p.file_name()
                    {
                        let dst = build.join(fname);
                        if !dst.exists() {
                            std::fs::create_dir_all(&build)?;
                            if std::fs::rename(&p, &dst).is_ok() {
                                moved += 1;
                            }
                        }
                    }
                }
            }
        }
    }
    Ok(moved)
}
