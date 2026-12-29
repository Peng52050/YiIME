//! 配置写入、WebDAV、方案切换、搜索与清除消息处理（自 `app.rs` 拆分，`WBG.2`）。

use super::*;

impl Settings {
    pub(super) fn handle_system_message(
        &mut self,
        message: Message,
        armed: Option<Action>,
    ) -> bool {
        match message {
            Message::WebDav(action) => {
                if !self.webdav.running() {
                    let Some(user_dir) = self.path.parent().map(std::path::Path::to_path_buf)
                    else {
                        self.notice = Some(("webdav", tr("common.no_data_dir").to_owned()));
                        return true;
                    };
                    let password =
                        yiime_platform::load_webdav_password(&user_dir).unwrap_or_default();
                    let creds = yiime_download::webdav::WebDavCredentials {
                        url: self.config.webdav.url.clone(),
                        username: self.config.webdav.username.clone(),
                        password,
                    };
                    let text = match self
                        .webdav
                        .start(action, creds, user_dir, self.waker.clone())
                    {
                        Ok(()) => tr("notice.webdav_connecting").to_owned(),
                        Err(err) => err,
                    };
                    self.notice = Some(("webdav", text));
                }
            }
            Message::Set(section, key, value) => {
                self.menu = None;
                if section == "shortcut"
                    && key == "pick_char_keys"
                    && let Some(pair) = value.as_str().map(str::trim)
                    && !pair.is_empty()
                {
                    let (prev, next) = self.config.general.page_keys();
                    let cur_page = format!("{prev}{next}");
                    if pair == cur_page || self.config.shortcut.extra_page_keys.contains(pair) {
                        self.notice = Some((
                            "pick_char_keys",
                            tr("notice.pick_char_conflict_page").to_owned(),
                        ));
                        return true;
                    }
                }
                if section == "general"
                    && key == "page_keys"
                    && let Some(pair) = value.as_str().map(str::trim)
                    && !pair.is_empty()
                    && pair == self.config.shortcut.pick_char_keys.as_str()
                {
                    self.notice = Some((
                        "pick_char_keys",
                        tr("notice.pick_char_conflict_pair").to_owned(),
                    ));
                    return true;
                }
                if section == "general" && key == "theme" {
                    self.theme_preview_id = None;
                    self.migrate_legacy_font();
                }
                if Self::is_debounced_slider_key(section, key) {
                    self.queue_slider_write(section, key, value.clone());
                } else {
                    self.write(section, key, value.clone());
                }
                if section == "reverse_lookup" && value.as_bool() == Some(true) {
                    let default_prefix = match key {
                        "chaizi_enabled"
                            if self.config.reverse_lookup.chaizi_prefix.trim().is_empty() =>
                        {
                            Some(("chaizi_prefix", FieldId::ReverseChaiziPrefix, "`"))
                        }
                        "stroke_enabled"
                            if self.config.reverse_lookup.stroke_prefix.trim().is_empty() =>
                        {
                            Some(("stroke_prefix", FieldId::ReverseStrokePrefix, "`b"))
                        }
                        "shape_enabled"
                            if self.config.reverse_lookup.shape_prefix.trim().is_empty() =>
                        {
                            Some(("shape_prefix", FieldId::ReverseShapePrefix, "`x"))
                        }
                        "standalone_pinyin_enabled"
                            if self
                                .config
                                .reverse_lookup
                                .standalone_pinyin_prefix
                                .trim()
                                .is_empty() =>
                        {
                            Some((
                                "standalone_pinyin_prefix",
                                FieldId::ReverseStandalonePinyinPrefix,
                                "`y",
                            ))
                        }
                        "pinyin_enabled"
                            if self.config.reverse_lookup.pinyin_prefix.trim().is_empty() =>
                        {
                            Some(("pinyin_prefix", FieldId::ReversePinyinPrefix, "z"))
                        }
                        _ => None,
                    };
                    if let Some((prefix_key, field_id, fallback)) = default_prefix {
                        self.write("reverse_lookup", prefix_key, fallback);
                        self.fields
                            .insert(field_id, bamboo_slip::TextEdit::new(fallback));
                    }
                }
                if section == "general" && matches!(key, "scheme" | "code" | "custom_scheme") {
                    self.refresh_scheme_dict_plan();
                    self.refresh_symbol_statuses();
                }
                if section == "general"
                    && matches!(
                        key,
                        "settings_backdrop"
                            | "settings_opacity"
                            | "settings_tint"
                            | "settings_appearance"
                    )
                {
                    self.queue_backdrop_command();
                }
            }
            Message::SetList(section, key, values) => self.write_list(section, key, &values),
            Message::SetCodeRule(key, value) => {
                if let Some(id) = self.config.general.code() {
                    self.write(&format!("code.{id}"), key, value);
                }
            }
            Message::SetCodeRuleStr(key, value) => {
                if let Some(id) = self.config.general.code() {
                    self.write(&format!("code.{id}"), key, value);
                }
            }
            Message::ApplyDingPreset(preset_id) => {
                if let (Some(id), Some(preset)) = (
                    self.config.general.code(),
                    yiime_core::BUILTIN_DING_PRESETS
                        .iter()
                        .find(|p| p.id == preset_id),
                ) {
                    let section = format!("code.{id}");
                    let section = section.as_str();
                    if self.write_many([
                        (section, "mode", preset.mode.into()),
                        (section, "ding_category", preset.category.key().into()),
                        (section, "ding_major_keys", preset.major_keys.into()),
                        (section, "ding_minor_keys", preset.minor_keys.into()),
                        (section, "ding_pattern", preset.pattern.into()),
                        (
                            section,
                            "unique_auto_commit_len",
                            (preset.unique_auto_commit_len as i64).into(),
                        ),
                        (section, "no_conflict_top", preset.no_conflict_top.into()),
                        (
                            section,
                            "forbid_minor_start",
                            preset.forbid_minor_start.into(),
                        ),
                        (section, "top", preset.top.into()),
                        (section, "auto_commit", preset.auto_commit.into()),
                        (section, "empty_action", "keep".into()),
                    ]) {
                        self.notice = Some((
                            "code_ding",
                            tr_args("notice.ding_preset_applied", &[("name", &preset.name)]),
                        ));
                    }
                }
            }
            Message::ApplyDeterministicShapePreset => {
                if self.write_many([
                    ("general", "learning", false.into()),
                    ("general", "auto_frequency", false.into()),
                    ("auto_phrase", "enabled", false.into()),
                    ("general", "sentence_input", false.into()),
                ]) {
                    self.notice = Some((
                        "auto_phrase",
                        tr("notice.deterministic_shape_preset_applied").to_owned(),
                    ));
                }
            }
            Message::SetThemeFont(font) => {
                self.menu = None;
                self.set_theme_font(font);
            }
            Message::OpenMenu(popup) => {
                if popup == Popup::Font && self.fonts.is_none() {
                    self.fonts = Some(fonts::families());
                }
                self.menu = Some(popup);
            }
            Message::CloseMenu => self.menu = None,
            Message::Size(kind, delta) => {
                let value = (self.size(kind) + delta as f32).clamp(*SIZES.start(), *SIZES.end());
                let key = match kind {
                    SizeKind::Candidate => "candidate_font_size",
                    SizeKind::Annotation => "annotation_font_size",
                };
                self.write("general", key, f64::from(value));
            }
            Message::Weight(delta) => {
                let value = (i32::from(self.weight()) + delta * 100).clamp(100, 900);
                self.write("general", "candidate_font_weight", i64::from(value));
            }
            Message::ResetSizes => {
                self.write("general", "candidate_font_size", 0.0);
                self.write("general", "annotation_font_size", 0.0);
                self.write("general", "candidate_font_weight", 0_i64);
            }
            Message::Run(action) => {
                // 清空要点两下：第一下只是把按钮换成确认
                if matches!(action, Action::ClearInputLog | Action::ClearClipboard)
                    && armed != Some(action)
                {
                    self.armed = Some(action);
                    self.notice = None;
                } else if matches!(action, Action::UnregisterPortable | Action::ExportLogs) {
                    let config_path = self.path.clone();
                    let waker = self.waker.clone();
                    let (tx, rx) = std::sync::mpsc::channel();
                    self.action_rx = Some(rx);
                    self.notice = Some((action.slot(), "正在后台执行…".to_owned()));
                    std::thread::spawn(move || {
                        if let Some(text) = action.run(&config_path) {
                            let _ = tx.send((action.slot(), text));
                        }
                        if let Some(waker) = waker {
                            waker.wake();
                        }
                    });
                } else {
                    self.notice = action.run(&self.path).map(|text| (action.slot(), text));
                }
            }
            Message::ExcludeClipboardApp => self.exclude_clipboard_app(),
            Message::ToggleAcks => self.acks_open = !self.acks_open,
            Message::ToggleSources => self.sources_open = !self.sources_open,
            Message::Expand(key) => {
                if let Some(at) = self.expanded.iter().position(|open| *open == key) {
                    self.expanded.remove(at);
                } else {
                    self.expanded.push(key);
                }
            }
            Message::StatsCloud(cloud) => self.stats_cloud = cloud,
            Message::ClearStats => {
                if let Some(dirs) = crate::system::paths::user_dirs() {
                    let records = dirs.records();
                    let mut failed = false;
                    if let Err(error) = yiime_learning::UsageStats::clear_dir(&records) {
                        tracing::warn!(%error, "清除输入统计失败");
                        failed = true;
                    }
                    for name in [
                        yiime_predict::API_USAGE_FILE,
                        yiime_predict::API_USAGE_HOURLY_FILE,
                    ] {
                        let path = records.join(name);
                        if let Err(error) = std::fs::remove_file(&path)
                            && error.kind() != std::io::ErrorKind::NotFound
                        {
                            tracing::warn!(%error, path = %path.display(), "清除云服务统计失败");
                            failed = true;
                        }
                    }
                    self.stats = Some(crate::stats::Stats::load(&self.config.general));
                    self.notice = Some((
                        "stats",
                        if failed {
                            tr("notice.stats_clear_partial").to_owned()
                        } else {
                            tr("notice.stats_cleared").to_owned()
                        },
                    ));
                }
            }
            Message::OpenSchemesDir => {
                if let Some(dirs) = crate::system::paths::user_dirs() {
                    let dir = dirs.schemes_dir(&self.config.general.schemes_dir);
                    if self.config.general.schemes_dir.trim().is_empty() {
                        let _ = std::fs::create_dir_all(&dir);
                    }
                    if let Err(error) = action::open(&dir.to_string_lossy()) {
                        tracing::warn!(%error, path = %dir.display(), "打开方案目录失败");
                    }
                }
            }
            Message::PickSchemesDir => {
                if let Some(dir) = self
                    .file_dialog()
                    .set_title(tr("input.schemes_dir_pick_title"))
                    .pick_folder()
                {
                    let dir_str = dir.to_string_lossy().into_owned();
                    self.write("general", "schemes_dir", dir_str.as_str());
                    self.library.rescan_schemes_for(&self.config);
                    self.library_dirty = true;
                    self.dirty_deploy_rx = None;
                    if let Some(dirs) = crate::system::paths::user_dirs() {
                        self.dirty_deploy =
                            yiime_platform::deploy::check_dirty_for(&dirs, &self.config)
                                .dirty_items;
                    }
                    self.refresh_symbol_statuses();
                    self.refresh_scheme_dict_plan();
                    self.notify_server_reload();
                    self.notice = Some((
                        "schemes_dir",
                        tr_args("input.schemes_dir_saved", &[("dir", &dir_str)]),
                    ));
                }
            }
            Message::ClearSchemesDir => {
                self.write("general", "schemes_dir", "");
                self.library.rescan_schemes_for(&self.config);
                self.library_dirty = true;
                self.dirty_deploy_rx = None;
                if let Some(dirs) = crate::system::paths::user_dirs() {
                    self.dirty_deploy =
                        yiime_platform::deploy::check_dirty_for(&dirs, &self.config).dirty_items;
                }
                self.refresh_symbol_statuses();
                self.refresh_scheme_dict_plan();
                self.notify_server_reload();
                self.notice = Some(("schemes_dir", tr("input.schemes_dir_reset_done").to_owned()));
            }
            Message::ActivateCustomScheme { id, is_code } => {
                // WBX.1：统一走 PrimarySchemeId 单轴主键，原子写入 scheme 与 code（杜绝 "none"/"off" 分裂与双次写盘）。
                let target = if is_code {
                    yiime_platform::PrimarySchemeId::Shape(id)
                } else {
                    yiime_platform::PrimarySchemeId::Phonetic(id)
                };
                let (scheme_val, code_val) = target.to_config_pair();
                self.write_many([
                    ("general", "scheme", scheme_val.into()),
                    ("general", "code", code_val.into()),
                ]);
                self.refresh_scheme_dict_plan();
                self.notify_server_reload();
            }
            Message::ApplyAndReloadSchemes => {
                // 提交输入页待定字段并刷新方案库，再写回配置时间戳通知 YiIMEServer 立即重载
                for field in [
                    FieldId::AuxSeparator,
                    FieldId::AuxAlphabet,
                    FieldId::FuzzyCustom,
                ] {
                    self.commit(field);
                }
                self.library.rescan_schemes_for(&self.config);
                self.library_dirty = true;
                self.dirty_deploy_rx = None;
                if let Some(dirs) = crate::system::paths::user_dirs() {
                    self.dirty_deploy =
                        yiime_platform::deploy::check_dirty_for(&dirs, &self.config).dirty_items;
                }
                self.refresh_symbol_statuses();
                self.refresh_scheme_dict_plan();
                if let Ok(raw) = std::fs::read_to_string(&self.path) {
                    let _ = yiime_core::storage::write_atomic(&self.path, |w| {
                        std::io::Write::write_all(w, raw.as_bytes())
                    });
                }
                self.reload();
                self.notice = Some(("schemes_reload", tr("notice.schemes_reloaded").to_owned()));
            }
            Message::Search(edit) => {
                self.search.edit.apply(&edit);
                if !self.search.active() {
                    self.search.index = None;
                } else if self.search.index.is_none() {
                    self.ensure_loaded_for_search();
                    self.search.index = Some(view::index(self));
                }
                self.search.refresh();
            }
            Message::SearchCommit => {
                if !self.search.hits.is_empty() {
                    return self.update(Message::Jump(self.search.hot.unwrap_or(0)));
                }
            }
            Message::SearchStep(down) => self.search.step(down),
            Message::ClearSearch => self.search.clear(),
            Message::OpenDoc(url) => {
                if let Err(error) = action::open(&url) {
                    tracing::warn!(%error, url, "打开文档失败");
                }
            }
            Message::Jump(index) => {
                if let Some(hit) = self.search.hits.get(index).cloned() {
                    let download_source_key = bamboo_slip::Key::ROOT.child("download-source");
                    let shelf_dicts_key = bamboo_slip::Key::ROOT.child("shelf-dicts");
                    let shelf_glossaries_key = bamboo_slip::Key::ROOT.child("shelf-glossaries");
                    let vocab_timeline_key = bamboo_slip::Key::ROOT.child("vocab-timeline");
                    let vocab_words_key = bamboo_slip::Key::ROOT.child("vocab-words");
                    // 收在展开卡片或另一页签里的一项先打开卡片 / 切换页签，跳过去才看得见
                    for region in hit.regions {
                        if region == download_source_key {
                            self.download_source_open = true;
                        } else if region == shelf_dicts_key {
                            self.dict_shelf = crate::jobs::dict_index::Shelf::Dictionaries;
                        } else if region == shelf_glossaries_key {
                            self.dict_shelf = crate::jobs::dict_index::Shelf::Glossaries;
                            let expand_key = bamboo_slip::Key::ROOT.child("optional-glossaries");
                            if !self.expanded.contains(&expand_key) {
                                self.expanded.push(expand_key);
                            }
                        } else if region == vocab_timeline_key {
                            if let Some(book) = self.vocabulary.as_mut() {
                                book.view = crate::vocabulary::View::Timeline;
                            }
                        } else if region == vocab_words_key {
                            if let Some(book) = self.vocabulary.as_mut() {
                                book.view = crate::vocabulary::View::Words;
                            }
                        } else if !self.expanded.contains(&region) {
                            self.expanded.push(region);
                        }
                    }
                    if hit.page != self.page {
                        self.update(Message::Page(hit.page));
                    }
                    self.spotlight(Some(
                        hit.key.unwrap_or_else(|| view::page_start_key(hit.page)),
                    ));
                    // Windows 的结果是搜索框下的浮层，跳过去就收起；侧栏里的结果留着接着点
                    if view::look::current() == Look::Fluent {
                        self.search.clear();
                    }
                }
            }
            Message::Clear(target) => self.clear_setting(target),
            Message::UndoClear => self.undo_clear(),
            _ => {}
        }
        false
    }
}
