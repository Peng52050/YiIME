//! 配置热加载：config.toml 改了就整份重新套用到 Engine 与窗口；激活期间的定时事务。

mod text_replacements;
mod watch;

pub(super) use text_replacements::TextReplacement;
pub(super) use watch::ConfigWatch;

use yiime_platform::Config;
use yiime_render::TextSizes;

use super::init::{glossary_files, glossary_path, load_english_glossary, load_glossary};
use super::*;

impl Host {
    /// 把当前配置推给 Engine 与界面：模糊音 / 模式键 / 翻页 / 外观直接设；学习语言变了换释义表；
    /// `[predict]` 变了（或 `force`）才重建 Predictor；最后刷新云朵标识、菜单勾选与设置窗口。
    pub fn apply_config(&mut self, force: bool) {
        let config = self.settings.config().clone();
        self.engine.set_fuzzy(config.fuzzy.clone());
        self.engine.set_traditional(config.general.traditional());
        self.engine
            .set_full_width_punctuation(config.general.full_width_punctuation);
        let pair = (
            config.general.pair_punctuation,
            config.general.english_pair_punctuation,
        );
        self.engine.set_pair_punctuation(pair.0, pair.1);
        let (disabled, custom) = config.general.parse_pair_rules();
        self.engine.set_pair_rules(disabled, custom);
        self.engine
            .set_rime_punctuation(&config.general.rime_punctuation);
        // 只在运行中从关打开时申请辅助功能权限；启动时就开着（老配置文件里写着 true）不弹，没授权就只插左半边
        let newly_enabled = self
            .applied_pair_punctuation
            .is_some_and(|(prev_zh, _)| pair.0 && !prev_zh);
        self.applied_pair_punctuation = Some(pair);
        if newly_enabled && !crate::imk::synthetic::has_access() {
            crate::imk::synthetic::request_access();
        }
        self.apply_custom_phrases(&config);
        self.engine.set_mode_keys(config.shortcut.mode);
        self.engine.set_chinese_first(config.general.chinese_first);
        self.engine
            .set_spelling_correction(config.general.spelling_correction);
        yiime_platform::apply_spelling_rules(&mut self.engine, &config);
        self.engine
            .set_zero_initial_abbreviation(config.general.zero_initial_abbreviation);
        self.engine
            .set_emoji_limit(usize::from(config.general.emoji.get()));
        self.engine
            .set_kaomoji_limit(usize::from(config.general.kaomoji.get()));
        self.engine
            .set_symbol_limit(usize::from(config.general.symbols.get()));
        self.engine
            .set_english_in_chinese(config.general.english_in_chinese);
        self.engine
            .set_english_max_in_chinese(config.general.english_max_in_chinese());
        self.engine
            .set_english_min_position(config.general.english_min_position());
        self.engine.set_auto_space(config.general.auto_space);
        self.engine
            .set_english_punct_after_alnum(config.general.english_punct_after_alnum);
        self.engine
            .set_half_width_symbols(&config.general.half_width_symbols);
        self.engine
            .set_shift_letter_compose(config.general.shift_letter.compose());
        self.apply_scheme(&config);
        self.apply_scheme_shortcodes_and_symbols(&config);
        self.engine.set_aux_mode(config.general.aux_code_mode());
        let aux_key = config.effective_aux_code_key();
        self.engine
            .set_aux_code_key(aux_key, config.general.page_keys());
        self.engine.set_aux_gather_key(
            config.general.aux_code_gather_key(),
            config.general.page_keys(),
        );
        self.engine
            .set_aux_keep_empty(config.general.aux_code_keep_empty);
        self.engine.set_aux_enabled(config.aux_code.enabled);
        self.engine
            .set_phrase_aux_enabled(config.general.phrase_aux_enabled);
        self.engine.set_aux_alphabet(&config.aux_code.alphabet);
        self.engine.set_aux_show(config.general.aux_code_show);
        self.engine
            .set_aux_weighting(config.general.aux_code_weighting);
        self.engine.set_show_tones(config.general.show_tones);
        self.engine
            .set_u_mode_stroke_hint(config.general.u_mode_stroke_hint);
        self.engine
            .set_v_mode_clipboard_cb(config.general.v_mode_clipboard_cb);
        self.engine
            .set_calendar_shortcuts_first(config.general.calendar_shortcuts_first);
        self.engine
            .set_letter_guide_runv(config.general.letter_guide_runv);
        self.engine
            .set_letter_guide_runv_keys(&config.general.letter_guide_runv_keys);
        self.engine
            .set_symbol_guide_key(config.general.symbol_guide_key());
        self.engine.set_stats_enabled(config.general.stats_enabled);
        self.engine
            .set_delimiter_single_char_first(config.general.delimiter_single_char_first_mode());
        self.engine
            .set_auto_word_mode(config.general.auto_word_mode_value());
        self.engine
            .set_user_word_code_rule(config.general.user_word_code_rule_value());
        self.engine
            .set_user_word_priority_top(config.super_comment.priority_top());
        self.engine
            .set_shortcode_priority_mode(config.shortcode_priority_mode().to_core());
        self.engine.set_tips_enabled(config.super_tips.enabled);
        self.engine
            .set_reverse_settings(config.reverse_lookup.to_core_settings());
        self.engine
            .set_auto_frequency(config.general.auto_frequency);
        self.engine
            .set_sentence_input(config.general.sentence_input);
        self.engine
            .set_next_marks_per_page(config.model.next_marks_per_page);
        self.aux_code_show = config.general.aux_code_show;
        if force || self.applied_aux_code.as_ref() != Some(&config.aux_code) {
            self.reload_aux_codes();
        }
        if let Some(dirs) = paths::user_dirs() {
            let schemes_dir = dirs.root().join("schemes");
            let stamp = yiime_core::TipsTable::dir_stamp(&schemes_dir);
            if force || stamp != self.tips_stamp {
                self.tips_stamp = stamp;
                self.engine.reload_tips_dir(&schemes_dir);
            }
        }
        self.engine
            .set_shuangpin_raw_preedit(config.general.shuangpin_raw_preedit);
        self.engine
            .set_shuangpin_raw_window(config.general.shuangpin_raw_window);
        self.engine
            .set_shuangpin_full_pinyin(config.general.shuangpin_full_pinyin);
        self.engine
            .set_hold_selections(config.general.hold_selections);
        self.engine
            .set_context_memory(config.model.context_memory_seconds);
        self.engine
            .set_scene_global_fallback(config.model.scene_global_fallback);
        self.engine.set_learning(config.general.learning);
        self.engine
            .set_auto_phrase(config.auto_phrase.enabled, config.auto_phrase.max_chars);
        logging::set_level(config.general.log_level);
        let conflicts = yiime_platform::validate_key_bindings(&config, None);
        for conflict in &conflicts {
            tracing::warn!(%conflict, "config key binding conflict ignored");
        }
        let allowed =
            |binding: yiime_platform::KeyBinding| !conflicts.iter().any(|c| c.secondary == binding);
        self.translation_keys = config.shortcut.translation_keys();
        self.translate_keys = config.shortcut.translate_selection;
        // 中英切换键：macOS 只认单击 Shift（勾上后 Caps Lock 退化成只管大小写），其余勾选项不用但要说一声。
        // 关掉英文模式时 Shift 与 Caps Lock 两条路都不切；默认英文与按应用记忆只在勾了单击 Shift 时生效
        self.mode_switch.apply_policy(
            config.general.english_mode && config.shortcut.switch_mode.shift,
            !config.general.english_mode,
            config.general.default_english,
            config.general.remember_mode_per_app,
        );
        self.mode_switch.set_third_enabled(
            config.general.double_shift_input == yiime_platform::ThirdInputMethod::Vietnamese,
        );
        if config.shortcut.switch_mode.control || config.shortcut.switch_mode.ctrl_alt_space {
            // macOS IMK 技术限制（SwitchKeyCombos 维持 NotApplicable）：
            // WindowServer 会在 `handleEvent:` 前吞掉 `Ctrl+Space`（系统输入源切换）与 `Ctrl+方向键`（调度中心/空间切换），
            // 输入法无法感知这些被截走的组合键，松开 Ctrl 会被误判为「单击 Ctrl」导致误切中英。
            tracing::warn!(
                "macOS only supports single-tap Shift as IME mode switch key; control / ctrl+alt+space ignored (system hotkeys swallowed before IMK handleEvent:)"
            );
        }
        self.punctuation_keys = config
            .shortcut
            .toggle_punctuation
            .filter(|_| allowed(yiime_platform::KeyBinding::TogglePunctuation));
        self.predict_keys = config.shortcut.predict;
        self.translate_panel_keys = config.shortcut.translate_panel;
        self.next_word_keys = next_word_key(&config.shortcut)
            .filter(|_| allowed(yiime_platform::KeyBinding::NextWord));
        self.commit_keys = config.shortcut.commit_keys();
        self.numpad_digit = config.general.numpad_digit;
        self.toggle_traditional_keys = config
            .shortcut
            .toggle_traditional
            .filter(|_| allowed(yiime_platform::KeyBinding::ToggleTraditional));
        self.single_chars_keys = config
            .shortcut
            .single_chars
            .filter(|_| allowed(yiime_platform::KeyBinding::SingleChars));
        self.pick_char_keys = config
            .shortcut
            .pick_char
            .filter(|_| allowed(yiime_platform::KeyBinding::PickChar));
        self.pick_char_pair = config
            .shortcut
            .pick_char_pair()
            .filter(|_| allowed(yiime_platform::KeyBinding::PickCharKeys));
        self.pronounce_keys = config
            .shortcut
            .pronounce
            .filter(|_| allowed(yiime_platform::KeyBinding::Pronounce));
        self.switch_scheme_keys = config
            .shortcut
            .switch_scheme
            .filter(|_| allowed(yiime_platform::KeyBinding::SwitchScheme));
        self.charset_filter_keys = config
            .shortcut
            .charset_filter
            .filter(|_| allowed(yiime_platform::KeyBinding::CharsetFilter));
        self.super_tips_toggle_keys = config
            .super_tips
            .toggle_shortcut
            .filter(|_| allowed(yiime_platform::KeyBinding::SuperTipsToggle));
        self.toggle_ding_mode_keys = config
            .shortcut
            .toggle_ding_mode
            .filter(|_| allowed(yiime_platform::KeyBinding::ToggleDingMode));
        self.commit_make_word_keys = config
            .shortcut
            .commit_make_word
            .filter(|_| allowed(yiime_platform::KeyBinding::CommitMakeWord));
        self.sequence_forward_keys = config
            .shortcut
            .sequence_forward
            .filter(|_| allowed(yiime_platform::KeyBinding::SequenceForward));
        self.sequence_backward_keys = config
            .shortcut
            .sequence_backward
            .filter(|_| allowed(yiime_platform::KeyBinding::SequenceBackward));
        self.sequence_reset_keys = config
            .shortcut
            .sequence_reset
            .filter(|_| allowed(yiime_platform::KeyBinding::SequenceReset));
        self.sequence_pin_keys = config
            .shortcut
            .sequence_pin
            .filter(|_| allowed(yiime_platform::KeyBinding::SequencePin));
        self.single_char_delimiter = config.general.single_char_delimiter_char();
        self.syllable_jump = config.shortcut.syllable_jump;
        self.quick_select = config.shortcut.quick_select_keys();
        self.page_size = config.general.page_size();
        self.cloud_slots = config.predict.slots;
        self.page_keys = config.general.page_keys();
        self.extra_page_keys = config.shortcut.extra_page_keys;
        self.highlight_keys = config.shortcut.highlight_keys;
        self.extra_candidate_navigation = config.shortcut.extra_candidate_navigation;
        self.punct_commits = config.general.punct_commits;
        self.preedit_mode = config.general.preedit;
        self.translation_pos = config.general.translation_pos;
        // 音标既要壳知道（画的时候用淡色），也要引擎知道（候选的 reading 才有内容）；
        // 只设壳这边的话，开关打开后候选上什么都不会出现
        self.engine
            .set_show_english_pronunciation(config.general.show_english_pronunciation);
        self.show_english_pronunciation = config.general.show_english_pronunciation;
        self.candidate_diff_highlight = config.general.candidate_diff_highlight;
        self.english_candidates = config.general.english_candidates;
        self.apps = config.apps.clone();
        self.window.set_appearance(config.general.appearance());
        self.key_hint_mode = config.general.key_hint;
        self.window
            .set_key_hint_opacity(config.general.key_hint_opacity());
        self.window
            .set_key_hint_size(config.general.key_hint_size());
        self.window.set_layout(config.general.layout);
        self.reverse_above = config.general.vertical_reverse_above;
        self.window
            .set_reverse_above(config.general.vertical_reverse_above);
        if self.layout != config.general.layout
            || self.horizontal_grid != config.general.horizontal_grid
            || self.vertical_grid != config.general.vertical_grid
            || self.tab_grid != config.general.tab_grid
            || self.grid_page_keys != config.general.grid_page_keys
        {
            self.layout = config.general.layout;
            self.horizontal_grid = config.general.horizontal_grid;
            self.vertical_grid = config.general.vertical_grid;
            self.tab_grid = config.general.tab_grid;
            self.grid_page_keys = config.general.grid_page_keys;
            self.session.collapse();
        }
        self.window.set_font(config.active_font());
        self.window
            .set_material_support(config.general.glass_backdrop);
        self.window
            .set_material_tint_opacity(Some(config.general.glass_opacity()));
        self.themes.refresh();
        self.applied_theme_overrides_stamp = paths::user_dirs().map(|dirs| {
            crate::candidates::theme_overrides_stamp(dirs.root(), config.general.theme_id())
        });
        self.window.set_render_theme(self.render_theme(&config));
        self.window.set_renderer(config.general.renderer);
        self.apply_learning_language(&config.general);
        if self.input_log_enabled != Some(config.general.input_log) {
            self.input_log_enabled = Some(config.general.input_log);
            self.open_input_log(config.general.input_log);
        }
        if force || config.predict != self.applied_predict {
            let usage = paths::user_dirs().map(|dirs| dirs.records().join(API_USAGE_FILE));
            yiime_predict::CloudServices::load(&config.predict, usage).install(&mut self.engine);
            self.monitor.stop();
            self.sentence = None;
            self.applied_predict = config.predict.clone();
        }
        let glossaries_toggled = config.dictionaries.disabled_glossaries
            != self.applied_dictionaries.disabled_glossaries;
        let component_toggled =
            config.dictionaries.component_reverse != self.applied_dictionaries.component_reverse;
        if force || config.dictionaries != self.applied_dictionaries {
            self.reload_dictionaries();
        }
        if force || glossaries_toggled {
            self.reload_glossaries();
        }
        if force || component_toggled || config.reverse_lookup != self.applied_reverse_lookup {
            self.applied_reverse_lookup = config.reverse_lookup.clone();
            self.reload_reverse_tables(&config);
        }
        let next_static_lm = if config.general.sentence_input {
            config.model.normalized_static_lm()
        } else {
            "off"
        };
        let next_octagram_dir = config.model.octagram_dir.trim();
        if force
            || next_static_lm != self.applied_static_lm
            || next_octagram_dir != self.applied_octagram_dir
        {
            self.reload_static_language_models(&config);
        }
        // 开关、选的模型、知意版本或模型目录文件快照变了就重载；档位、前文记多久当场改
        self.model_dirs = Host::build_model_dirs();
        let model_stamp = self.model_dirs.stamp(&config.model);
        let same = self
            .applied_model
            .as_ref()
            .is_some_and(|model| model.loads_same_model(&config.model))
            && model_stamp == self.applied_model_stamp;
        if !same {
            self.unload_local_model();
            self.model_hibernated = false;
            if config.model.enabled {
                self.load_local_model(&config.model);
            }
        }
        self.applied_model = Some(config.model.clone());
        self.applied_model_stamp = model_stamp;
        self.refresh_choice_tier();
        let cloud_active = self.engine.prediction_enabled();
        self.indicator.set_enabled(config.general.menubar_indicator);
        self.indicator.set_cloud(cloud_active);
        self.refresh_mode_ui();
        self.menu.sync(&config, cloud_active, self.settings.error());
        let key_present = config
            .predict
            .api_key
            .as_deref()
            .is_some_and(|key| !key.trim().is_empty())
            || std::env::var(&config.predict.api_key_env).is_ok_and(|key| !key.trim().is_empty());
        self.dictionary_list = self.dictionary_infos();
        self.preferences.sync(
            &config,
            key_present,
            self.settings.error(),
            &self.dictionary_list,
            &self.update_status,
        );
        self.sync_update();
        super::clipboard_process::sync(config.clipboard.enabled);
    }

