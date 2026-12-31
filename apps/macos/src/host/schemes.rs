//! 方案增强、反查词典、静态语言模型热切换、方案轮切与简繁热切换。

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use yiime_core::TraditionalVariant;
use yiime_core::engine::ReverseTable;
use yiime_lm::{
    CompositeLanguageModel, LanguageModelFiles, OctagramModel, TrigramModel, ZHANGJU_FULL_FILE,
    ZHANGJU_LITE_FILE,
};
use yiime_platform::Config;

use super::Host;
use crate::app::paths;

impl Host {
    /// 装配静态三元语言模型与万象 `.gram` 模型，支持 `full / lite / auto / off` 与 `sentence_input` 总控。
    pub(super) fn reload_static_language_models(&mut self, config: &Config) {
        let effective_static_lm = if config.general.sentence_input {
            config.model.normalized_static_lm()
        } else {
            "off"
        };
        let oct_dir = resolve_octagram_dir(
            &config.model.octagram_dir,
            paths::user_models_dir().as_deref(),
        );
        let lm_files = paths::resources_dir()
            .ok()
            .and_then(|dir| LanguageModelFiles::find(&dir))
            .or_else(|| {
                paths::downloaded_models_dir().and_then(|dir| LanguageModelFiles::find(&dir))
            });
        install_static_language_models(
            &mut self.engine,
            lm_files.as_ref(),
            effective_static_lm,
            oct_dir.as_deref(),
        );
        self.applied_static_lm = effective_static_lm.to_owned();
        self.applied_octagram_dir = config.model.octagram_dir.trim().to_owned();
    }

    /// 装载当前方案简码、分号短语与方案符号引导表。
    pub(super) fn apply_scheme_shortcodes_and_symbols(&mut self, config: &Config) {
        if let Some(custom) = paths::custom_dir() {
            config.apply_shortcodes(&mut self.engine, &custom);
            let local_schemes = custom.join("schemes");
            let scope = config.shortcode_scope();
            self.engine
                .reload_semicolon_phrases_dir(&local_schemes, &scope);
            let trimmed = scope.trim();
            let guide = if trimmed.is_empty() {
                yiime_core::PreparedSymbolGuide::load(&local_schemes)
            } else {
                yiime_core::PreparedSymbolGuide::load_for_scheme(&local_schemes, trimmed)
            };
            self.engine.apply_prepared_symbol_guide(guide);
        } else {
            self.engine
                .set_shortcodes(yiime_core::ShortcodeTable::default());
        }
    }

    /// 装载自定义反查表（用户 `reverse/`、下载 `downloads/dicts/` 与随包 `Resources/reverse/` 的 `.yirev` / `.ymrev`）。
    pub(super) fn reload_reverse_tables(&mut self, config: &Config) {
        self.engine
            .set_reverse_settings(config.reverse_lookup.to_core_settings());
        if !config.reverse_lookup.enabled {
            self.engine.set_reverse_tables(Vec::new());
            return;
        }
        let mut paths_to_load = Vec::new();
        if let Some(dirs) = paths::user_dirs() {
            let rev_dir = dirs.reverse();
            let _ = std::fs::create_dir_all(&rev_dir);
            collect_reverse_files(&rev_dir, &mut paths_to_load);
            if config.dictionaries.component_reverse {
                collect_reverse_files(&dirs.downloaded_dicts(), &mut paths_to_load);
            }
        }
        if config.dictionaries.component_reverse
            && let Some(bundled) = paths::bundled_reverse_dir()
        {
            collect_reverse_files(&bundled, &mut paths_to_load);
        }
        let mut tables = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for path in paths_to_load {
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase();
            if !seen.insert(stem) {
                continue;
            }
            if let Some(table) = ReverseTable::load_bin(&path) {
                tracing::info!(path = %path.display(), "reverse lookup table loaded");
                tables.push(Arc::new(table));
            }
        }
        self.engine.set_reverse_tables(tables);
    }

