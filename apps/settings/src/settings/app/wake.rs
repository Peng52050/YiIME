//! 后台任务完成唤醒汇总（自 `app.rs` 拆分，`WBG.2`）。

use super::*;

impl Settings {
    pub(super) fn handle_wake(&mut self) -> bool {
        let mut changed = self.search.expire(Instant::now());
        if let Some((_, expires_at)) = self.popup_preview
            && Instant::now() >= expires_at
        {
            self.popup_preview = None;
            changed = true;
        }
        if let Some(deadline) = self.pending_slider_deadline {
            let now = Instant::now();
            if now >= deadline {
                changed |= self.flush_pending_slider_writes();
            } else {
                self.slider_debounce_armed = false;
                self.arm_slider_debounce(deadline.saturating_duration_since(now));
            }
        }
        changed |= self.finish_shortcode_job();
        if let Some(text) = self.cloud_test.finish() {
            self.notice = Some(("cloud", text));
            changed = true;
        }
        if let Some(text) = self.ollama.poll(
            &self.config.model.ollama_host,
            &self.config.model.ollama_model,
        ) {
            self.notice = Some(("ollama", text));
            changed = true;
        } else if self.ollama.busy() {
            changed = true;
        }
        if let Some(report) = self.import.finish() {
            self.imported(report);
            changed = true;
        }
        if let Some(outcome) = self.export.finish() {
            if let Some(text) = outcome {
                self.notice = Some((library::Kind::Dictionary.slot(), text));
            }
            changed = true;
        }
        if let Some(job) = self.theme_import_rx.as_ref() {
            match job.try_recv() {
                Ok(Ok((name, changed_ids, lib))) => {
                    self.theme_import_rx = None;
                    self.themes = lib;
                    self.theme_page = 0;
                    {
                        let mut previews = self.previews.borrow_mut();
                        for id in &changed_ids {
                            previews.clear_theme(id);
                        }
                    }
                    self.notice = Some((
                        "themes",
                        tr_args("appearance.theme_imported", &[("name", &name)]),
                    ));
                    changed = true;
                }
                Ok(Err((reason, error))) => {
                    self.theme_import_rx = None;
                    tracing::warn!(%reason, %error, "theme import failed");
                    self.notice = Some((
                        "themes",
                        tr_args("appearance.theme_import_failed", &[("error", &error)]),
                    ));
                    changed = true;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.theme_import_rx = None;
                    changed = true;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some(job) = self.scheme_dict_rebuild.as_ref() {
            match job.try_recv() {
                Ok((name, result)) => {
                    self.scheme_dict_rebuild = None;
                    self.start_library_scan_async();
                    let text = match result {
                        Ok(()) => tr_args("dictionaries.cache_rebuilt", &[("name", &name)]),
                        Err(error) => tr_args("dictionaries.cache_failed", &[("error", &error)]),
                    };
                    self.notice = Some(("scheme_dict", text));
                    changed = true;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.scheme_dict_rebuild = None;
                    changed = true;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some(job) = self.recipe_pull_rx.as_ref() {
            match job.try_recv() {
                Ok(result) => {
                    self.recipe_pull_rx = None;
                    self.recipe_pulling = None;
                    self.start_library_scan_async();
                    let text = match result {
                        Ok(rep) => format!(
                            "已拉取社区方案 {}：写入 {} 个文件，跳过 {} 个未变更文件（目录 user/schemes/{}）",
                            rep.id, rep.written, rep.skipped_unchanged, rep.id
                        ),
                        Err(err) => format!("拉取社区方案失败：{err}"),
                    };
                    self.notice = Some(("rime-import", text));
                    changed = true;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.recipe_pull_rx = None;
                    self.recipe_pulling = None;
                    changed = true;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        // 下载线程每报一次进度都叫醒一次，重画进度条
        changed |= self.download.stage().is_some();
        match self.download.finished() {
            // 下好了直接用上它：用户点下载就是想用
            Some(Item::Model(id)) => {
                if self.paused_for_update.as_deref() == Some(id.as_str()) {
                    self.paused_for_update = None;
                }
                let entry = self.model_index.entry(&id);
                self.use_model(entry.as_ref());
                self.notify_server_reload();
                self.restore_next();
            }
            // 下好的词库和导入的一样缺省开着，重扫清单显示出来并通知输入法热加载
            Some(Item::Dict(id)) => {
                self.start_library_scan_async();
                self.notify_server_reload();
                self.restore.done(&id);
                self.restore_next();
            }
            None => {
                if let Some(id) = self.paused_for_update.as_ref() {
                    let item = Item::Model(id.clone());
                    let still_running = matches!(
                        self.download.stage_of(&item),
                        Some(
                            yiime_download::Stage::Downloading { .. }
                                | yiime_download::Stage::Queued
                                | yiime_download::Stage::Installing
                        )
                    );
                    if !still_running {
                        let paused = self.paused_for_update.take();
                        if let Some(entry) = paused.and_then(|id| self.model_index.entry(&id))
                            && entry.installed()
                        {
                            self.use_model(Some(&entry));
                        }
                    }
                }
            }
        }
        if self.dict_index.take_finished() {
            changed = true;
            self.restore_next();
        }
        changed |= self.model_index.take_finished();
        if let Some(outcome) = self.offline_import.finish() {
            match outcome {
                Ok(installed) => {
                    self.paused_for_offline_import = false;
                    self.use_offline_model(&installed);
                    self.notify_server_reload();
                    self.notice = Some((
                        "offline_model",
                        tr_args("notice.offline_imported", &[("id", &installed.model_id)]),
                    ));
                }
                Err(error) => {
                    if self.paused_for_offline_import {
                        self.paused_for_offline_import = false;
                        self.write("model", "enabled", true);
                    }
                    let msg = describe(&error);
                    self.notice = Some((
                        "offline_model",
                        tr_args("notice.offline_import_failed", &[("error", &msg)]),
                    ));
                }
            }
            changed = true;
        }
        if let Some(text) = self.update.finish(&self.config.update) {
            self.notice = Some(("update", text));
            changed = true;
        }
        if let Some(text) = self.update.finish_zhiyi() {
            self.notice = Some(("zhiyi-update", text));
            changed = true;
        }
        if let Some(rx) = self.dirty_deploy_rx.as_ref() {
            match rx.try_recv() {
                Ok(items) => {
                    self.dirty_deploy = items;
                    self.dirty_deploy_rx = None;
                    changed = true;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.dirty_deploy_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some(rx) = self.deploy_rx.as_ref() {
            match rx.try_recv() {
                Ok(Ok((summary, dirty, scanned))) => {
                    self.deploy_rx = None;
                    self.dirty_deploy = dirty;
                    self.library = scanned;
                    self.library_dirty = false;
                    self.refresh_scheme_dict_plan();
                    self.notice = Some((
                        "deploy",
                        tr_args(
                            "common.deploy_done",
                            &[
                                ("schemes", &summary.compiled_schemes),
                                ("symbols", &summary.compiled_symbols),
                                ("tips", &summary.compiled_tips),
                                ("entries", &summary.total_entries),
                            ],
                        ),
                    ));
                    changed = true;
                }
                Ok(Err(err)) => {
                    self.deploy_rx = None;
                    self.notice = Some((
                        "deploy",
                        tr_args("common.deploy_failed", &[("error", &err)]),
                    ));
                    changed = true;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.deploy_rx = None;
                    changed = true;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some(rx) = self.scheme_bundle_rx.as_ref() {
            match rx.try_recv() {
                Ok(Ok((scheme_name, stats, dirty, scanned))) => {
                    self.scheme_bundle_rx = None;
                    self.dirty_deploy = dirty;
                    self.library = scanned;
                    self.library_dirty = false;
                    self.refresh_scheme_dict_plan();
                    self.notice = Some((
                        "scheme_dict_mgr",
                        tr_args(
                            "dictionaries.scheme_dicts_saved",
                            &[
                                ("name", &scheme_name),
                                ("lexicon", &stats.lexicon_entries),
                                ("shortcodes", &stats.shortcodes_entries),
                                ("semicolons", &stats.semicolon_entries),
                                ("aux", &stats.aux_entries),
                            ],
                        ),
                    ));
                    changed = true;
                }
                Ok(Err(err)) => {
                    self.scheme_bundle_rx = None;
                    self.notice = Some((
                        "scheme_dict_mgr",
                        tr_args("dictionaries.scheme_dicts_failed", &[("error", &err)]),
                    ));
                    changed = true;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.scheme_bundle_rx = None;
                    changed = true;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some(rx) = self.themes_rx.as_ref() {
            match rx.try_recv() {
                Ok(loaded) => {
                    self.themes_rx = None;
                    self.themes = loaded;
                    self.themes_dirty = false;
                    changed = true;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.themes_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some(rx) = self.library_rx.as_ref() {
            match rx.try_recv() {
                Ok(scanned) => {
                    self.library_rx = None;
                    self.library = scanned;
                    self.library_dirty = false;
                    changed = true;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.library_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some(rx) = self.action_rx.as_ref() {
            match rx.try_recv() {
                Ok((slot, text)) => {
                    self.action_rx = None;
                    self.notice = Some((slot, text));
                    changed = true;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.action_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some((reload, text)) = self.webdav.finish() {
            if reload {
                self.reload();
                for id in FieldId::ALL {
                    self.reset_field(id);
                }
                self.invalidate_all_caches();
            }
            self.notice = Some(("webdav", text));
            changed = true;
        }
        changed
    }
}