    /// 配置里的自定义短语，`[general] system_text_replacements` 开着时再并上系统的文本替换，一起推给 Engine。
    fn apply_custom_phrases(&mut self, config: &yiime_platform::Config) {
        let phrases = if config.general.system_text_replacements {
            yiime_core::custom_phrase::merge_replacements(
                &config.custom_phrases,
                self.text_replacements
                    .iter()
                    .map(|(code, text)| (code.as_str(), text.as_str())),
            )
        } else {
            config.custom_phrases.clone()
        };
        if let Err(error) = self.engine.set_custom_phrases(phrases) {
            tracing::warn!(%error, "自定义短语配置未应用");
        }
    }

    /// 重读系统的文本替换（激活输入法时调，系统设置里改过就能跟上）；列表变了才重新套用短语。
    pub fn refresh_text_replacements(&mut self) {
        let latest = text_replacements::read_system();
        if latest == self.text_replacements {
            return;
        }
        tracing::info!(count = latest.len(), "系统文本替换已读取");
        self.text_replacements = latest;
        let config = self.settings.config().clone();
        if config.general.system_text_replacements {
            self.apply_custom_phrases(&config);
        }
    }

    /// 学习语言变了就换释义表，`off` 换成不翻译；文件缺失或坏了保持原样，只记日志。
    pub(super) fn apply_learning_language(&mut self, general: &GeneralConfig) {
        if general.learning_language_off() {
            if self.learning_language.take().is_some() {
                self.engine.set_translator(Box::new(NoTranslator));
                tracing::info!("学习语言已关，不显示译文");
            }
            return;
        }
        let code = general.learning_language.as_str();
        let Ok(language) = code.parse::<Language>() else {
            tracing::warn!(code, "unknown learning language; keeping current");
            return;
        };
        if !self
            .settings
            .config()
            .dictionaries
            .is_glossary_enabled(&format!("glossary-{}", language.code()))
        {
            if self.learning_language.take().is_some() {
                self.engine.set_translator(Box::new(NoTranslator));
            }
            return;
        }
        if self.learning_language == Some(language) {
            return;
        }
        match load_glossary(language) {
            Ok(glossary) => {
                tracing::info!(
                    language = language.code(),
                    glosses = glossary.len(),
                    "glossary switched"
                );
                self.engine.set_translator(Box::new(glossary));
                self.learning_language = Some(language);
            }
            Err(error) => tracing::warn!(%error, "glossary load failed; keeping current"),
        }
    }

