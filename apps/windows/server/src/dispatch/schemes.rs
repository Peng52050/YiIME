//! 输入方案的装载：拼音侧（内置或用户双拼）与形码侧按配置找出来挂到引擎上。
//!
//! 随包方案在安装目录的 `data/generated/schemes/`（词库仓库发的 `<id>.qj`），用户方案在 `%APPDATA%\Yima\schemes\<id>\`，
//! 找法与「没变不重读」见 [`yiime_platform::SchemeSlot`]。

use std::path::{Path, PathBuf};

use yiime_platform::Config;

use super::Router;

/// 随包的方案目录：dicts-fetch 把词库仓库的码表解到这里，安装目录与开发布局是同一个相对路径。
const BUNDLED_SCHEMES: &str = "data/generated/schemes";

/// 随包的方案目录；不在为 `None`。
pub fn find_bundled_schemes(bundled_root: &Path) -> Option<PathBuf> {
    let dir = bundled_root.join(BUNDLED_SCHEMES);
    dir.is_dir().then_some(dir)
}

/// 随包的内置反查词典目录（`data/reverse/`）；不在为 `None`。
pub fn find_bundled_reverse(bundled_root: &Path) -> Option<PathBuf> {
    let dir = bundled_root.join("data/reverse");
    dir.is_dir().then_some(dir)
}

impl Router {
    pub fn set_bundled_reverse(&mut self, bundled_reverse: Option<PathBuf>) {
        self.bundled_reverse = bundled_reverse;
    }

    fn resolve_user_dirs(&self) -> Option<yiime_platform::UserDirs> {
        self.reload
            .as_ref()
            .and_then(|r| r.dirs.user.clone())
            .or_else(yiime_platform::dirs::user_dirs)
    }

    /// 启动时把随包方案目录交给路由器，并按当前配置装配一次。
    pub fn configure_schemes(&mut self, config: &Config, bundled_schemes: Option<PathBuf>) {
        self.configure_schemes_in(config, bundled_schemes, None);
    }

    fn configure_schemes_in(
        &mut self,
        config: &Config,
        bundled_schemes: Option<PathBuf>,
        user_dirs: Option<&yiime_platform::UserDirs>,
    ) {
        self.bundled_schemes = bundled_schemes;
        self.reload_schemes_in(config, user_dirs);
        let scope = config.shortcode_scope();
        self.activate_scheme_pipeline(config, user_dirs, Some(scope.as_str()), true, true);
    }

    /// 三路切方案（冷启动 / 配置热加载 / 快捷键轮切）共用的统一事务收口（`WAY.4`）：
    /// 按固定顺序完成 Rime 辅码、反查表、方案符号表与 6 级键位编译 + 共享状态页发布。
    pub(super) fn activate_scheme_pipeline(
        &mut self,
        config: &Config,
        user_dirs: Option<&yiime_platform::UserDirs>,
        symbol_scope: Option<&str>,
        reload_aux: bool,
        reload_reverse: bool,
    ) {
        if reload_aux {
            self.apply_custom_rime_aux_in(config, user_dirs);
        }
        if reload_reverse {
            self.apply_reverse_tables_in(config, user_dirs);
        }
        if let Some(scope) = symbol_scope
            && let Some(dirs) = user_dirs.cloned().or_else(|| self.resolve_user_dirs())
        {
            let local_schemes = dirs.custom().join("schemes");
            let trimmed = scope.trim();
            let guide = if trimmed.is_empty() {
                yiime_core::PreparedSymbolGuide::load(&local_schemes)
            } else {
                yiime_core::PreparedSymbolGuide::load_for_scheme(&local_schemes, trimmed)
            };
            self.engine.apply_prepared_symbol_guide(guide);
        }
        self.rebuild_compiled_keymap(config);
    }

    /// 主题与启动日志显示的方案名（单开全拼也写「全拼」）。
    pub fn scheme_name(&self) -> String {
        self.scheme_slot.scheme_name(self.config.scheme)
    }

    /// 热加载：按新配置的两条轴重新装配；方案与码表都没变时不重读码表。
    pub(super) fn reload_schemes(&mut self, config: &Config) {
        self.reload_schemes_in(config, None);
    }

    fn reload_schemes_in(&mut self, config: &Config, user_dirs: Option<&yiime_platform::UserDirs>) {
        if let Some(reload) = &mut self.reload {
            reload.scheme_sources.clear_state();
            reload.applied_scheme_config = config.clone();
        }
        let custom = user_dirs
            .cloned()
            .or_else(|| self.resolve_user_dirs())
            .map(|dirs| dirs.custom());
        let prepared = self.scheme_slot.prepare(
            config,
            custom.as_deref(),
            self.bundled_schemes.as_deref(),
            self.engine.code_scheme().is_some(),
        );
        self.apply_prepared_scheme(config, custom.as_deref(), prepared);
    }

    fn apply_prepared_scheme(
        &mut self,
        config: &Config,
        custom: Option<&Path>,
        prepared: yiime_platform::PreparedScheme,
    ) {
        if let Some(root) = custom {
            config.apply_shortcodes(&mut self.engine, root);
            self.engine
                .reload_semicolon_phrases_dir(&root.join("schemes"), &config.shortcode_scope());
        } else {
            self.engine
                .set_shortcodes(yiime_core::ShortcodeTable::default());
        }
        let was_shape_only = self.engine.uses_shape_only();
        self.scheme_slot.apply_prepared(&mut self.engine, prepared);
        if was_shape_only != self.engine.uses_shape_only() {
            self.sync_scheme_local_model();
        }
    }

