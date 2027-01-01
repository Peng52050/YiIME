//! 配置热加载：空闲时看 `config.toml` 的 mtime，改了就重读并应用（与 macOS 壳对齐）。
//! 便宜的设置无条件重设；云联想 / 释义表按配置变化重建，附加词库也检查文件增删与更新。热加载状态在 [`ConfigReload`]。

mod scheme_sources;
pub(in crate::dispatch) use scheme_sources::{PreparedSources, SchemeSources};
mod models;
mod state;
mod wave_bw;

#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant, SystemTime};
use yiime_render::ThemeLibrary;

use yiime_core::{Engine, Language, NoTranslator};
use yiime_platform::Config;
use yiime_predict::{API_USAGE_FILE, CloudServices, PredictConfig};

pub(super) use self::state::ConfigReload;
pub use self::state::DataDirs;

/// 看配置文件 mtime 的最短间隔；运行期零目录轮询，外部资源改动走 `ReloadBinaries` IPC 触发。
pub(super) const CONFIG_POLL_INTERVAL: Duration = Duration::from_secs(3);

/// 检查更新的结果文件名，在用户数据目录下（见 `yiime-update::UpdateState`）。
const UPDATE_STATE_FILE: &str = "update.json";
use super::{Router, RouterConfig};
use crate::assembly;

fn mtime(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path)
        .and_then(|meta| meta.modified())
        .ok()
}

fn file_stamp(path: &Path) -> (Option<SystemTime>, u64) {
    std::fs::metadata(path).map_or((None, 0), |m| (m.modified().ok(), m.len()))
}
fn symbol_assets_stamp(schemes_dir: &Path, primary: &str, secondary: Option<&str>) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let dirs = [
        Some(schemes_dir.to_path_buf()),
        Some(schemes_dir.join("public")),
        Some(schemes_dir.join(primary)),
        Some(schemes_dir.join(primary).join("build")),
        secondary.map(|s| schemes_dir.join(s)),
        secondary.map(|s| schemes_dir.join(s).join("build")),
    ];
    for dir in dirs.into_iter().flatten() {
        if let Ok(entries) = std::fs::read_dir(dir) {
            let mut items: Vec<_> = entries
                .flatten()
                .filter_map(|e| {
                    let p = e.path();
                    matches!(
                        p.extension().and_then(|x| x.to_str()).unwrap_or(""),
                        "yisym" | "ymsym" | "yaml" | "yml" | "txt"
                    )
                    .then(|| {
                        let m = e.metadata().ok();
                        (
                            p.file_name().map(|n| n.to_os_string()),
                            m.as_ref().and_then(|x| x.modified().ok()),
                            m.map_or(0, |x| x.len()),
                        )
                    })
                })
                .collect();
            items.sort();
            items.hash(&mut h);
        }
    }
    h.finish()
}

/// 按 `[predict]` 接云联想与释义兜底；关着或缺密钥就退回本地实现。启动与热加载共用。
pub fn attach_cloud(engine: &mut Engine, predict: &PredictConfig, usage_path: Option<PathBuf>) {
    CloudServices::load(predict, usage_path).install(engine);
}

/// 学习语言变了就换释义表：关是不翻译；换语言重装随包 + 个人释义表，没有这门语言的表或装不上就保持原样。
/// 换成功（或关掉）返回 true。
fn swap_translator(
    engine: &mut Engine,
    language: Option<Language>,
    root: &Path,
    dirs: &DataDirs,
) -> bool {
    let Some(language) = language else {
        engine.set_translator(Box::new(NoTranslator));
        tracing::info!("学习语言已关，不显示译文");
        return true;
    };
    let Some(path) = assembly::glossary_file(root, dirs.downloads().as_deref(), language) else {
        tracing::warn!(
            language = language.code(),
            "没有这门语言的释义表，学习语言不变"
        );
        return false;
    };
    match assembly::load_glossary(language, &path, dirs.learning().as_deref()) {
        Ok(glossary) => {
            tracing::info!(language = language.code(), "释义表已切换");
            engine.set_translator(Box::new(glossary));
            true
        }
        Err(error) => {
            tracing::warn!(%error, "释义表加载失败，学习语言不变");
            false
        }
    }
}

impl Router {
    /// 检查更新查到了要提示的新版本（开关关着、本地开发包都不算）。
    pub(super) fn update_available(&self) -> bool {
        self.reload.as_ref().is_some_and(|reload| {
            reload
                .updates
                .as_ref()
                .is_some_and(|updates| updates.available(&reload.update).is_some())
        })
    }

    /// `config.toml` 路径；没开热加载（测试）时为 `None`。
    pub(super) fn config_path(&self) -> Option<&Path> {
        self.reload
            .as_ref()
            .map(|reload| reload.config_path.as_path())
    }

