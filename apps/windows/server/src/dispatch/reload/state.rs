//! 配置热加载记的状态。

use std::path::PathBuf;
use std::sync::{Arc, atomic::AtomicBool, mpsc};
use std::time::{Instant, SystemTime};

use yiime_core::Language;
use yiime_dictionary::Dictionary;
use yiime_platform::code_tables::AuxCodeSources;
use yiime_platform::{
    AuxCodeConfig, DictionariesConfig, ReverseLookupConfig, UpdateConfig, UserDirs, WebDavConfig,
    extra_dictionaries,
};
use yiime_predict::PredictConfig;
use yiime_translate::DOWNLOADED_DIR;

/// 随包与用户数据目录：启动与热加载用的是同一批（词库、码表）。
/// 分开传参数会越传越长，且热加载与原路径不一致时找不到文件。
#[derive(Debug, Clone, Default)]
pub struct DataDirs {
    /// 用户数据（分类见 `UserDirs`）；没有就都只在内存。
    pub user: Option<UserDirs>,

    /// 随包领域词库目录。
    pub bundled_dicts: Option<PathBuf>,

    /// 随包辅码码表目录（随包根 `data/generated/codes/`，与 `dicts/` 并列）。
    pub bundled_codes: Option<PathBuf>,

    /// 随包方案目录（辅码方案在这里与用户的 `custom\schemes\` 里找）。
    pub bundled_schemes: Option<PathBuf>,
}

impl DataDirs {
    /// 辅码码表从哪几处找。
    pub(in crate::dispatch) fn aux_sources(&self) -> AuxCodeSources {
        AuxCodeSources {
            bundled_codes: self.bundled_codes.clone(),
            user_codes: self.user.as_ref().map(UserDirs::code_tables),
            bundled_schemes: self.bundled_schemes.clone(),
            user_dir: self.user.as_ref().map(UserDirs::custom),
            schemes_dir: None,
        }
    }

    pub(in crate::dispatch) fn aux_sources_for(
        &self,
        config: &yiime_platform::Config,
    ) -> AuxCodeSources {
        let schemes_dir = self
            .user
            .as_ref()
            .filter(|_| !config.general.schemes_dir.trim().is_empty())
            .map(|u| u.schemes_dir(&config.general.schemes_dir));
        AuxCodeSources {
            schemes_dir,
            ..self.aux_sources()
        }
    }

    /// 学习数据目录（个人释义表在这里）。
    pub(in crate::dispatch) fn learning(&self) -> Option<PathBuf> {
        self.user.as_ref().map(UserDirs::learning)
    }

    /// 下载目录（释义表在它的 `glossaries\` 里）。
    pub(super) fn downloads(&self) -> Option<PathBuf> {
        self.user.as_ref().map(UserDirs::downloads)
    }

    /// 附加词库：导入的与下载的。
    pub(super) fn extra_dict_dirs(&self) -> Vec<PathBuf> {
        self.user
            .as_ref()
            .map(UserDirs::extra_dict_dirs)
            .into_iter()
            .flatten()
            .collect()
    }

    /// `downloads\glossaries\`（设置页下载的释义表）的同一份快照；没有用户目录为空。
    pub(super) fn glossary_snapshot(&self) -> Vec<(PathBuf, Option<SystemTime>, u64)> {
        self.downloads()
            .map(|dir| extra_dictionaries::snapshot(&dir.join(DOWNLOADED_DIR)))
            .unwrap_or_default()
    }

    /// 附加词库（导入的与下载的）的同一份快照；没有用户目录为空。
    pub(super) fn dict_snapshot(&self) -> Vec<(PathBuf, Option<SystemTime>, u64)> {
        self.extra_dict_dirs()
            .iter()
            .flat_map(|dir| extra_dictionaries::snapshot(dir))
            .collect()
    }
}

/// 热加载状态。
pub(crate) struct ConfigReload {
    /// `config.toml` 路径。
    pub(in crate::dispatch) config_path: PathBuf,

    /// 上次看文件的时间（节流用）。
    pub(super) last_check: Instant,

    /// 随包数据根目录（释义表在 `data/generated` 下）。
    pub(super) root: PathBuf,

    /// 随包与用户数据目录。
    pub(in crate::dispatch) dirs: DataDirs,

    pub(super) punctuation_watcher: yiime_core::SharedPunctuationWatcher,
    pub(super) symbol_recompiler: yiime_core::SharedSymbolRecompiler,

    /// 上次看到的形码词库快照：变了就按当前配置重装形码方案。
    pub(super) shortcode_scope: String,

