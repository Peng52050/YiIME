//! 方案覆写、基线恢复、轮切与词库 LRU 缓存（自 `schemes.rs` 拆分，`WBG.2`）。

use super::*;

impl Router {
    pub(super) fn apply_scheme_overlay(
        &mut self,
        config: &Config,
        overlay: &yiime_platform::scheme_manifest::SchemeOverlay,
    ) {
        if let Some(size) = overlay.page_size {
            self.config.page_size = size.clamp(2, yiime_platform::MAX_PAGE_SIZE);
        }
        if let Some(raw) = &overlay.page_keys {
            let mut chars = raw.trim().chars();
            if let (Some(prev), Some(next), None) = (chars.next(), chars.next(), chars.next()) {
                self.config.page_keys = (prev, next);
            }
        }
        if let Some(pairs) = &overlay.extra_page_keys {
            let mut next = yiime_platform::PageKeys::default();
            for pair in pairs {
                next = next.with(pair.trim(), true);
            }
            self.config.extra_page_keys = next;
        }
        if let Some(mode_raw) = &overlay.aux_mode {
            let mode = match mode_raw.trim().to_ascii_lowercase().as_str() {
                "direct" => Some(yiime_core::AuxCodeMode::Direct),
                "trigger" | "semicolon" => Some(yiime_core::AuxCodeMode::Trigger),
                _ => None,
            };
            if let Some(m) = mode {
                self.engine.set_aux_mode(m);
            }
        }
        if let Some(pc) = overlay.punct_commits {
            self.config.punct_commits = pc;
        }
        if let Some(aux_on) = overlay.aux_enabled {
            self.engine.set_aux_enabled(aux_on);
        }
        if let Some(af) = overlay.auto_frequency {
            self.engine.set_auto_frequency(af);
        }
        if let Some(lr) = overlay.learn_records {
            self.engine.set_learning(lr);
        }
        if let Some(aw) = overlay.auto_word {
            self.engine.set_auto_word_mode(if aw {
                yiime_core::AutoWordMode::Auto
            } else {
                yiime_core::AutoWordMode::ExplicitOnly
            });
        }
        if let Some(si) = overlay.sentence_input {
            self.engine.set_sentence_input(si);
        }
        if let Some(raw) = &overlay.pick_char_pair {
            let mut chars = raw.trim().chars();
            match (chars.next(), chars.next(), chars.next()) {
                (Some(a), Some(b), None) => self.config.pick_char_pair = Some((a, b)),
                (None, None, None) => self.config.pick_char_pair = None,
                _ => {}
            }
        }
        // WBR.4 / S05: 使用已叠加方案覆写后的生效翻页键 `self.config.page_keys`，而非旧全局翻页键校验辅码键。
        let effective_page_keys = self.config.page_keys;
        if let Some(key) = overlay
            .aux_code_key
            .as_deref()
            .and_then(|s| s.trim().chars().next())
        {
            self.engine.set_aux_code_key(key, effective_page_keys);
            self.config.aux_code_key = self.engine.aux_code_key();
        }
        if let Some(raw) = &overlay.aux_code_gather_key {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                self.engine.set_aux_gather_key(None, effective_page_keys);
            } else {
                let mut keys = trimmed.chars();
                if let (Some(key), None) = (keys.next(), keys.next())
                    && yiime_core::is_valid_aux_code_key(key, effective_page_keys)
                {
                    let conflict = yiime_platform::validate_key_bindings(config, Some(overlay))
                        .into_iter()
                        .find(|item| {
                            use yiime_platform::KeyBinding::AuxCodeGatherKey;
                            item.primary == AuxCodeGatherKey || item.secondary == AuxCodeGatherKey
                        });
                    if let Some(conflict) = conflict {
                        tracing::warn!(
                            ?conflict,
                            "Ignored conflicting scheme auxiliary gather key"
                        );
                    } else {
                        self.engine
                            .set_aux_gather_key(Some(key), effective_page_keys);
                    }
                }
            }
        }
        if let Some(alpha) = &overlay.aux_alphabet {
            self.engine.set_aux_alphabet(alpha);
        }
        if let Some(sec) = &overlay.select_second {
            self.config.quick_select.second = sec.trim().chars().next();
        }
        if let Some(thd) = &overlay.select_third {
            self.config.quick_select.third = thd.trim().chars().next();
        }
        if (overlay.auto_commit.is_some() || overlay.top.is_some())
            && let Some(code) = self.engine.code_scheme()
        {
            let auto_commit = overlay.auto_commit.unwrap_or(code.auto_commit);
            let top = overlay.top.unwrap_or(code.top);
            self.engine.set_code_rules(auto_commit, top);
        }
    }

    pub(super) fn restore_scheme_baseline(
        &mut self,
        config: &Config,
        user_dirs: &yiime_platform::UserDirs,
    ) {
        let themes_stamp = self.config.themes_stamp;
        self.config = crate::dispatch::RouterConfig::from(config);
        self.config.themes_stamp = themes_stamp;

        self.engine.set_base_words(config.dictionaries.base);
        // WBR.2 / S02: 轮切回基线时全量还原调频 / 学习 / 构词 / 整句 4 项状态，根除跨方案串味。
        self.engine
            .set_auto_frequency(config.general.auto_frequency);
        self.engine.set_learning(config.general.learning);
        self.engine
            .set_auto_word_mode(config.general.auto_word_mode_value());
        self.engine
            .set_sentence_input(config.general.sentence_input);
        self.engine.set_aux_mode(config.general.aux_code_mode());
        self.engine.set_aux_gather_key(
            config.general.aux_code_gather_key(),
            config.general.page_keys(),
        );
        let aux_key = if !config.aux_code.separator.trim().is_empty() {
            config.aux_code.separator_char()
        } else {
            config.general.aux_code_key()
        };
        self.engine
            .set_aux_code_key(aux_key, config.general.page_keys());
        self.engine.set_aux_enabled(config.aux_code.enabled);
        self.engine.set_aux_alphabet(&config.aux_code.alphabet);
        let tables = if let Some(reload) = &self.reload {
            reload.dirs.aux_sources_for(config).load(&config.aux_code)
        } else {
            yiime_platform::code_tables::AuxCodeSources {
                bundled_codes: None,
                user_codes: Some(user_dirs.code_tables()),
                bundled_schemes: self.bundled_schemes.clone(),
                user_dir: Some(user_dirs.custom()),
                schemes_dir: (!config.general.schemes_dir.trim().is_empty())
                    .then(|| user_dirs.schemes_dir(&config.general.schemes_dir)),
            }
            .load(&config.aux_code)
        };
        self.engine.set_aux_codes(tables);

        // WAX.2: 不再在按键热路径同步重读全部基础大词库；改走 O(1) 掩码恢复与方案槽清空。
        self.engine.set_general_masked(false);
        self.stash_active_scheme_lexicon_lru();
        self.engine.replace_scheme_dictionaries(Vec::new());
        if let Some(reload) = &mut self.reload {
            reload.scheme_dicts_active = false;
            reload.independent_scheme_dict = false;
        }
        self.rebuild_compiled_keymap(config);
    }

    /// 零拷贝将当前方案多词库整包移入 LRU-2 热缓存（`WAZ.12` + `WBD.13` 字节预算上限 128 MiB）。
    pub(super) fn stash_active_scheme_lexicon_lru(&mut self) {
        self.stash_active_scheme_lexicon_lru_with_budget(SCHEME_LRU_MAX_BYTES, scheme_bundle_bytes);
    }

    pub(super) fn stash_active_scheme_lexicon_lru_with_budget(
        &mut self,
        max_bytes: u64,
        size_of: impl Fn(&[PathBuf]) -> u64,
    ) {
        let prev_paths = std::mem::take(&mut self.active_scheme_lexicon_paths);
        if prev_paths.is_empty() {
            return;
        }
        let taken = self.engine.take_scheme_dictionaries();
        if taken.len() == prev_paths.len() && !taken.is_empty() {
            let new_bytes = size_of(&prev_paths);
            if new_bytes > max_bytes {
                tracing::debug!(
                    new_bytes,
                    max_bytes,
                    "方案词库包超出 LRU 字节预算，跳过热缓存"
                );
                return;
            }
            self.scheme_dict_lru.retain(|(p, _)| p != &prev_paths);
            let mut total_bytes: u64 = self.scheme_dict_lru.iter().map(|(p, _)| size_of(p)).sum();
            while self.scheme_dict_lru.len() >= 2
                || (total_bytes.saturating_add(new_bytes) > max_bytes
                    && !self.scheme_dict_lru.is_empty())
            {
                if let Some((evicted_paths, _)) = self.scheme_dict_lru.pop_front() {
                    self.scheme_dict_stamps.remove(&evicted_paths);
                    total_bytes = total_bytes.saturating_sub(size_of(&evicted_paths));
                }
            }
            let stamp = scheme_bundle_content_stamps(&prev_paths);
            self.scheme_dict_stamps.insert(prev_paths.clone(), stamp);
            self.scheme_dict_lru.push_back((prev_paths, taken));
        }
    }

    /// 快捷键一键轮切方案，共用设置页的可用形码列表，并保留可见的清单配置。
    pub(in crate::dispatch) fn cycle_scheme(&mut self) -> Option<String> {
        let user_dirs = self.resolve_user_dirs()?;
        let cfg_path = self
            .reload
            .as_ref()
            .map(|r| r.config_path.clone())
            .or_else(yiime_platform::dirs::config_path)?;
        self.cycle_scheme_in(&user_dirs, &cfg_path)
    }

    pub(super) fn cycle_scheme_in(
        &mut self,
        user_dirs: &yiime_platform::UserDirs,
        cfg_path: &Path,
    ) -> Option<String> {
        struct RingEntry {
            id: String,
            label: String,
            is_code: bool,
            mixed_phonetic: Option<String>,
        }

        let current_cfg = Config::load(cfg_path).ok()?;
        let custom = user_dirs.custom();
        let local_schemes_dir = custom.join("schemes");
        let schemes_dir = user_dirs.schemes_dir(&current_cfg.general.schemes_dir);
        let schemes_override =
            (!current_cfg.general.schemes_dir.trim().is_empty()).then_some(schemes_dir.as_path());
        let manifest = yiime_platform::scheme_manifest::SchemeManifest::load_with_local_overrides(
            &schemes_dir,
            Some(&local_schemes_dir),
        );
        let code_schemes = yiime_platform::code_schemes::list_in(
            Some(&custom),
            schemes_override,
            self.bundled_schemes.as_deref(),
        );
        let mut ring: Vec<RingEntry> = vec![RingEntry {
            id: "pinyin".to_owned(),
            label: "全拼".to_owned(),
            is_code: false,
            mixed_phonetic: None,
        }];
        let mut visible: Vec<_> = manifest
            .schemes
            .iter()
            .filter(|entry| entry.visible)
            .collect();
        visible.sort_by_key(|entry| entry.order);
        for entry in visible {
            let id = entry.id.trim();
            if id.is_empty() || ring.iter().any(|e| e.id == id) {
                continue;
            }
            if entry.matches_kind(yiime_platform::code_schemes::KIND)
                && let Some(code) = code_schemes.iter().find(|code| code.id == id)
            {
                ring.push(RingEntry {
                    id: code.id.clone(),
                    label: code.label.clone(),
                    is_code: true,
                    mixed_phonetic: None,
                });
                continue;
            }
            // 明确写为形码却不在共同的可用列表：隐藏、缺表或无法读取，不当作拼音方案。
            if entry
                .kind
                .trim()
                .eq_ignore_ascii_case(yiime_platform::code_schemes::KIND)
            {
                continue;
            }
            let label = if entry.name.trim().is_empty() {
                id
            } else {
                entry.name.trim()
            };
            ring.push(RingEntry {
                id: id.to_owned(),
                label: label.to_owned(),
                is_code: false,
                mixed_phonetic: None,
            });
        }
        for code in code_schemes {
            if !ring.iter().any(|entry| entry.id == code.id) {
                ring.push(RingEntry {
                    id: code.id,
                    label: code.label,
                    is_code: true,
                    mixed_phonetic: None,
                });
            }
        }
        // 内置双拼与注音仅在显式列入 enabled_schemes / favorite_schemes 或当前正激活时加入轮切环，避免强行轮切 9 套未用布局。
        let active_key = current_cfg.general.scheme().key();
        for item in yiime_platform::build_scheme_catalog(
            Some(&custom),
            schemes_override,
            self.bundled_schemes.as_deref(),
        ) {
            if item.is_code || item.id == "pinyin" || ring.iter().any(|e| e.id == item.id) {
                continue;
            }
            let explicitly_listed = current_cfg
                .general
                .enabled_schemes
                .iter()
                .any(|s| s == &item.id)
                || current_cfg
                    .general
                    .favorite_schemes
                    .iter()
                    .any(|s| s == &item.id)
                || item.id == active_key;
            if explicitly_listed {
                ring.push(RingEntry {
                    id: item.id,
                    label: item.label,
                    is_code: false,
                    mixed_phonetic: None,
                });
            }
        }
        // 按 enabled_schemes 严格过滤；若 favorite_schemes 至少含 2 个已启用方案，仅在常用集合中按顺序轮切。
        ring.retain(|entry| {
            let key = if entry.is_code {
                format!("code:{}", entry.id)
            } else {
                entry.id.clone()
            };
            current_cfg.general.is_scheme_enabled(&key)
        });
        if !current_cfg.general.favorite_schemes.is_empty() {
            let mut fav_ring = Vec::new();
            for fav_id in &current_cfg.general.favorite_schemes {
                if let Some(pos) = ring.iter().position(|entry| {
                    let key = if entry.is_code {
                        format!("code:{}", entry.id)
                    } else {
                        entry.id.clone()
                    };
                    key == *fav_id
                }) {
                    fav_ring.push(ring.remove(pos));
                }
            }
            if fav_ring.len() >= 2 {
                ring = fav_ring;
            } else {
                fav_ring.extend(ring);
                ring = fav_ring;
            }
        }
        // WAX.1: 显式「开启音形混输」复合轮切槽位 `mixed:<phonetic>+<code_id>`。
        if let Some((ph, cd)) = current_cfg.general.explicit_mixed_pair() {
            let ph_label = ring
                .iter()
                .find(|e| e.mixed_phonetic.is_none() && !e.is_code && e.id == ph)
                .map(|e| e.label.clone())
                .unwrap_or_else(|| ph.to_owned());
            let cd_label = ring
                .iter()
                .find(|e| e.mixed_phonetic.is_none() && e.is_code && e.id == cd)
                .map(|e| e.label.clone())
                .unwrap_or_else(|| cd.to_owned());
            ring.push(RingEntry {
                id: cd.to_owned(),
                label: format!("{ph_label}+{cd_label} (音+形)"),
                is_code: true,
                mixed_phonetic: Some(ph.to_owned()),
            });
        }
        if ring.len() <= 1 {
            return None;
        }
        let current_code = current_cfg.general.code().unwrap_or_default();
        let current_scheme = current_cfg.general.scheme.trim();
        let current_scheme = if current_scheme.is_empty() {
            "pinyin"
        } else {
            current_scheme
        };
        let next_idx = if !current_code.is_empty() && current_scheme != "none" {
            ring.iter()
                .position(|e| {
                    e.mixed_phonetic.as_deref() == Some(current_scheme) && e.id == current_code
                })
                .map_or(0, |pos| (pos + 1) % ring.len())
        } else if !current_code.is_empty() {
            ring.iter()
                .position(|e| e.mixed_phonetic.is_none() && e.is_code && e.id == current_code)
                .or_else(|| {
                    ring.iter().position(|e| {
                        e.mixed_phonetic.is_none() && !e.is_code && e.id == current_scheme
                    })
                })
                .map_or(0, |pos| (pos + 1) % ring.len())
        } else {
            ring.iter()
                .position(|e| e.mixed_phonetic.is_none() && !e.is_code && e.id == current_scheme)
                .map_or(0, |pos| (pos + 1) % ring.len())
        };
        let next = &ring[next_idx];
        let (scheme, code) = if let Some(ref ph) = next.mixed_phonetic {
            (ph.as_str(), next.id.as_str())
        } else if next.is_code {
            ("none", next.id.as_str())
        } else {
            (next.id.as_str(), "off")
        };
        let (new_cfg, prepared) =
            Config::set_scheme_pair_if_prepared(cfg_path, scheme, code, |candidate| {
                let prepared = self.scheme_slot.prepare(
                    candidate,
                    Some(&custom),
                    self.bundled_schemes.as_deref(),
                    self.engine
                        .code_scheme()
                        .is_some_and(|code| !code.table.is_empty()),
                );
                let ready = if next.is_code {
                    prepared.has_usable_code()
                } else if prepared.pinyin() == yiime_platform::Scheme::Custom
                    && !prepared.has_custom_shuangpin()
                {
                    // 旧配置可以用辅码方案名作为拼音轴；真正有可装载的表才保留这条兼容路。
                    let sources = yiime_platform::code_tables::AuxCodeSources {
                        bundled_codes: None,
                        user_codes: Some(user_dirs.code_tables()),
                        bundled_schemes: self.bundled_schemes.clone(),
                        user_dir: Some(custom.clone()),
                        schemes_dir: schemes_override.map(Path::to_path_buf),
                    };
                    prepared.pinyin().is_on()
                        && sources.options().iter().any(|(id, _)| id == &next.id)
                        && {
                            let mut aux = candidate.aux_code.clone();
                            aux.enabled = true;
                            aux.scheme.clone_from(&next.id);
                            !sources.load(&aux).is_empty()
                        }
                } else {
                    prepared.pinyin().is_on()
                };
                ready.then_some(prepared)
            })
            .map_err(|error| tracing::warn!(%error, "Scheme switch could not be committed"))
            .ok()??;
        if let Some(reload) = &mut self.reload {
            reload.scheme_sources.clear_state();
            reload.applied_scheme_config = new_cfg.clone();
            // WAX.2: 同步 mtime 与方案域指纹，彻底消除 3s 后 poll_config_reload 二次重装。
            reload.last_mtime = std::fs::metadata(cfg_path).and_then(|m| m.modified()).ok();
            reload.applied_scheme_id = new_cfg.general.scheme.trim().to_owned();
            reload.applied_schemes_dir = new_cfg.general.schemes_dir.trim().to_owned();
        }
        self.reset_composition();
        self.restore_scheme_baseline(&new_cfg, user_dirs);
        let requested_code = new_cfg.general.code();
        let _ = self.apply_prepared_scheme(
            &new_cfg,
            Some(&custom),
            requested_code.as_deref(),
            prepared,
        );
        self.activate_scheme_pipeline(&new_cfg, Some(user_dirs), Some(next.id.trim()), true, true);
        // WAX.2: 标记当帧随 KeyResult 立即回传 updated_input，消灭 TSF 250ms 旧键位盲窗。
        self.mark_input_settings_dirty();
        Some(next.label.clone())
    }
}

