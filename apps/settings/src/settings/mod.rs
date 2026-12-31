//! 设置程序的状态：配置文件（唯一事实源）、主题库、当前页。改动一律原地写回配置文件再重读，输入法热加载它。
//! 结构体与构造在这里，各职责的 `impl` 在子模块。

mod app;
pub(crate) mod aux_preview;
pub(crate) mod backup;
mod clear;
mod clipboard;
mod config;
pub mod draft;
pub mod effective;
mod fields;
mod library;
mod navigation;
mod ollama;
mod phrases;
mod reverse_pool;
pub(crate) mod rime_punctuation;
mod search;
mod shortcodes;
mod single_codes;
pub use single_codes::SingleCodesAction;
mod shortcuts;
pub(crate) mod spelling;
pub mod theme_studio;
mod themes;
mod transfer;
pub mod unified_table;
mod vocabulary;

#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use bamboo_slip::{FamilyId, Key, ParentWindow, SvgImage, TextEdit, Waker};
use yiime_download::Downloads;
use yiime_download::dicts::DictIndex;
use yiime_platform::{Appearance, Config};
use yiime_render::{TextSizes, Theme, ThemeLibrary};

use crate::jobs::connection_check::CloudTest;
use crate::jobs::dict_index::Shelf;
use crate::jobs::download::{OfflineModelJob, cache_dir, downloads_dir};
use crate::jobs::export::ExportJob;
use crate::jobs::import::ImportJob;
use crate::jobs::model_index::ModelIndex;
use crate::jobs::restore::Restore;
use crate::jobs::update_check::UpdateCheck;
use crate::jobs::webdav::WebDavJob;
use crate::library::Library;
use crate::message::{
    ClearTarget, FieldId, InputTab, Popup, SchemeFilterTab, SizeKind, ThemeFilter, ThemeViewMode,
};
use crate::page_id::PageId;
use crate::phrase_editor::PhraseEditor;
use crate::search::Search;
use crate::shortcut::Shortcut;
use crate::stats::Stats;
use crate::system::action::Action;
use crate::view::previews::Previews;
use crate::vocabulary::Vocabulary;

/// 字号步进的范围（点）。
const SIZES: std::ops::RangeInclusive<f32> = 6.0..=72.0;

type DeployResult = Result<(yiime_platform::deploy::DeploySummary, Vec<String>, Library), String>;
/// 后台异步主题包导入结果：`(Ok((name, changed_ids, loaded_library)) | Err((reason, display_msg)))`。
type ThemeImportOutcome = Result<(String, Vec<String>, ThemeLibrary), (String, String)>;
type SchemeBundleResult = Result<
    (
        String,
        yiime_platform::scheme_dict_cache::rime_tree::CompiledBundleStats,
        Vec<String>,
        Library,
    ),
    String,
>;

pub struct Settings {
    path: PathBuf,

    pub config: Config,

    pub themes: ThemeLibrary,
    pub theme_filter: ThemeFilter,
    pub theme_view_mode: ThemeViewMode,
    pub theme_preview_id: Option<String>,
    pub theme_page: usize,
    pub studio: theme_studio::ThemeStudioState,

    pub input_tab: InputTab,
    /// 各设置页当前选中的下划线子 Tab 索引（对齐澄青 HTML）。
    pub page_tabs: HashMap<PageId, usize>,
    pub scheme_filter: SchemeFilterTab,
    pub selected_scheme_id: String,
    pub popup_preview: Option<(crate::message::PopupPreviewKind, std::time::Instant)>,
    pub pending_window_command: Option<bamboo_slip::WindowCommand>,

    pub page: PageId,

    /// 看过的页，工具栏的后退箭头按它倒回去；前进箭头走 `forward`。
    pub back: Vec<PageId>,

    pub forward: Vec<PageId>,

    /// 系统是深色：设置窗口自己跟它走，候选窗「跟随系统」时也按它。
    pub system_dark: bool,
    /// 窄窗（`< 831pt`）时是否临时展开侧栏导航抽屉。
    pub nav_drawer_open: bool,

    /// 窗口背后垫了系统材质（macOS 毛玻璃、Windows Mica），配色要在该透的地方留半透明。
    pub backdrop: bool,

    pub previews: RefCell<Previews>,

    reverse_pool: reverse_pool::ReversePool,