    pub(super) shortcode_stamp: Option<yiime_core::ShortcodeStamp>,
    pub(super) shortcode_secondary_stamp: Option<yiime_core::ShortcodeStamp>,

    pub(in crate::dispatch) scheme_sources: super::SchemeSources,
    pub(in crate::dispatch) applied_scheme_config: yiime_platform::Config,

    /// `user/schemes/` 下 Super Tips 文件摘要，未变时跳过重解析。
    pub(super) tips_stamp: u64,
    /// `WCE.2`：符号表/分号词库上次加载时的作用域键与目录元数据指纹，未变时跳过重读解析。
    pub(super) last_symbol_scope_key: String,
    pub(super) last_symbol_dir_stamp: u64,

    /// 上次看到的 mtime。
    pub(in crate::dispatch) last_mtime: Option<SystemTime>,

    /// 已应用的 `[predict]`。
    pub(super) applied_predict: PredictConfig,

    /// 已应用的 `[dictionaries]`。
    pub(super) applied_dictionaries: DictionariesConfig,

    /// 已应用的 `[aux_code]`。
    pub(super) applied_aux_code: AuxCodeConfig,

    /// 已应用的 `[reverse_lookup]` 与方案域指纹（避免仅改顶功参数时重读词库/反查/辅码）。
    pub(super) applied_reverse_lookup: ReverseLookupConfig,
    pub(in crate::dispatch) applied_scheme_id: String,
    pub(in crate::dispatch) applied_schemes_dir: String,

    /// 异步单槽词库重载代际序号与结果接收端（WBR.6 / E01：丢弃过期线程产物，避免旧重载覆盖新状态）。
    pub(super) dict_reload_gen: u64,
    pub(super) pending_dicts_rx: Option<mpsc::Receiver<(u64, Vec<Dictionary>)>>,

    /// 异步单槽 Rime 方案重编代际序号与接收端（校验 `(gen, scheme_id)` 防旧方案词库错灌，`WAY.9`）。
    pub(in crate::dispatch) pending_scheme_compile_gen: u64,
    pub(in crate::dispatch) pending_scheme_compile_independent: bool,
    pub(in crate::dispatch) pending_scheme_compile_rx:
        Option<mpsc::Receiver<(u64, String, PathBuf)>>,

    /// 基础单字底座与英文/音标/emoji 热重载路径及元数据指纹（`WAX.6`）。
    pub(super) base_dict_path: Option<PathBuf>,
    pub(super) base_dict_stamp: Option<(Option<SystemTime>, u64)>,
    /// `WCE.5`：运行期基础单字底座或词库热重载最近一次失败原因，供 IPC 返回与 UI 透传。
    pub(super) last_dict_reload_error: Option<String>,
    pub(super) english_assets: (Option<PathBuf>, Option<PathBuf>, Vec<PathBuf>),
    pub(super) english_assets_stamp: Vec<(PathBuf, Option<SystemTime>, u64)>,

    /// 已应用的静态三元语言模型策略与 `.gram` 目录。
    pub(super) applied_static_lm: String,
    pub(super) applied_octagram_dir: String,

    /// 已应用的学习语言（`None` 为关）。
    pub(super) applied_language: Option<Language>,

    /// 最近加载的用户词库文件快照（路径、修改时间、长度）。
    pub(super) dictionary_files: Vec<(PathBuf, Option<SystemTime>, u64)>,

    /// 最近看到的下载释义表快照：设置页装上新表不改配置，靠它发现并重装。
    pub(super) glossary_files: Vec<(PathBuf, Option<SystemTime>, u64)>,

    /// 当前的 `[update]`。
    pub(super) update: UpdateConfig,

    /// 检查更新：结果写进 `cache\update.json`，设置程序的「关于」页读它；拿不到用户目录时没有。
    pub(super) updates: Option<yiime_update::Checker>,

    /// 当前的 `[webdav]` 定时同步配置与上次同步时间戳、并发防重入标记。
    pub(in crate::dispatch) webdav: WebDavConfig,
    pub(super) last_webdav_sync: Instant,
    pub(super) webdav_busy: Arc<AtomicBool>,

    /// 当前是否挂载了方案级 `dicts` 附加词库：切换方案或配置改动时用于还原基础附加词库。
    pub(in crate::dispatch) scheme_dicts_active: bool,

    /// 当前挂载的方案是否声明了 `independent_dict`（异步基础词库重载完成时不回填基础附加词库）。
    pub(in crate::dispatch) independent_scheme_dict: bool,