/// 收集方案目录下已启用、存在的预编译二进制词库（`.yi` / `.ym` / `.qj`），保持声明顺序并去重。
pub(in crate::dispatch) fn collect_precompiled_scheme_dict_paths(
    dict_dir: &Path,
    plan: &yiime_platform::scheme_dict_cache::rime_tree::SchemeDictPlan,
    manifest_paths: &[PathBuf],
) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let is_binary_dict = |p: &Path| {
        p.is_file()
            && p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(yiime_format::is_dict_ext)
    };
    let mut push_unique = |p: &Path| {
        if !is_binary_dict(p) {
            return;
        }
        let key = p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
        if seen.insert(key) {
            out.push(p.to_path_buf());
        }
    };

    for item in &plan.items {
        if item.enabled && item.exists {
            push_unique(&item.resolved_path);
        }
    }
    for path in manifest_paths {
        push_unique(path);
    }
    if plan.items.is_empty() && manifest_paths.is_empty() {
        let dicts_dir = dict_dir.join("dicts");
        if let Ok(entries) = std::fs::read_dir(&dicts_dir) {
            let mut extra: Vec<PathBuf> = entries
                .filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| {
                    p.file_name().and_then(|n| n.to_str())
                        != Some(yiime_platform::scheme_dict_cache::rime_tree::COMPILED_LEXICON_FILE)
                        && is_binary_dict(p)
                })
                .collect();
            extra.sort();
            for path in extra {
                push_unique(&path);
            }
        }
    }
    out
}