    /// 配置文件被手改过就热加载；激活输入法时和监视定时器都会调。
    pub fn reload_config_if_changed(&mut self) {
        if self.settings.reload_if_changed() {
            self.apply_config(false);
        }
        self.reload_aux_codes_if_changed();
        if self.engine.composition().is_empty() && code_word_files() != self.code_word_files {
            let config = self.settings.config().clone();
            self.apply_scheme(&config);
        }
        if super::dictionaries::dictionary_files() != self.dictionary_files {
            self.reload_dictionaries();
        }
        let glossaries = glossary_files();
        if glossaries != self.glossary_files {
            self.glossary_files = glossaries;
            self.reload_glossaries();
        }
        let model_config = self.settings.config().model.clone();
        let model_stamp = self.model_dirs.stamp(&model_config);
        if model_stamp != self.applied_model_stamp {
            self.unload_local_model();
            self.model_hibernated = false;
            self.applied_model_stamp = model_stamp;
            if model_config.enabled {
                self.load_local_model(&model_config);
            }
        }
    }

    /// 下载装上（或更新了）释义表：重算有表的学习语言，英→中表与当前学习语言的表都重装。
    fn reload_glossaries(&mut self) {
        self.languages = GLOSSARY_LANGUAGES
            .into_iter()
            .filter(|language| glossary_path(*language).is_ok())
            .collect();
        let zh_enabled = self
            .settings
            .config()
            .dictionaries
            .is_glossary_enabled("glossary-zh");
        match zh_enabled.then(load_english_glossary).flatten() {
            Some(glossary) => self.engine.set_english_translator(Box::new(glossary)),
            None => self.engine.set_english_translator(Box::new(NoTranslator)),
        }
        self.learning_language = None;
        let general = self.settings.config().general.clone();
        self.apply_learning_language(&general);
    }