    /// 开启热加载：记下路径与当前已应用的 predict / dictionaries / aux_code / 学习语言，
    /// 以及启动用的那批数据目录。目录必须与启动同款语义（`dicts/` / `codes/`），
    /// 热加载才找得到文件。
    pub fn watch_config(
        &mut self,
        config: &Config,
        config_path: PathBuf,
        root: PathBuf,
        dirs: DataDirs,
    ) {
        let last_mtime = mtime(&config_path);
        let dictionary_files = dirs.dict_snapshot();
        let glossary_files = dirs.glossary_snapshot();
        let updates = dirs.user.as_ref().map(|user| {
            yiime_update::Checker::new(
                user.cache().join(UPDATE_STATE_FILE),
                env!("CARGO_PKG_VERSION"),
            )
        });
        let shortcode_scopes = config.resolved_scopes();
        let shortcode_scope = shortcode_scopes.primary.clone();
        let shortcode_stamp = dirs.user.as_ref().and_then(|user| {
            yiime_core::ShortcodeTable::source_stamp(
                &user.custom().join("schemes"),
                &shortcode_scope,
            )
            .ok()
            .flatten()
        });
        let shortcode_secondary_stamp = dirs.user.as_ref().and_then(|user| {
            shortcode_scopes.secondary.as_deref().and_then(|sec| {
                yiime_core::ShortcodeTable::source_stamp(&user.custom().join("schemes"), sec)
                    .ok()
                    .flatten()
            })
        });
        let tips_stamp = dirs.user.as_ref().map_or(0, |u| {
            yiime_core::TipsTable::dir_stamp(&u.root().join("schemes"))
        });
        if self.profile_stats.is_none()
            && let Some(user) = &dirs.user
        {
            let path = user.root().join("profile_stats.json");
            let store = yiime_platform::profile_stats::ProfileStatsStore::load(&path);
            self.profile_stats = Some((path, store, false));
        }
        if let Some(user) = &dirs.user {
            let report = yiime_platform::deploy::check_dirty_for(user, config);
            if report.is_dirty() {
                tracing::warn!(
                    items = ?report.dirty_items,
                    "检测到词库、方案或符号源文件比当前二进制缓存更新，请打开设置点击「立即重新部署」或运行 YiIME.exe --deploy"
                );
            }
        }
        self.reload = Some(ConfigReload {
            config_path,
            last_check: Instant::now(),
            root,
            dirs,
            punctuation_watcher: Default::default(),
            symbol_recompiler: Default::default(),
            shortcode_scope,
            shortcode_stamp,
            shortcode_secondary_stamp,
            last_mtime,
            applied_predict: config.predict.clone(),
            applied_dictionaries: config.dictionaries.clone(),
            applied_aux_code: config.aux_code.clone(),
            applied_reverse_lookup: config.reverse_lookup.clone(),
            applied_scheme_id: yiime_platform::PrimarySchemeId::from_axes(
                &config.general.scheme,
                &config.general.code,
            )
            .canonical_key(),
            applied_schemes_dir: config.general.schemes_dir.trim().to_owned(),
            dict_reload_gen: 0,
            pending_dicts_rx: None,
            pending_scheme_compile_gen: 0,
            pending_scheme_compile_independent: false,
            pending_scheme_compile_rx: None,
            base_dict_path: None,
            base_dict_stamp: None,
            last_dict_reload_error: None,
            english_assets: (None, None, Vec::new()),
            english_assets_stamp: Vec::new(),
            applied_static_lm: config.model.normalized_static_lm().to_owned(),
            applied_octagram_dir: config.model.octagram_dir.trim().to_owned(),
            dictionary_files,
            glossary_files,
            applied_language: assembly::learning_language(config),
            update: config.update.clone(),
            updates,
            webdav: config.webdav.clone(),
            last_webdav_sync: Instant::now(),
            webdav_busy: Arc::new(AtomicBool::new(false)),
            scheme_dicts_active: config.general.custom_shuangpin().is_some(),
            independent_scheme_dict: false,
            pending_binary_reload: false,
            pending_force_config: false,
            scheme_sources: SchemeSources::default(),
            applied_scheme_config: config.clone(),
            tips_stamp,
            last_symbol_scope_key: String::new(),
            last_symbol_dir_stamp: 0,
            #[cfg(test)]
            dict_reload_count: 0,
        });
    }

