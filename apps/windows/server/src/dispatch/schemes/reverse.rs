//! `user/reverse/` 公共多路反查池增量加载与文件时间戳（自 `schemes.rs` 拆分，`WBG.2`）。

use super::*;

impl super::Router {
    /// 加载/增量编译 `user/reverse/` 公共多路反查池并同步 `[reverse_lookup]` 配置（统一由 `activate_scheme_pipeline` 调用）。
    pub(super) fn apply_reverse_tables_in(
        &mut self,
        config: &Config,
        user_dirs: Option<&yiime_platform::UserDirs>,
    ) {
        self.engine
            .set_reverse_settings(config.reverse_lookup.to_core_settings());
        if !config.reverse_lookup.enabled {
            self.engine.set_reverse_tables(Vec::new());
            return;
        }
        let Some(user_dirs) = user_dirs.cloned().or_else(|| self.resolve_user_dirs()) else {
            let mut bundled_paths = Vec::new();
            if let Some(bundled) = &self.bundled_reverse {
                collect_ymrev_sorted(bundled, &mut bundled_paths);
            }
            let tables = self.load_reverse_paths(&bundled_paths);
            self.engine.set_reverse_tables(tables);
            return;
        };
        let rev_dir = user_dirs.reverse();
        let _ = std::fs::create_dir_all(&rev_dir);
        let local_schemes_dir = user_dirs.custom().join("schemes");
        let schemes_dir = user_dirs.schemes_dir(&config.general.schemes_dir);
        let public_rev_dir = local_schemes_dir.join(yiime_core::SYMBOLS_SHARED_DIR);
        let scopes = config.resolved_scopes();
        let active_id = scopes.primary.as_str();
        let active_build_dir =
            (!active_id.is_empty()).then(|| local_schemes_dir.join(active_id).join("build"));

        // 1) 收集需增量编译的反查词典源：`user/reverse/*` -> `user/reverse/`，方案内 `dicts/*reverse*` -> 本地 `schemes/<id>/build/`
        let mut sources: Vec<(PathBuf, PathBuf)> = Vec::new();
        if let Ok(entries) = std::fs::read_dir(&rev_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_file() && is_reverse_source_file(&p, false) {
                    let dst = rev_dir.join(format!("{}.yirev", strip_reverse_ext(&p)));
                    sources.push((p, dst));
                }
            }
        }
        let manifest = yiime_platform::scheme_manifest::SchemeManifest::load_with_local_overrides(
            &schemes_dir,
            Some(&local_schemes_dir),
        );
        let mut scan_roots = vec![local_schemes_dir.clone()];
        if !yiime_platform::UserDirs::same_path(&schemes_dir, &local_schemes_dir) {
            scan_roots.push(schemes_dir.clone());
        }
        let mut scheme_dirs_to_scan: Vec<(String, PathBuf)> = Vec::new();
        for scan_root in scan_roots {
            if let Ok(scheme_dirs) = std::fs::read_dir(&scan_root) {
                for entry in scheme_dirs.flatten() {
                    let scheme_root = entry.path();
                    let Some(name) = scheme_root.file_name().and_then(|n| n.to_str()) else {
                        continue;
                    };
                    if scheme_root.is_dir() {
                        scheme_dirs_to_scan.push((name.to_owned(), scheme_root));
                    }
                }
            }
        }
        for m in &manifest.schemes {
            if let Some(dir) = m.resolve_path(&schemes_dir)
                && dir.is_dir()
                && !scheme_dirs_to_scan
                    .iter()
                    .any(|(id, p)| id == &m.id && p == &dir)
            {
                scheme_dirs_to_scan.push((m.id.trim().to_owned(), dir));
            }
        }
        for (id, scheme_root) in scheme_dirs_to_scan {
            let dicts_dir = scheme_root.join("dicts");
            if !dicts_dir.is_dir() {
                continue;
            }
            let build_dir = local_schemes_dir.join(&id).join("build");
            if let Ok(dict_files) = std::fs::read_dir(&dicts_dir) {
                for df in dict_files.flatten() {
                    let p = df.path();
                    if p.is_file() && is_reverse_source_file(&p, true) {
                        let dst = build_dir.join(format!("{}.yirev", strip_reverse_ext(&p)));
                        sources.push((p, dst));
                    }
                }
            }
        }

        // 2) 若缓存有效且源文件时间戳未变则跳过读盘/重编；否则增量编译
        for (src, dst) in sources {
            let cached_fresh = self
                .reverse_cache
                .get(&dst)
                .is_some_and(|(_, _, tbl)| dst.is_file() && tbl.matches_source_stamp(&src));
            if cached_fresh {
                continue;
            }
            match yiime_core::load_or_compile_reverse(Some(&src), &dst) {
                Ok(table) => {
                    let (len, mtime) = file_stamp(&dst);
                    tracing::info!(
                        src = %src.display(),
                        dst = %dst.display(),
                        entries = table.len(),
                        "反查词典已就绪"
                    );
                    self.reverse_cache
                        .insert(dst, (len, mtime, std::sync::Arc::new(table)));
                }
                Err(error) => {
                    tracing::warn!(src = %src.display(), %error, "编译/加载反查词典失败，跳过");
                }
            }
        }