    /// 若当前方案选了 `user/schemes/<id>` 下的 Rime `;` 辅码方案（如 `pinyin_simp`），
    /// 自动编译缓存并挂载辅码表，同时应用 `schemes.toml` 中的 `dicts` 与 `[scheme.overlay]`（统一由 `activate_scheme_pipeline` 调用）。
    fn apply_custom_rime_aux_in(
        &mut self,
        config: &Config,
        user_dirs: Option<&yiime_platform::UserDirs>,
    ) {
        let Some(user_dirs) = user_dirs.cloned().or_else(|| self.resolve_user_dirs()) else {
            return;
        };
        let custom_root = user_dirs.custom();
        let local_schemes_dir = custom_root.join("schemes");
        let schemes_dir = user_dirs.schemes_dir(&config.general.schemes_dir);
        let schemes_override =
            (!config.general.schemes_dir.trim().is_empty()).then_some(schemes_dir.as_path());
        let manifest = yiime_platform::scheme_manifest::SchemeManifest::load_with_local_overrides(
            &schemes_dir,
            Some(&local_schemes_dir),
        );

        // 双拼/主方案轴与独立辅码轴正交解耦：显式注册为 `kind = "aux"` 的 Rime 辅码方案优先挂载自身辅码表，
        // 其余方案仅在 `[aux_code]` 未显式指定时兼容 `scheme = "<rime_aux_id>"`。
        let manifest_aux = config
            .general
            .custom_shuangpin()
            .as_deref()
            .is_some_and(|id| {
                manifest
                    .find(id, yiime_platform::aux_schemes::KIND)
                    .is_some()
            });
        let has_explicit_aux =
            !manifest_aux && config.aux_code.enabled && !config.aux_code.scheme.trim().is_empty();
        if !has_explicit_aux && let Some(custom_id) = config.general.custom_shuangpin() {
            let scheme_dir = if yiime_platform::code_schemes::is_single_scheme_root(
                &schemes_dir,
                Some(&local_schemes_dir),
            ) && schemes_dir.file_name().and_then(|n| n.to_str())
                == Some(custom_id.as_str())
            {
                yiime_platform::code_schemes::unwrap_single_scheme_dir(&schemes_dir)
            } else {
                manifest
                    .find(&custom_id, yiime_platform::aux_schemes::KIND)
                    .and_then(|m| m.resolve_path(&schemes_dir))
                    .map(|p| yiime_platform::code_schemes::unwrap_single_scheme_dir(&p))
                    .unwrap_or_else(|| schemes_dir.join(&custom_id))
            };
            let has_rime_aux = yiime_platform::aux_schemes::from_dir(&scheme_dir).is_some()
                || scheme_dir.join(format!("{custom_id}.dict.yaml")).is_file()
                || scheme_dir.join("dicts").is_dir()
                || scheme_dir.join("cn_dicts").is_dir();
            if has_rime_aux {
                let sources = yiime_platform::code_tables::AuxCodeSources {
                    bundled_codes: None,
                    user_codes: Some(user_dirs.code_tables()),
                    bundled_schemes: self.bundled_schemes.clone(),
                    user_dir: Some(custom_root.clone()),
                    schemes_dir: schemes_override.map(Path::to_path_buf),
                };
                if sources.options().iter().any(|(id, _)| id == &custom_id) {
                    let mut aux_cfg = config.aux_code.clone();
                    aux_cfg.enabled = true;
                    aux_cfg.scheme = custom_id;
                    let tables = sources.load(&aux_cfg);
                    if !tables.is_empty() {
                        let sep = config.aux_code.separator_char();
                        self.engine.set_aux_codes(tables);
                        self.engine.set_aux_enabled(true);
                        self.engine.set_aux_alphabet(&config.aux_code.alphabet);
                        self.engine.set_aux_mode(yiime_core::AuxCodeMode::Trigger);
                        self.engine
                            .set_aux_code_key(sep, config.general.page_keys());
                        self.config.aux_code_key = self.engine.aux_code_key();
                    }
                }
            }
        }

        // 应用 `schemes.toml` 中的 `dicts` 逐表独立增量缓存与方案级 `[scheme.overlay]` 覆盖
        let active_scheme_id = if config.general.scheme().is_on() {
            let trimmed = config.general.scheme.trim();
            if trimmed.is_empty() {
                "pinyin".to_owned()
            } else {
                trimmed.to_owned()
            }
        } else {
            String::new()
        };
        let mut attached_scheme_dicts = false;
        let mut independent_scheme = false;
        let mut health_active_lexicon: Option<String> = None;
        let mut health_dict_files: Vec<String> = Vec::new();
        let mut health_warnings: Vec<String> = Vec::new();

        // WAX.7: 统一调用共用 SchemeResolver（优先匹配 schemes.toml，其次自动扫描中英文目录）。
        let resolved_dir_and_name =
            yiime_platform::scheme_manifest::SchemeResolver::resolve_scheme_dir(
                &manifest,
                &schemes_dir,
                Some(&local_schemes_dir),
                &active_scheme_id,
            );

        if let Some((dict_dir, scheme_display_name, manifest_independent, manifest_paths)) =
            resolved_dir_and_name
        {
            let build_dir = user_dirs.scheme_build_dir(&active_scheme_id, &dict_dir);
            let override_dir = user_dirs
                .is_external_scheme_dir(&dict_dir)
                .then(|| user_dirs.scheme_override_toml_dir(&active_scheme_id, &dict_dir));
            let plan =
                yiime_platform::scheme_dict_cache::rime_tree::discover_scheme_dict_plan_with_override(
                    &dict_dir,
                    override_dir.as_deref(),
                );
            let independent = manifest_independent || plan.independent_dict;
            independent_scheme = independent;

            let precompiled_paths =
                collect_precompiled_scheme_dict_paths(&dict_dir, &plan, &manifest_paths);
            let has_text_plan_items = plan.items.iter().any(|it| {
                it.enabled
                    && it.exists
                    && !it
                        .resolved_path
                        .extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(yiime_format::is_dict_ext)
            });
            let text_manifest_paths: Vec<PathBuf> = manifest_paths
                .iter()
                .filter(|p| {
                    !p.extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(yiime_format::is_dict_ext)
                })
                .cloned()
                .collect();

            // WAX.8: 优先读取代际 active.manifest.json 指向的 lexicon-<hash16>.yi；
            // 指纹漂移或文件损坏时自动重编新代际（Windows 下旧 mmap 文件不会被原地覆盖锁死）。
            let mut active_lexicon =
                yiime_platform::scheme_dict_cache::rime_tree::resolve_active_lexicon(&build_dir);
            let needs_redeploy = has_text_plan_items
                && (active_lexicon.is_none()
                    || yiime_platform::scheme_dict_cache::rime_tree::scheme_bundle_needs_deploy_in(
                        &dict_dir,
                        &build_dir,
                        override_dir.as_deref(),
                    ));
            if needs_redeploy {
                let large_cold_scheme = active_lexicon.is_none()
                    && self.reload.is_some()
                    && scheme_source_size_exceeds(&dict_dir, 512 * 1024);
                if active_lexicon.is_some() || large_cold_scheme {
                    // WAX.8 / WAZ.13: 已有旧代际或首次无缓存大方案（>512 KB）时走后台单槽异步编译，避免阻塞 TSF 300ms 超时。
                    if large_cold_scheme {
                        health_warnings
                            .push("大方案首次词库正在后台异步编译，完成后自动挂载".to_owned());
                    }
                    let bg_local = local_schemes_dir.clone();
                    let bg_dict = dict_dir.clone();
                    let bg_build = build_dir.clone();
                    let bg_ovr = override_dir.clone();
                    let bg_id = active_scheme_id.clone();
                    let (tx, rx) = std::sync::mpsc::channel();
                    let req_gen = if let Some(reload) = &mut self.reload {
                        reload.pending_scheme_compile_gen =
                            reload.pending_scheme_compile_gen.wrapping_add(1);
                        reload.pending_scheme_compile_rx = Some(rx);
                        reload.pending_scheme_compile_gen
                    } else {
                        0
                    };
                    let _ = std::thread::Builder::new()
                        .name("yiime-scheme-recompile".to_owned())
                        .spawn(move || {
                            match yiime_platform::scheme_dict_cache::rime_tree::compile_scheme_rime_bundle_in(
                                &bg_local,
                                &bg_dict,
                                &bg_build,
                                bg_ovr.as_deref(),
                                &bg_id,
                            ) {
                                Ok(_) => {
                                    let _ = tx.send((req_gen, bg_id, bg_build));
                                }
                                Err(err) => {
                                    tracing::warn!(%err, scheme = %bg_id, "Background scheme recompile failed; keeping previous generation");
                                }
                            }
                        });
                } else {
                    match yiime_platform::scheme_dict_cache::rime_tree::compile_scheme_rime_bundle_in(
                        &local_schemes_dir,
                        &dict_dir,
                        &build_dir,
                        override_dir.as_deref(),
                        &active_scheme_id,
                    ) {
                        Ok(_) => {
                            config.apply_shortcodes(&mut self.engine, &custom_root);
                            active_lexicon =
                                yiime_platform::scheme_dict_cache::rime_tree::resolve_active_lexicon(
                                    &build_dir,
                                );
                        }
                        Err(err) => {
                            health_warnings.push(format!("方案词库重编失败（继续沿用旧缓存）: {err}"));
                            tracing::warn!(%err, scheme = %active_scheme_id, "Scheme bundle recompile failed; keeping previous generation");
                        }
                    }
                }
            }

            let mut target_paths =
                Vec::with_capacity(precompiled_paths.len() + usize::from(active_lexicon.is_some()));
            if let Some(p) = &active_lexicon {
                target_paths.push(p.clone());
            }
            target_paths.extend(precompiled_paths.iter().cloned());

            // WAX.7 / WAZ.12: 优先从零拷贝 LRU-2 整包缓存取回全部已打开的 Dictionary（< 0.1 ms 零磁盘读取）。
            let bundle_cached = if text_manifest_paths.is_empty() && !target_paths.is_empty() {
                self.scheme_dict_lru
                    .iter()
                    .position(|(paths, _)| paths == &target_paths)
                    .and_then(|idx| self.scheme_dict_lru.remove(idx))
            } else {
                None
            };

            let mut scheme_dicts = if let Some((_, cached_dicts)) = bundle_cached {
                if let Some(lex_path) = active_lexicon.as_ref() {
                    health_active_lexicon = lex_path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned());
                }
                for p in &target_paths {
                    health_dict_files.push(p.display().to_string());
                }
                cached_dicts
            } else {
                let mut loaded = if let Some(lex_path) = active_lexicon.as_ref() {
                    match yiime_dictionary::Dictionary::open_qj(lex_path) {
                        Ok(dict) => {
                            health_active_lexicon = lex_path
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned());
                            health_dict_files.push(lex_path.display().to_string());
                            vec![dict]
                        }
                        Err(error) => {
                            health_warnings.push(format!(
                                "打开编译词库失败（尝试自愈重编）: {} ({error})",
                                lex_path.display()
                            ));
                            tracing::warn!(path = %lex_path.display(), %error, "Could not open compiled scheme lexicon");
                            if has_text_plan_items
                                && yiime_platform::scheme_dict_cache::rime_tree::compile_scheme_rime_bundle_in(
                                    &local_schemes_dir,
                                    &dict_dir,
                                    &build_dir,
                                    override_dir.as_deref(),
                                    &active_scheme_id,
                                )
                                .is_ok()
                                && let Some(healed) =
                                    yiime_platform::scheme_dict_cache::rime_tree::resolve_active_lexicon(
                                        &build_dir,
                                    )
                                && let Ok(dict) = yiime_dictionary::Dictionary::open_qj(&healed)
                            {
                                health_active_lexicon = healed
                                    .file_name()
                                    .map(|n| n.to_string_lossy().into_owned());
                                health_dict_files.push(healed.display().to_string());
                                vec![dict]
                            } else {
                                Vec::new()
                            }
                        }
                    }
                } else if !text_manifest_paths.is_empty() {
                    load_scheme_extra_dicts(
                        &dict_dir,
                        &build_dir,
                        &scheme_display_name,
                        &text_manifest_paths,
                    )
                } else {
                    Vec::new()
                };

                if !precompiled_paths.is_empty() {
                    for p in &precompiled_paths {
                        health_dict_files.push(p.display().to_string());
                    }
                    loaded.extend(load_scheme_extra_dicts(
                        &dict_dir,
                        &build_dir,
                        &scheme_display_name,
                        &precompiled_paths,
                    ));
                }
                loaded
            };