    /// 空闲时调；仅轻量检查单个 `config.toml` mtime（运行期零目录轮询与后台哈希线程），
    /// 外部词库/方案/符号变更由设置页「立即重新部署」或 `YiIME.exe --deploy` 通过 IPC 主动通知重载。
    pub fn poll_config_reload(&mut self) {
        let Some(reload) = &mut self.reload else {
            return;
        };
        // 组句过程中不做配置重装，避免输入中断卡顿。
        if !self.engine.composition().is_empty() {
            return;
        }
        // 非阻塞先排空已完成的后台词库与方案重编接收端，不受 3s config.toml 轮询节流拖慢。
        if let Some(dicts) = reload.poll_loaded_dicts() {
            self.engine.replace_user_and_domain_dictionaries(dicts);
        }
        let compiled_ready = if let Some(rx) = reload.pending_scheme_compile_rx.as_ref() {
            match rx.try_recv() {
                Ok(triple) => {
                    reload.pending_scheme_compile_rx = None;
                    let expected_gen = reload.pending_scheme_compile_gen;
                    let expected_id = reload.applied_scheme_id.as_str();
                    if triple.0 == expected_gen && triple.1 == expected_id {
                        Some(triple)
                    } else {
                        tracing::info!(
                            got_gen = triple.0,
                            expected_gen,
                            got_scheme = %triple.1,
                            expected_scheme = %expected_id,
                            "丢弃已过期的后台方案重编产物"
                        );
                        None
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => None,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    reload.pending_scheme_compile_rx = None;
                    None
                }
            }
        } else {
            None
        };
        if let Some((_, scheme_id, build_dir)) = compiled_ready
            && let Some(lex_path) =
                yiime_platform::scheme_dict_cache::rime_tree::resolve_active_lexicon(&build_dir)
            && let Ok(dict) = yiime_dictionary::Dictionary::open_qj(&lex_path)
        {
            let old_lex_names = |p: &std::path::Path| {
                p.file_name().and_then(|n| n.to_str()).is_some_and(|name| {
                    name == yiime_platform::scheme_dict_cache::rime_tree::COMPILED_LEXICON_FILE
                        || (name.starts_with("lexicon-") && name.ends_with(".yi"))
                })
            };
            let existing_tail_paths: Vec<PathBuf> = self
                .active_scheme_lexicon_paths
                .iter()
                .filter(|p| !old_lex_names(p) && p != &&lex_path)
                .cloned()
                .collect();
            let mut next_dicts = vec![dict];
            let mut next_paths = vec![lex_path.clone()];
            let mut all_ok = true;
            for extra in &existing_tail_paths {
                match yiime_dictionary::Dictionary::open_qj(extra) {
                    Ok(extra_dict) => {
                        next_dicts.push(extra_dict);
                        next_paths.push(extra.clone());
                    }
                    Err(err) => {
                        all_ok = false;
                        tracing::warn!(path = %extra.display(), %err, "保留附加词库重开失败，取消覆盖");
                        break;
                    }
                }
            }
            if all_ok {
                self.scheme_dict_lru
                    .retain(|(paths, _)| !paths.iter().any(|p| p == &lex_path));
                self.scheme_dict_stamps
                    .retain(|paths, _| !paths.iter().any(|p| p == &lex_path));
                self.engine.replace_scheme_dictionaries(next_dicts);
                self.active_scheme_lexicon_paths = next_paths;
                // F-03: 异步冷编译完成回挂时同步恢复 `general_masked` 与 `scheme_dicts_active`。
                if let Some(reload) = &mut self.reload {
                    let ind = reload.pending_scheme_compile_independent;
                    reload.scheme_dicts_active = true;
                    reload.independent_scheme_dict = ind;
                    self.engine.set_general_masked(ind);
                }
                tracing::info!(
                    scheme = %scheme_id,
                    lexicon = %lex_path.display(),
                    tables = self.active_scheme_lexicon_paths.len(),
                    "后台代际方案词库已按完整清单原子切换"
                );
            }
        }
        let Some(reload) = &mut self.reload else {
            return;
        };
        if reload.last_check.elapsed() < CONFIG_POLL_INTERVAL {
            return;
        }
        reload.last_check = Instant::now();
        // 若组字期间收到了延迟的 `ReloadBinaries` IPC，在空闲瞬间保留强制标志补执行一次（`WBR.3`）。
        if reload.pending_binary_reload {
            reload.pending_binary_reload = false;
            let force = std::mem::take(&mut reload.pending_force_config);
            let _ = self.reload_all_binaries(force);
            return;
        }
        if let Some(updates) = &reload.updates {
            updates.poll(&reload.update);
        }
        // 可选后台定时 WebDAV 双向同步（非阻塞后台线程，防重入）
        if reload.webdav.auto_sync
            && reload.webdav.is_configured()
            && reload.last_webdav_sync.elapsed()
                >= Duration::from_secs(u64::from(reload.webdav.effective_interval_minutes()) * 60)
            && !reload.webdav_busy.swap(true, Ordering::AcqRel)
        {
            reload.last_webdav_sync = Instant::now();
            if let Some(user_dir) = reload.dirs.user.as_ref().map(|u| u.root().to_path_buf()) {
                // 4844aaf F：凭据读取也放进后台同步线程，彻底移出按键/Router 处理路径；任何路径都确保释放 webdav_busy。
                let url = reload.webdav.url.clone();
                let username = reload.webdav.username.clone();
                let busy = Arc::clone(&reload.webdav_busy);
                let spawned = std::thread::Builder::new()
                    .name("yiime-webdav-sync".to_owned())
                    .spawn(move || {
                        let outcome =
                            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                                let Some(password) =
                                    yiime_platform::load_webdav_password(&user_dir)
                                else {
                                    return Ok("WebDAV 定时同步跳过：未保存密码凭据".to_owned());
                                };
                                let creds = yiime_download::webdav::WebDavCredentials {
                                    url,
                                    username,
                                    password,
                                };
                                yiime_download::webdav::run(
                                    yiime_download::webdav::WebDavAction::Sync,
                                    &creds,
                                    &user_dir,
                                )
                            }));
                        match outcome {
                            Ok(Ok(msg)) => tracing::info!("{msg}"),
                            Ok(Err(err)) => tracing::warn!("WebDAV 定时同步失败：{err}"),
                            Err(_) => tracing::warn!("WebDAV 定时同步线程异常退出，已释放同步锁"),
                        }
                        busy.store(false, Ordering::Release);
                    });
                if spawned.is_err() {
                    reload.webdav_busy.store(false, Ordering::Release);
                    tracing::warn!("WebDAV 定时同步线程启动失败，已释放同步锁");
                }
            } else {
                reload.webdav_busy.store(false, Ordering::Release);
            }
        }
        let Some(reload) = &mut self.reload else {
            return;
        };
        let (observed_mtime, config_changed) = {
            let current = mtime(&reload.config_path);
            let changed = current != reload.last_mtime;
            (current, changed)
        };
        let path = reload.config_path.clone();
        if !config_changed {
            return;
        }
        match Config::load(&path) {
            Ok(config) => {
                // WBD.8 / F-08: 仅在 apply_config_checked 成功后才提交 last_mtime 与简码/符号戳。
                if let Err(error) = self.apply_config_checked(&config) {
                    tracing::error!(%error, "配置热加载应用失败，保持原配置与时间戳待重试");
                    return;
                }
                if let Some(reload) = &mut self.reload {
                    reload.last_mtime = observed_mtime;
                    let eff = config.effective_for_active_scheme();
                    let scopes = eff.resolved_scopes();
                    let scope = scopes.primary;
                    let (next_stamp, next_sec_stamp) = match reload.dirs.user.as_ref() {
                        Some(user) => {
                            let schemes_dir = user.custom().join("schemes");
                            let p = yiime_core::ShortcodeTable::source_stamp(&schemes_dir, &scope)
                                .ok()
                                .flatten();
                            let s = scopes.secondary.as_deref().and_then(|sec| {
                                yiime_core::ShortcodeTable::source_stamp(&schemes_dir, sec)
                                    .ok()
                                    .flatten()
                            });
                            (p, s)
                        }
                        None => (None, None),
                    };
                    if reload.shortcode_scope != scope
                        || reload.shortcode_stamp != next_stamp
                        || reload.shortcode_secondary_stamp != next_sec_stamp
                    {
                        if let Some(user) = &reload.dirs.user {
                            let schemes_dir = user.root().join("schemes");
                            eff.apply_shortcodes(&mut self.engine, &user.custom());
                            self.engine.apply_prepared_symbol_guide(
                                yiime_core::PreparedSymbolGuide::load_for_scopes(
                                    &schemes_dir,
                                    &scope,
                                    scopes.secondary.as_deref(),
                                ),
                            );
                            self.engine
                                .reload_semicolon_phrases_dir(&schemes_dir, &scope);
                        } else {
                            self.engine.apply_prepared_symbol_guide(
                                yiime_core::PreparedSymbolGuide::builtin(),
                            );
                        }
                    }
                    reload.shortcode_scope = scope;
                    reload.shortcode_stamp = next_stamp;
                    reload.shortcode_secondary_stamp = next_sec_stamp;
                }
                tracing::info!("配置已热加载");
            }
            Err(error) => tracing::error!(%error, "配置热加载解析失败，保持原配置"),
        }
    }

    pub(super) fn reload_all_binaries(&mut self, force_config: bool) -> Result<(), String> {
        self.reload_all_binaries_status(force_config).map(|_| ())
    }

    pub(super) fn reload_all_binaries_status(
        &mut self,
        force_config: bool,
    ) -> Result<yiime_platform::protocol::ReloadState, String> {
        let Some(reload) = &mut self.reload else {
            return Err("config reload watcher is not initialized".to_owned());
        };
        if !self.engine.composition().is_empty() {
            reload.pending_binary_reload = true;
            reload.pending_force_config |= force_config;
            tracing::debug!(force_config, "组字进行中，延后执行二进制资源热重载");
            return Ok(yiime_platform::protocol::ReloadState::Deferred);
        }
        let (loaded_config, config_err) = reload.load_config_for_ipc_reload(force_config);
        let effective_config = loaded_config
            .clone()
            .unwrap_or_else(|| reload.applied_scheme_config.clone());

        let files = reload.dirs.dict_snapshot();
        if files != reload.dictionary_files {
            self.engine
                .replace_user_and_domain_dictionaries(reload.load_dictionaries());
            reload.dictionary_files = files;
        }
        // WBR.3 / D07: 仅在基础单字底座成功打开后推进 stamp，失败保持旧表待重试。
        let next_base_stamp = reload.base_dict_path.as_deref().map(file_stamp);
        if let Some(base_path) = reload.base_dict_path.as_deref()
            && next_base_stamp != reload.base_dict_stamp
        {
            match yiime_dictionary::Dictionary::open_qj(base_path) {
                Ok(dict) => {
                    reload.base_dict_stamp = next_base_stamp;
                    reload.last_dict_reload_error = None;
                    self.engine.replace_base_dictionary(dict);
                    tracing::info!(path = %base_path.display(), "基础单字底座已热替换");
                }
                Err(err) => {
                    reload.last_dict_reload_error = Some(format!("base dict reload failed: {err}"));
                    tracing::warn!(path = %base_path.display(), %err, "基础单字底座热替换失败，保持旧表待重试");
                }
            }
        }
        let eng_stamp: Vec<_> = reload
            .english_assets
            .0
            .iter()
            .chain(reload.english_assets.1.iter())
            .chain(reload.english_assets.2.iter())
            .map(|p| {
                let (m, l) = file_stamp(p);
                (p.clone(), m, l)
            })
            .collect();
        if !eng_stamp.is_empty() && eng_stamp != reload.english_assets_stamp {
            let eng_path = reload.english_assets.0.as_deref();
            let eng = eng_path
                .map(yiime_format::upgrade_legacy_auto)
                .and_then(|p| yiime_dictionary::WordList::from_path(&p).ok());
            if eng_path.is_some_and(Path::exists) && eng.is_none() {
                tracing::warn!("英文词表热替换失败，保持旧表待重试");
            } else {
                reload.english_assets_stamp = eng_stamp;
                let ipa = reload
                    .english_assets
                    .1
                    .as_deref()
                    .map(yiime_format::upgrade_legacy_auto)
                    .map(|p| yiime_platform::pronunciations::load_english_pronunciations(&p));
                let emoji = assembly::load_emoji(&reload.english_assets.2);
                self.engine.set_english_assets(eng, ipa.flatten(), emoji);
                tracing::info!("英文词表/音标/emoji 资源已热替换");
            }
        }
        self.scheme_dict_lru.clear();
        self.scheme_dict_stamps.clear();
        self.active_scheme_lexicon_paths.clear();
        reload.pending_scheme_compile_gen = reload.pending_scheme_compile_gen.wrapping_add(1);
        reload.pending_scheme_compile_rx = None;
        let glossaries = reload.dirs.glossary_snapshot();
        if glossaries != reload.glossary_files {
            reload.glossary_files = glossaries;
            self.reload_glossaries();
        }
        if let Some(dir) = yiime_platform::dirs::themes_dir() {
            let stamp = ThemeLibrary::stamp(&dir);
            if stamp != self.config.themes_stamp {
                self.config.themes_stamp = stamp;
                self.candidates.configure(self.config.render_settings());
            }
        }
        self.reload_model_if_files_changed();
        self.reload_static_language_models(&effective_config);
        let mut reloaded_punctuation = None;
        if let Some(reload) = &mut self.reload
            && let Some(user) = &reload.dirs.user
        {
            let schemes_dir = user.root().join("schemes");
            match reload.punctuation_watcher.refresh(&schemes_dir) {
                Ok(Some(punct)) => reloaded_punctuation = Some(punct),
                Ok(None) => {}
                Err(err) => tracing::warn!(%err, "标点 YAML 热重载失败，保持原规则"),
            }
        }
        if let Some(punct) = reloaded_punctuation {
            self.engine.apply_rime_punctuation_file(punct);
        }
        if let Some(reload) = &mut self.reload
            && let Some(user) = &reload.dirs.user
        {
            let eff = effective_config.effective_for_active_scheme();
            let scopes = eff.resolved_scopes();
            let schemes_dir = user.root().join("schemes");
            let sym_changed = reload
                .symbol_recompiler
                .refresh_for_scheme(&schemes_dir, &scopes.primary)
                .unwrap_or_else(|err| {
                    tracing::debug!(%err, scope = %scopes.primary, "符号 YAML 后台重编译跳过");
                    false
                });
            let (next_sc, next_sec_sc) = {
                let cdir = user.custom().join("schemes");
                let p = yiime_core::ShortcodeTable::source_stamp(&cdir, &scopes.primary)
                    .ok()
                    .flatten();
                let s = scopes.secondary.as_deref().and_then(|sec| {
                    yiime_core::ShortcodeTable::source_stamp(&cdir, sec)
                        .ok()
                        .flatten()
                });
                (p, s)
            };
            if reload.shortcode_scope != scopes.primary
                || reload.shortcode_stamp != next_sc
                || reload.shortcode_secondary_stamp != next_sec_sc
            {
                eff.apply_shortcodes(&mut self.engine, &user.custom());
                reload.shortcode_scope = scopes.primary.clone();
                reload.shortcode_stamp = next_sc;
                reload.shortcode_secondary_stamp = next_sec_sc;
            }
            let scope_key = format!(
                "{}|{}",
                scopes.primary,
                scopes.secondary.as_deref().unwrap_or("")
            );
            let sym_stamp =
                symbol_assets_stamp(&schemes_dir, &scopes.primary, scopes.secondary.as_deref());
            if sym_changed
                || scope_key != reload.last_symbol_scope_key
                || sym_stamp != reload.last_symbol_dir_stamp
            {
                reload.last_symbol_scope_key = scope_key;
                reload.last_symbol_dir_stamp = sym_stamp;
                self.engine
                    .reload_semicolon_phrases_dir(&schemes_dir, &scopes.primary);
                self.engine.apply_prepared_symbol_guide(
                    yiime_core::PreparedSymbolGuide::load_for_scopes(
                        &schemes_dir,
                        &scopes.primary,
                        scopes.secondary.as_deref(),
                    ),
                );
            }
            let next_tips_stamp = yiime_core::TipsTable::dir_stamp(&schemes_dir);
            if next_tips_stamp != reload.tips_stamp {
                reload.tips_stamp = next_tips_stamp;
                self.engine.reload_tips_dir(&schemes_dir);
            }
        }
        // WCK.1 (F-01): 只要配置校验成功就强制 reload_aux=true 刷新 Rime 方案词库与辅码；
        // 配置解析/应用失败时保留旧辅码与旧方案，不无条件覆写。
        let mut scheme_err = loaded_config
            .as_ref()
            .and_then(|c| self.apply_config_checked(c).err());
        let eff_config = effective_config.effective_for_active_scheme();
        if scheme_err.is_none() {
            self.reload_aux_codes(&eff_config);
            scheme_err = self.reload_schemes_checked(&eff_config).err();
        }
        if scheme_err.is_none() {
            self.activate_scheme_pipeline(&eff_config, None, None, true, true);
        }
        tracing::info!("已按 IPC 指令完成全部二进制资源热重载");
        let dict_err = self
            .reload
            .as_ref()
            .and_then(|r| r.last_dict_reload_error.clone());
        config_err
            .or(scheme_err)
            .or(dict_err)
            .map_or(Ok(yiime_platform::protocol::ReloadState::Applied), Err)
    }

    /// 登记单字底座与英文/音标/emoji 资产路径供 `ReloadBinaries` 热替换（`WAX.6`）。
    pub fn set_hot_asset_paths(
        &mut self,
        base_dict: Option<PathBuf>,
        english: Option<PathBuf>,
        english_ipa: Option<PathBuf>,
        emoji: Vec<PathBuf>,
    ) {
        if let Some(reload) = &mut self.reload {
            reload.base_dict_stamp = base_dict.as_deref().map(file_stamp);
            reload.base_dict_path = base_dict;
            let mut stamp = Vec::new();
            for p in english.iter().chain(english_ipa.iter()).chain(emoji.iter()) {
                let (m, l) = file_stamp(p);
                stamp.push((p.clone(), m, l));
            }
            reload.english_assets = (english, english_ipa, emoji);
            reload.english_assets_stamp = stamp;
        }
    }

    /// 下载的释义表变了：英→中表重装；学习语言按当前配置重新换一次表（之前缺表没换成的这次能换上）。
    fn reload_glossaries(&mut self) {
        let Some(reload) = &mut self.reload else {
            return;
        };
        let downloads = reload.dirs.downloads();
        let config = Config::load(&reload.config_path).ok();
        let zh_enabled = config
            .as_ref()
            .is_none_or(|c| c.dictionaries.is_glossary_enabled("glossary-zh"));
        // 下载的删了、又没随包的、或被用户开关关掉的：英文候选右侧留空
        let english = if zh_enabled {
            assembly::glossary_file(&reload.root, downloads.as_deref(), Language::Chinese)
                .and_then(|path| assembly::load_english_glossary(&path))
        } else {
            None
        };
        match english {
            Some(glossary) => self.engine.set_english_translator(Box::new(glossary)),
            None => self.engine.set_english_translator(Box::new(NoTranslator)),
        }
        let language = config.as_ref().map_or(reload.applied_language, |c| {
            assembly::learning_language(c).filter(|lang| {
                c.dictionaries
                    .is_glossary_enabled(&format!("glossary-{}", lang.code()))
            })
        });
        if swap_translator(&mut self.engine, language, &reload.root, &reload.dirs) {
            reload.applied_language = language;
        }
    }
}