    pub logo: Option<Arc<SvgImage>>,
    pub logo_dark: Option<Arc<SvgImage>>,

    /// 侧栏品牌字用的宋体字族。
    pub serif: FamilyId,
    /// 各中国风主题对应的背景书法水印「逸」字体家族（青花瓷/南竹/荷·江南/荷花韵/澄青）。
    pub motif_fonts: [FamilyId; 5],

    /// 开着的下拉菜单。
    pub menu: Option<Popup>,

    /// 本机字族，第一次打开字体菜单时扫。
    pub fonts: Option<Vec<String>>,

    /// 点过一次、等再点一次确认的动作（清空输入日志）；点了别的就作废。
    pub armed: Option<Action>,
    pub clear_armed: Option<(ClearTarget, std::time::Instant)>,
    undo_clear: Option<clear::UndoSnapshot>,
    pub backup_layers: [bool; 3],
    pub backup_snapshots: Vec<backup::BackupSnapshot>,
    pub backup_selected: usize,

    /// 配置文件读不了时的错误：这时界面按缺省值显示，每页顶上都提示，改好了重读成功就清掉。
    pub config_error: Option<String>,

    /// 做完一件事的那句话和它显示在哪一行下面（[`Action::slot`]、`"cloud"`），点了别的就收掉。
    pub notice: Option<(&'static str, String)>,

    /// 输入框的编辑状态；回车或离开时才存进配置。
    pub fields: HashMap<FieldId, TextEdit>,

    pub aux_preview: aux_preview::AuxPreview,
    pub blocked_table: unified_table::UnifiedTable,
    pub unified_table_tab: usize,

    pub tolerant_spelling_editor: spelling::SpellingEditor,
    pub spelling_editor: spelling::SpellingEditor,
    pub rime_punctuation_editor: Option<TextEdit>,
    pub rime_import: Option<yiime_platform::rime_config::RimeImportReport>,
    pub semicolon_split_shortcodes: Option<(String, String, usize)>,
    pub scheme_dict_plan: Option<yiime_platform::scheme_dict_cache::rime_tree::SchemeDictPlan>,
    pub dirty_deploy: Vec<String>,
    /// 待落盘草稿与已确认生效快照（消除热重载失败时的假生效 UI）。
    pub draft: draft::SettingsDraft,
    pub effective: effective::EffectiveSnapshot,

    pub cloud_test: CloudTest,

    pub ollama: ollama::OllamaManager,

    pub octagram_status: yiime_lm::OctagramStatus,

    pub webdav: WebDavJob,

    pub update: UpdateCheck,

    /// 正在录的快捷键。
    pub recording: Option<Shortcut>,

    /// 词库与码表的清单，进词库页、导入、移除后重扫。
    pub library: Library,

    pub dictionary_removal: Option<crate::library::removal::Removal>,

    pub removed_dictionary: Option<crate::library::removal::Removed>,

    pub import: ImportJob,

    pub export: ExportJob,

    shortcode_job: Option<shortcodes::ShortcodeJob>,
    shortcode_prompt: Option<shortcodes::ImportPrompt>,
    pub shortcode_global: bool,
    pub dict_import_shape: bool,

    pub scheme_dict_rebuild: Option<std::sync::mpsc::Receiver<(String, Result<(), String>)>>,
    pub recipe_pull_rx: Option<
        std::sync::mpsc::Receiver<Result<yiime_download::recipes::RecipeInstallReport, String>>,
    >,
    pub recipe_pulling: Option<String>,
    /// 后台异步主题包导入通道（`PF-01`）：`(Ok((name, changed_ids, loaded_library)) | Err((reason, display_msg)))`。
    pub theme_import_rx: Option<std::sync::mpsc::Receiver<ThemeImportOutcome>>,

    /// 正在下的模型或词库，一次一个。
    pub download: Downloads,

    /// 「词库」页从词库仓库取的可下载清单。
    pub dict_index: DictIndex,

    /// 「实验功能」从模型仓库取的模型清单。
    pub model_index: ModelIndex,

    /// 从老版本升上来时要补下的词库，依次下。
    pub restore: Restore,

    /// 「可下载的」那一节选着的标签。
    pub dict_shelf: Shelf,

    /// 点过一次「删除」、等再点一次确认的下载词库（id）；点了别的就作废。
    pub dict_remove_armed: Option<String>,

    /// 点过一次「删除」、等再点一次确认的模型（id）；点了别的就作废。
    pub remove_armed: Option<String>,

    /// Windows 原地更新正开着的模型时先临时关掉让后台释放 mmap 句柄，更新取消或失败时再恢复。
    pub(super) paused_for_update: Option<String>,

    /// 离线导入模型包时在 Windows 上临时关闭当前模型释放 mmap 句柄。
    pub(super) paused_for_offline_import: bool,

    /// 本地离线模型包导入任务。
    pub offline_import: OfflineModelJob,

    /// 「本地模型」页下载源与代理设置是否展开。
    pub download_source_open: bool,

    /// 开着的短语编辑卡片。
    pub phrase: Option<PhraseEditor>,
    phrase_page: usize,

    /// 统计页的数，进统计页时读。
    pub stats: Option<Stats>,

    /// 统计页在「云服务」层。
    pub stats_cloud: bool,

    /// 生词本页的词，进页时读；学习语言关着为 `None`。
    pub vocabulary: Option<Vocabulary>,

    waker: Option<Waker>,

    /// 主窗口句柄：系统文件对话框挂成它的子窗口，防止 Windows 下二级确认框失去归属或卡死。
    window: Option<ParentWindow>,

    /// 「关于」页的引用与致谢展开着（默认收起）。
    pub acks_open: bool,

    /// 「关于」页的数据来源展开着。
    pub sources_open: bool,

    /// Windows 展开着的卡片（`view/parts/branch.rs` 里 `branch` 的 key）；不记进配置，下次打开都收着。
    pub expanded: Vec<Key>,

    pub search: Search,

    /// Windows 的系统 Ctrl + Space 开着；别的平台总是 `false`。打开窗口时读一次，改了再读。
    pub ctrl_space: bool,

    /// 缓存的符号表状态（仅在启动、切方案、导入/恢复/清除时刷新，避免 `view()` 每帧同步读盘）。
    pub symbol_guide_status: Option<yiime_core::SymbolGuideStatus>,
    pub semicolon_status: Option<yiime_core::SemicolonStatus>,

    /// 缓存的方案健康账单（`WAY.8`：避免 `input.rs` 每帧读 `scheme-health.json`）。
    pub scheme_health: Option<yiime_platform::scheme_dict_cache::rime_tree::SchemeHealthReport>,
    /// 缓存是否具备 30 万基础词组包（`WAY.8`：避免 `dictionaries.rs` 每帧 `is_file()`）。
    pub has_base_phrases: bool,
    /// 缓存反查库安装与版本状态（`rev_stem` -> `Some(installed_ver)` 为下载版，`None` 为随包版，`WAY.8`）。
    pub reverse_versions: HashMap<String, Option<String>>,

    /// 缓存的 WebDAV 密码是否已保存状态（避免高级页 `view()` 每帧读 `.env`）。
    pub has_webdav_password: bool,

    /// 切页懒刷新脏标记：未发生导入/改目录/重载时切回「词库」「输入」直接复用内存，避免每次换页同步扫盘。
    pub(super) library_dirty: bool,
    pub(super) schemes_dirty: bool,
    pub(super) themes_dirty: bool,
    pub(super) octagram_dirty: bool,
    pub(super) advanced_dirty: bool,
    pub(super) dirty_deploy_rx: Option<std::sync::mpsc::Receiver<Vec<String>>>,
    pub(super) deploy_rx: Option<std::sync::mpsc::Receiver<DeployResult>>,
    pub(super) scheme_bundle_rx: Option<std::sync::mpsc::Receiver<SchemeBundleResult>>,
    pub(super) themes_rx: Option<std::sync::mpsc::Receiver<ThemeLibrary>>,
    pub(super) library_rx: Option<std::sync::mpsc::Receiver<Library>>,
    pub(super) action_rx: Option<std::sync::mpsc::Receiver<(&'static str, String)>>,

    /// 仅记录实际被用户编辑过的输入框，切页时按需提交而非空转遍历全量 `FieldId::ALL`。
    pub(super) dirty_fields: std::collections::HashSet<FieldId>,

    /// 滑块拖动 150ms 防抖待写队列（`WAZ.13`）。
    pending_slider_writes: Vec<(&'static str, &'static str, toml_edit::Value)>,
    pending_slider_deadline: Option<std::time::Instant>,
    slider_debounce_armed: bool,
}

impl Drop for Settings {
    fn drop(&mut self) {
        self.cloud_test.cancel();
        self.ollama.cancel();
        if !self.pending_slider_writes.is_empty() {
            let edits = std::mem::take(&mut self.pending_slider_writes);
            let _ = Config::edit_and_load(&self.path, edits);
        }
    }
}

#[cfg(windows)]
fn system_ctrl_space() -> bool {
    crate::system::hotkey::ctrl_space_enabled()
}

#[cfg(not(windows))]
fn system_ctrl_space() -> bool {
    false
}

impl Settings {
    /// 改系统的 Ctrl + Space，没改成就在切换键下面说一句；勾选状态按系统实际的来。
    fn set_ctrl_space(&mut self, on: bool) {
        #[cfg(windows)]
        if let Err(error) = crate::system::hotkey::set_ctrl_space(on) {
            self.notice = Some(("switch-keys", error));
        }
        #[cfg(not(windows))]
        let _ = on;
        self.ctrl_space = system_ctrl_space();
    }

    pub fn load(path: PathBuf) -> Self {
        // macOS 偏好设置以前把密钥写在配置同目录的 .env 里，读进环境才知道密钥设没设、测试连接也用得上
        let _ = dotenvy::from_path(path.with_file_name(".env"));
        // 下线的取值（含章·知微）改写成现在的；只由设置程序做，输入法进程只读配置
        match Config::rewrite_retired_values(&path) {
            Ok(true) => tracing::info!("配置里已下线的取值改写成现在的"),
            Ok(false) => {}
            Err(error) => tracing::warn!(%error, "改写配置里已下线的取值失败，照旧读"),
        }
        // 配置写坏了也要能打开设置：按缺省值显示、每页顶上提示，不然用户连改回来的地方都没有
        let (config, config_error) = match Config::load(&path) {
            Ok(config) => (config, None),
            Err(error) => {
                tracing::warn!(%error, "配置文件有错误，设置按缺省值打开");
                (Config::default(), Some(error.to_string()))
            }
        };
        Self::from_loaded(path, config, config_error)
    }

    /// 由启动阶段已完成单次解析的 `(Config, Option<String>)` 直接构造，避免冷启重复读盘与解析。
    pub fn from_loaded(path: PathBuf, config: Config, config_error: Option<String>) -> Self {
        if let Some(error) = &config_error {
            tracing::warn!(%error, "配置文件有错误，设置按缺省值打开");
        }
        // 冷启首屏只加载内置主题，148+ 外部主题延后至首次进入「外观」页再解析
        let themes = ThemeLibrary::load(None);
        let logo = SvgImage::parse(include_bytes!("../../assets/logo.svg"))
            .map(Arc::new)
            .inspect_err(|error| tracing::warn!(%error, "logo 解析失败"))
            .ok();
        let logo_dark = SvgImage::parse(include_bytes!("../../assets/logo-dark.svg"))
            .map(Arc::new)
            .inspect_err(|error| tracing::warn!(%error, "logo-dark 解析失败"))
            .ok();
        let download_config = config.download.clone();
        let octagram_status = yiime_lm::OctagramStatus::Unconfigured;
        let ollama = ollama::OllamaManager::default();
        let spelling_editor = spelling::SpellingEditor::new(
            spelling::SpellingKind::Correction,
            &config.spelling_rules.rules,
        );
        let tolerant_spelling_editor = spelling::SpellingEditor::new(
            spelling::SpellingKind::Tolerant,
            &config.tolerant_spelling_rules.rules,
        );
        // 备份快照、WebDAV 密码与万象语法模型状态均延后至首次进入对应页面加载
        let backup_snapshots = Vec::new();
        // 脏部署检测在 `set_waker` 拿到唤醒句柄后由一次性后台线程发起，不阻塞首帧出窗（零常驻）
        let dirty_deploy = Vec::new();
        let dirty_deploy_rx = None;
        let library = Library::scan_schemes_only(&config);
        let blocked_table = unified_table::UnifiedTable::from_entries(
            config
                .dictionaries
                .blocked
                .iter()
                .map(|w| unified_table::TableEntry {
                    key: w.clone(),
                    value: String::new(),
                    note: String::new(),
                })
                .collect(),
        );
        Self {
            path,
            config,
            config_error,
            themes,
            theme_filter: ThemeFilter::All,
            theme_view_mode: ThemeViewMode::Cards,
            theme_preview_id: None,
            theme_page: 0,
            studio: theme_studio::ThemeStudioState::default(),
            input_tab: InputTab::Phonetic,
            page_tabs: HashMap::new(),
            scheme_filter: SchemeFilterTab::All,
            selected_scheme_id: String::new(),
            popup_preview: None,
            pending_window_command: None,
            page: PageId::Input,
            back: Vec::new(),
            forward: Vec::new(),
            system_dark: false,
            nav_drawer_open: false,
            backdrop: false,
            previews: RefCell::new(Previews::new()),
            reverse_pool: reverse_pool::ReversePool::default(),
            logo,
            logo_dark,
            serif: FamilyId::default(),
            motif_fonts: [FamilyId::default(); 5],
            menu: None,
            fonts: None,
            armed: None,
            clear_armed: None,
            undo_clear: None,
            backup_layers: [true, true, false],
            backup_snapshots,
            backup_selected: 0,
            notice: None,
            acks_open: false,
            sources_open: false,
            expanded: Vec::new(),
            fields: HashMap::new(),
            aux_preview: aux_preview::AuxPreview::default(),
            blocked_table,
            unified_table_tab: 0,
            spelling_editor,
            tolerant_spelling_editor,
            rime_punctuation_editor: None,
            rime_import: None,
            semicolon_split_shortcodes: None,
            scheme_dict_plan: None,
            dirty_deploy,
            draft: draft::SettingsDraft::default(),
            effective: effective::EffectiveSnapshot::default(),
            cloud_test: CloudTest::default(),
            ollama,
            octagram_status,
            webdav: WebDavJob::default(),
            update: UpdateCheck::load(),
            recording: None,
            library,
            dictionary_removal: None,
            removed_dictionary: None,
            import: ImportJob::default(),
            export: ExportJob::default(),
            shortcode_job: None,
            shortcode_prompt: None,
            shortcode_global: false,
            dict_import_shape: false,
            scheme_dict_rebuild: None,
            recipe_pull_rx: None,
            recipe_pulling: None,
            theme_import_rx: None,
            download: Downloads::with_config(downloads_dir(), download_config),
            dict_index: DictIndex::new(cache_dir()),
            model_index: ModelIndex::new(cache_dir()),
            restore: Restore::default(),
            dict_shelf: Shelf::default(),
            dict_remove_armed: None,
            remove_armed: None,
            paused_for_update: None,
            paused_for_offline_import: false,
            offline_import: OfflineModelJob::default(),
            download_source_open: false,
            phrase: None,
            phrase_page: 0,
            stats: None,
            stats_cloud: false,
            vocabulary: None,
            waker: None,
            window: None,
            search: Search::default(),
            ctrl_space: system_ctrl_space(),
            symbol_guide_status: None,
            semicolon_status: None,
            scheme_health: None,
            has_base_phrases: false,
            reverse_versions: HashMap::new(),
            has_webdav_password: false,
            library_dirty: true,
            schemes_dirty: false,
            themes_dirty: true,
            octagram_dirty: true,
            advanced_dirty: true,
            dirty_deploy_rx,
            deploy_rx: None,
            scheme_bundle_rx: None,
            themes_rx: None,
            library_rx: None,
            action_rx: None,
            dirty_fields: std::collections::HashSet::new(),
            pending_slider_writes: Vec::new(),
            pending_slider_deadline: None,
            slider_debounce_armed: false,
        }
        .with_fields()
        .with_cached_statuses()
    }

    /// 设置窗口实际生效的深浅色（支持独立 `"light"` / `"dark"` / `"system"`，与候选框解耦）。
    pub fn effective_dark(&self) -> bool {
        match self
            .config
            .general
            .settings_appearance
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "light" => false,
            "dark" => true,
            _ => self.system_dark,
        }
    }

    /// 按深浅外观返回对应的飞羽 v2 Logo（缺失深色版本时回退浅色版本）。
    pub fn active_logo(&self) -> Option<&Arc<SvgImage>> {
        if self.effective_dark() {
            self.logo_dark.as_ref().or(self.logo.as_ref())
        } else {
            self.logo.as_ref()
        }
    }

    /// 预览弹窗到期后仅唤醒一次重绘清除预览胶囊，不产生后台常驻线程。
    pub(super) fn schedule_popup_preview_clear(&self, delay_ms: u32) {
        if let Some(waker) = self.waker.clone() {
            let delay = std::time::Duration::from_millis(u64::from(delay_ms) + 20);
            let _ = std::thread::Builder::new()
                .name("yiime-popup-preview-timer".to_owned())
                .spawn(move || {
                    std::thread::sleep(delay);
                    waker.wake();
                });
        }
    }

    /// 按当前配置构造实时背景命令，免重启热切四档材质与透明度。
    pub(super) fn queue_backdrop_command(&mut self) {
        let general = &self.config.general;
        let dark = self.effective_dark();
        let mode = bamboo_slip::BackdropMode::parse(general.settings_backdrop.key());
        let opacity_pct = general.settings_opacity_for(dark);
        self.pending_window_command = Some(bamboo_slip::WindowCommand::SetBackdrop {
            mode,
            opacity_pct,
            dark,
        });
        self.backdrop = mode.resolve_effective().to_backdrop().is_some();
    }

    /// 请求下一帧重绘（用于外观页主题卡片渐进式补齐缩略图）。
    pub fn wake_repaint(&self) {
        if let Some(waker) = &self.waker {
            waker.wake();
        }
    }

    fn with_cached_statuses(mut self) -> Self {
        self.refresh_symbol_statuses();
        self
    }

    /// 刷新缓存的 `/` 与 `;` 引导符号状态与 UI 文件快照，确保 `view()` 渲染热路径零磁盘 I/O（`WAY.8`）。
    pub(super) fn refresh_symbol_statuses(&mut self) {
        let scope = self.config.shortcode_scope();
        if let Some(schemes) = crate::system::paths::user_dir().map(|d| d.join("schemes")) {
            self.symbol_guide_status = Some(yiime_core::symbol_guide_status(&schemes, &scope));
            self.semicolon_status = Some(yiime_core::semicolon_status(&schemes, &scope));
        } else {
            self.symbol_guide_status = None;
            self.semicolon_status = None;
        }
        self.refresh_ui_snapshot();
    }

    /// 预读取设置页展示所需的只读状态快照，彻底消除 `view()` 逐帧磁盘 I/O（`WAY.8`）。
    pub(super) fn refresh_ui_snapshot(&mut self) {
        self.scheme_health = crate::system::paths::user_dirs()
            .map(|dirs| dirs.cache().join("scheme-health.json"))
            .and_then(|path| std::fs::read_to_string(path).ok())
            .and_then(|raw| serde_json::from_str(&raw).ok());

        self.has_base_phrases =
            crate::system::paths::bundled("data/generated/dicts/base-phrases.yi").is_some()
                || crate::system::paths::bundled("data/generated/dict.yi").is_some()
                || crate::jobs::download::downloads_dir()
                    .is_some_and(|dl| dl.join("dicts/base-phrases.yi").is_file());

        let mut rev = HashMap::new();
        if let Some(bundled_rev) = crate::system::paths::bundled("data/reverse")
            && let Ok(entries) = std::fs::read_dir(bundled_rev)
        {
            for entry in entries.flatten() {
                let path = entry.path();
                if path
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| {
                        ext.eq_ignore_ascii_case("yirev") || ext.eq_ignore_ascii_case("ymrev")
                    })
                    && let Some(stem) = path.file_stem().and_then(|s| s.to_str())
                {
                    rev.insert(stem.to_owned(), None);
                }
            }
        }
        if let Some(dl) = crate::jobs::download::downloads_dir()
            && let Ok(entries) = std::fs::read_dir(dl.join("reverse"))
        {
            for entry in entries.flatten() {
                let path = entry.path();
                let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
                    continue;
                };
                if !ext.eq_ignore_ascii_case("yirev") && !ext.eq_ignore_ascii_case("ymrev") {
                    continue;
                }
                let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                    continue;
                };
                let sidecar = path.with_extension(format!("{ext}.version"));
                let installed_ver = std::fs::read_to_string(sidecar).unwrap_or_default();
                rev.insert(stem.to_owned(), Some(installed_ver));
            }
        }
        self.reverse_versions = rev;
    }

    /// 刷新缓存的 WebDAV 密码存在状态，避免渲染热路径每帧读取 `.env`。
    pub(super) fn refresh_webdav_password_status(&mut self) {
        self.has_webdav_password = crate::system::paths::user_dir()
            .as_deref()
            .and_then(yiime_platform::load_webdav_password)
            .is_some();
    }

    /// 刷新万象 `.gram` 语法模型目录状态。
    pub(super) fn refresh_octagram_status(&mut self) {
        self.octagram_status = inspect_octagram(&self.config.model.octagram_dir);
    }

    /// 通过 IPC 异步通知运行中的 `YiIMEServer` 立即热重载已编译二进制资源与词库/符号缓存（不阻塞 UI 线程）。
    pub(super) fn notify_server_reload(&self) {
        yiime_platform::deploy::send_reload_binaries_async();
    }

    /// 新建一个挂在设置主窗口下的系统文件对话框。
    pub(super) fn file_dialog(&self) -> rfd::FileDialog {
        let dialog = rfd::FileDialog::new();
        match &self.window {
            Some(window) => dialog.set_parent(window),
            None => dialog,
        }
    }

    /// 候选窗该用深色：按「外观」设置；「跟随系统」且关闭背景自适应时回退主题默认外观。
    pub fn candidate_dark(&self) -> bool {
        match self.config.general.appearance() {
            Appearance::System => {
                if self.config.general.adaptive_backdrop {
                    self.system_dark
                } else {
                    false
                }
            }
            Appearance::Light => false,
            Appearance::Dark => true,
        }
    }

    /// 当前主题，按外观与设置里的字号换好。
    pub fn theme(&self, id: &str) -> Theme {
        let general = &self.config.general;
        let density = match general.panel_density() {
            yiime_platform::PanelDensity::Comfortable => yiime_render::DensityPreset::Comfortable,
            yiime_platform::PanelDensity::Compact => yiime_render::DensityPreset::Compact,
            yiime_platform::PanelDensity::UltraCompact => yiime_render::DensityPreset::UltraCompact,
        };
        self.themes
            .resolve(id, self.candidate_dark())
            .with_text_sizes(TextSizes::new(
                general.candidate_font_size.0,
                general.annotation_font_size.0,
            ))
            .with_candidate_weight(general.candidate_font_weight())
            .with_density(density)
            .with_corner_radius(general.corner_radius_px())
            .with_panel_opacity(
                (!id.starts_with("high-contrast"))
                    .then(|| general.panel_opacity_pct())
                    .flatten(),
            )
    }

    /// 字重框里显示的数：设置里写了用它，没写用主题的。
    pub fn weight(&self) -> u16 {
        let general = &self.config.general;
        general
            .candidate_font_weight()
            .or_else(|| self.theme(general.theme_id()).theme_weight("candidate"))
            .unwrap_or(400)
    }

    /// 字号框里显示的数：设置里写了用它，没写用主题的。
    pub fn size(&self, kind: SizeKind) -> f32 {
        let general = &self.config.general;
        let (own, name) = match kind {
            SizeKind::Candidate => (general.candidate_font_size, "candidate"),
            SizeKind::Annotation => (general.annotation_font_size, "annotation"),
        };
        own.get()
            .or_else(|| self.theme(general.theme_id()).theme_size(name))
            .unwrap_or(13.0)
    }
}

/// 探测万象 / Rime `.gram`（Octagram）语法模型状态（优先用户指定文件夹，否则自动探测 `user/models`）。
fn inspect_octagram(configured_dir: &str) -> yiime_lm::OctagramStatus {
    let trimmed = configured_dir.trim();
    if !trimmed.is_empty() {
        return yiime_lm::OctagramModel::inspect_dir(std::path::Path::new(trimmed));
    }
    if let Some(dirs) = crate::system::paths::user_dirs() {
        let fallback = dirs.models();
        let status = yiime_lm::OctagramModel::inspect_dir(&fallback);
        if status.is_ready()
            || matches!(
                status,
                yiime_lm::OctagramStatus::Unverified { .. }
                    | yiime_lm::OctagramStatus::Invalid { .. }
            )
        {
            return status;
        }
    }
    yiime_lm::OctagramStatus::Unconfigured
}