    /// 激活期间的定时器每秒调一次：看配置文件，再看学习数据要不要落盘。
    /// 学习数据原本只在停用输入法时保存，进程被 launchd 杀掉就丢一整段；现在最多丢 [`LEARNING_FLUSH_INTERVAL`] 这么久。
    /// 配置里选的主题，盖上设置里的字号、字重、密度预设（`WBM.4`）、`ThemeColorOverrides`、圆角与动画开关。
    fn render_theme(&self, config: &Config) -> yiime_render::Theme {
        let general = &config.general;
        let sizes = TextSizes {
            candidate: general.candidate_font_size.get(),
            annotation: general.annotation_font_size.get(),
        };
        let corner_radius =
            (general.corner_radius > 0).then_some(f32::from(general.corner_radius.clamp(2, 32)));
        let overrides = paths::user_dirs()
            .map(|dirs| {
                yiime_render::ThemeColorOverrides::load_for_theme(dirs.root(), general.theme_id())
            })
            .unwrap_or_default();
        let base = self
            .themes
            .resolve(general.theme_id(), false)
            .with_text_sizes(sizes)
            .with_candidate_weight(general.candidate_font_weight())
            .with_user_font(!config.active_font().is_empty())
            .with_animations(general.animations)
            .with_corner_radius(corner_radius);
        crate::candidates::apply_render_overrides(base, general.compact_panel, &overrides)
    }

