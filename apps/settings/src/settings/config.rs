//! 写配置文件：原地改一项再重读，输入法热加载它。

use yiime_download::OfflineModelInstall;
use yiime_platform::{Config, LocalModel};

use crate::jobs::model_index::ModelEntry;

use super::Settings;

impl Settings {
    pub(super) fn write(&mut self, section: &str, key: &str, value: impl Into<toml_edit::Value>) {
        self.write_many([(section, key, value.into())]);
    }

    /// 滑块拖动期间节流写盘的 4 个连续百分比配置项（`WAZ.13`）。
    pub(super) fn is_debounced_slider_key(section: &str, key: &str) -> bool {
        matches!(
            (section, key),
            (
                "general",
                "glass_opacity"
                    | "panel_opacity"
                    | "key_hint_opacity"
                    | "key_hint_size"
                    | "settings_opacity"
            ) | ("status_bar", "size")
        )
    }

    /// 先即时更新内存预览值，150ms 无新拖动后再合并落盘（无 `waker` 的测试态直接写盘）。
    pub(super) fn queue_slider_write(
        &mut self,
        section: &'static str,
        key: &'static str,
        value: toml_edit::Value,
    ) {
        if let Some(raw) = value.as_integer() {
            let clamped = raw.clamp(0, 255) as u8;
            match (section, key) {
                ("general", "glass_opacity") => self.config.general.glass_opacity = clamped,
                ("general", "panel_opacity") => self.config.general.panel_opacity = clamped,
                ("general", "key_hint_opacity") => self.config.general.key_hint_opacity = clamped,
                ("general", "key_hint_size") => self.config.general.key_hint_size = clamped,
                ("general", "settings_opacity") => {
                    self.config.general.settings_opacity = clamped.clamp(
                        crate::view::palette::OPACITY_MIN_PCT,
                        crate::view::palette::OPACITY_MAX_PCT,
                    );
                    self.queue_backdrop_command();
                }
                ("status_bar", "size") => self.config.status_bar.size = clamped,
                _ => {}
            }
        }
        if let Some(slot) = self
            .pending_slider_writes
            .iter_mut()
            .find(|(s, k, _)| *s == section && *k == key)
        {
            slot.2 = value;
        } else {
            self.pending_slider_writes.push((section, key, value));
        }
        if self.waker.is_none() {
            let _ = self.flush_pending_slider_writes();
            return;
        }
        let delay = std::time::Duration::from_millis(150);
        self.pending_slider_deadline = Some(std::time::Instant::now() + delay);
        self.arm_slider_debounce(delay);
    }

    pub(super) fn arm_slider_debounce(&mut self, delay: std::time::Duration) {
        if self.slider_debounce_armed {
            return;
        }
        if let Some(waker) = self.waker.clone() {
            self.slider_debounce_armed = true;
            let _ = std::thread::Builder::new()
                .name("yiime-slider-debounce".to_owned())
                .spawn(move || {
                    std::thread::sleep(delay);
                    waker.wake();
                });
        }
    }

    pub(super) fn flush_pending_slider_writes(&mut self) -> bool {
        self.slider_debounce_armed = false;
        self.pending_slider_deadline = None;
        if self.pending_slider_writes.is_empty() {
            return false;
        }
        let edits = std::mem::take(&mut self.pending_slider_writes);
        self.write_many(edits)
    }