/// 拼音/辅码方案的 `dicts` 使用与设置页相同的内容寻址缓存。
pub(super) fn load_scheme_extra_dicts(
    scheme_dir: &Path,
    build_dir: &Path,
    scheme_name: &str,
    dict_paths: &[PathBuf],
) -> Vec<yiime_dictionary::Dictionary> {
    dict_paths.iter().filter_map(|source| {
        let request = yiime_platform::scheme_dict_cache::Source {
            scheme_name: scheme_name.to_owned(),
            scheme_dir: scheme_dir.to_owned(),
            source: source.clone(),
        };
        match request.load_in(build_dir) {
            Ok(dict) => Some(dict),
            Err(error) => {
                tracing::warn!(source = %source.display(), %error, "Could not load scheme dictionary");
                None
            }
        }
    }).collect()
}

pub(super) fn scheme_source_size_exceeds(dir: &Path, limit: u64) -> bool {
    let mut total = 0u64;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(cur) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&cur) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                if p.file_name().and_then(|n| n.to_str()) != Some("build") {
                    stack.push(p);
                }
            } else if let Ok(meta) = entry.metadata() {
                total = total.saturating_add(meta.len());
                if total > limit {
                    return true;
                }
            }
        }
    }
    false
}

/// 方案词库热缓存总字节预算上限（128 MiB），防多方案频繁切换抬高驻留内存。
const SCHEME_LRU_MAX_BYTES: u64 = 128 * 1024 * 1024;

