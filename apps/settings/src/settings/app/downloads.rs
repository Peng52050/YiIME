//! 更新检查、模型/词库下载与本地 Ollama 运维消息处理（自 `app.rs` 拆分，`WBG.2`）。

use super::*;

impl Settings {
    pub(super) fn handle_download_message(
        &mut self,
        message: Message,
        remove_armed: Option<String>,
        dict_remove_armed: Option<String>,
    ) -> bool {
        match message {
            Message::CheckUpdate => {
                if !self.update.running() {
                    let started = self.update.start(&self.config.update, self.waker.clone());
                    self.notice = Some((
                        "update",
                        started
                            .err()
                            .unwrap_or_else(|| tr("about.checking").to_owned()),
                    ));
                }
                if !self.update.zhiyi_running() {
                    let _ = self.update.start_zhiyi(self.waker.clone());
                }
            }
            Message::CheckZhiyiUpdate => {
                if !self.update.zhiyi_running() {
                    let started = self.update.start_zhiyi(self.waker.clone());
                    self.notice = Some((
                        "zhiyi-update",
                        started
                            .err()
                            .unwrap_or_else(|| tr("about.zhiyi_checking").to_owned()),
                    ));
                }
            }
            Message::DismissZhiyiUpdate => {
                self.update.dismiss_zhiyi();
                self.notice = None;
            }
            Message::DownloadModel(id) => {
                let entry = self.model_index.entry(&id);
                let target = entry.as_ref().and_then(|entry| entry.target());
                let started = match target {
                    Some(target) => {
                        // Windows 上知意 CPU 快路径会持续 mmap 权重文件；原地更新正开着的模型时先临时关掉，
                        // 让后台输入法释放句柄后再换目录，更新完成或取消/失败时再恢复开启。
                        let pause_active = cfg!(windows)
                            && entry
                                .as_ref()
                                .is_some_and(|e| e.installed() && self.model_on(e));
                        self.download.set_config(self.config.download.clone());
                        let result = self
                            .download
                            .start(target, notify(self.waker.clone()))
                            .map_err(|error| describe(&error));
                        if result.is_ok() && pause_active {
                            self.use_model(None);
                            self.paused_for_update = Some(id);
                        }
                        result
                    }
                    None => Err(tr("download.not_needed").to_owned()),
                };
                if let Err(error) = started {
                    self.notice = Some(("download", error));
                }
            }
            Message::FetchModelIndex => self
                .model_index
                .start_with(notify(self.waker.clone()), self.config.download.clone()),
            Message::FetchDictIndex => self
                .dict_index
                .start_with(notify(self.waker.clone()), self.config.download.clone()),
            Message::DownloadDict(id) => {
                if let Some(entry) = self.dict_index.entry(&id) {
                    self.download.set_config(self.config.download.clone());
                    if let Err(error) = self
                        .download
                        .start(entry.target(), notify(self.waker.clone()))
                    {
                        self.notice = Some(("dicts_download", describe(&error)));
                    }
                } else {
                    self.notice = Some((
                        "dicts_download",
                        format!("清单中暂无可下载条目：{id}（请刷新清单或使用本地导入）"),
                    ));
                }
            }
            Message::CheckDualUpdates => {
                self.dict_index
                    .start_with(notify(self.waker.clone()), self.config.download.clone());
                self.model_index
                    .start_with(notify(self.waker.clone()), self.config.download.clone());
                if !self.update.zhiyi_running() {
                    let _ = self.update.start_zhiyi(self.waker.clone());
                }
            }
            Message::DictShelf(shelf) => self.dict_shelf = shelf,
            Message::RemoveDownload(id) => {
                if let Some(entry) = self.dict_index.entry(&id) {
                    if entry.kind == yiime_download::dicts::DictKind::Reverse {
                        if dict_remove_armed.as_ref() != Some(&id) {
                            self.dict_remove_armed = Some(id);
                        } else {
                            let stem = entry.id.strip_suffix("-reverse").unwrap_or(&entry.id);
                            if let Some(dl) = crate::jobs::download::downloads_dir() {
                                for ext in ["yirev", "ymrev"] {
                                    let p = dl.join("reverse").join(format!("{stem}.{ext}"));
                                    if p.is_file()
                                        && let Err(error) = std::fs::remove_file(&p)
                                    {
                                        self.notice = Some((
                                            "dicts_download",
                                            tr_args("download.cant_remove", &[("error", &error)]),
                                        ));
                                    }
                                }
                            }
                            self.reverse_pool.invalidate();
                            self.notify_server_reload();
                        }
                    } else if entry.glossary_language().is_none() {
                        self.preview_dictionary_removal(
                            library::Kind::Dictionary,
                            &entry.stem(),
                            true,
                        );
                    } else if dict_remove_armed.as_ref() != Some(&id) {
                        self.dict_remove_armed = Some(id);
                    } else {
                        if let Err(error) = library::remove_glossary(&entry.stem()) {
                            self.notice = Some(("dicts_download", error));
                        } else {
                            self.notify_server_reload();
                        }
                        self.library = Library::scan_for(&self.config);
                    }
                }
            }
            Message::OpenLink(url) => {
                if is_safe_link(&url)
                    && let Err(error) = action::open(&url)
                {
                    self.notice = Some(("dicts_download", error));
                }
            }
            Message::CancelDownload(item) => {
                self.download.cancel(&item);
                if let Item::Model(id) = &item
                    && self.paused_for_update.as_deref() == Some(id.as_str())
                {
                    let paused = self.paused_for_update.take();
                    if let Some(entry) = paused.and_then(|id| self.model_index.entry(&id))
                        && entry.installed()
                    {
                        self.use_model(Some(&entry));
                    }
                }
            }
            Message::UseModel(id) => {
                let entry = id.and_then(|id| self.model_index.entry(&id));
                if let Some(e) = &entry
                    && e.engine == crate::jobs::model_index::Engine::StaticLm
                {
                    self.toggle_static_lm(true);
                } else {
                    self.use_model(entry.as_ref());
                }
            }
            Message::ToggleDownloadSource => {
                self.download_source_open = !self.download_source_open;
            }
            Message::ImportOfflineModel | Message::ImportOfflineModelDir => {
                if self.config.download.require_signed_models {
                    self.notice = Some((
                        "offline_model",
                        tr("download.signed_offline_unsupported").into(),
                    ));
                    return true;
                }
                let is_dir = matches!(message, Message::ImportOfflineModelDir);
                let result = if is_dir {
                    self.offline_import
                        .start_dir(self.window.as_ref(), self.waker.clone())
                } else {
                    self.offline_import
                        .start_file(self.window.as_ref(), self.waker.clone())
                };
                match result {
                    Ok(true) => {
                        if cfg!(windows) && self.config.model.enabled {
                            self.use_model(None);
                            self.paused_for_offline_import = true;
                        }
                        self.notice =
                            Some(("offline_model", tr("notice.offline_importing").to_owned()));
                    }
                    Ok(false) => {}
                    Err(error) => self.notice = Some(("offline_model", error)),
                }
            }
            Message::OpenModelsDir => {
                if let Some(dir) = crate::jobs::download::models_dir() {
                    let _ = std::fs::create_dir_all(&dir);
                    if let Err(error) = action::open(&dir.to_string_lossy()) {
                        self.notice = Some(("offline_model", error));
                    }
                } else {
                    self.notice = Some(("offline_model", tr("common.no_data_dir").to_owned()));
                }
            }
            Message::RemoveModel(id) => {
                if remove_armed.as_ref() != Some(&id) {
                    self.remove_armed = Some(id);
                } else if let Some(entry) = self.model_index.entry(&id) {
                    // 先按真实通道停用再删；若移除失败则恢复原开关状态，防止配置漂移。
                    let was_on = self.model_on(&entry);
                    let is_static = entry.engine == crate::jobs::model_index::Engine::StaticLm;
                    if was_on {
                        if is_static {
                            self.toggle_static_lm(false);
                        } else {
                            self.use_model(None);
                        }
                    }
                    if let Err(error) = entry.remove() {
                        if was_on {
                            if is_static {
                                self.toggle_static_lm(true);
                            } else {
                                self.use_model(Some(&entry));
                            }
                        }
                        self.notice = Some(("download", error));
                    } else {
                        self.notify_server_reload();
                    }
                }
            }
            Message::Commit(id) => self.commit(id),
            Message::Cancel(id) => self.reset_field(id),
            Message::TestCloud => {
                if !self.cloud_test.running() {
                    let text = match self
                        .cloud_test
                        .start(&self.config.predict, self.waker.clone())
                    {
                        Ok(()) => tr("cloud.testing").to_owned(),
                        Err(error) => error,
                    };
                    self.notice = Some(("cloud", text));
                }
            }
            Message::CancelCloudTest => {
                self.cloud_test.cancel();
                self.notice = Some(("cloud", tr("cloud_test.cancelled").to_owned()));
            }
            Message::ApplyLlmPreset(base_url, model) => {
                let mut edits = vec![
                    ("predict", "enabled", false.into()),
                    ("predict", "translation_enabled", false.into()),
                    ("predict", "local_service_enabled", false.into()),
                    ("predict", "base_url", base_url.into()),
                    ("predict", "model", model.into()),
                ];
                if crate::settings::ollama::same_ollama_origin(
                    base_url,
                    &self.config.model.ollama_host,
                ) {
                    edits.push(("model", "ollama_model", model.into()));
                }
                if self.write_many(edits) {
                    self.notice = Some(("cloud", tr("ollama_runtime.preset_saved").into()));
                }
            }
            Message::PickOctagramDir => {
                if let Some(dir) = self
                    .file_dialog()
                    .set_title(tr("notice.pick_octagram_title"))
                    .pick_folder()
                {
                    let dir_str = dir.to_string_lossy().into_owned();
                    self.write("model", "octagram_dir", dir_str);
                    self.refresh_octagram_status();
                    self.notice = Some(("octagram", self.octagram_status.summary()));
                }
            }
            Message::ClearOctagramDir => {
                self.write("model", "octagram_dir", "");
                self.refresh_octagram_status();
                self.notice = Some(("octagram", self.octagram_status.summary()));
            }
            Message::ToggleOllamaService
            | Message::PullOllamaModel
            | Message::RefreshOllamaStatus
            | Message::ProbeOllamaInference => {
                use crate::settings::ollama::Operation;
                let model = &self.config.model;
                let (reachable, _, _) = self.ollama.status(&model.ollama_host, &model.ollama_model);
                let operation = match message {
                    Message::ToggleOllamaService
                        if reachable == Some(true) || self.ollama.owns_child() =>
                    {
                        Operation::Stop
                    }
                    Message::ToggleOllamaService => Operation::Start,
                    Message::PullOllamaModel => Operation::Pull,
                    Message::ProbeOllamaInference => Operation::Infer,
                    _ => Operation::Refresh,
                };
                if matches!(operation, Operation::Start | Operation::Pull) && !model.ollama_enabled
                {
                    self.notice = Some(("ollama", tr("ollama_runtime.confirm_management").into()));
                    return true;
                }
                let targets_prediction = crate::settings::ollama::same_ollama_origin(
                    &self.config.predict.base_url,
                    &model.ollama_host,
                );
                let started = self.ollama.begin(
                    operation,
                    &model.ollama_dir,
                    &model.ollama_host,
                    &model.ollama_model,
                    self.waker.clone(),
                );
                if started.is_ok() && operation == Operation::Stop {
                    let mut edits = vec![("model", "ollama_enabled", false.into())];
                    if targets_prediction && self.config.predict.local_service_enabled {
                        edits.push(("predict", "local_service_enabled", false.into()));
                    }
                    self.write_many(edits);
                }
                let msg = match started {
                    Ok(message) | Err(message) => message,
                };
                self.notice = Some(("ollama", msg));
            }
            Message::RefreshOctagramStatus => {
                self.refresh_octagram_status();
                self.notice = Some(("octagram", self.octagram_status.summary()));
            }
            Message::CancelOllamaJob => {
                self.ollama.cancel();
                self.notice = Some(("ollama", tr("ollama_runtime.cancelling").into()));
            }
            Message::PickOllamaDir => {
                if let Some(dir) = self
                    .file_dialog()
                    .set_title(tr("notice.pick_ollama_title"))
                    .pick_folder()
                {
                    let dir_str = dir.to_string_lossy().into_owned();
                    self.write("model", "ollama_dir", dir_str.clone());
                    let msg = if crate::settings::ollama::resolve_ollama_bin(&dir_str).is_some() {
                        tr_args("notice.ollama_dir_ok", &[("dir", &dir_str)])
                    } else {
                        tr_args("notice.ollama_dir_missing", &[("dir", &dir_str)])
                    };
                    self.notice = Some(("ollama", msg));
                }
            }
            Message::ClearOllamaDir => {
                self.write("model", "ollama_dir", "");
                self.notice = Some(("ollama", tr("notice.ollama_dir_cleared").to_owned()));
            }
            _ => return false,
        }
        true
    }
}