    /// 快捷键在简体与上次使用的繁体之间切换输出字形，并持久化到 `config.toml`。
    pub fn toggle_traditional(&mut self) -> &'static str {
        let current = self.engine.traditional();
        let last = self.settings.config().general.last_traditional();
        let next = if current == TraditionalVariant::Off {
            last
        } else {
            self.settings
                .set_value("general", "last_traditional", current.key());
            TraditionalVariant::Off
        };
        self.settings
            .set_value("general", "traditional_variant", next.key());
        self.apply_config(false);
        let label = if next == TraditionalVariant::Off {
            "简体"
        } else {
            "繁體"
        };
        self.osd.show(label);
        label
    }

    /// 快捷键一键轮切方案（拼音 / 形码 / 显式音形混输槽位），写回配置并套用。
    pub fn cycle_scheme(&mut self) -> Option<String> {
        struct RingEntry {
            id: String,
            label: String,
            is_code: bool,
            mixed_phonetic: Option<String>,
        }

        let current_cfg = self.settings.config().clone();
        let user_dirs = paths::user_dirs()?;
        let custom = user_dirs.custom();
        let local_schemes_dir = custom.join("schemes");
        let schemes_dir = user_dirs.schemes_dir(&current_cfg.general.schemes_dir);
        let schemes_override =
            (!current_cfg.general.schemes_dir.trim().is_empty()).then_some(schemes_dir.as_path());
        let bundled = paths::bundled_schemes_dir();
        let manifest = yiime_platform::scheme_manifest::SchemeManifest::load_with_local_overrides(
            &schemes_dir,
            Some(&local_schemes_dir),
        );
        let code_schemes = yiime_platform::code_schemes::list_in(
            Some(&custom),
            schemes_override,
            bundled.as_deref(),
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
            if !ring.iter().any(|e| e.id == code.id) {
                ring.push(RingEntry {
                    id: code.id,
                    label: code.label,
                    is_code: true,
                    mixed_phonetic: None,
                });
            }
        }
        let active_key = current_cfg.general.scheme().key();
        for item in yiime_platform::build_scheme_catalog(
            Some(&custom),
            schemes_override,
            bundled.as_deref(),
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
        ring.retain(|entry| {
            let key = if entry.is_code {
                format!("code:{}", entry.id)
            } else {
                entry.id.clone()
            };
            let meta_blocked = current_cfg
                .scheme_meta
                .get(&key)
                .is_some_and(|m| m.needs_confirm);
            !meta_blocked && current_cfg.general.is_scheme_enabled(&key)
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
        let current_code = current_cfg.general.code().unwrap_or_default();
        let current_scheme = current_cfg.general.scheme.trim();
        let current_scheme = if current_scheme.is_empty() {
            "pinyin"
        } else {
            current_scheme
        };
        let current_idx = if !current_code.is_empty() && current_scheme != "none" {
            ring.iter().position(|e| {
                e.mixed_phonetic.as_deref() == Some(current_scheme) && e.id == current_code
            })
        } else if !current_code.is_empty() {
            ring.iter()
                .position(|e| e.mixed_phonetic.is_none() && e.is_code && e.id == current_code)
        } else {
            ring.iter()
                .position(|e| e.mixed_phonetic.is_none() && !e.is_code && e.id == current_scheme)
        };
        let next = &ring[current_idx.map_or(0, |i| (i + 1) % ring.len())];
        if let Some(phonetic) = &next.mixed_phonetic {
            self.settings
                .set_value("general", "scheme", phonetic.as_str());
            self.settings.set_value("general", "code", next.id.as_str());
        } else if next.is_code {
            self.settings.set_value("general", "scheme", "none");
            self.settings.set_value("general", "code", next.id.as_str());
        } else {
            self.settings
                .set_value("general", "scheme", next.id.as_str());
            self.settings.set_value("general", "code", "off");
        }
        self.apply_config(false);
        let notice = yiime_platform::scheme_switch_notice(Some(&next.label));
        self.osd.show(&next.label);
        Some(notice)
    }
}

pub(super) fn resolve_octagram_dir(
    configured: &str,
    user_models: Option<&Path>,
) -> Option<PathBuf> {
    let raw = configured.trim();
    if !raw.is_empty() {
        return Some(PathBuf::from(raw));
    }
    user_models.filter(|p| p.is_dir()).map(Path::to_path_buf)
}

pub(super) fn install_static_language_models(
    engine: &mut yiime_core::Engine,
    files: Option<&LanguageModelFiles>,
    static_lm: &str,
    octagram_dir: Option<&Path>,
) {
    let octagram = octagram_dir.and_then(|dir| match OctagramModel::open_dir(dir) {
        Ok(Some(model)) if model.can_score_runtime() => {
            tracing::info!(
                path = %model.path().display(),
                format = model.format(),
                "octagram .gram language model loaded"
            );
            Some(Arc::new(model))
        }
        Ok(Some(model)) => {
            tracing::warn!(
                format = model.format(),
                "octagram scoring unverified; skipping"
            );
            None
        }
        Ok(None) => None,
        Err(error) => {
            tracing::warn!(%error, dir = %dir.display(), "octagram .gram load failed");
            None
        }
    });
    if let Some(files) = files
        && let Some(model) = load_static_trigram(files, static_lm)
    {
        engine.set_phrase_model(Some(Arc::clone(&model) as _));
        if let Some(oct) = octagram {
            engine.set_language_model(Box::new(CompositeLanguageModel::new(oct, model)));
        } else {
            engine.set_language_model(Box::new(model));
        }
    } else {
        engine.set_phrase_model(None);
        if let Some(oct) = octagram {
            engine.set_language_model(Box::new(oct));
        } else {
            engine.set_language_model(Box::new(yiime_core::sentence::NoLanguageModel));
        }
    }
}

fn load_static_trigram(files: &LanguageModelFiles, static_lm: &str) -> Option<Arc<TrigramModel>> {
    let mode = match static_lm.trim().to_ascii_lowercase().as_str() {
        "full" => "full",
        "lite" => "lite",
        "off" => "off",
        _ => "auto",
    };
    if mode == "off" {
        tracing::info!("static trigram model disabled (static_lm = off)");
        return None;
    }
    let mut candidates = Vec::new();
    if let Some(dir) = files.path().parent() {
        let base_names: &[&str] = if mode == "lite" {
            &[ZHANGJU_LITE_FILE]
        } else {
            &[ZHANGJU_FULL_FILE, ZHANGJU_LITE_FILE]
        };
        for name in base_names {
            let old = dir.join(name);
            for p in [old.with_extension("yim"), old.with_extension("ymm"), old] {
                if p.is_file() && !candidates.contains(&p) {
                    candidates.push(p);
                }
            }
        }
    }
    if mode != "lite" && files.path().is_file() && !candidates.contains(&files.path().to_path_buf())
    {
        candidates.push(files.path().to_path_buf());
    }
    for path in candidates {
        let started = Instant::now();
        match TrigramModel::open(&path) {
            Ok(model) => {
                let model = Arc::new(model);
                let meta = model.metadata();
                tracing::info!(
                    mode,
                    path = %path.display(),
                    name = meta.map_or("raw", |m| m.name.as_str()),
                    version = meta.map_or("raw", |m| m.version.as_str()),
                    load_ms = started.elapsed().as_millis(),
                    "trigram language model loaded"
                );
                return Some(model);
            }
            Err(error) => {
                tracing::warn!(%error, path = %path.display(), "trigram model load failed");
            }
        }
    }
    None
}

fn collect_reverse_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut found: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && path
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| {
                        ext.eq_ignore_ascii_case("yirev") || ext.eq_ignore_ascii_case("ymrev")
                    })
        })
        .collect();
    found.sort();
    out.extend(found);
}