    /// 没有新数据时 flush 是空操作（各表按 dirty 位判断），不会每分钟碰一次磁盘。
    pub fn tick(&mut self) {
        self.reload_config_if_changed();
        // 用户主题目录里的 theme.json 或 theme-overrides/<id>.toml 改了就重读，当前主题当场换上（边改主题边看效果）
        let config = self.settings.config().clone();
        let next_override_stamp = paths::user_dirs().map(|dirs| {
            crate::candidates::theme_overrides_stamp(dirs.root(), config.general.theme_id())
        });
        let overrides_changed = next_override_stamp != self.applied_theme_overrides_stamp;
        if self.themes.refresh() || overrides_changed {
            self.applied_theme_overrides_stamp = next_override_stamp;
            tracing::info!(
                id = config.general.theme_id(),
                overrides_changed,
                "主题或配色覆写有变化，已热重载"
            );
            self.window.set_render_theme(self.render_theme(&config));
        }
        let learned = self.engine.poll_glosses();
        if learned > 0 {
            tracing::info!(learned, "释义兜底写入个人释义表");
        }
        if self.last_flush.elapsed() >= LEARNING_FLUSH_INTERVAL {
            self.engine.flush_learning();
            self.last_flush = std::time::Instant::now();
        }
        if let Some(updates) = &self.updates {
            updates.poll(&self.settings.config().update);
        }
        self.maybe_hibernate_local_model();
        self.sync_update();
    }