    /// 相关参数一次持久化，避免输入法看到半套变更，或每改一项就同步重刷设置。
    pub(super) fn write_many<'a>(
        &mut self,
        edits: impl IntoIterator<Item = (&'a str, &'a str, toml_edit::Value)>,
    ) -> bool {
        self.slider_debounce_armed = false;
        self.pending_slider_deadline = None;
        let mut combined: Vec<(&'a str, &'a str, toml_edit::Value)> =
            std::mem::take(&mut self.pending_slider_writes)
                .into_iter()
                .collect();
        combined.extend(edits);
        for (section, key, val) in &combined {
            self.draft.set(*section, *key, "", val.to_string());
        }
        match Config::edit_and_load(&self.path, combined) {
            Ok(config) => {
                let committed = self.draft.take_all();
                self.effective.commit_changes(&committed);
                self.apply_loaded_config(config);
                true
            }
            Err(error) => {
                self.draft.discard();
                // 解析诊断可能附带配置片段；对日志只写失败类型，不回显设置值。
                tracing::error!("Settings transaction failed");
                self.config_error = Some(error.to_string());
                false
            }
        }
    }

    /// 兼容旧配置：如果 `[general] font` 还有非空全局字体，把它迁到当前主题名下并清空全局项，
    /// 避免切去新主题或导入带字体主题时把旧全局字体串过去。
    pub(super) fn migrate_legacy_font(&mut self) {
        let legacy = self.config.general.font.trim().to_owned();
        if legacy.is_empty() {
            return;
        }
        let theme_id = self.config.general.theme_id().to_owned();
        let mut edits = vec![("general", "font", "".into())];
        if !self.config.theme_fonts.contains_key(&theme_id) {
            edits.push(("theme_fonts", theme_id.as_str(), legacy.into()));
        }
        self.write_many(edits);
    }

    /// 记住当前主题的自定义字体（空串为「跟随主题」）。
    pub(super) fn set_theme_font(&mut self, font: String) {
        let theme_id = self.config.general.theme_id().to_owned();
        let mut edits = vec![("theme_fonts", theme_id.as_str(), font.into())];
        if !self.config.general.font.trim().is_empty() {
            edits.push(("general", "font", "".into()));
        }
        self.write_many(edits);
    }

    /// 一键关闭宿主背景自适应，并将覆盖当前主题的参数全部归零回退至主题默认设置。
    pub(super) fn reset_theme_defaults(&mut self) {
        let theme_id = self.config.general.theme_id().to_owned();
        let edits: Vec<(&str, &str, toml_edit::Value)> = vec![
            ("general", "adaptive_backdrop", false.into()),
            ("general", "appearance", "system".into()),
            ("general", "theme_light", "".into()),
            ("general", "theme_dark", "".into()),
            (
                "general",
                "glass_opacity",
                i64::from(yiime_platform::DEFAULT_GLASS_OPACITY).into(),
            ),
            ("general", "panel_opacity", 0_i64.into()),
            ("general", "corner_radius", 0_i64.into()),
            ("general", "candidate_font_size", 0.0_f64.into()),
            ("general", "annotation_font_size", 0.0_f64.into()),
            ("general", "candidate_font_weight", 0_i64.into()),
            ("general", "font", "".into()),
            ("theme_fonts", theme_id.as_str(), "".into()),
        ];
        if self.write_many(edits) {
            self.notice = Some((
                "themes",
                crate::i18n::tr("appearance.reset_theme_defaults_ok").to_owned(),
            ));
        }
    }

    /// 开清单里的一个模型（写 `name`，知意再写用哪一版，最后打开 `enabled`），`None` 是关掉、不用模型（选的留着）。
    /// 静态语言模型（`Engine::StaticLm`）单独读写 `model.static_lm`，不连带禁用神经模型或 Octagram。
    pub(super) fn use_model(&mut self, entry: Option<&ModelEntry>) {
        if let Some(entry) = entry
            && entry.engine == crate::jobs::model_index::Engine::StaticLm
        {
            self.write("model", "static_lm", "auto");
            return;
        }
        let model = entry.and_then(|entry| Some((entry, entry.engine.local_model()?)));
        let mut edits = vec![("model", "enabled", model.is_some().into())];
        if let Some((entry, model)) = model {
            edits.push(("model", "name", model.key().into()));
            if model == LocalModel::Zhiyi {
                edits.push(("model", "zhiyi_model", entry.id.as_str().into()));
            }
        }
        self.write_many(edits);
    }

    /// 切换静态语言模型开关（关闭写 `"off"`，开启恢复 `"auto"`）。
    pub(super) fn toggle_static_lm(&mut self, on: bool) {
        self.write("model", "static_lm", if on { "auto" } else { "off" });
    }

    /// 清单里的这个模型是不是正开着。
    pub fn model_on(&self, entry: &ModelEntry) -> bool {
        let model = &self.config.model;
        if entry.engine == crate::jobs::model_index::Engine::StaticLm {
            return model.normalized_static_lm() != "off";
        }
        model.enabled
            && entry.engine.local_model() == Some(model.name)
            && (model.name != LocalModel::Zhiyi || model.zhiyi_model == entry.id)
    }

    /// 离线导入模型完成后自动启用（在模型清单里的走 `use_model`，自定义目录按目录文件识别）。
    pub(super) fn use_offline_model(&mut self, installed: &OfflineModelInstall) {
        if let Some(entry) = self.model_index.entry(&installed.model_id) {
            self.use_model(Some(&entry));
            return;
        }
        let dir = &installed.install_dir;
        if dir.join("model.safetensors").is_file()
            || dir.join("sentence-model.safetensors").is_file()
            || dir.join("laya.int8g.onnx").is_file()
        {
            self.write_many([
                ("model", "name", LocalModel::Zhiyi.key().into()),
                ("model", "zhiyi_model", installed.model_id.as_str().into()),
                ("model", "enabled", true.into()),
            ]);
        } else {
            self.write_many([
                ("model", "name", LocalModel::Tongbian.key().into()),
                ("model", "enabled", true.into()),
            ]);
        }
    }

    pub(super) fn write_list(&mut self, section: &str, key: &str, values: &[String]) {
        let mut array = toml_edit::Array::new();
        for value in values {
            array.push(value.as_str());
        }
        self.write(section, key, array);
    }

    pub(super) fn reload(&mut self) {
        match Config::load(&self.path) {
            Ok(config) => self.apply_loaded_config(config),
            Err(error) => {
                tracing::error!("Could not reload settings");
                self.config_error = Some(error.to_string());
            }
        }
    }

    pub(super) fn apply_loaded_config(&mut self, config: Config) {
        if self.config.model.ollama_host != config.model.ollama_host
            || self.config.model.ollama_model != config.model.ollama_model
            || self.config.model.ollama_dir != config.model.ollama_dir
        {
            self.ollama.cancel();
        }
        if self.cloud_test.running() && self.config.predict != config.predict {
            self.cloud_test.cancel();
            self.notice = Some(("cloud", crate::i18n::tr("cloud_test.cancelled").to_owned()));
        }
        if self.config.download != config.download {
            self.download.set_config(config.download.clone());
        }
        if self.config.spelling_rules.rules != config.spelling_rules.rules {
            self.spelling_editor.sync(
                super::spelling::SpellingKind::Correction,
                &config.spelling_rules.rules,
            );
        }
        if self.config.tolerant_spelling_rules.rules != config.tolerant_spelling_rules.rules {
            self.tolerant_spelling_editor.sync(
                super::spelling::SpellingKind::Tolerant,
                &config.tolerant_spelling_rules.rules,
            );
        }
        self.config = config;
        self.config_error = None;
    }
}
