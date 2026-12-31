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
        self.engine
            .set_rime_punctuation(&config.general.rime_punctuation);
        self.engine
            .set_symbol_guide_key(config.general.symbol_guide_key());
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
        self.cycle_scheme_dir(false)
    }

    /// 快捷键逆序切换到上一个可用方案。
    pub(in crate::dispatch) fn cycle_scheme_prev(&mut self) -> Option<String> {
        self.cycle_scheme_dir(true)
    }

    fn cycle_scheme_dir(&mut self, reverse: bool) -> Option<String> {
        let user_dirs = self.resolve_user_dirs()?;
        let cfg_path = self
            .reload
            .as_ref()
            .map(|r| r.config_path.clone())
            .or_else(yiime_platform::dirs::config_path)?;
        self.cycle_scheme_step_in(&user_dirs, &cfg_path, reverse)
    }

    #[cfg(test)]
    pub(super) fn cycle_scheme_in(
        &mut self,
        user_dirs: &yiime_platform::UserDirs,
        cfg_path: &Path,
    ) -> Option<String> {
        self.cycle_scheme_step_in(user_dirs, cfg_path, false)
    }

    pub(super) fn cycle_scheme_step_in(
        &mut self,
        user_dirs: &yiime_platform::UserDirs,
        cfg_path: &Path,
        reverse: bool,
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
        // WBX.3: enabled_schemes 为空时视为全部已校验方案启用；仅在非空时按列表过滤。
        // 同时执行第 3 层准入门禁：阻断标记为 `needs_confirm`（待确认）的未确认方案。
        ring.retain(|entry| {
            let key = if entry.is_code {
                format!("code:{}", entry.id)
            } else {
                entry.id.clone()
            };
            let enabled_ok = current_cfg.general.enabled_schemes.is_empty()
                || current_cfg.general.is_scheme_enabled(&key)
                || current_cfg.general.is_scheme_enabled(&entry.id);
            let meta_blocked = current_cfg
                .scheme_meta
                .get(&key)
                .or_else(|| current_cfg.scheme_meta.get(&entry.id))
                .is_some_and(|m| m.needs_confirm);
            if meta_blocked {
                tracing::debug!(scheme = %key, "跳过处于「待确认」准入阻断态的方案");
            }
            enabled_ok && !meta_blocked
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
        // WBX.1: 使用 PrimarySchemeId 统一归一化 "off" / "none" 双轴。
        let current_primary = yiime_platform::PrimarySchemeId::from_axes(
            &current_cfg.general.scheme,
            &current_cfg.general.code,
        );
        let current_pos = match &current_primary {
            yiime_platform::PrimarySchemeId::Mixed { phonetic, code } => {
                ring.iter().position(|e| {
                    e.mixed_phonetic.as_deref() == Some(phonetic.as_str()) && e.id == *code
                })
            }
            yiime_platform::PrimarySchemeId::Shape(code) => ring
                .iter()
                .position(|e| e.mixed_phonetic.is_none() && e.is_code && e.id == *code),
            yiime_platform::PrimarySchemeId::Phonetic(phonetic) => ring
                .iter()
                .position(|e| e.mixed_phonetic.is_none() && !e.is_code && e.id == *phonetic),
            yiime_platform::PrimarySchemeId::None => ring
                .iter()
                .position(|e| e.mixed_phonetic.is_none() && !e.is_code && e.id == "pinyin"),
        };
        let start_idx = if reverse {
            current_pos.map_or(ring.len() - 1, |pos| (pos + ring.len() - 1) % ring.len())
        } else {
            current_pos.map_or(0, |pos| (pos + 1) % ring.len())
        };
        let max_attempts = if current_pos.is_some() {
            ring.len() - 1
        } else {
            ring.len()
        };

        // WBX.3: 故障自动绕行环——遇损坏/不可用方案自动记录告警并尝试下一个槽位，绝不卡死整条轮切。
        let mut chosen: Option<(usize, Config, yiime_platform::PreparedScheme)> = None;
        for step in 0..max_attempts {
            let candidate_idx = if reverse {
                (start_idx + ring.len() - (step % ring.len())) % ring.len()
            } else {
                (start_idx + step) % ring.len()
            };
            let entry = &ring[candidate_idx];
            let (scheme, code) = if let Some(ref ph) = entry.mixed_phonetic {
                (ph.as_str(), entry.id.as_str())
            } else if entry.is_code {
                ("none", entry.id.as_str())
            } else {
                (entry.id.as_str(), "off")
            };
            let committed =
                Config::set_scheme_pair_if_prepared(cfg_path, scheme, code, |candidate| {
                    let prepared = self.scheme_slot.prepare(
                        candidate,
                        Some(&custom),
                        self.bundled_schemes.as_deref(),
                        self.engine
                            .code_scheme()
                            .is_some_and(|code| !code.table.is_empty()),
                    );
                    let ready = if entry.is_code {
                        prepared.has_usable_code()
                    } else if prepared.pinyin() == yiime_platform::Scheme::Custom
                        && !prepared.has_custom_shuangpin()
                    {
                        let sources = yiime_platform::code_tables::AuxCodeSources {
                            bundled_codes: None,
                            user_codes: Some(user_dirs.code_tables()),
                            bundled_schemes: self.bundled_schemes.clone(),
                            user_dir: Some(custom.clone()),
                            schemes_dir: schemes_override.map(Path::to_path_buf),
                        };
                        prepared.pinyin().is_on()
                            && sources.options().iter().any(|(id, _)| id == &entry.id)
                            && {
                                let mut aux = candidate.aux_code.clone();
                                aux.enabled = true;
                                aux.scheme.clone_from(&entry.id);
                                !sources.load(&aux).is_empty()
                            }
                    } else {
                        prepared.pinyin().is_on()
                    };
                    ready.then_some(prepared)
                });
            match committed {
                Ok(Some((new_cfg, prepared))) => {
                    chosen = Some((candidate_idx, new_cfg, prepared));
                    break;
                }
                Ok(None) => {
                    tracing::warn!(
                        scheme = %entry.id,
                        label = %entry.label,
                        "轮切跳过不可用方案，继续尝试下一项"
                    );
                }
                Err(error) => {
                    tracing::warn!(%error, scheme = %entry.id, "Scheme switch could not be committed");
                    return None;
                }
            }
        }
        let (next_idx, new_cfg, prepared) = chosen?;
        let next = &ring[next_idx];
        let new_primary = yiime_platform::PrimarySchemeId::from_axes(
            &new_cfg.general.scheme,
            &new_cfg.general.code,
        );
        let prev_primary_key = current_primary.canonical_key();
        if let Some(reload) = &mut self.reload {
            reload.scheme_sources.clear_state();
            reload.applied_scheme_config = new_cfg.clone();
            // WAX.2 / WBX.1: 同步 mtime 与归一化 PrimarySchemeId 域指纹，彻底消除 3s 后二次重装与纯形码碰撞。
            reload.last_mtime = std::fs::metadata(cfg_path).and_then(|m| m.modified()).ok();
            reload.applied_scheme_id = new_primary.canonical_key();
            reload.applied_schemes_dir = new_cfg.general.schemes_dir.trim().to_owned();
        }
        self.reset_composition();
        let eff_cfg = new_cfg.effective_for_active_scheme();
        self.restore_scheme_baseline(&eff_cfg, user_dirs);
        let requested_code = eff_cfg.general.code();
        if let Err(error) =
            self.apply_prepared_scheme(&eff_cfg, Some(&custom), requested_code.as_deref(), prepared)
        {
            tracing::warn!(%error, target = %next.id, "安装预检方案失败，正在回滚至原配置");
            let (prev_s, prev_c) = current_primary.to_config_pair();
            let _ = Config::set_scheme_pair(cfg_path, &prev_s, &prev_c);
            let prev_eff = current_cfg.effective_for_active_scheme();
            self.restore_scheme_baseline(&prev_eff, user_dirs);
            let prev_scope = prev_eff.resolved_scopes().primary;
            prev_eff.apply_shortcodes(&mut self.engine, &custom);
            self.engine
                .reload_semicolon_phrases_dir(&custom.join("schemes"), &prev_scope);
            self.activate_scheme_pipeline(
                &prev_eff,
                Some(user_dirs),
                Some(&prev_scope),
                true,
                true,
            );
            if let Some(reload) = &mut self.reload {
                reload.applied_scheme_config = current_cfg;
                reload.applied_scheme_id = prev_primary_key;
                reload.applied_schemes_dir = prev_eff.general.schemes_dir.trim().to_owned();
                reload.last_mtime = std::fs::metadata(cfg_path).and_then(|m| m.modified()).ok();
            }
            return None;
        }
        let target_scope = eff_cfg.resolved_scopes().primary;
        self.activate_scheme_pipeline(&eff_cfg, Some(user_dirs), Some(&target_scope), true, true);
        self.record_recent_scheme(prev_primary_key);
        self.record_recent_scheme(new_primary.canonical_key());
        self.bump_scheme_epoch();
        // WAX.2: 标记当帧随 KeyResult 立即回传 updated_input，消灭 TSF 250ms 旧键位盲窗。
        self.mark_input_settings_dirty();
        Some(next.label.clone())
    }

    /// `WBX.2` / `WBX.3`: 事务化切换方案（单次 `prepare` 复用、四层准入门禁、失败零副作用回滚并返回真实原因）。
    pub(in crate::dispatch) fn switch_scheme_tx(
        &mut self,
        request: yiime_platform::SwitchRequest,
    ) -> yiime_platform::SwitchResult {
        let retained = self.active_primary_scheme();
        let retained_mode = self.active_scheme_type_tag().unwrap_or_default();
        if let Some(inst) = request.server_instance
            && inst != self.server_instance
        {
            return yiime_platform::SwitchResult::err(
                retained,
                retained_mode,
                self.scheme_epoch,
                self.server_instance,
                "服务端实例已变化，已拒绝过期切换请求",
            );
        }
        if let Some(exp) = request.expected_epoch
            && exp != self.scheme_epoch
        {
            return yiime_platform::SwitchResult::err(
                retained,
                retained_mode,
                self.scheme_epoch,
                self.server_instance,
                format!("方案世代号已过期（期望 {exp}，当前 {}）", self.scheme_epoch),
            );
        }
        let Some(cfg_path) = self
            .reload
            .as_ref()
            .map(|r| r.config_path.clone())
            .or_else(yiime_platform::dirs::config_path)
        else {
            return yiime_platform::SwitchResult::err(
                retained,
                retained_mode,
                self.scheme_epoch,
                self.server_instance,
                "未配置 config.toml 路径",
            );
        };
        let Some(user_dirs) = self.resolve_user_dirs() else {
            return yiime_platform::SwitchResult::err(
                retained,
                retained_mode,
                self.scheme_epoch,
                self.server_instance,
                "无法定位用户数据目录",
            );
        };
        self.switch_scheme_tx_in(&user_dirs, &cfg_path, request)
    }

    pub(in crate::dispatch) fn switch_scheme_tx_in(
        &mut self,
        user_dirs: &yiime_platform::UserDirs,
        cfg_path: &Path,
        request: yiime_platform::SwitchRequest,
    ) -> yiime_platform::SwitchResult {
        let retained = self.active_primary_scheme();
        let retained_mode = self.active_scheme_type_tag().unwrap_or_default();
        if let Some(inst) = request.server_instance
            && inst != self.server_instance
        {
            return yiime_platform::SwitchResult::err(
                retained,
                retained_mode,
                self.scheme_epoch,
                self.server_instance,
                "服务端实例已变化",
            );
        }
        if let Some(exp) = request.expected_epoch
            && exp != self.scheme_epoch
        {
            return yiime_platform::SwitchResult::err(
                retained,
                retained_mode,
                self.scheme_epoch,
                self.server_instance,
                format!("方案世代号已过期（期望 {exp}，当前 {}）", self.scheme_epoch),
            );
        }
        let target = request.target;
        if target.is_none() {
            return yiime_platform::SwitchResult::err(
                retained,
                retained_mode,
                self.scheme_epoch,
                self.server_instance,
                "目标方案为空",
            );
        }
        let current_cfg = match Config::load(cfg_path) {
            Ok(cfg) => cfg,
            Err(error) => {
                return yiime_platform::SwitchResult::err(
                    retained,
                    retained_mode,
                    self.scheme_epoch,
                    self.server_instance,
                    format!("读取配置失败：{error}"),
                );
            }
        };
        if let Err(reason) = check_scheme_admission(&current_cfg, &target) {
            return yiime_platform::SwitchResult::err(
                retained,
                retained_mode,
                self.scheme_epoch,
                self.server_instance,
                reason,
            );
        }
        let custom = user_dirs.custom();
        let (scheme, code) = target.to_config_pair();
        let is_code_target = target.code_id().is_some();
        let committed =
            Config::set_scheme_pair_if_prepared(cfg_path, &scheme, &code, |candidate| {
                let prepared = self.scheme_slot.prepare(
                    candidate,
                    Some(&custom),
                    self.bundled_schemes.as_deref(),
                    self.engine
                        .code_scheme()
                        .is_some_and(|c| !c.table.is_empty()),
                );
                let ready = match &target {
                    yiime_platform::PrimarySchemeId::Shape(_) => prepared.has_usable_code(),
                    yiime_platform::PrimarySchemeId::Mixed { .. } => {
                        prepared.pinyin().is_on() && prepared.has_usable_code()
                    }
                    yiime_platform::PrimarySchemeId::Phonetic(_) => prepared.pinyin().is_on(),
                    yiime_platform::PrimarySchemeId::None => false,
                };
                ready.then_some(prepared)
            });
        let (new_cfg, prepared) = match committed {
            Ok(Some(pair)) => pair,
            Ok(None) => {
                return yiime_platform::SwitchResult::err(
                    retained,
                    retained_mode,
                    self.scheme_epoch,
                    self.server_instance,
                    if is_code_target {
                        "形码方案码表缺失或不可用"
                    } else {
                        "音码方案不可用"
                    },
                );
            }
            Err(error) => {
                return yiime_platform::SwitchResult::err(
                    retained,
                    retained_mode,
                    self.scheme_epoch,
                    self.server_instance,
                    format!("写入配置失败：{error}"),
                );
            }
        };

        // 复用单次 prepare 产物完成原子提交，不再调用 apply_config -> reload_schemes 双倍解析。
        let prev_key = retained.canonical_key();
        let next_key = target.canonical_key();
        let requested_code = new_cfg.general.code();
        // WCE.4: 运行期事务切换纳入 SchemeBootGuard（正常或回滚返回前均 commit）。
        let mut switch_guard = yiime_platform::SchemeBootGuard::begin(
            &user_dirs.root().join("logs"),
            &target,
            self.scheme_epoch.wrapping_add(1),
            "runtime_switch",
        );
        if let Some(reload) = &mut self.reload {
            reload.scheme_sources.clear_state();
            reload.applied_scheme_config = new_cfg.clone();
            reload.last_mtime = std::fs::metadata(cfg_path).and_then(|m| m.modified()).ok();
            reload.applied_scheme_id = next_key.clone();
            reload.applied_schemes_dir = new_cfg.general.schemes_dir.trim().to_owned();
        }
        self.reset_composition();
        let eff_cfg = new_cfg.effective_for_active_scheme();
        self.restore_scheme_baseline(&eff_cfg, user_dirs);
        if let Err(error) =
            self.apply_prepared_scheme(&eff_cfg, Some(&custom), requested_code.as_deref(), prepared)
        {
            tracing::warn!(%error, target = %next_key, "方案原子提交失败，回滚至原方案");
            let (prev_s, prev_c) = retained.to_config_pair();
            let _ = Config::set_scheme_pair(cfg_path, &prev_s, &prev_c);
            let prev_eff = current_cfg.effective_for_active_scheme();
            self.restore_scheme_baseline(&prev_eff, user_dirs);
            let prev_scope = prev_eff.resolved_scopes().primary;
            prev_eff.apply_shortcodes(&mut self.engine, &custom);
            self.engine
                .reload_semicolon_phrases_dir(&custom.join("schemes"), &prev_scope);
            self.activate_scheme_pipeline(
                &prev_eff,
                Some(user_dirs),
                Some(&prev_scope),
                true,
                true,
            );
            if let Some(reload) = &mut self.reload {
                reload.applied_scheme_config = current_cfg;
                reload.applied_scheme_id = prev_key;
                reload.last_mtime = std::fs::metadata(cfg_path).and_then(|m| m.modified()).ok();
            }
            switch_guard.commit();
            return yiime_platform::SwitchResult::err(
                retained,
                retained_mode,
                self.scheme_epoch,
                self.server_instance,
                error,
            );
        }
        let target_scope = eff_cfg.resolved_scopes().primary;
        self.activate_scheme_pipeline(&eff_cfg, Some(user_dirs), Some(&target_scope), true, true);
        self.record_recent_scheme(prev_key);
        self.record_recent_scheme(next_key);
        let epoch = self.bump_scheme_epoch();
        self.mark_input_settings_dirty();
        self.reconcile_status();
        let active_mode = self.active_scheme_type_tag().unwrap_or_default();
        switch_guard.commit();
        yiime_platform::SwitchResult::ok(target, active_mode, epoch, self.server_instance)
    }
}

/// 四层准入门禁（非空 + `enabled_schemes` + `scheme_meta.needs_confirm` 阻断；第 4 层由 `prepare` 预检承担）。
pub(super) fn check_scheme_admission(
    cfg: &Config,
    target: &yiime_platform::PrimarySchemeId,
) -> Result<(), String> {
    if target.is_none() {
        return Err("方案标识为空".to_owned());
    }
    let key = target.canonical_key();
    if !cfg.general.enabled_schemes.is_empty() {
        let enabled = cfg.general.is_scheme_enabled(&key)
            || target
                .code_id()
                .is_some_and(|c| cfg.general.is_scheme_enabled(c))
            || target
                .phonetic_id()
                .is_some_and(|p| cfg.general.is_scheme_enabled(p));
        if !enabled {
            return Err(format!("方案已停用：{key}"));
        }
    }
    let meta = cfg
        .scheme_meta
        .get(&key)
        .or_else(|| target.code_id().and_then(|c| cfg.scheme_meta.get(c)))
        .or_else(|| target.phonetic_id().and_then(|p| cfg.scheme_meta.get(p)));
    if meta.is_some_and(|m| m.needs_confirm) {
        return Err(format!("方案处于「待确认」状态，暂不可切换：{key}"));
    }
    Ok(())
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