    /// 检查更新的状态变了就刷菜单里的「有新版本」与「关于」页；没变什么都不做。
    pub fn sync_update(&mut self) {
        let Some(updates) = &self.updates else {
            return;
        };
        let config = self.settings.config();
        let status = UpdateStatus {
            available: updates.available(&config.update).map(|found| found.version),
            checking: updates.checking(),
            checked: updates.checked_at() > 0,
            dev_build: updates.is_dev_build(),
        };
        if status != self.update_status {
            self.menu.sync_update(status.available.as_deref());
            self.preferences.sync_update(config, &status);
            self.update_status = status;
        }
    }

    /// 按配置的两条轴装配引擎：拼音侧（全拼 / 双拼 / 注音 / 关）与形码侧（随包或用户方案），
    /// 找法、退回拼音与原子快照回滚见 [`yiime_platform::SchemeSlot::apply_prepared_atomic`]。
    fn apply_scheme(&mut self, config: &Config) {
        let was_shape_only = self.engine.uses_shape_only();
        let prepared = self.scheme_slot.prepare(
            config,
            paths::custom_dir().as_deref(),
            paths::bundled_schemes_dir().as_deref(),
            self.engine.code_scheme().is_some(),
        );
        let requested_code = config.general.active_code();
        if let Err(error) = self.scheme_slot.apply_prepared_atomic_for(
            &mut self.engine,
            requested_code.as_deref(),
            prepared,
        ) {
            tracing::error!(%error, "方案切换失败，已原子回滚保持原方案");
            self.osd.show("方案规则无效，已保持原方案");
        }
        if let Some(dirs) = paths::user_dirs() {
            let local_schemes = dirs.custom().join("schemes");
            let schemes_dir = dirs.schemes_dir(&config.general.schemes_dir);
            yiime_platform::apply_active_scheme_overlays(
                &mut self.engine,
                config,
                &schemes_dir,
                Some(&local_schemes),
            );
        }
        if was_shape_only != self.engine.uses_shape_only() {
            if !self.allows_local_model_for_scheme(&config.model) {
                self.unload_local_model();
            } else if config.model.enabled {
                self.load_local_model(&config.model);
            }
        }
        self.code_word_files = code_word_files();
    }
}

