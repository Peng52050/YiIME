//! 接上 bamboo-slip：建界面、处理消息、后台任务完成时叫醒。

mod downloads;
mod imports;
mod system_actions;
mod wake;

use std::sync::Arc;
use std::time::Instant;

use bamboo_slip::taffy::NodeId;
use bamboo_slip::{
    App, FamilyList, FamilyTable, Key, Look, ParentWindow, RenderError, TextPainter, Ui, Waker,
};

use yiime_download::Item;
use yiime_download::dicts::is_safe_link;

use super::{SIZES, Settings};

use crate::i18n::{tr, tr_args};
use crate::jobs::download::{describe, notify};
use crate::library::{self, Library};
use crate::message::{FieldId, Message, Popup, SizeKind};
use crate::system::action::{self, Action};
use crate::system::fonts;
use crate::view;

impl App for Settings {
    type Message = Message;

    fn view(
        &self,
        ui: &mut Ui<Message>,
        scale: f32,
        size: (u32, u32),
    ) -> Result<NodeId, RenderError> {
        view::view(ui, self, scale, size)
    }

    fn update(&mut self, message: Message) -> bool {
        let armed = self.armed.take();
        let remove_armed = self.remove_armed.take();
        let dict_remove_armed = self.dict_remove_armed.take();
        if !matches!(
            message,
            Message::Run(_)
                | Message::ImportTheme
                | Message::ResetThemeDefaults
                | Message::ImportConfig
                | Message::ExportConfig
                | Message::ToggleBackupLayer(_)
                | Message::CreateBackupSnapshot
                | Message::SelectBackupSnapshot(_)
                | Message::RestoreBackupSnapshot
                | Message::MigrateLegacySchemes
                | Message::TestCloud
                | Message::CancelCloudTest
                | Message::ApplyLlmPreset(_, _)
                | Message::CheckUpdate
                | Message::CheckZhiyiUpdate
                | Message::DismissZhiyiUpdate
                | Message::DownloadModel(_)
                | Message::DownloadDict(_)
                | Message::CheckDualUpdates
                | Message::Import(_)
                | Message::ExportDict(_)
                | Message::RebuildSchemeDictionary(_)
                | Message::VocabularyExport(_)
                | Message::ImportPhrases
                | Message::CheckSymbols
                | Message::RestoreSymbols
                | Message::ImportSemicolon { .. }
                | Message::RestoreSemicolon { .. }
                | Message::ImportSemicolonShortcodesSplit
                | Message::ImportRimeConfig
                | Message::PullRimeRecipe(_)
                | Message::RestoreRimeBackup
                | Message::ToggleSchemeDictItem(_)
                | Message::MoveSchemeDictUp(_)
                | Message::ToggleSchemeIndependentDict
                | Message::SaveAndDeploySchemeDicts
                | Message::ResetSchemeDictsDefault
                | Message::WriteYongSampleSchemeToml
                | Message::DeployAllBinaries
                | Message::Clear(_)
                | Message::UndoClear
                | Message::ImportShortcodes
                | Message::ManageSingleCodes(..)
                | Message::ExportSystemWords { .. }
                | Message::ImportTips
                | Message::ImportGlossary
                | Message::ImportReverse { .. }
                | Message::WebDav(_)
                | Message::ExportPhrases
                | Message::ImportOfflineModel
                | Message::ImportOfflineModelDir
                | Message::OpenModelsDir
                | Message::OpenSchemesDir
                | Message::PickSchemesDir
                | Message::ClearSchemesDir
                | Message::ResetSchemeMeta(_)
                | Message::ConfirmSchemeMeta(_)
                | Message::PreviewPopupIcon
                | Message::PreviewPopupScheme
                | Message::ResetSettingsWindow
        ) {
            self.notice = None;
        }
        // 几选一的下拉菜单点了一项发的是那一项自己的消息，这里统一收起
        if matches!(self.menu, Some(Popup::Choice(_))) && !matches!(message, Message::OpenMenu(_)) {
            self.menu = None;
        }
        match message {
            Message::Page(page) => {
                if page != self.page {
                    self.back.push(self.page);
                    self.forward.clear();
                }
                self.open_page(page);
            }
            Message::PageAtRow(page, title) => {
                if page == crate::page_id::PageId::Input {
                    self.input_tab = if title.starts_with("input.ding") {
                        crate::message::InputTab::Ding
                    } else if title == "input.code"
                        || title.starts_with("input.single_code")
                        || title.starts_with("input.empty_action")
                        || title == "input.key_hint"
                    {
                        crate::message::InputTab::Fixed
                    } else if title.starts_with("input.aux")
                        || title == "shortcut.aux_code_key"
                        || title == "input.import_code_table"
                        || title.starts_with("reverse")
                    {
                        crate::message::InputTab::Aux
                    } else {
                        crate::message::InputTab::Phonetic
                    };
                }
                self.update(Message::Page(page));
                self.spotlight(Some(bamboo_slip::Key::ROOT.child(("row", tr(title)))));
            }
            Message::Back => {
                if let Some(page) = self.back.pop() {
                    self.forward.push(self.page);
                    self.open_page(page);
                }
            }
            Message::Forward => {
                if let Some(page) = self.forward.pop() {
                    self.back.push(self.page);
                    self.open_page(page);
                }
            }
            Message::SystemCtrlSpace(on) => self.set_ctrl_space(on),
            Message::Record(shortcut) => self.recording = Some(shortcut),
            Message::StopRecording => self.recording = None,
            Message::Recorded(shortcut, press) => match shortcut.accept(&press, &self.config) {
                Ok(value) if shortcut.taken(&value, &self.config) => {
                    self.notice = Some((shortcut.title(), tr("shortcut.hotkey_taken").to_owned()));
                }
                Ok(value) => {
                    let (section, key) = shortcut.config_key();
                    self.write(section, key, value);
                    self.recording = None;
                    if let Some(conflict_key) =
                        yiime_platform::gather_symbol_guide_conflict(&self.config)
                    {
                        self.notice = Some((
                            shortcut.title(),
                            tr_args("input.gather_symbol_conflict", &[("key", &conflict_key)]),
                        ));
                    }
                }
                Err(reason) => self.notice = Some((shortcut.title(), reason)),
            },
            Message::ResetShortcuts => self.reset_shortcuts(),
            Message::OpenPhrase(index) => self.open_phrase(index),
            Message::PhrasePage(index) => self.set_phrase_page(index),
            Message::SavePhrase => self.save_phrase(false),
            Message::DeletePhrase => {
                let confirmed = self
                    .phrase
                    .as_ref()
                    .is_some_and(|editor| editor.confirm_delete);
                if confirmed {
                    self.save_phrase(true);
                } else if let Some(editor) = self.phrase.as_mut() {
                    editor.confirm_delete = true;
                }
            }
            Message::ClosePhrase => self.close_phrase(),
            Message::TogglePhrase(index) => {
                let mut list = self.config.custom_phrases.clone();
                if let Some(phrase) = list.get_mut(index) {
                    phrase.enabled = !phrase.enabled;
                    self.write_phrases(&list).unwrap_or_else(|error| {
                        self.notice = Some(("phrases", error));
                    });
                }
            }
            Message::TogglePhraseScope => {
                if let Some(editor) = self.phrase.as_mut() {
                    editor.scheme = if editor.scheme.is_some() {
                        None
                    } else {
                        Some(self.config.shortcode_scope())
                    };
                }
            }
            Message::ShortcodeScope(global) => {
                self.shortcode_global = global;
            }
            Message::DictImportScope(shape) => {
                self.dict_import_shape = shape;
            }
            Message::ImportPhrases => self.import_phrases(),
            Message::ShortcodePriority(mode) => {
                let scope = self.config.shortcode_scope();
                if yiime_core::ShortcodeTable::valid_scope(&scope) {
                    self.write("shortcode_priority", &scope, mode);
                }
            }
            Message::ImportRimeConfig => self.import_rime_config(),
            Message::PullRimeRecipe(id) => {
                if self.recipe_pull_rx.is_none() {
                    let Some(schemes_root) =
                        crate::system::paths::user_dir().map(|d| d.join("schemes"))
                    else {
                        self.notice = Some(("rime-import", "无法定位用户方案目录".to_owned()));
                        return true;
                    };
                    let downloads = crate::jobs::download::downloads_dir();
                    let dl_cfg = self.config.download.clone();
                    let wake = notify(self.waker.clone());
                    let id_owned = id.to_owned();
                    let (tx, rx) = std::sync::mpsc::channel();
                    let started = std::thread::Builder::new()
                        .name("yima-recipe-pull".into())
                        .spawn(move || {
                            let res = yiime_download::recipes::install_recipe(
                                &id_owned,
                                &schemes_root,
                                downloads.as_deref(),
                                &dl_cfg,
                            )
                            .map_err(|e| describe(&e));
                            let _ = tx.send(res);
                            if let Some(wake) = &wake {
                                wake();
                            }
                        });
                    if started.is_ok() {
                        self.recipe_pulling = Some(id.to_owned());
                        self.recipe_pull_rx = Some(rx);
                        self.notice =
                            Some(("rime-import", format!("正在后台拉取社区方案 {id}，请稍候…")));
                    }
                }
            }
            Message::RestoreRimeBackup => self.restore_rime_backup(),
            Message::ToggleSchemeDictItem(rel) => {
                if let Some(plan) = self.scheme_dict_plan.as_mut()
                    && let Some(item) = plan.items.iter_mut().find(|item| item.rel_path == rel)
                {
                    item.enabled = !item.enabled;
                }
            }
            Message::MoveSchemeDictUp(idx) => {
                if let Some(plan) = self.scheme_dict_plan.as_mut()
                    && idx > 0
                    && idx < plan.items.len()
                {
                    plan.items.swap(idx - 1, idx);
                }
            }
            Message::ToggleSchemeIndependentDict => {
                if let Some(plan) = self.scheme_dict_plan.as_mut() {
                    plan.independent_dict = !plan.independent_dict;
                }
            }
            Message::SaveAndDeploySchemeDicts => self.save_and_deploy_scheme_dicts(),
            Message::ResetSchemeDictsDefault => self.reset_scheme_dicts_default(),
            Message::WriteYongSampleSchemeToml => self.write_yong_sample_scheme_toml(),
            Message::DeployAllBinaries => self.deploy_all_binaries(),
            Message::ImportSemicolon { global } => self.import_semicolon(global),
            Message::RestoreSemicolon { global } => self.restore_semicolon(global),
            Message::ImportSemicolonShortcodesSplit => self.import_semicolon_split_shortcodes(),
            Message::ImportShortcodes => self.import_shortcodes(),
            Message::ShortcodeImportChoice(choice) => self.choose_shortcode_import(choice),
            Message::ManageSingleCodes(id, variant, action) => {
                self.manage_single_codes(&id, variant, action);
            }

            Message::UndoShortcodes => self.undo_shortcodes(),
            Message::ExportPhrases => self.export_phrases(),
            Message::ImportTheme => self.import_theme(),
            Message::ResetThemeDefaults => self.reset_theme_defaults(),
            Message::Studio(msg) => self.handle_studio_message(msg),
            Message::ImportConfig => self.import_config(),
            Message::ExportConfig => self.export_config(),
            Message::ToggleBackupLayer(idx) => {
                if let Some(slot) = self.backup_layers.get_mut(idx) {
                    *slot = !*slot;
                }
            }
            Message::CreateBackupSnapshot => self.create_backup_snapshot(),
            Message::SelectBackupSnapshot(idx) => {
                if idx < self.backup_snapshots.len() {
                    self.backup_selected = idx;
                }
            }
            Message::RestoreBackupSnapshot => self.restore_selected_snapshot(),
            Message::MigrateLegacySchemes => {
                if let Some(schemes) = crate::system::paths::user_dir().map(|d| d.join("schemes")) {
                    let count = yiime_core::migrate_legacy_scheme_files(&schemes).unwrap_or(0);
                    let msg = if count > 0 {
                        self.notify_server_reload();
                        self.refresh_symbol_statuses();
                        self.schemes_dirty = true;
                        tr_args("language.migrate_legacy_ok", &[("count", &count)])
                    } else {
                        tr("language.migrate_legacy_none").to_owned()
                    };
                    self.notice = Some(("migrate-schemes", msg));
                }
            }
            Message::Import(kind) => {
                match self.import.start(
                    kind,
                    self.code_target(),
                    self.window.as_ref(),
                    self.waker.clone(),
                ) {
                    Ok(true) => {
                        self.notice = Some((kind.slot(), tr("common.importing").to_owned()))
                    }
                    Ok(false) => {}
                    Err(error) => self.notice = Some((kind.slot(), error)),
                }
            }
            Message::Remove(kind, stem) => {
                self.menu = None;
                if kind == library::Kind::CodeTable {
                    if let Err(error) = library::remove(kind, &stem) {
                        self.notice = Some((kind.slot(), error));
                    }
                    self.library = Library::scan_for(&self.config);
                } else {
                    self.preview_dictionary_removal(kind, &stem, false);
                }
            }
            Message::ConfirmDictRemoval => {
                if let Some(pending) = self.dictionary_removal.take() {
                    match pending.remove() {
                        Ok(removed) => {
                            if !removed.verified() {
                                self.notice = Some((
                                    "dict-removal",
                                    tr("library.remove_unverified").to_owned(),
                                ));
                            }
                            self.removed_dictionary = Some(removed);
                            self.library = Library::scan_for(&self.config);
                            self.notify_server_reload();
                        }
                        Err(error) => self.notice = Some(("dict-removal", error)),
                    }
                }
            }
            Message::CancelDictRemoval => self.dictionary_removal = None,
            Message::InspectLearnedWords => {
                self.notice = Some(("learned-words", self.learned_word_locations()));
            }
            Message::RestoreRemovedDictionary => {
                if let Some(removed) = self.removed_dictionary.as_ref() {
                    match removed.restore() {
                        Ok(()) => {
                            let count = removed.words().map_or_else(
                                || tr("library.count_unknown").to_owned(),
                                |count| count.to_string(),
                            );
                            self.notice = Some((
                                "dict-removal",
                                tr_args("library.restore_verified", &[("count", &count)]),
                            ));
                            self.removed_dictionary = None;
                            self.library = Library::scan_for(&self.config);
                            self.notify_server_reload();
                        }
                        Err(error) => self.notice = Some(("dict-removal", error)),
                    }
                }
            }
            Message::RebuildSchemeDictionary(source) => {
                if self.scheme_dict_rebuild.is_none()
                    && self
                        .library
                        .scheme_dictionaries
                        .iter()
                        .any(|(listed, _)| *listed == source)
                {
                    let (send, receive) = std::sync::mpsc::channel();
                    let waker = self.waker.clone();
                    let build_dir = crate::system::paths::user_dirs().map(|dirs| {
                        let sid = source
                            .scheme_dir
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or(&source.scheme_name);
                        dirs.scheme_build_dir(sid, &source.scheme_dir)
                    });
                    let started = std::thread::Builder::new()
                        .name("yima-scheme-cache".to_owned())
                        .spawn(move || {
                            let result = match build_dir {
                                Some(dir) => source.rebuild_in(&dir),
                                None => source.rebuild(),
                            }
                            .map_err(|error| error.to_string());
                            let _ = send.send((source.name().to_owned(), result));
                            if let Some(waker) = waker {
                                waker.wake();
                            }
                        });
                    if started.is_ok() {
                        self.scheme_dict_rebuild = Some(receive);
                        self.notice = Some((
                            "scheme_dict",
                            tr("dictionaries.cache_rebuilding").to_owned(),
                        ));
                    }
                }
            }
            Message::ExportDict(stem) => {
                self.menu = None;
                self.export_dict(&stem);
            }
            Message::BlockWord(word, add) => self.change_blocked_word(&word, add),
            Message::ModeKey(key, letter) => {
                let mode = self.config.shortcut.mode.sanitized();
                let (current, other, other_key) = if key == "expression" {
                    (mode.expression, mode.question, "question")
                } else {
                    (mode.question, mode.expression, "expression")
                };
                if letter == other {
                    self.write("shortcut", other_key, current.to_string());
                }
                self.write("shortcut", key, letter.to_string());
            }
            Message::ThemeFilter(filter) => {
                self.theme_filter = filter;
                self.theme_page = 0;
            }
            Message::InputTab(tab) => {
                self.input_tab = tab;
            }
            Message::PageTab(page, idx) => {
                self.page_tabs.insert(page, idx);
            }
            Message::SchemeFilter(filter) => {
                self.scheme_filter = filter;
            }
            Message::SelectSchemeMeta(id) => {
                self.selected_scheme_id = id;
                self.reset_field(FieldId::SchemeDisplayLabel);
                self.reset_field(FieldId::SchemePersonalTags);
            }
            Message::ResetSchemeMeta(id) => {
                let section = format!("scheme_meta.{id}");
                self.write_many([
                    (section.as_str(), "type_override", "auto".into()),
                    (section.as_str(), "display_label", "".into()),
                    (
                        section.as_str(),
                        "personal_tags",
                        toml_edit::Array::new().into(),
                    ),
                    (section.as_str(), "show_type_on_switch", true.into()),
                ]);
                self.reset_field(FieldId::SchemeDisplayLabel);
                self.reset_field(FieldId::SchemePersonalTags);
                self.notice = Some(("scheme_meta", tr("input.meta_reset_done").to_owned()));
            }
            Message::ConfirmSchemeMeta(id) => {
                let section = format!("scheme_meta.{id}");
                self.write(&section, "needs_confirm", false);
                self.notice = Some(("scheme_meta", tr("input.meta_confirmed_done").to_owned()));
            }
            Message::SetSchemeMetaType { id, value } => {
                let section = format!("scheme_meta.{id}");
                self.write(&section, "type_override", value);
            }
            Message::SetSchemeMetaShowType { id, value } => {
                let section = format!("scheme_meta.{id}");
                self.write(&section, "show_type_on_switch", value);
            }
            Message::SetSchemeSubMode(mode_key) => {
                if let Some(id) = self.config.general.code() {
                    let section = format!("code.{id}");
                    self.write(&section, "mode", mode_key);
                    self.refresh_scheme_dict_plan();
                    self.notify_server_reload();
                }
            }
            Message::PreviewPopupIcon => {
                // WBY.5：无副作用预览，不修改真实中英文/方案状态；同步通知运行中的服务端弹真实鼠标旁图标
                yiime_platform::deploy::send_preview_popup_async(false, false);
                let dur_ms = self.config.transient_popup.clamped_icon_duration_ms();
                self.popup_preview = Some((
                    crate::message::PopupPreviewKind::Icon,
                    std::time::Instant::now() + std::time::Duration::from_millis(u64::from(dur_ms)),
                ));
                self.schedule_popup_preview_clear(dur_ms);
                self.notice = Some((
                    "transient_popup",
                    tr("language.popup_preview_icon_sent").to_owned(),
                ));
            }
            Message::PreviewPopupScheme => {
                // WBY.5：无副作用预览，不修改真实中英文/方案状态；同步通知运行中的服务端弹真实方案胶囊
                yiime_platform::deploy::send_preview_popup_async(true, false);
                let dur_ms = self.config.transient_popup.clamped_scheme_duration_ms();
                self.popup_preview = Some((
                    crate::message::PopupPreviewKind::Scheme,
                    std::time::Instant::now() + std::time::Duration::from_millis(u64::from(dur_ms)),
                ));
                self.schedule_popup_preview_clear(dur_ms);
                self.notice = Some((
                    "transient_popup",
                    tr("language.popup_preview_scheme_sent").to_owned(),
                ));
            }
            Message::ToggleNavDrawer => {
                self.nav_drawer_open = !self.nav_drawer_open;
            }
            Message::ResetSettingsWindow => {
                // 写回 0 表示自动跟随系统浅/深色出厂预设（76%/84%），不再锁定固定百分比。
                self.write_many([
                    ("general", "settings_backdrop", "acrylic".into()),
                    ("general", "settings_opacity", 0i64.into()),
                    ("general", "settings_tint", "jade_glass".into()),
                    ("general", "settings_appearance", "system".into()),
                ]);
                self.queue_backdrop_command();
                self.notice = Some((
                    "settings_window",
                    tr("appearance.window_reset_done").to_owned(),
                ));
            }
            Message::ThemeViewMode(mode) => {
                self.theme_view_mode = mode;
                self.theme_page = 0;
            }
            Message::ThemePreview(id) => {
                if id == self.config.general.theme_id() {
                    self.theme_preview_id = None;
                } else {
                    self.theme_preview_id = Some(id);
                }
            }
            Message::ThemePage(page) => {
                self.theme_page = page;
            }
            Message::VocabularyView(_)
            | Message::VocabularyLanguage(_)
            | Message::VocabularyDay(_)
            | Message::VocabularyFilter(_)
            | Message::VocabularySort(_)
            | Message::VocabularyPage(_)
            | Message::VocabularyKnown(..)
            | Message::VocabularyRemove(_)
            | Message::VocabularyClear
            | Message::VocabularyExport(_) => self.vocabulary_message(message),
            Message::EditAuxPreview(index, edit) => self.aux_preview.edit(index, &edit),
            Message::EditDingPreview(index, edit) => self.aux_preview.edit_ding(index, &edit),
            Message::ResetDingPreview(index) => self.aux_preview.reset_ding(index),
            Message::EditSpellingRules(edit) => {
                self.edit_spelling_rules(super::spelling::SpellingKind::Correction, &edit)
            }
            Message::SaveSpellingRules => {
                self.save_spelling_rules(super::spelling::SpellingKind::Correction)
            }
            Message::RestoreSpellingRules => {
                self.restore_spelling_rules(super::spelling::SpellingKind::Correction)
            }
            Message::EnableSpellingRules(enabled) => {
                self.toggle_spelling_rules(super::spelling::SpellingKind::Correction, enabled)
            }
            Message::EditTolerantSpellingRules(edit) => {
                self.edit_spelling_rules(super::spelling::SpellingKind::Tolerant, &edit)
            }
            Message::SaveTolerantSpellingRules => {
                self.save_spelling_rules(super::spelling::SpellingKind::Tolerant)
            }
            Message::RestoreTolerantSpellingRules => {
                self.restore_spelling_rules(super::spelling::SpellingKind::Tolerant)
            }
            Message::EnableTolerantSpellingRules(enabled) => {
                self.toggle_spelling_rules(super::spelling::SpellingKind::Tolerant, enabled)
            }
            Message::ResetAuxPreview(index) => self.aux_preview.reset(index),
            Message::CopyAuxPreview(input) => {
                self.notice = Some((
                    "aux-preview-copy",
                    tr(if bamboo_slip::try_set_clipboard(&input) {
                        "aux_preview.copied"
                    } else {
                        "aux_preview.copy_failed"
                    })
                    .to_owned(),
                ));
            }
            Message::PickPlainAuxPreview => {
                let mut dialog =
                    rfd::FileDialog::new().add_filter("Plain Aux", &["txt", "tsv", "csv", "yaml"]);
                if let Some(parent) = self.window.as_ref() {
                    dialog = dialog.set_parent(parent);
                }
                if let Some(path) = dialog.pick_file() {
                    let is_yaml = path
                        .extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|e| e.eq_ignore_ascii_case("yaml"));
                    self.aux_preview.plain_aux_summary = Some(
                        std::fs::read(&path)
                            .map_err(|e| e.to_string())
                            .and_then(|b| {
                                super::aux_preview::inspect_plain_aux_bytes(&b, is_yaml, None)
                            }),
                    );
                }
            }
            Message::UnifiedTableTab(tab) => {
                self.unified_table_tab = tab.min(1);
                self.notice = None;
            }
            Message::BlockedTableToggle(index) => self.blocked_table.toggle_select(index),
            Message::BlockedTableDeleteSelected => {
                let removed = self.blocked_table.delete_selected();
                if removed > 0 {
                    let words: Vec<String> = self
                        .blocked_table
                        .entries()
                        .iter()
                        .map(|e| e.key.clone())
                        .collect();
                    self.config.dictionaries.blocked = words.clone();
                    self.write_list("dictionaries", "blocked", &words);
                    self.notice = Some(("wave-bw-table", format!("已批量删除 {removed} 条")));
                }
            }
            Message::BlockedTableUndo => {
                if self.blocked_table.undo() {
                    let words: Vec<String> = self
                        .blocked_table
                        .entries()
                        .iter()
                        .map(|e| e.key.clone())
                        .collect();
                    self.config.dictionaries.blocked = words.clone();
                    self.write_list("dictionaries", "blocked", &words);
                    self.notice = Some(("wave-bw-table", "已撤销上次操作".to_owned()));
                }
            }
            Message::BlockedTableImportTsv => {
                let mut dialog = rfd::FileDialog::new().add_filter("TSV", &["tsv", "txt"]);
                if let Some(parent) = self.window.as_ref() {
                    dialog = dialog.set_parent(parent);
                }
                if let Some(path) = dialog.pick_file()
                    && let Ok(text) = std::fs::read_to_string(&path)
                {
                    let added = self.blocked_table.import_tsv(&text);
                    let words: Vec<String> = self
                        .blocked_table
                        .entries()
                        .iter()
                        .map(|e| e.key.clone())
                        .collect();
                    self.config.dictionaries.blocked = words.clone();
                    self.write_list("dictionaries", "blocked", &words);
                    self.notice = Some(("wave-bw-table", format!("已导入 {added} 条")));
                }
            }
            Message::BlockedTableExportTsv => {
                let tsv = if self.unified_table_tab == 1 {
                    let mut out = String::new();
                    for p in &self.config.custom_phrases {
                        out.push_str(&p.code);
                        out.push('\t');
                        out.push_str(&p.text);
                        out.push('\t');
                        out.push_str(&p.weight.to_string());
                        out.push('\n');
                    }
                    out
                } else {
                    self.blocked_table.export_tsv()
                };
                let ok = bamboo_slip::try_set_clipboard(&tsv);
                self.notice = Some((
                    "wave-bw-table",
                    if ok {
                        "已复制 TSV 至剪贴板".to_owned()
                    } else {
                        "导出失败".to_owned()
                    },
                ));
            }
            Message::CopyMarker(symbol) => {
                let feedback = if bamboo_slip::try_set_clipboard(symbol) {
                    crate::i18n::tr_args("candidates.marker_copied", &[("symbol", &symbol)])
                } else {
                    tr("candidates.marker_copy_failed").to_owned()
                };
                self.notice = Some(("marker-copy", feedback));
            }
            Message::Edit(id, edit) => {
                self.dirty_fields.insert(id);
                if id == FieldId::VocabularySearch
                    && let Some(vocabulary) = self.vocabulary.as_mut()
                {
                    vocabulary.page = 0;
                }
                if id == FieldId::ThemeSearch {
                    self.theme_page = 0;
                }
                if let Some(copied) = self
                    .fields
                    .get_mut(&id)
                    .and_then(|field| field.apply(&edit))
                {
                    bamboo_slip::set_clipboard(&copied);
                }
                if id == FieldId::UnifiedTableSearch
                    && let Some(field) = self.fields.get(&id)
                {
                    self.blocked_table.set_query(field.text().to_owned());
                }
            }
            Message::Quit => return false,
            other => match other {
                m @ (Message::ExportSystemWords { .. }
                | Message::OpenRimePunctuation
                | Message::EditRimePunctuation(_)
                | Message::SaveRimePunctuation
                | Message::ChooseRimePunctuation
                | Message::CloseRimePunctuation
                | Message::CheckSymbols
                | Message::RestoreSymbols
                | Message::ImportTips
                | Message::ImportGlossary
                | Message::ImportReverse { .. }) => {
                    let _ = self.handle_import_message(m);
                }
                m @ (Message::CheckUpdate
                | Message::CheckZhiyiUpdate
                | Message::DismissZhiyiUpdate
                | Message::DownloadModel(_)
                | Message::FetchModelIndex
                | Message::FetchDictIndex
                | Message::DownloadDict(_)
                | Message::CheckDualUpdates
                | Message::DictShelf(_)
                | Message::RemoveDownload(_)
                | Message::OpenLink(_)
                | Message::CancelDownload(_)
                | Message::UseModel(_)
                | Message::ToggleDownloadSource
                | Message::ImportOfflineModel
                | Message::ImportOfflineModelDir
                | Message::OpenModelsDir
                | Message::RemoveModel(_)
                | Message::Commit(_)
                | Message::Cancel(_)
                | Message::TestCloud
                | Message::CancelCloudTest
                | Message::ApplyLlmPreset(_, _)
                | Message::PickOctagramDir
                | Message::ClearOctagramDir
                | Message::ToggleOllamaService
                | Message::PullOllamaModel
                | Message::ProbeOllamaInference
                | Message::RefreshOctagramStatus
                | Message::CancelOllamaJob
                | Message::PickOllamaDir
                | Message::ClearOllamaDir) => {
                    let _ = self.handle_download_message(m, remove_armed, dict_remove_armed);
                }
                m => {
                    let _ = self.handle_system_message(m, armed);
                }
            },
        }
        true
    }

    /// 界面语言在侧栏里换了，汉字的地区字形跟着换（繁体中文界面用台湾字形）。
    fn locale(&self) -> Option<&str> {
        Some(yiime_platform::glyph_locale::ui_glyph_locale())
    }

    fn setup(&mut self, text: &mut TextPainter) {
        self.previews.borrow_mut().init_library(text.library());
        let mut table = FamilyTable::new(FamilyList::system());
        self.serif = table.intern(&FamilyList(vec![
            "Songti SC".to_owned(),
            "SimSun".to_owned(),
            "Noto Serif CJK SC".to_owned(),
        ]));
        self.motif_fonts = [
            // 0: 青花瓷 — 秀丽楷书
            table.intern(&FamilyList(vec![
                "STKaiti".to_owned(),
                "KaiTi".to_owned(),
                "Kaiti SC".to_owned(),
                "Noto Serif CJK SC".to_owned(),
            ])),
            // 1: 南竹 — 潇洒行楷
            table.intern(&FamilyList(vec![
                "STXingkai".to_owned(),
                "Xingkai SC".to_owned(),
                "DaYunKaiShu".to_owned(),
                "KaiTi".to_owned(),
            ])),
            // 2: 荷·江南 — 清隽舒体/仿宋
            table.intern(&FamilyList(vec![
                "FZShuTi".to_owned(),
                "STFangsong".to_owned(),
                "FangSong".to_owned(),
                "Songti SC".to_owned(),
            ])),
            // 3: 荷花韵 — 典雅隶书
            table.intern(&FamilyList(vec![
                "LiSu".to_owned(),
                "STLiti".to_owned(),
                "STKaiti".to_owned(),
                "KaiTi".to_owned(),
            ])),
            // 4: 澄青及其他 — 大运楷书
            table.intern(&FamilyList(vec![
                "DaYunKaiShu".to_owned(),
                "STKaiti".to_owned(),
                "KaiTi".to_owned(),
                "Noto Serif CJK SC".to_owned(),
            ])),
        ];
        text.use_families(&Arc::new(table));
    }

    /// 窗口起来、拿到叫醒的句柄时取一次词库与模型清单：进「词库」「实验功能」页时多半已经取好了。
    /// 有上次缓存的清单就先按它补下升级前开着的词库。
    fn set_waker(&mut self, waker: Waker) {
        self.dict_index
            .start_with(notify(Some(waker.clone())), self.config.download.clone());
        self.model_index
            .start_with(notify(Some(waker.clone())), self.config.download.clone());
        if self.dirty_deploy_rx.is_none()
            && let Some(u) = crate::system::paths::user_dirs()
        {
            let cfg_clone = self.config.clone();
            let wake_cb = waker.clone();
            let (tx, rx) = std::sync::mpsc::channel();
            let _ = std::thread::Builder::new()
                .name("yiime-settings-dirty-check".to_owned())
                .spawn(move || {
                    let items = yiime_platform::deploy::check_dirty_for(&u, &cfg_clone).dirty_items;
                    let _ = tx.send(items);
                    wake_cb.wake();
                });
            self.dirty_deploy_rx = Some(rx);
        }
        self.waker = Some(waker);
        self.restore_next();
    }

    fn set_window(&mut self, window: ParentWindow) {
        self.window = Some(window);
    }

    fn wake(&mut self) -> bool {
        self.handle_wake()
    }

    fn set_system_dark(&mut self, dark: bool) {
        if self.system_dark != dark {
            self.system_dark = dark;
            self.queue_backdrop_command();
        }
    }

    fn take_window_command(&mut self) -> Option<bamboo_slip::WindowCommand> {
        self.pending_window_command.take()
    }

    /// 切回设置窗口时仅在输入页立即重扫方案，其余页面置脏标记延迟至切回输入页再扫，避免焦点切换卡顿。
    fn set_active(&mut self, active: bool) {
        if active {
            if self.page == crate::page_id::PageId::Input {
                self.library.rescan_schemes_for(&self.config);
            } else {
                self.schemes_dirty = true;
            }
        }
    }

    fn spotlight(&self) -> Option<Key> {
        self.search.spotlight.map(|(key, _)| key)
    }

    fn spotlight_revision(&self) -> u64 {
        self.search.spotlight_revision
    }
}
