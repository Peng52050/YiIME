//! 平台层共用的、与具体窗口系统无关的部分：配置文件，以及将来 Core 与壳之间的协议类型。
//!
//! 这里的类型必须可序列化：macOS / Linux 上 Core 与壳同进程，Windows 上 Core 在独立
//! Server 进程，同一套类型两边都用。

pub mod aux_encoding;
pub mod aux_schemes;
pub mod candidate_menu;
pub mod code_schemes;
pub mod code_tables;
mod config;
pub mod deploy;
pub mod ding_templates;
pub mod dirs;
mod error;
pub mod extra_dictionaries;
pub mod glyph_locale;
mod i18n;
pub mod input_indicator;
pub mod key_hint_import;
pub mod language_queue;
pub mod logs;
pub mod mcp_words;
#[cfg(windows)]
pub use yiime_ipc::pipe;
pub mod plugin_pack;
pub mod privacy_redact;
pub mod profile_stats;
pub mod pronunciations;
pub use yiime_ipc::diag_ring;
pub use yiime_ipc::protocol;
pub use yiime_ipc::shm_journal;
pub use yiime_ipc::visible_state;
pub mod resources;
pub mod rime_config;
pub mod runtime_probe;
mod scheme;
pub mod scheme_dict_cache;
pub mod scheme_family;
pub mod scheme_manifest;
pub mod shuangpin_schemes;
mod spelling_config;
pub use spelling_config::apply_spelling_rules;
#[cfg(test)]
mod test_support;
mod user_dirs;

pub use config::{
    Appearance, AppsConfig, AutoPhraseConfig, AuxCodeConfig, BUILTIN_MARKER_SYMBOLS, BadgeStyle,
    CLIPBOARD_HISTORY_LIMITS, CandidateRenderer, ClipboardConfig, ClipboardEdge, CodeRules,
    CommitKey, CommitKeys, CommitRoute, Config, DEFAULT_CLIPBOARD_EXCLUDED_APPS, DEFAULT_DOMAINS,
    DEFAULT_DOWNLOAD_CONNECT_TIMEOUT_SEC, DEFAULT_DOWNLOAD_MAX_RETRIES, DEFAULT_DOWNLOAD_PROXY,
    DEFAULT_DOWNLOAD_READ_TIMEOUT_SEC, DEFAULT_ENGLISH_CANDIDATES_ON,
    DEFAULT_ENGLISH_CANDIDATES_ON_LINUX, DEFAULT_ENGLISH_CANDIDATES_ON_MACOS,
    DEFAULT_ENGLISH_CANDIDATES_ON_WINDOWS, DEFAULT_GLASS_OPACITY, DEFAULT_ICON_DURATION_MS,
    DEFAULT_KEY_HINT_OPACITY, DEFAULT_PAGE_KEYS, DEFAULT_PAGE_SIZE, DEFAULT_SCHEME_DURATION_MS,
    DEFAULT_SETTINGS_OPACITY, DEFAULT_SETTINGS_OPACITY_DARK, DEFAULT_SETTINGS_OPACITY_LIGHT,
    DEFAULT_THEME, DictionariesConfig, DownloadConfig, DownloadMirror, DownloadProxy, EmojiCount,
    FontSize, GeneralConfig, HighlightKeys, KeyBinding, KeyCombo, KeyConflict, KeyHintMode,
    KeyScope, LEARNING_LANGUAGE_OFF, LayoutMode, LocalModel, LocalModelConfig, LogLevel,
    MAX_PAGE_SIZE, MAX_PHRASE_IMPORT_BYTES, MAX_SETTINGS_OPACITY, MIN_SETTINGS_OPACITY,
    MarkerFactor, ModelFilesStamp, Modifiers, NumpadDigit, PAGE_KEY_OPTIONS, PageKeys,
    PanelDensity, PickCharKeys, PopupIconStyle, PreeditMode, QuickSelectKeys, ResolvedScopes,
    ReverseLookupConfig, Scheme, SchemeProfileOverride, SchemeTypeOverride, SchemeUserMeta,
    SettingsBackdrop, SettingsTint, ShapeMixTier, ShiftLetter, ShortcodePriorityMode,
    ShortcutConfig, StatusBarConfig, StatusModeIcon, SuperCommentConfig, SuperTipsConfig,
    SwitchKey, SwitchKeys, ThirdInputMethod, ToastPosition, TransientPopupConfig,
    UI_LANGUAGE_DEFAULT, UI_LANGUAGE_SYSTEM, UpdateChannel, UpdateConfig, WEBDAV_PASSWORD_ENV,
    WaveBwConfig, WebDavConfig, ZhiyiTier, appearance_label, export_phrases, export_settings,
    font_size_to_toml, gather_symbol_guide_conflict, import_phrases, import_settings,
    layout_mode_label, load_webdav_password, model_dir_stamp, preedit_mode_label,
    save_webdav_password, scheme_label, scheme_name, settings_opacity_default_for, slot_label,
    switch_key_label, switch_keys_describe, validate_key_bindings,
};
pub use config::{
    MAX_SPELLING_RULE_BYTES, SpellingInputError, SpellingRulesConfig, SpellingRulesSummary,
};
pub use error::ConfigError;
pub use scheme::{
    BOOT_GUARD_FILE, BootGuardRecord, CrashRecord, LAST_CRASH_FILE, PreparedScheme,
    SchemeBootGuard, SchemeCatalogItem, SchemeCatalogKind, SchemeMeta, SchemeSlot,
    SourcePriorityTier, apply_active_scheme_overlays, apply_overlay_to_engine,
    build_scheme_catalog, resolve_source_priority, scheme_switch_notice,
};
pub use user_dirs::UserDirs;
pub use yiime_ipc::protocol::{
    PrimarySchemeId, SchemeEpoch, ServerInstanceId, SwitchRequest, SwitchResult,
};
