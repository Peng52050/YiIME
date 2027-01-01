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
        let eff = config.effective_for_active_scheme();
        if let Err(error) = self.reload_schemes_in(&eff, user_dirs) {
            tracing::warn!(%error, "启动装配方案失败，保留当前可用状态");
        }
        let scope = eff.resolved_scopes().primary;
        self.activate_scheme_pipeline(&eff, user_dirs, Some(scope.as_str()), true, true);
        self.record_recent_scheme(
            yiime_platform::PrimarySchemeId::from_axes(&eff.general.scheme, &eff.general.code)
                .canonical_key(),
        );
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
                let sec = config.resolved_scopes().secondary;
                yiime_core::PreparedSymbolGuide::load_for_scopes(
                    &local_schemes,
                    trimmed,
                    sec.as_deref(),
                )
            };
            self.engine.apply_prepared_symbol_guide(guide);
            self.engine
                .set_symbol_guide_key(config.general.symbol_guide_key());
            self.engine
                .reload_semicolon_phrases_dir(&local_schemes, trimmed);
        }
        self.engine
            .set_rime_punctuation(&config.general.rime_punctuation);
        self.rebuild_compiled_keymap(config);
    }

    /// 主题与启动日志显示的方案名（单开全拼也写「全拼」）。
    pub fn scheme_name(&self) -> String {
        self.scheme_slot.scheme_name(self.config.scheme)
    }

    /// 热加载：按新配置的两条轴重新装配并返回结果；方案与码表都没变时不重读码表。
    pub(super) fn reload_schemes_checked(&mut self, config: &Config) -> Result<(), String> {
        self.reload_schemes_in(config, None)
    }

    fn reload_schemes_in(
        &mut self,
        config: &Config,
        user_dirs: Option<&yiime_platform::UserDirs>,
    ) -> Result<(), String> {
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
        let requested_code = config.general.active_code();
        let res = self.apply_prepared_scheme(
            config,
            custom.as_deref(),
            requested_code.as_deref(),
            prepared,
        );
        if res.is_ok()
            && let Some(reload) = &mut self.reload
        {
            reload.scheme_sources.clear_state();
            reload.applied_scheme_config = config.clone();
        }
        res
    }

    fn apply_prepared_scheme(
        &mut self,
        config: &Config,
        custom: Option<&Path>,
        requested_code: Option<&str>,
        prepared: yiime_platform::PreparedScheme,
    ) -> Result<(), String> {
        let was_shape_only = self.engine.uses_shape_only();
        // WBR.1 / S01: 先做带目标形码 ID 校验的原子替换，失败时绝不卸载旧表或覆写简码/短语。
        self.scheme_slot
            .apply_prepared_atomic_for(&mut self.engine, requested_code, prepared)?;
        if let Some(root) = custom {
            config.apply_shortcodes(&mut self.engine, root);
            let scope = config.resolved_scopes().primary;
            self.engine
                .reload_semicolon_phrases_dir(&root.join("schemes"), &scope);
        } else {
            self.engine
                .set_shortcodes(yiime_core::ShortcodeTable::default());
        }
        if was_shape_only != self.engine.uses_shape_only() {
            self.sync_scheme_local_model();
        }
        Ok(())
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
                    let bg_canonical_id = yiime_platform::PrimarySchemeId::from_axes(
                        &config.general.scheme,
                        &config.general.code,
                    )
                    .canonical_key();
                    let (tx, rx) = std::sync::mpsc::channel();
                    let req_gen = if let Some(reload) = &mut self.reload {
                        if let Some(prev_rx) = reload.pending_scheme_compile_rx.take()
                            && matches!(
                                prev_rx.try_recv(),
                                Err(std::sync::mpsc::TryRecvError::Empty)
                            )
                        {
                            tracing::debug!(
                                prev_gen = reload.pending_scheme_compile_gen,
                                "取消了上一次未完成的后台方案编译"
                            );
                        }
                        reload.pending_scheme_compile_gen =
                            reload.pending_scheme_compile_gen.wrapping_add(1);
                        reload.pending_scheme_compile_independent = independent;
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
                                    let _ = tx.send((req_gen, bg_canonical_id, bg_build));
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

            // WAX.7 / WAZ.12 / WBR.5 (D01): 优先从零拷贝 LRU-2 整包缓存取回（校验长度+mtime+首尾 64B 摘要防同名同长陈旧命中）。
            let live_stamps = if text_manifest_paths.is_empty() && !target_paths.is_empty() {
                Some(cycle::scheme_bundle_content_stamps(&target_paths))
            } else {
                None
            };
            let bundle_cached = if let Some(ref stamps) = live_stamps {
                self.scheme_dict_lru
                    .iter()
                    .position(|(paths, _)| {
                        paths == &target_paths
                            && self
                                .scheme_dict_stamps
                                .get(paths)
                                .is_some_and(|saved| saved == stamps)
                    })
                    .and_then(|idx| self.scheme_dict_lru.remove(idx))
            } else {
                None
            };
            if bundle_cached.is_none() {
                self.scheme_dict_lru
                    .retain(|(paths, _)| paths != &target_paths);
                self.scheme_dict_stamps.remove(&target_paths);
            } else {
                self.scheme_dict_stamps.remove(&target_paths);
            }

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

            // WAX.6 + WCL.3: 音形混输下默认保留内置音码词库，仅纯形码独立方案屏蔽 general.yi。
            if !scheme_dicts.is_empty() {
                self.engine.set_general_masked(
                    independent && self.engine.scheme_profile() != yiime_core::SchemeProfile::Mixed,
                );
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
        if !attached_scheme_dicts {
            self.engine.set_general_masked(false);
            self.active_scheme_lexicon_paths.clear();
            // F-10: 无论是否存在 reload 句柄，切换至空方案包时均无条件清空旧 scheme 槽。
            self.engine.replace_scheme_extra_dictionaries(Vec::new());
        }
        if let Some(reload) = &mut self.reload {
            reload.scheme_dicts_active = attached_scheme_dicts;
            reload.independent_scheme_dict = attached_scheme_dicts && independent_scheme;
        }
        // WAX.1: 先应用 overlay 与重编不可变 CompiledKeymap，再写入健康账单（含真实避让明细）。
        if !active_scheme_id.is_empty()
            && let Some(overlay) = manifest.overlay_for(&active_scheme_id)
        {
            self.apply_scheme_overlay(config, overlay);
        }
        if let Some(code_id) = config.general.active_code()
            && let Some(overlay) = manifest.overlay_for(&code_id)
        {
            self.apply_scheme_overlay(config, overlay);
        }
        self.rebuild_compiled_keymap(config);
        // WAX.9 / WBX.1: 写入轻量化方案加载健康账单（user/cache/scheme-health.json），
        // 使用归一化 PrimarySchemeId::health_key()，确保纯形码切换有独立键且绝不写入 "off"。
        let health_primary = yiime_platform::PrimarySchemeId::from_axes(
            &config.general.scheme,
            &config.general.code,
        );
        if !health_primary.is_none() {
            if let Some(code) = self.engine.code_scheme() {
                health_warnings.extend(code.diagnose_ding_config());
                if health_active_lexicon.is_none() {
                    health_active_lexicon = Some(format!("code:{}", code.key));
                }
            }
            let now_secs = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            let profile = match self.engine.scheme_profile() {
                yiime_core::SchemeProfile::PhoneticOnly => "phonetic",
                yiime_core::SchemeProfile::ShapeOnly => "shape",
                yiime_core::SchemeProfile::Mixed => "mixed",
            };
            let report = yiime_platform::scheme_dict_cache::rime_tree::SchemeHealthReport {
                scheme_id: health_primary.health_key(),
                scheme_name: self.scheme_name(),
                profile: profile.to_owned(),
                active_lexicon: health_active_lexicon,
                dict_files: health_dict_files,
                general_masked: self.engine.general_masked(),
                key_override_notices: self.compiled_keymap.notices().to_vec(),
                warnings: health_warnings,
                updated_at_secs: now_secs,
            };
            if let Err(error) = report.save_in(&user_dirs.cache()) {
                tracing::warn!(%error, "写入 scheme-health.json 失败");
            }
        }
    }

    /// `WBX.1` / `WBX.2`: 生成当前服务端进程实例唯一标识。
    pub(in crate::dispatch) fn generate_server_instance_id() -> u64 {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |d| d.as_nanos() as u64);
        let pid = u64::from(std::process::id());
        (nanos ^ pid.rotate_left(17)).max(1)
    }

    pub(in crate::dispatch) fn active_primary_scheme(&self) -> yiime_platform::PrimarySchemeId {
        let phonetic = self.config.scheme.key();
        let code = self.config.code_id.as_deref().unwrap_or("off");
        yiime_platform::PrimarySchemeId::from_axes(phonetic, code)
    }

    pub(in crate::dispatch) fn record_recent_scheme(&mut self, canonical_key: String) {
        if canonical_key.is_empty() || canonical_key == "none" {
            return;
        }
        if self.recent_schemes[0].as_deref() == Some(canonical_key.as_str()) {
            return;
        }
        let prev = self.recent_schemes[0].take();
        self.recent_schemes[0] = Some(canonical_key);
        if prev.is_some() {
            self.recent_schemes[1] = prev;
        }
    }

    pub(in crate::dispatch) fn bump_scheme_epoch(&mut self) -> u64 {
        self.scheme_epoch = self.scheme_epoch.saturating_add(1).max(1);
        self.scheme_epoch
    }

    pub(in crate::dispatch) fn recent_other_scheme(&self) -> Option<String> {
        let active = self.active_primary_scheme().canonical_key();
        self.recent_schemes
            .iter()
            .flatten()
            .find(|k| *k != &active && *k != "none")
            .cloned()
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
        if let Some(code_id) = config.general.active_code()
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
}

mod cycle;
mod reverse;
pub(in crate::dispatch) use cycle::collect_precompiled_scheme_dict_paths;
use cycle::{load_scheme_extra_dicts, scheme_source_size_exceeds};
#[cfg(test)]
mod tests;