    /// 组字期间收到 `ReloadBinaries` IPC 时置位，待上屏/清空后再执行热重载（保留强制重读语义，`WBR.3`）。
    pub(in crate::dispatch) pending_binary_reload: bool,
    pub(in crate::dispatch) pending_force_config: bool,

    /// 诊断计数器：累计词库重载触发次数（单测断言仅改 `[code.<id>]` 顶功参数时为 0）。
    #[cfg(test)]
    pub(super) dict_reload_count: usize,
}

impl ConfigReload {
    /// 按上次有效配置装配词库，不把用户目录中的学习数据当作词库。
    pub(in crate::dispatch) fn load_dictionaries(&self) -> Vec<Dictionary> {
        let user_dicts = self.dirs.extra_dict_dirs();
        let user_dicts: Vec<&std::path::Path> = user_dicts.iter().map(PathBuf::as_path).collect();
        let dictionaries = extra_dictionaries::load(
            self.dirs.bundled_dicts.as_deref(),
            &user_dicts,
            &self.applied_dictionaries,
        );
        tracing::info!(count = dictionaries.len(), "附加词库已热重装");
        dictionaries
    }

    /// 投递单槽后台异步词库重载任务（新任务递增代际并覆盖旧槽位，仅保留最新配置快照，`WBR.6` / `E01`）。
    pub(super) fn spawn_dict_reload(&mut self) {
        #[cfg(test)]
        {
            self.dict_reload_count += 1;
        }
        self.dict_reload_gen = self.dict_reload_gen.wrapping_add(1);
        let req_gen = self.dict_reload_gen;
        let bundled = self.dirs.bundled_dicts.clone();
        let user_dicts = self.dirs.extra_dict_dirs();
        let cfg = self.applied_dictionaries.clone();
        let (tx, rx) = mpsc::channel();
        self.pending_dicts_rx = Some(rx);
        let spawned = std::thread::Builder::new()
            .name("yiime-dict-reload".to_owned())
            .spawn(move || {
                let paths: Vec<&std::path::Path> =
                    user_dicts.iter().map(PathBuf::as_path).collect();
                let dicts = extra_dictionaries::load(bundled.as_deref(), &paths, &cfg);
                tracing::info!(req_gen, count = dicts.len(), "附加词库异步预载完成");
                let _ = tx.send((req_gen, dicts));
            });
        if spawned.is_err() {
            self.pending_dicts_rx = None;
            tracing::warn!("附加词库异步重载线程启动失败，跳过本次后台重载");
        }
    }

    /// 尝试非阻塞取出后台预载完成的词库（严格校验代际号，丢弃过期产物，`WBR.6` / `E01`）。
    pub(super) fn poll_loaded_dicts(&mut self) -> Option<Vec<Dictionary>> {
        let rx = self.pending_dicts_rx.as_ref()?;
        match rx.try_recv() {
            Ok((req_gen, dicts)) => {
                self.pending_dicts_rx = None;
                if req_gen == self.dict_reload_gen {
                    Some(dicts)
                } else {
                    tracing::debug!(
                        got_gen = req_gen,
                        expected = self.dict_reload_gen,
                        "丢弃过期词库重载产物"
                    );
                    None
                }
            }
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.pending_dicts_rx = None;
                None
            }
        }
    }

    /// WBL.5 / WBL.6: `force_config=true`（`ReloadBinariesV2` 主动推送）强制重读 `config.toml` 消除 3s mtime 盲窗；
    /// `force_config=false`（旧 `ReloadBinaries`）沿用 mtime 去重，不反复重试已损坏配置。
    pub(super) fn load_config_for_ipc_reload(
        &mut self,
        force_config: bool,
    ) -> (Option<yiime_platform::Config>, Option<String>) {
        self.pending_binary_reload = false;
        self.pending_force_config = false;
        let path = self.config_path.clone();
        let current_mtime = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        if !force_config && current_mtime == self.last_mtime {
            return (None, None);
        }
        if !path.exists() {
            return (None, None);
        }
        match yiime_platform::Config::load(&path) {
            Ok(cfg) => {
                self.last_mtime = current_mtime;
                (Some(cfg), None)
            }
            Err(err) => {
                // F-05: 主动推送（force_config=true）失败时不推进 last_mtime 以便自动重试；
                // 后台词库重载（force_config=false）沿用 mtime 去重，不反复重试已损坏配置。
                if !force_config {
                    self.last_mtime = current_mtime;
                }
                tracing::error!(%err, "IPC 重载配置解析失败，保持原配置并继续重载二进制资源");
                (None, Some(format!("config reload failed: {err}")))
            }
        }
    }
}