pub(super) fn scheme_bundle_bytes(paths: &[PathBuf]) -> u64 {
    paths
        .iter()
        .map(|p| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0))
        .sum()
}

/// WBR.5 / D01: 计算词库包每文件的轻量内容指纹（长度 + mtime ns + 首尾 64 B FNV-1a），
/// 即使 A→B→A 期间发生同名、同长度、同秒时间戳替换也能立即使热缓存失效。
pub(super) fn scheme_bundle_content_stamps(paths: &[PathBuf]) -> Vec<u64> {
    use std::io::{Read, Seek, SeekFrom};
    paths
        .iter()
        .map(|p| {
            let mut h: u64 = 0xcbf2_9ce4_8422_2325;
            let mix = |h: &mut u64, bytes: &[u8]| {
                for &b in bytes {
                    *h ^= u64::from(b);
                    *h = h.wrapping_mul(0x0100_0000_01b3);
                }
            };
            let Ok(meta) = std::fs::metadata(p) else {
                return 0;
            };
            let len = meta.len();
            mix(&mut h, &len.to_le_bytes());
            if let Ok(mtime) = meta.modified()
                && let Ok(dur) = mtime.duration_since(std::time::UNIX_EPOCH)
            {
                mix(&mut h, &dur.as_nanos().to_le_bytes());
            }
            if let Ok(mut file) = std::fs::File::open(p) {
                let mut buf = [0u8; 64];
                if let Ok(n) = file.read(&mut buf) {
                    mix(&mut h, &buf[..n]);
                }
                if len > 64
                    && file.seek(SeekFrom::End(-64)).is_ok()
                    && let Ok(n) = file.read(&mut buf)
                {
                    mix(&mut h, &buf[..n]);
                }
            }
            h
        })
        .collect()
}