        // 3) 按「当前方案 <active>/build/*.ymrev > 全局 public/*.ymrev + user/reverse/*.ymrev > 内置 data/reverse/*.ymrev」顺序装配
        let resolved_active_dir =
            yiime_platform::scheme_manifest::SchemeResolver::resolve_scheme_dir(
                &manifest,
                &schemes_dir,
                Some(&local_schemes_dir),
                active_id,
            )
            .map(|(dir, _, _, _)| dir)
            .unwrap_or_else(|| schemes_dir.join(active_id));
        let mut requested: Vec<String> = Vec::new();
        if let Some(m) = manifest.schemes.iter().find(|s| s.id.trim() == active_id) {
            requested.extend(m.reverse.iter().cloned());
        }
        requested.extend(config.reverse_lookup.tables.iter().cloned());

        let dl_rev_dir = user_dirs.downloads().join("reverse");
        let mut target_paths: Vec<PathBuf> = Vec::new();
        if requested.is_empty() {
            if let Some(build_dir) = &active_build_dir {
                collect_ymrev_sorted(build_dir, &mut target_paths);
            }
            collect_ymrev_sorted(&public_rev_dir, &mut target_paths);
            collect_ymrev_sorted(&rev_dir, &mut target_paths);
            if let Some(bundled) = &self.bundled_reverse {
                collect_ymrev_sorted(bundled, &mut target_paths);
            }
            if dl_rev_dir != rev_dir
                && self.bundled_reverse.as_deref() != Some(dl_rev_dir.as_path())
            {
                collect_ymrev_sorted(&dl_rev_dir, &mut target_paths);
            }
        } else {
            for item in requested {
                let t = item.trim();
                if t.is_empty() {
                    continue;
                }
                let p = Path::new(t);
                let lower = t.to_ascii_lowercase();
                let filename = if lower.ends_with(".yirev") || lower.ends_with(".ymrev") {
                    t.to_owned()
                } else {
                    format!("{}.yirev", strip_reverse_ext(p))
                };
                let resolved = if p.is_absolute() {
                    p.to_path_buf()
                } else if let Some(found) = active_build_dir
                    .as_ref()
                    .map(|d| d.join(&filename))
                    .filter(|cand| cand.is_file())
                    .or_else(|| {
                        let cand = public_rev_dir.join(&filename);
                        cand.is_file().then_some(cand)
                    })
                    .or_else(|| {
                        let cand = rev_dir.join(&filename);
                        cand.is_file().then_some(cand)
                    })
                    .or_else(|| {
                        self.bundled_reverse
                            .as_ref()
                            .map(|d| d.join(&filename))
                            .filter(|cand| cand.is_file())
                    })
                    .or_else(|| {
                        let cand = dl_rev_dir.join(&filename);
                        cand.is_file().then_some(cand)
                    })
                {
                    found
                } else {
                    resolved_active_dir.join(&filename)
                };
                if resolved.is_file() && !target_paths.contains(&resolved) {
                    target_paths.push(resolved);
                }
            }
        }

        if !config.dictionaries.component_reverse {
            target_paths.retain(|p| {
                !p.file_stem()
                    .and_then(|s| s.to_str())
                    .is_some_and(|s| s.eq_ignore_ascii_case("component"))
            });
        }
        let tables = self.load_reverse_paths(&target_paths);
        tracing::info!(count = tables.len(), "多路反查池已挂载");
        self.engine.set_reverse_tables(tables);
    }

    pub(super) fn load_reverse_paths(
        &mut self,
        target_paths: &[PathBuf],
    ) -> Vec<std::sync::Arc<yiime_core::ReverseTable>> {
        let mut tables = Vec::with_capacity(target_paths.len());
        for path in target_paths {
            let (len, mtime) = file_stamp(path);
            if let Some((c_len, c_mtime, tbl)) = self.reverse_cache.get(path)
                && *c_len == len
                && *c_mtime == mtime
            {
                tables.push(std::sync::Arc::clone(tbl));
                continue;
            }
            if let Some(tbl) = yiime_core::ReverseTable::load_bin(path) {
                let arc = std::sync::Arc::new(tbl);
                self.reverse_cache
                    .insert(path.clone(), (len, mtime, std::sync::Arc::clone(&arc)));
                tables.push(arc);
            }
        }
        tables
    }
}

pub(super) fn collect_ymrev_sorted(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut found: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(yiime_format::is_reverse_ext)
        })
        .collect();
    found.sort();
    for path in found {
        if !out.contains(&path) {
            out.push(path);
        }
    }
}

pub(super) fn is_reverse_source_file(path: &Path, require_reverse_name: bool) -> bool {
    let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
        return false;
    };
    let lower = name.to_ascii_lowercase();
    if require_reverse_name {
        return lower.contains("reverse") && lower.ends_with(".dict.yaml");
    }
    lower.ends_with(".dict.yaml")
        || lower.ends_with(".yaml")
        || lower.ends_with(".yml")
        || lower.ends_with(".tsv")
        || lower.ends_with(".txt")
}

pub(super) fn strip_reverse_ext(path: &Path) -> &str {
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("reverse");
    name.strip_suffix(".dict.yaml")
        .or_else(|| name.strip_suffix(".yaml"))
        .or_else(|| name.strip_suffix(".yml"))
        .or_else(|| name.strip_suffix(".tsv"))
        .or_else(|| name.strip_suffix(".txt"))
        .or_else(|| name.strip_suffix(".yirev"))
        .or_else(|| name.strip_suffix(".ymrev"))
        .unwrap_or(name)
}

pub(super) fn file_stamp(path: &Path) -> (u64, u64) {
    let Ok(meta) = std::fs::metadata(path) else {
        return (0, 0);
    };
    let len = meta.len();
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    (len, mtime)
}