/// 按词跳的有效组合键：与已占用的其他组合键或「译词修饰键 + 数字」冲突时禁用，让给原功能。
fn next_word_key(shortcut: &yiime_platform::ShortcutConfig) -> Option<KeyCombo> {
    let combo = shortcut.next_word?;
    let others = [
        Some(shortcut.translate_selection),
        Some(shortcut.translate_panel),
        Some(shortcut.predict),
        Some(shortcut.clipboard),
        shortcut.toggle_punctuation,
    ];
    let (first, second) = shortcut.translation_keys();
    let translation =
        combo.key.is_ascii_digit() && (combo.modifiers == first || combo.modifiers == second);
    (!translation && !others.contains(&Some(combo))).then_some(combo)
}

/// 用户 `custom/code_dicts/` 的快照，只 stat。
fn code_word_files() -> Vec<(std::path::PathBuf, Option<std::time::SystemTime>, u64)> {
    paths::custom_dir()
        .map(|dir| {
            let mut files = yiime_platform::code_schemes::words_snapshot(
                &yiime_platform::code_schemes::user_words_dir(&dir),
            );
            files.extend(yiime_platform::code_schemes::single_table_snapshot(&dir));
            files
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::next_word_key;
    use yiime_platform::{KeyCombo, ShortcutConfig};

    #[test]
    fn next_word_key_yields_to_existing_shortcuts_and_translation_digits() {
        let mut shortcut = ShortcutConfig::default();
        assert_eq!(next_word_key(&shortcut), Some(KeyCombo::NEXT_WORD_DEFAULT));

        shortcut.next_word = Some(shortcut.predict);
        assert_eq!(next_word_key(&shortcut), None);

        let (first, _) = shortcut.translation_keys();
        shortcut.next_word = Some(KeyCombo {
            modifiers: first,
            key: '1',
        });
        assert_eq!(next_word_key(&shortcut), None);

        shortcut.next_word = None;
        assert_eq!(next_word_key(&shortcut), None);
    }
}