            // WAX.6: 非破坏性 O(1) 掩码 —— 屏蔽/恢复 general.yi 无需清空个人词库或重读磁盘。
            self.engine.set_general_masked(independent);
            if !scheme_dicts.is_empty() {
                self.stash_active_scheme_lexicon_lru();
                let cacheable_paths: Vec<PathBuf> = if text_manifest_paths.is_empty()
                    && health_dict_files.len() == scheme_dicts.len()
                {
                    health_dict_files.iter().map(PathBuf::from).collect()
                } else {
                    Vec::new()
                };
                self.active_scheme_lexicon_paths = cacheable_paths;
                self.engine
                    .replace_scheme_dictionaries(std::mem::take(&mut scheme_dicts));
                attached_scheme_dicts = true;
            }
        } else {
            self.engine.set_general_masked(false);
        }
        if let Some(reload) = &mut self.reload {
            if !attached_scheme_dicts && reload.scheme_dicts_active {
                self.engine.replace_scheme_extra_dictionaries(Vec::new());
            }
            reload.scheme_dicts_active = attached_scheme_dicts;
            reload.independent_scheme_dict = attached_scheme_dicts && independent_scheme;
        }
        // WAX.1: 先应用 overlay 与重编不可变 CompiledKeymap，再写入健康账单（含真实避让明细）。
        if !active_scheme_id.is_empty()
            && let Some(overlay) = manifest.overlay_for(&active_scheme_id)
        {
            self.apply_scheme_overlay(config, overlay);
        }
        if let Some(code_id) = config.general.code()
            && let Some(overlay) = manifest.overlay_for(&code_id)
        {
            self.apply_scheme_overlay(config, overlay);
        }
        self.rebuild_compiled_keymap(config);
        // WAX.9: 写入轻量化方案加载健康账单（user/cache/scheme-health.json）。
        if !active_scheme_id.is_empty() {
            let now_secs = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            let profile = match self.engine.scheme_profile() {
                yiime_core::SchemeProfile::PhoneticOnly => "phonetic",
                yiime_core::SchemeProfile::ShapeOnly => "shape",
                yiime_core::SchemeProfile::Mixed => "mixed",
            };
            let report = yiime_platform::scheme_dict_cache::rime_tree::SchemeHealthReport {
                scheme_id: active_scheme_id.clone(),
                scheme_name: self.scheme_name(),
                profile: profile.to_owned(),
                active_lexicon: health_active_lexicon,
                dict_files: health_dict_files,
                general_masked: self.engine.general_masked(),
                key_override_notices: self.compiled_keymap.notices().to_vec(),
                warnings: health_warnings,
                updated_at_secs: now_secs,
            };
            let _ = report.save_in(&user_dirs.cache());
        }
    }

    /// 仅重新叠加当前激活方案（音码先、形码后）的 `[scheme.overlay]`，不重读大词库（`WBD.6` / `S1`）。
    pub(super) fn reapply_active_scheme_overlay(&mut self, config: &Config) {
        let Some(user_dirs) = self.resolve_user_dirs() else {
            return;
        };
        let local_schemes_dir = user_dirs.custom().join("schemes");
        let schemes_dir = user_dirs.schemes_dir(&config.general.schemes_dir);
        let manifest = yiime_platform::scheme_manifest::SchemeManifest::load_with_local_overrides(
            &schemes_dir,
            Some(&local_schemes_dir),
        );
        let active_scheme_id = if config.general.scheme().is_on() {
            let trimmed = config.general.scheme.trim();
            if trimmed.is_empty() {
                "pinyin"
            } else {
                trimmed
            }
        } else {
            ""
        };
        if !active_scheme_id.is_empty()
            && let Some(overlay) = manifest.overlay_for(active_scheme_id)
        {
            self.apply_scheme_overlay(config, overlay);
        }
        if let Some(code_id) = config.general.code()
            && let Some(overlay) = manifest.overlay_for(&code_id)
        {
            self.apply_scheme_overlay(config, overlay);
        }
        self.rebuild_compiled_keymap(config);
    }

    /// 后台源改动已经经过验证；这里仅在非组字状态安装，不再扫盘。
    #[allow(dead_code)]
    pub(super) fn apply_hot_scheme_sources(&mut self, ready: super::reload::PreparedSources) {
        let was_shape_only = self.engine.uses_shape_only();
        self.scheme_slot
            .apply_prepared(&mut self.engine, ready.scheme);
        self.engine.set_aux_codes(ready.aux);

        let config = &ready.config;
        let baseline = super::RouterConfig::from(config);
        self.config.page_size = baseline.page_size;
        self.config.quick_select = baseline.quick_select;
        self.engine.set_aux_gather_key(
            config.general.aux_code_gather_key(),
            config.general.page_keys(),
        );
        let key = if ready.implicit_aux || !config.aux_code.separator.trim().is_empty() {
            config.aux_code.separator_char()
        } else {
            config.general.aux_code_key()
        };
        self.engine
            .set_aux_code_key(key, config.general.page_keys());
        self.config.aux_code_key = self.engine.aux_code_key();
        self.engine
            .set_aux_enabled(ready.implicit_aux || config.aux_code.enabled);
        self.engine.set_aux_alphabet(&config.aux_code.alphabet);
        self.engine.set_aux_mode(if ready.implicit_aux {
            yiime_core::AuxCodeMode::Trigger
        } else {
            config.general.aux_code_mode()
        });
        if let Some(tables) = ready.extras {
            let has_attached = !tables.is_empty();
            self.engine.replace_scheme_extra_dictionaries(tables);
            if let Some(reload) = &mut self.reload {
                reload.scheme_dicts_active = has_attached;
            }
        }
        if let Some(overlay) = ready.phonetic_overlay {
            self.apply_scheme_overlay(config, &overlay);
        }
        if let Some(overlay) = ready.code_overlay {
            self.apply_scheme_overlay(config, &overlay);
        }
        if was_shape_only != self.engine.uses_shape_only() {
            self.sync_scheme_local_model();
        }
    }

    fn apply_scheme_overlay(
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
        if let Some(key) = overlay
            .aux_code_key
            .as_deref()
            .and_then(|s| s.trim().chars().next())
        {
            self.engine
                .set_aux_code_key(key, config.general.page_keys());
            self.config.aux_code_key = self.engine.aux_code_key();
        }
        if let Some(raw) = &overlay.aux_code_gather_key {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                self.engine
                    .set_aux_gather_key(None, config.general.page_keys());
            } else {
                let mut keys = trimmed.chars();
                if let (Some(key), None) = (keys.next(), keys.next())
                    && yiime_core::is_valid_aux_code_key(key, config.general.page_keys())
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
                            .set_aux_gather_key(Some(key), config.general.page_keys());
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

    fn restore_scheme_baseline(&mut self, config: &Config, user_dirs: &yiime_platform::UserDirs) {
        let themes_stamp = self.config.themes_stamp;
        self.config = super::RouterConfig::from(config);
        self.config.themes_stamp = themes_stamp;

        self.engine.set_base_words(config.dictionaries.base);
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
    fn stash_active_scheme_lexicon_lru(&mut self) {
        self.stash_active_scheme_lexicon_lru_with_budget(SCHEME_LRU_MAX_BYTES, scheme_bundle_bytes);
    }

    fn stash_active_scheme_lexicon_lru_with_budget(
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
                    total_bytes = total_bytes.saturating_sub(size_of(&evicted_paths));
                }
            }
            self.scheme_dict_lru.push_back((prev_paths, taken));
        }
    }

    /// 快捷键一键轮切方案，共用设置页的可用形码列表，并保留可见的清单配置。
    pub(super) fn cycle_scheme(&mut self) -> Option<String> {
        let user_dirs = self.resolve_user_dirs()?;
        let cfg_path = self
            .reload
            .as_ref()
            .map(|r| r.config_path.clone())
            .or_else(yiime_platform::dirs::config_path)?;
        self.cycle_scheme_in(&user_dirs, &cfg_path)
    }

    fn cycle_scheme_in(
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
        self.apply_prepared_scheme(&new_cfg, Some(&custom), prepared);
        self.activate_scheme_pipeline(&new_cfg, Some(user_dirs), Some(next.id.trim()), true, true);
        // WAX.2: 标记当帧随 KeyResult 立即回传 updated_input，消灭 TSF 250ms 旧键位盲窗。
        self.mark_input_settings_dirty();
        Some(next.label.clone())
    }
}