/// 启动与热加载共用的引擎参数装配入口；确保两者设置项始终一一对应。
pub fn apply_engine_settings(engine: &mut Engine, config: &Config) {
    engine.set_rime_punctuation(&config.general.rime_punctuation);
    engine.set_fuzzy(config.fuzzy.clone());
    if let Err(error) = engine.set_custom_phrases(config.custom_phrases.clone()) {
        tracing::warn!(%error, "自定义短语配置未应用，保持原短语");
    }
    engine.set_traditional(config.general.traditional());
    engine.set_learning(config.general.learning);
    engine.set_auto_frequency(config.general.auto_frequency);
    engine.set_sentence_input(config.general.sentence_input);
    engine.set_auto_phrase(config.auto_phrase.enabled, config.auto_phrase.max_chars);
    engine.set_mode_keys(config.shortcut.mode);
    engine.set_aux_mode(config.general.aux_code_mode());
    let aux_key = config.effective_aux_code_key();
    engine.set_aux_code_key(aux_key, config.general.page_keys());
    engine.set_aux_gather_key(
        config.general.aux_code_gather_key(),
        config.general.page_keys(),
    );
    engine.set_aux_keep_empty(config.general.aux_code_keep_empty);
    engine.set_aux_enabled(config.aux_code.enabled);
    engine.set_phrase_aux_enabled(config.general.phrase_aux_enabled);
    engine.set_aux_alphabet(&config.aux_code.alphabet);
    engine.set_aux_show(config.general.aux_code_show);
    engine.set_aux_weighting(config.general.aux_code_weighting);
    engine.set_show_tones(config.general.show_tones);
    engine.set_u_mode_stroke_hint(config.general.u_mode_stroke_hint);
    engine.set_v_mode_clipboard_cb(config.general.v_mode_clipboard_cb);
    engine.set_calendar_shortcuts_first(config.general.calendar_shortcuts_first);
    engine.set_chinese_first(config.general.chinese_first);
    engine.set_spelling_correction(config.general.spelling_correction);
    yiime_platform::apply_spelling_rules(engine, config);
    engine.set_zero_initial_abbreviation(config.general.zero_initial_abbreviation);
    engine.set_emoji_limit(usize::from(config.general.emoji.get()));
    engine.set_kaomoji_limit(usize::from(config.general.kaomoji.get()));
    engine.set_symbol_limit(usize::from(config.general.symbols.get()));
    engine.set_english_in_chinese(config.general.english_in_chinese);
    engine.set_show_english_pronunciation(config.general.show_english_pronunciation);
    engine.set_english_max_in_chinese(config.general.english_max_in_chinese());
    engine.set_english_min_position(config.general.english_min_position());
    engine.set_shift_letter_compose(config.general.shift_letter.compose());
    engine.set_auto_space(config.general.auto_space);
    engine.set_english_punct_after_alnum(config.general.english_punct_after_alnum);
    engine.set_half_width_symbols(&config.general.half_width_symbols);
    engine.set_letter_guide_runv(config.general.letter_guide_runv);
    engine.set_letter_guide_runv_keys(&config.general.letter_guide_runv_keys);
    engine.set_symbol_guide_key(config.general.symbol_guide_key());
    engine.set_page_size(config.general.page_size());
    engine.set_stats_enabled(config.general.stats_enabled);
    let mode = config.general.effective_shuangpin_display_mode();
    engine.set_shuangpin_display_mode(mode);
    engine.set_shuangpin_raw_preedit(mode == yiime_core::ShuangpinDisplayMode::Raw);
    engine.set_shuangpin_raw_window(
        mode == yiime_core::ShuangpinDisplayMode::Raw
            || (mode == yiime_core::ShuangpinDisplayMode::Expanded
                && config.general.shuangpin_raw_window),
    );
    engine.set_shuangpin_full_pinyin(config.general.shuangpin_full_pinyin);
    engine.set_hold_selections(config.general.hold_selections);
    engine.set_delimiter_single_char_first(config.general.delimiter_single_char_first_mode());
    engine.set_auto_word_mode(config.general.auto_word_mode_value());
    engine.set_user_word_code_rule(config.general.user_word_code_rule_value());
    engine.set_user_word_priority_top(config.super_comment.priority_top());
    engine.set_shortcode_priority_mode(config.shortcode_priority_mode().to_core());
    engine.set_tips_enabled(config.super_tips.enabled);
    engine.set_reverse_settings(config.reverse_lookup.to_core_settings());
    engine.set_pair_punctuation(
        config.general.pair_punctuation,
        config.general.english_pair_punctuation,
    );
    let (pair_disabled, pair_custom) = config.general.parse_pair_rules();
    engine.set_pair_rules(pair_disabled, pair_custom);
    engine.set_context_memory(config.model.context_memory_seconds);
    engine.set_scene_global_fallback(config.model.scene_global_fallback);
    // FP02: 将用户配置的 shape_mix_tier 真实同步到内核（Auto 沿用兼容守卫 Off）。
    engine.set_shape_mix_tier(
        config
            .general
            .shape_mix_tier
            .to_core()
            .unwrap_or(yiime_core::ShapeMixTier::Off),
    );
    wave_bw::apply_wave_bw(engine, &config.wave_bw);
}