/// 收集方案目录下已启用、存在的预编译二进制词库（`.yi` / `.ym` / `.qj`），保持声明顺序并去重。
pub(super) fn collect_precompiled_scheme_dict_paths(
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
fn load_scheme_extra_dicts(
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

fn scheme_source_size_exceeds(dir: &Path, limit: u64) -> bool {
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

impl super::Router {
    /// 加载/增量编译 `user/reverse/` 公共多路反查池并同步 `[reverse_lookup]` 配置（统一由 `activate_scheme_pipeline` 调用）。
    fn apply_reverse_tables_in(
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
        let active_id = config.general.scheme.trim();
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

    fn load_reverse_paths(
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

fn collect_ymrev_sorted(dir: &Path, out: &mut Vec<PathBuf>) {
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

fn is_reverse_source_file(path: &Path, require_reverse_name: bool) -> bool {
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

fn strip_reverse_ext(path: &Path) -> &str {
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

fn file_stamp(path: &Path) -> (u64, u64) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dispatch::{DataDirs, RouterConfig};
    use yiime_core::Engine;
    use yiime_dictionary::Dictionary;
    use yiime_platform::UserDirs;

    fn temp_test_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "yima-schemes-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn cycle_scheme_restores_baseline_and_routes_code_scheme() {
        let dir = temp_test_dir("cycle");
        let user = UserDirs::at(dir.clone());
        user.prepare();

        // 1) 准备常规 `[aux_code]` 码表与基础附加词库
        let stroke_src = dir.join("stroke.tsv");
        std::fs::write(&stroke_src, "木\thspn\n").unwrap();
        yiime_dictionary::import_aux_code_table(&stroke_src, &user.code_tables()).unwrap();

        let base_dict_src = dir.join("base.dict.yaml");
        std::fs::write(
            &base_dict_src,
            "---\nname: base\n...\n基础词\tji chu ci\t100\n",
        )
        .unwrap();
        yiime_dictionary::import::import(&base_dict_src, &user.custom_dicts()).unwrap();

        // 2) 准备通过 `path` 映射到 `pinyin_simp` 的辅码方案，以及形码方案 `tiger`
        let schemes_dir = user.custom().join("schemes");
        let simp_dir = schemes_dir.join("pinyin_simp");
        let simp_dicts = simp_dir.join("dicts");
        std::fs::create_dir_all(&simp_dicts).unwrap();
        std::fs::write(
            simp_dir.join("pinyin_simp.dict.yaml"),
            "---\nname: pinyin_simp\n...\n爱\tai;iv\t100\n",
        )
        .unwrap();
        std::fs::write(
            simp_dicts.join("extra.dict.yaml"),
            "---\nname: extra\n...\n方案词\tfang an ci\t100\n",
        )
        .unwrap();

        let tiger_dir = schemes_dir.join("tiger");
        std::fs::create_dir_all(&tiger_dir).unwrap();
        std::fs::write(
            tiger_dir.join("scheme.toml"),
            "name = \"虎码\"\nauto_commit = true\ntop = true\n",
        )
        .unwrap();
        std::fs::write(tiger_dir.join("table.tsv"), "虎\thuma\t100\n").unwrap();

        std::fs::write(
            schemes_dir.join("schemes.toml"),
            r#"
[[scheme]]
id = "missing_table"
name = "不应轮切"
type = "code"
order = -99

[[scheme]]
id = "my_aux"
path = "pinyin_simp"
name = "简体辅码"
kind = "aux"
dicts = ["dicts/extra.dict.yaml"]

[scheme.overlay]
page_size = 5
aux_code_key = ":"
select_second = ""
select_third = "/"

[[scheme]]
id = "tiger"
name = "虎码"
kind = "code"

[scheme.overlay]
page_size = 6
auto_commit = false
top = false
"#,
        )
        .unwrap();

        let cfg_path = dir.join("config.toml");
        std::fs::write(
            &cfg_path,
            r#"[general]
page_size = 9
aux_code_key = ";"
scheme = "pinyin"

[reverse_lookup]
enabled = false

[shortcut]
select_second = ","
select_third = "."

[aux_code]
enabled = true
scheme = "stroke"
"#,
        )
        .unwrap();

        let cfg = Config::load(&cfg_path).unwrap();
        let data_dirs = DataDirs {
            user: Some(user.clone()),
            ..DataDirs::default()
        };
        let mut engine = Engine::new(Dictionary::default());
        engine.set_extra_dictionaries(yiime_platform::extra_dictionaries::load(
            None,
            &[user.custom_dicts().as_path()],
            &cfg.dictionaries,
        ));
        engine.set_aux_codes(data_dirs.aux_sources().load(&cfg.aux_code));
        engine.set_aux_enabled(true);
        engine.set_aux_code_key(';', cfg.general.page_keys());

        let mut router = Router::new(engine, RouterConfig::from(&cfg));
        router.watch_config(&cfg, cfg_path.clone(), dir.clone(), data_dirs);
        router.configure_schemes(&cfg, None);

        // 切到 my_aux：resolve_path 挂载 pinyin_simp 辅码 + dicts + overlay
        let label = router.cycle_scheme().unwrap();
        assert_eq!(label, "简体辅码");
        let after_aux = Config::load(&cfg_path).unwrap();
        assert_eq!(after_aux.general.scheme, "my_aux");
        assert_eq!(after_aux.general.code(), None);
        assert_eq!(router.config.page_size, 5);
        assert_eq!(router.config.quick_select.second, None);
        assert_eq!(router.config.quick_select.third, Some('/'));
        assert_eq!(router.config.aux_code_key, ':');
        assert_eq!(router.engine.aux_code_key(), ':');
        assert_eq!(router.engine.extra_dictionaries().len(), 2);
        assert!(
            router.engine.aux_codes()[0]
                .code_with_prefix("爱", "iv")
                .is_some()
        );

        // WBD.6 (S1) 回归：只改无关设置（animations），不得冲掉当前方案的页长/二三选/辅码键！
        let mut flipped = after_aux.clone();
        flipped.general.animations = !flipped.general.animations;
        router.apply_config(&flipped);
        assert_eq!(router.config.page_size, 5);
        assert_eq!(router.config.quick_select.second, None);
        assert_eq!(router.config.quick_select.third, Some('/'));
        assert_eq!(router.config.aux_code_key, ':');
        assert_eq!(router.engine.aux_code_key(), ':');

        // 切到 tiger（kind = "code"）：写 general.code 而非 general.scheme，还原基线并应用 auto_commit/top overlay
        let label = router.cycle_scheme().unwrap();
        assert_eq!(label, "虎码");
        let after_code = Config::load(&cfg_path).unwrap();
        assert_eq!(after_code.general.code().as_deref(), Some("tiger"));
        assert_eq!(after_code.general.scheme, "none");
        assert_eq!(router.config.page_size, 6);
        assert_eq!(router.config.quick_select.second, Some(','));
        assert_eq!(router.config.quick_select.third, Some('.'));
        assert_eq!(router.config.aux_code_key, ';');
        assert_eq!(router.engine.aux_code_key(), ';');
        assert_eq!(router.engine.extra_dictionaries().len(), 1);
        assert!(
            router.engine.aux_codes()[0]
                .code_with_prefix("木", "h")
                .is_some()
        );
        let code_scheme = router.engine.code_scheme().expect("应加载形码方案");
        assert!(!code_scheme.auto_commit);
        assert!(!code_scheme.top);

        // 切回 pinyin：全面还原基线 RouterConfig、常规 aux_code、基础 extra_dictionaries 并卸载形码
        let label = router.cycle_scheme().unwrap();
        assert_eq!(label, "全拼");
        let after_pinyin = Config::load(&cfg_path).unwrap();
        assert_eq!(after_pinyin.general.scheme, "pinyin");
        assert_eq!(after_pinyin.general.code(), None);
        assert_eq!(router.config.page_size, 9);
        assert_eq!(router.config.quick_select.second, Some(','));
        assert_eq!(router.config.quick_select.third, Some('.'));
        assert_eq!(router.config.aux_code_key, ';');
        assert_eq!(router.engine.aux_code_key(), ';');
        assert!(router.engine.code_scheme().is_none());
        assert_eq!(router.engine.extra_dictionaries().len(), 1);
        assert!(
            router.engine.aux_codes()[0]
                .code_with_prefix("木", "h")
                .is_some()
        );

        drop(router);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn apply_custom_rime_aux_resolves_manifest_path_and_code_overlay() {
        let dir = temp_test_dir("manifest-overlay");
        let user = UserDirs::at(dir.clone());
        user.prepare();

        let schemes_dir = user.custom().join("schemes");
        let real_dir = schemes_dir.join("real_aux_dir");
        std::fs::create_dir_all(&real_dir).unwrap();
        std::fs::write(
            real_dir.join("real_aux_dir.dict.yaml"),
            "---\nname: real_aux\n...\n好\thao;nz\t100\n",
        )
        .unwrap();

        let wubi_dir = schemes_dir.join("custom_code");
        std::fs::create_dir_all(&wubi_dir).unwrap();
        std::fs::write(
            wubi_dir.join("scheme.toml"),
            "name = \"自定义形码\"\nauto_commit = false\ntop = false\n",
        )
        .unwrap();
        std::fs::write(wubi_dir.join("table.tsv"), "工\taaaa\t100\n").unwrap();

        std::fs::write(
            schemes_dir.join("schemes.toml"),
            r#"
[[scheme]]
id = "aliased_aux"
path = "real_aux_dir"
kind = "aux"

[[scheme]]
id = "custom_code"
kind = "code"

[scheme.overlay]
auto_commit = true
top = true
"#,
        )
        .unwrap();

        let cfg_path = dir.join("config.toml");
        std::fs::write(
            &cfg_path,
            "[general]\nscheme = \"aliased_aux\"\ncode = \"custom_code\"\n\n[reverse_lookup]\nenabled = false\n",
        )
        .unwrap();
        let cfg = Config::load(&cfg_path).unwrap();

        let mut router = Router::new(Engine::new(Dictionary::default()), RouterConfig::from(&cfg));
        router.configure_schemes_in(&cfg, None, Some(&user));

        assert!(!router.engine.aux_codes().is_empty());
        assert!(
            router.engine.aux_codes()[0]
                .code_with_prefix("好", "nz")
                .is_some()
        );
        let code_scheme = router.engine.code_scheme().expect("应挂载形码方案");
        assert!(code_scheme.auto_commit);
        assert!(code_scheme.top);

        drop(router);
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn cycle_includes_discovered_shape_schemes_when_manifest_is_absent() {
        let dir = temp_test_dir("cycle-discovered");
        let user = UserDirs::at(dir.clone());
        user.prepare();
        let scheme = user.custom().join("schemes/sample-shape");
        std::fs::create_dir_all(&scheme).unwrap();
        std::fs::write(
            scheme.join("scheme.toml"),
            "type = \"code\"\nname = \"测试形码\"",
        )
        .unwrap();
        std::fs::write(scheme.join("table.tsv"), "字\tabc\t1\n").unwrap();
        let cfg_path = dir.join("config.toml");
        std::fs::write(&cfg_path, "[general]\nscheme = \"pinyin\"").unwrap();
        let cfg = Config::load(&cfg_path).unwrap();
        let mut router = Router::new(Engine::new(Dictionary::default()), RouterConfig::from(&cfg));
        assert_eq!(
            router.cycle_scheme_in(&user, &cfg_path).as_deref(),
            Some("测试形码")
        );
        let selected = Config::load(&cfg_path).unwrap();
        assert_eq!(selected.general.code().as_deref(), Some("sample-shape"));
        assert_eq!(router.scheme_name(), "测试形码");
        assert_eq!(
            router.cycle_scheme_in(&user, &cfg_path).as_deref(),
            Some("全拼")
        );
        drop(router);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn failed_cycle_keeps_active_scheme_configuration_and_composition() {
        let dir = temp_test_dir("cycle-rollback");
        let user = UserDirs::at(dir.clone());
        user.prepare();
        let scheme = user.custom().join("schemes/bad-shape");
        std::fs::create_dir_all(&scheme).unwrap();
        std::fs::write(
            scheme.join("scheme.toml"),
            "type = \"code\"\nname = \"不可用\"",
        )
        .unwrap();
        let config_path = dir.join("config.toml");
        let original = "# keep this comment\n[general]\nscheme = \"pinyin\"\ncode = \"off\"\n";
        std::fs::write(&config_path, original).unwrap();
        std::fs::write(scheme.join("table.tsv"), "只写词条\n").unwrap();
        let config = Config::load(&config_path).unwrap();
        let dictionary = Dictionary::parse("你\tni\t100\n").unwrap();
        let mut router = Router::new(Engine::new(dictionary), RouterConfig::from(&config));
        router.configure_schemes_in(&config, None, Some(&user));
        router.engine.push('n');
        router.engine.push('i');
        assert!(router.cycle_scheme_in(&user, &config_path).is_none());
        assert_eq!(std::fs::read_to_string(&config_path).unwrap(), original);
        assert_eq!(router.config.scheme, yiime_platform::Scheme::Pinyin);
        assert!(router.engine.code_scheme().is_none());
        assert_eq!(
            router.engine.query().unwrap().candidates.items[0].text,
            "你"
        );

        std::fs::write(scheme.join("table.tsv"), "字\tabc\t1\n").unwrap();
        assert!(router.cycle_scheme_in(&user, &config_path).is_some());
        assert_eq!(
            Config::load(&config_path)
                .unwrap()
                .general
                .code()
                .as_deref(),
            Some("bad-shape")
        );
        assert!(router.engine.code_scheme().is_some());
        assert!(router.engine.composition().is_empty());
        drop(router);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn wax5_cycle_from_30key_ding_to_shuangpin_zero_drop_jianma_and_no_double_reload() {
        let dir = temp_test_dir("wax5-ding-to-sp");
        let user = UserDirs::at(dir.clone());
        user.prepare();
        let scheme = user.custom().join("schemes/ding30");
        std::fs::create_dir_all(&scheme).unwrap();
        std::fs::write(
            scheme.join("scheme.toml"),
            r#"
type = "code"
name = "三十键顶功"
code_length = 4
input_mode = "ding_set"
top = true
auto_commit = false
"#,
        )
        .unwrap();
        std::fs::write(scheme.join("table.tsv"), "字\t;a\t1\n").unwrap();

        let cfg_path = dir.join("config.toml");
        std::fs::write(
            &cfg_path,
            r#"
[general]
scheme = "none"
code = "ding30"
favorite_schemes = ["xiaohe"]
"#,
        )
        .unwrap();
        let cfg = Config::load(&cfg_path).unwrap();
        let data_dirs = DataDirs {
            user: Some(user.clone()),
            ..DataDirs::default()
        };
        let dict = Dictionary::parse("简码\tjian ma\t500\n").unwrap();
        let mut router = Router::new(Engine::new(dict), RouterConfig::from(&cfg));
        router.watch_config(&cfg, cfg_path.clone(), dir.clone(), data_dirs);
        router.configure_schemes(&cfg, None);
        router.rebuild_compiled_keymap(&cfg);
        assert_eq!(
            router.compiled_keymap.action_for(';'),
            yiime_core::KeyAction::CodeInput
        );

        let label = router.cycle_scheme().expect("should cycle to xiaohe");
        assert_eq!(label, "小鹤双拼");
        assert!(router.pending_input_sync);
        // 同步 mtime 与域指纹，杜绝 3s 后二次重载
        let expected_mtime = std::fs::metadata(&cfg_path).unwrap().modified().unwrap();
        assert_eq!(
            router.reload.as_ref().unwrap().last_mtime,
            Some(expected_mtime)
        );
        assert_eq!(router.reload.as_ref().unwrap().applied_scheme_id, "xiaohe");
        // 切到双拼后 `;` 不再是 L2 编码键
        assert_ne!(
            router.compiled_keymap.action_for(';'),
            yiime_core::KeyAction::CodeInput
        );
        // 立即连敲 j-i-a-n-m-a，零丢键
        for ch in ['j', 'i', 'a', 'n', 'm', 'a'] {
            let ev = yiime_platform::protocol::KeyEvent {
                character: Some(ch),
                virtual_key: ch.to_ascii_uppercase() as u32,
                modifiers: yiime_platform::protocol::KeyModifiers::default(),
                repeat: false,
            };
            let _ = router.apply_key(&ev);
        }
        assert_eq!(router.engine.composition().text(), "jianma");

        drop(router);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn waz12_lru2_caches_multi_dict_scheme_bundle_and_evicts_oldest() {
        let mut router = Router::new(
            yiime_core::Engine::new(yiime_dictionary::Dictionary::parse("你\tni\t1000\n").unwrap()),
            crate::dispatch::RouterConfig::default(),
        );
        let make_dict = |text: &str, syl: &str| {
            yiime_dictionary::Dictionary::parse(&format!("{text}\t{syl}\t500\n")).unwrap()
        };

        let p_a = vec![PathBuf::from("a1.yi"), PathBuf::from("a2.yi")];
        router.active_scheme_lexicon_paths = p_a.clone();
        router.engine.replace_scheme_dictionaries(vec![
            make_dict("甲一", "jia yi"),
            make_dict("甲二", "jia er"),
        ]);
        router.stash_active_scheme_lexicon_lru();
        assert_eq!(router.scheme_dict_lru.len(), 1);
        assert_eq!(router.scheme_dict_lru[0].0, p_a);
        assert_eq!(router.scheme_dict_lru[0].1.len(), 2);

        let p_b = vec![PathBuf::from("b1.yi"), PathBuf::from("b2.yi")];
        router.active_scheme_lexicon_paths = p_b.clone();
        router.engine.replace_scheme_dictionaries(vec![
            make_dict("乙一", "yi yi"),
            make_dict("乙二", "yi er"),
        ]);
        router.stash_active_scheme_lexicon_lru();
        assert_eq!(router.scheme_dict_lru.len(), 2);

        let p_c = vec![PathBuf::from("c1.yi")];
        router.active_scheme_lexicon_paths = p_c.clone();
        router
            .engine
            .replace_scheme_dictionaries(vec![make_dict("丙一", "bing yi")]);
        router.stash_active_scheme_lexicon_lru();
        assert_eq!(router.scheme_dict_lru.len(), 2);
        assert_eq!(router.scheme_dict_lru[0].0, p_b);
        assert_eq!(router.scheme_dict_lru[1].0, p_c);
    }

    #[test]
    fn wbd13_lru_evicts_by_byte_budget_and_skips_oversized_bundle() {
        let mut router = Router::new(
            yiime_core::Engine::new(yiime_dictionary::Dictionary::parse("你\tni\t1000\n").unwrap()),
            crate::dispatch::RouterConfig::default(),
        );
        let make_dict = |text: &str, syl: &str| {
            yiime_dictionary::Dictionary::parse(&format!("{text}\t{syl}\t500\n")).unwrap()
        };
        let size_fn = |paths: &[PathBuf]| -> u64 {
            paths
                .iter()
                .map(|p| match p.to_str().unwrap_or("") {
                    "small_a.yi" => 40,
                    "small_b.yi" => 70,
                    "huge.yi" => 120,
                    _ => 0,
                })
                .sum()
        };

        let p_a = vec![PathBuf::from("small_a.yi")];
        router.active_scheme_lexicon_paths = p_a.clone();
        router
            .engine
            .replace_scheme_dictionaries(vec![make_dict("甲", "jia")]);
        router.stash_active_scheme_lexicon_lru_with_budget(100, size_fn);
        assert_eq!(router.scheme_dict_lru.len(), 1);

        // 40 + 70 = 110 > 100，应淘汰 small_a.yi 仅保留 small_b.yi。
        let p_b = vec![PathBuf::from("small_b.yi")];
        router.active_scheme_lexicon_paths = p_b.clone();
        router
            .engine
            .replace_scheme_dictionaries(vec![make_dict("乙", "yi")]);
        router.stash_active_scheme_lexicon_lru_with_budget(100, size_fn);
        assert_eq!(router.scheme_dict_lru.len(), 1);
        assert_eq!(router.scheme_dict_lru[0].0, p_b);

        // 单包 120 > 100，跳过热缓存且不误清现有合法缓存。
        let p_huge = vec![PathBuf::from("huge.yi")];
        router.active_scheme_lexicon_paths = p_huge;
        router
            .engine
            .replace_scheme_dictionaries(vec![make_dict("丙", "bing")]);
        router.stash_active_scheme_lexicon_lru_with_budget(100, size_fn);
        assert_eq!(router.scheme_dict_lru.len(), 1);
        assert_eq!(router.scheme_dict_lru[0].0, p_b);
    }

    #[test]
    fn wbd14_scheme_overlay_splits_sort_learn_and_auto_word() {
        let mut router = Router::new(
            yiime_core::Engine::new(yiime_dictionary::Dictionary::parse("你\tni\t1000\n").unwrap()),
            crate::dispatch::RouterConfig::default(),
        );
        let config = Config::default();
        let overlay = yiime_platform::scheme_manifest::SchemeOverlay {
            auto_frequency: Some(false),
            learn_records: Some(false),
            auto_word: Some(false),
            ..Default::default()
        };
        router.apply_scheme_overlay(&config, &overlay);
        assert!(!router.engine.auto_frequency());
        assert!(!router.engine.learning_enabled());
        assert_eq!(
            router.engine.auto_word_mode(),
            yiime_core::AutoWordMode::ExplicitOnly
        );

        let reenable = yiime_platform::scheme_manifest::SchemeOverlay {
            auto_frequency: Some(true),
            learn_records: Some(true),
            auto_word: Some(true),
            ..Default::default()
        };
        router.apply_scheme_overlay(&config, &reenable);
        assert!(router.engine.auto_frequency());
        assert!(router.engine.learning_enabled());
        assert_eq!(
            router.engine.auto_word_mode(),
            yiime_core::AutoWordMode::Auto
        );
    }
}

/// 方案词库热缓存总字节预算上限（128 MiB），防多方案频繁切换抬高驻留内存。
const SCHEME_LRU_MAX_BYTES: u64 = 128 * 1024 * 1024;

fn scheme_bundle_bytes(paths: &[PathBuf]) -> u64 {
    paths
        .iter()
        .map(|p| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0))
        .sum()
}