impl Router {
    pub(super) fn apply_config_checked(&mut self, raw_config: &Config) -> Result<(), String> {
        let eff_config = raw_config.effective_for_active_scheme();
        let config = &eff_config;
        crate::clipboard_process::sync(config.clipboard.enabled);
        let scheme_res = self.reload_schemes_checked(config);
        if let Err(ref error) = scheme_res {
            tracing::warn!(%error, "热加载方案失败，保留原活跃方案与身份");
            return scheme_res;
        }
        let prev_active_pair = (self.config.scheme, self.config.code_id.clone());
        apply_engine_settings(&mut self.engine, config);
        if let Some(reload) = &mut self.reload
            && let Some(user) = &reload.dirs.user
        {
            let schemes_dir = user.root().join("schemes");
            let stamp = yiime_core::TipsTable::dir_stamp(&schemes_dir);
            if stamp != reload.tips_stamp {
                reload.tips_stamp = stamp;
                self.engine.reload_tips_dir(&schemes_dir);
            }
        }
        let previous = self.config.render_settings();
        let next = RouterConfig::from(config);
        let active_pair_changed = (next.scheme, next.code_id.clone()) != prev_active_pair;
        if next.log_level != self.config.log_level {
            crate::logging::set_level(next.log_level);
        }
        self.reload_mode(&next);
        let themes_stamp = self.config.themes_stamp;
        self.config = next;
        self.config.themes_stamp = themes_stamp;
        self.reapply_active_scheme_overlay(config);
        // 两个展开开关都不生效了（排布切走 / 开关关掉）：展开着的矩阵收回去，等下一帧照单行画
        if !self.config.grid_keys() && !self.config.page_keys_expand() {
            self.collapse_grid();
        }
        let settings = self.config.render_settings();
        if settings != previous {
            self.candidates.configure(settings);
        }
        self.reconcile_status();
        self.apply_model_config(&config.model);

        if active_pair_changed {
            self.bump_scheme_epoch();
        }
        let Some(reload) = &mut self.reload else {
            return scheme_res;
        };
        reload.update = config.update.clone();
        reload.webdav = config.webdav.clone();
        if config.predict != reload.applied_predict {
            let usage_path = reload
                .dirs
                .user
                .as_ref()
                .map(|user| user.records().join(API_USAGE_FILE));
            attach_cloud(&mut self.engine, &config.predict, usage_path);
            reload.applied_predict = config.predict.clone();
        }
        let language = assembly::learning_language(config).filter(|lang| {
            config
                .dictionaries
                .is_glossary_enabled(&format!("glossary-{}", lang.code()))
        });
        if language != reload.applied_language
            && swap_translator(&mut self.engine, language, &reload.root, &reload.dirs)
        {
            reload.applied_language = language;
        }
        let next_primary_key = yiime_platform::PrimarySchemeId::from_axes(
            &config.general.scheme,
            config.general.active_code().as_deref().unwrap_or("off"),
        )
        .canonical_key();
        let next_schemes_dir = config.general.schemes_dir.trim();
        let id_changed = next_primary_key != reload.applied_scheme_id;
        let scheme_domain_changed = id_changed || next_schemes_dir != reload.applied_schemes_dir;
        if scheme_domain_changed {
            reload.applied_scheme_id = next_primary_key;
            reload.applied_schemes_dir = next_schemes_dir.to_owned();
            if id_changed && !active_pair_changed {
                self.scheme_epoch = self.scheme_epoch.saturating_add(1).max(1);
            }
        }
        // 仅当词库域实际变化，或方案域变化且之前挂载了方案级附加词库时才触发异步重载；
        // 绝不再因为仅修改 `[code.<id>]` 顶功参数而在同步按键热路径重读大词库！
        let mut glossaries_toggled = false;
        if config.dictionaries != reload.applied_dictionaries {
            glossaries_toggled = config.dictionaries.disabled_glossaries
                != reload.applied_dictionaries.disabled_glossaries;
            reload.applied_dictionaries = config.dictionaries.clone();
            self.engine
                .set_blocked_words(config.dictionaries.blocked.clone());
            self.engine.set_base_words(config.dictionaries.base);
            self.engine
                .set_base_phrases_enabled(config.dictionaries.base);
            self.engine
                .set_top_rank_order(yiime_core::TopRankLayer::normalize_order(
                    &config.dictionaries.top_rank_order,
                ));
            reload.spawn_dict_reload();
        } else if scheme_domain_changed && reload.scheme_dicts_active {
            reload.spawn_dict_reload();
        }
        let mut aux_changed = false;
        if config.aux_code != reload.applied_aux_code {
            reload.applied_aux_code = config.aux_code.clone();
            aux_changed = true;
        }
        let reverse_changed = config.reverse_lookup != reload.applied_reverse_lookup;
        if reverse_changed {
            reload.applied_reverse_lookup = config.reverse_lookup.clone();
        }
        let next_static_lm = if config.general.sentence_input {
            config.model.normalized_static_lm()
        } else {
            "off"
        };
        let next_octagram_dir = config.model.octagram_dir.trim();
        if next_static_lm != reload.applied_static_lm
            || next_octagram_dir != reload.applied_octagram_dir
        {
            self.reload_static_language_models(config);
        }
        if aux_changed {
            // 配置改动时按常规 `[aux_code]` 重装，防止从 Rime 辅码方案切回常规方案或无辅码双拼时残留旧表
            self.reload_aux_codes(config);
        }
        if glossaries_toggled {
            self.reload_glossaries();
        }
        // 若非组句态且方案/辅码/反查域变化，清空残留瞬态辅码态，避免元音被旧辅码吞掉。
        if self.engine.composition().is_empty()
            && (aux_changed || scheme_domain_changed || reverse_changed)
        {
            self.engine.clear_aux();
        }
        // 统一走 `activate_scheme_pipeline` 按域收口 Rime 辅码、反查表、符号表与键位表重编（`WAY.4`）。
        let symbol_scope = scheme_domain_changed.then(|| config.resolved_scopes().primary);
        self.activate_scheme_pipeline(
            config,
            None,
            symbol_scope.as_deref(),
            aux_changed || scheme_domain_changed,
            reverse_changed || scheme_domain_changed,
        );
        // 递增共享内存 settings_seq，确保当前聚焦应用无需切换窗口即可拿到最新 InputSettings / 键位表。
        self.mark_input_settings_dirty();
        scheme_res
    }

    /// 按当前配置重装辅码码表：`codes/` 目录变了或 `[aux_code]` 变了都走这里。
    fn reload_aux_codes(&mut self, config: &Config) {
        let Some(reload) = &self.reload else {
            return;
        };
        let tables = reload
            .dirs
            .aux_sources_for(config)
            .load(&reload.applied_aux_code);
        tracing::info!(count = tables.len(), "辅码码表已重装");
        self.engine.set_aux_codes(tables);
    }
}

#[cfg(test)]
mod traditional_tests;
