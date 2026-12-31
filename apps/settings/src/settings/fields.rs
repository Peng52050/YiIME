//! 输入框：编辑状态与配置之间的换入、存回。

use bamboo_slip::TextEdit;
use yiime_core::CustomRule;

use super::Settings;
use crate::i18n::{tr, tr_args};
use crate::message::FieldId;

impl Settings {
    /// 方案实表描述优先铺底，配置仅覆盖显式填写的字段。
    fn current_code_input_mode(&self) -> yiime_core::CodeInputMode {
        let Some(id) = self.config.general.code() else {
            return yiime_core::CodeInputMode::Auto;
        };
        if let Some(mode) = self.config.code_rules(&id).input_mode() {
            return mode;
        }
        self.library
            .code_schemes
            .iter()
            .find(|entry| entry.id == id)
            .map_or(yiime_core::CodeInputMode::Auto, |entry| entry.input_mode)
    }

    fn current_ding_rule(&self) -> yiime_core::DingRule {
        let Some(id) = self.config.general.code() else {
            return yiime_core::DingRule::default();
        };
        let base = self
            .library
            .code_schemes
            .iter()
            .find(|entry| entry.id == id)
            .map_or_else(yiime_core::DingRule::default, |entry| {
                entry.ding_rule.clone()
            });
        self.config.code_rules(&id).apply_ding_rule(base)
    }

    pub(super) fn with_fields(mut self) -> Self {
        for id in FieldId::ALL {
            self.reset_field(id);
        }
        self.reset_field(FieldId::ThemeSearch);
        self.reset_field(FieldId::SchemeSearch);
        self.reset_field(FieldId::SchemeDisplayLabel);
        self.reset_field(FieldId::SchemePersonalTags);
        self
    }

    /// 输入框换回配置里的值（密钥框总是空的，不显示已存的密钥）。
    pub(super) fn reset_field(&mut self, id: FieldId) {
        let predict = &self.config.predict;
        let value = match id {
            FieldId::BaseUrl => predict.base_url.clone(),
            FieldId::Model => predict.model.clone(),
            FieldId::ApiKey => String::new(),
            FieldId::HalfWidthSymbols => self.config.general.half_width_symbols.clone(),
            FieldId::FuzzyCustom => self.config.fuzzy.custom.join(" "),
            FieldId::VocabularySearch
            | FieldId::ThemeSearch
            | FieldId::SchemeSearch
            | FieldId::UnifiedTableSearch => String::new(),
            FieldId::SchemeDisplayLabel => self
                .config
                .scheme_meta
                .get(&self.selected_scheme_id)
                .map(|m| m.display_label.clone())
                .unwrap_or_default(),
            FieldId::SchemePersonalTags => self
                .config
                .scheme_meta
                .get(&self.selected_scheme_id)
                .map(|m| m.personal_tags.join(" "))
                .unwrap_or_default(),
            FieldId::WaveBwCandidateLatinFont => self.config.wave_bw.candidate_latin_font.clone(),
            FieldId::WaveBwAnnotationLatinFont => self.config.wave_bw.annotation_latin_font.clone(),
            // 屏蔽词输入框每次都是空的，等这一条敲完再提交
            FieldId::BlockedWord => String::new(),
            FieldId::WebDavUrl => self.config.webdav.url.clone(),
            FieldId::WebDavUsername => self.config.webdav.username.clone(),
            FieldId::WebDavPassword => String::new(),
            FieldId::AuxSeparator => self.config.aux_code.separator_char().to_string(),
            FieldId::AuxAlphabet => self.config.aux_code.alphabet.clone(),
            FieldId::MarkerShortcode => self.config.super_comment.shortcode_marker.clone(),
            FieldId::MarkerUserPhrase => self.config.super_comment.user_phrase_marker.clone(),
            FieldId::MarkerUserDict => self.config.super_comment.user_dict_marker.clone(),
            FieldId::MarkerSystemWord => self.config.super_comment.system_word_marker.clone(),
            FieldId::MarkerAiWord => self.config.super_comment.ai_word_marker.clone(),
            FieldId::MarkerCustomPhrase => self.config.super_comment.custom_phrase_marker.clone(),
            FieldId::MarkerSentence => self.config.super_comment.sentence_marker.clone(),
            FieldId::DingMajorKeys => self.current_ding_rule().major_keys,
            FieldId::DingMinorKeys => self.current_ding_rule().minor_keys,
            FieldId::DingPattern => self.current_ding_rule().pattern,
            FieldId::SuperTipsCommitKey => self.config.super_tips.commit_key.clone(),
            FieldId::ReverseMasterPrefix => self.config.reverse_lookup.master_prefix.clone(),
            FieldId::ReverseChaiziPrefix => self.config.reverse_lookup.chaizi_prefix.clone(),
            FieldId::ReverseStrokePrefix => self.config.reverse_lookup.stroke_prefix.clone(),
            FieldId::ReverseShapePrefix => self.config.reverse_lookup.shape_prefix.clone(),
            FieldId::ReverseStandalonePinyinPrefix => {
                self.config.reverse_lookup.standalone_pinyin_prefix.clone()
            }
            FieldId::ReversePinyinPrefix => self.config.reverse_lookup.pinyin_prefix.clone(),
            FieldId::LetterGuideRunvKeys => self.config.general.letter_guide_runv_keys.clone(),
            FieldId::DownloadCustomMirror => self.config.download.custom_mirror_url.clone(),
            FieldId::DownloadProxy => self.config.download.proxy.clone(),
            FieldId::PairDisabled => self.config.general.pair_disabled.join(" "),
            FieldId::PairCustom => self.config.general.pair_custom.join(" "),
            FieldId::PhraseCode | FieldId::PhraseWeight | FieldId::PhraseText => return,
        };
        self.fields.insert(id, TextEdit::new(value));
        self.dirty_fields.remove(&id);
    }

    /// 存一个输入框：没改的不存；清空等于不改，保持半角的符号与自定义模糊音除外（清空就是一个都不要）。
    pub(super) fn commit(&mut self, id: FieldId) {
        self.dirty_fields.remove(&id);
        let Some(text) = self
            .fields
            .get(&id)
            .map(|edit| edit.text().trim().to_owned())
        else {
            return;
        };
        match id {
            FieldId::BaseUrl | FieldId::Model => {
                let current = match id {
                    FieldId::BaseUrl => &self.config.predict.base_url,
                    _ => &self.config.predict.model,
                };
                if !text.is_empty() && text != *current {
                    self.write_many([
                        ("predict", id.key(), text.into()),
                        ("predict", "enabled", false.into()),
                        ("predict", "translation_enabled", false.into()),
                        ("predict", "local_service_enabled", false.into()),
                    ]);
                }
            }
            // 只留会转全角的标点，存下来的就是生效的
            FieldId::HalfWidthSymbols => {
                let mut symbols = String::new();
                for c in text.chars() {
                    if yiime_core::punctuation::converts(c) && !symbols.contains(c) {
                        symbols.push(c);
                    }
                }
                if symbols != self.config.general.half_width_symbols {
                    self.write("general", id.key(), symbols);
                }
            }
            FieldId::FuzzyCustom => self.commit_fuzzy_custom(&text),
            // 屏蔽词输入框：回车把这一条加进去，然后清空等下一句
            FieldId::BlockedWord => self.change_blocked_word(&text, true),
            FieldId::PhraseCode
            | FieldId::PhraseWeight
            | FieldId::PhraseText
            | FieldId::VocabularySearch
            | FieldId::ThemeSearch
            | FieldId::SchemeSearch
            | FieldId::UnifiedTableSearch => return,
            FieldId::SchemeDisplayLabel => {
                let id = self.selected_scheme_id.clone();
                if !id.is_empty() {
                    let section = format!("scheme_meta.{id}");
                    self.write(&section, "display_label", text);
                }
            }
            FieldId::SchemePersonalTags => {
                let id = self.selected_scheme_id.clone();
                if !id.is_empty() {
                    let tags: Vec<String> = text
                        .split(|c: char| {
                            c.is_whitespace() || matches!(c, ',' | '，' | '、' | ';' | '；')
                        })
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                        .collect();
                    let section = format!("scheme_meta.{id}");
                    self.write_list(&section, "personal_tags", &tags);
                    // 方案 1：仅当尚未手动指定分类（Auto）时，按标签关键词自动预选既有 4 类目录（不覆盖手动选择）。
                    let is_auto = self
                        .config
                        .scheme_meta
                        .get(&id)
                        .is_none_or(|m| !m.type_override.is_explicit());
                    if is_auto
                        && let Some(inferred) =
                            yiime_platform::SchemeTypeOverride::infer_from_tags(&tags)
                    {
                        self.write(&section, "type_override", inferred.key());
                        let label = match inferred {
                            yiime_platform::SchemeTypeOverride::Phonetic => "音码",
                            yiime_platform::SchemeTypeOverride::Shape => "形码",
                            yiime_platform::SchemeTypeOverride::Mixed => "混输",
                            yiime_platform::SchemeTypeOverride::Aux => "辅码",
                            yiime_platform::SchemeTypeOverride::Auto => "自动",
                        };
                        self.notice = Some((
                            "scheme_meta",
                            format!(
                                "已根据方案标签自动归类为「{label}」（可在方案类型中随时改选）"
                            ),
                        ));
                    }
                }
            }
            FieldId::WaveBwCandidateLatinFont | FieldId::WaveBwAnnotationLatinFont => {
                self.write("wave_bw", id.key(), text);
            }
            FieldId::ApiKey if text.is_empty() => {}
            // 密码框看不见内容，粘贴多了（带上了终端提示符、命令）用户发现不了
            FieldId::ApiKey if text.chars().any(|c| !c.is_ascii_graphic()) => {
                self.notice = Some(("cloud", tr("cloud.bad_key").to_owned()));
            }
            FieldId::ApiKey => {
                yiime_platform::logs::secrets::register(&text);
                self.write("predict", id.key(), text);
                self.notice = Some(("cloud", tr("cloud.key_saved").to_owned()));
            }
            FieldId::WebDavUrl | FieldId::WebDavUsername => {
                let current = match id {
                    FieldId::WebDavUrl => &self.config.webdav.url,
                    _ => &self.config.webdav.username,
                };
                if text != *current {
                    self.write("webdav", id.key(), text);
                }
            }
            FieldId::WebDavPassword if text.is_empty() => {}
            FieldId::WebDavPassword => {
                yiime_platform::logs::secrets::register(&text);
                let Some(user_dir) = self.path.parent() else {
                    self.notice = Some(("webdav", tr("common.no_data_dir").to_owned()));
                    return;
                };
                match yiime_platform::save_webdav_password(user_dir, &text) {
                    Ok(()) => {
                        self.refresh_webdav_password_status();
                        self.notice = Some(("webdav", tr("notice.webdav_pwd_saved").to_owned()));
                    }
                    Err(err) => {
                        self.notice = Some((
                            "webdav",
                            tr_args("notice.webdav_pwd_failed", &[("error", &err)]),
                        ));
                    }
                }
            }
            FieldId::AuxSeparator => {
                let mut chars = text.chars();
                let valid = match (chars.next(), chars.next()) {
                    (Some(c), None)
                        if yiime_core::is_valid_aux_code_key(
                            c,
                            self.config.general.page_keys(),
                        ) =>
                    {
                        Some(c)
                    }
                    _ => None,
                };
                if let Some(ch) = valid {
                    let s = ch.to_string();
                    self.write("aux_code", "separator", s.as_str());
                    self.write("general", "aux_code_key", s.as_str());
                    self.notice = Some((
                        "aux_custom",
                        tr_args("notice.aux_sep_saved", &[("key", &ch)]),
                    ));
                } else {
                    self.notice = Some(("aux_custom", tr("notice.aux_sep_invalid").to_owned()));
                }
            }
            FieldId::AuxAlphabet => {
                let mut clean = String::new();
                for c in text.chars() {
                    let c = c.to_ascii_lowercase();
                    if c.is_ascii_graphic() && !c.is_ascii_digit() && !clean.contains(c) {
                        clean.push(c);
                    }
                }
                if clean != self.config.aux_code.alphabet {
                    self.write("aux_code", "alphabet", clean.as_str());
                }
                let msg = if clean.is_empty() {
                    tr("notice.aux_alphabet_cleared").to_owned()
                } else {
                    tr_args("notice.aux_alphabet_saved", &[("keys", &clean)])
                };
                self.notice = Some(("aux_custom", msg));
            }
            FieldId::MarkerShortcode
            | FieldId::MarkerUserPhrase
            | FieldId::MarkerUserDict
            | FieldId::MarkerSystemWord
            | FieldId::MarkerAiWord
            | FieldId::MarkerCustomPhrase
            | FieldId::MarkerSentence => {
                let current = match id {
                    FieldId::MarkerShortcode => &self.config.super_comment.shortcode_marker,
                    FieldId::MarkerUserPhrase => &self.config.super_comment.user_phrase_marker,
                    FieldId::MarkerUserDict => &self.config.super_comment.user_dict_marker,
                    FieldId::MarkerSystemWord => &self.config.super_comment.system_word_marker,
                    FieldId::MarkerAiWord => &self.config.super_comment.ai_word_marker,
                    FieldId::MarkerCustomPhrase => &self.config.super_comment.custom_phrase_marker,
                    _ => &self.config.super_comment.sentence_marker,
                };
                if text != *current {
                    self.write("super_comment", id.key(), text);
                }
            }
            FieldId::DingMajorKeys | FieldId::DingMinorKeys | FieldId::DingPattern => {
                let Some(scheme_id) = self.config.general.code() else {
                    return;
                };
                let current = self.current_ding_rule().normalized();
                let mode = self.current_code_input_mode();
                let proposed = match id {
                    FieldId::DingMinorKeys if mode != yiime_core::CodeInputMode::DingNoPattern => {
                        current.with_minor_auto_complement(&text)
                    }
                    FieldId::DingMajorKeys if mode != yiime_core::CodeInputMode::DingNoPattern => {
                        current.with_major_auto_complement(&text)
                    }
                    FieldId::DingMajorKeys => {
                        let mut p = current.clone();
                        p.major_keys = text;
                        p.normalized()
                    }
                    FieldId::DingMinorKeys => {
                        let mut p = current.clone();
                        p.minor_keys = text;
                        p.normalized()
                    }
                    _ => {
                        let mut p = current.clone();
                        p.pattern = text;
                        p.normalized()
                    }
                };
                if proposed == current {
                    self.reset_field(FieldId::DingMajorKeys);
                    self.reset_field(FieldId::DingMinorKeys);
                    return;
                }
                match proposed.validate_for_mode(mode) {
                    Ok(()) => {
                        let section = format!("code.{scheme_id}");
                        match id {
                            FieldId::DingMinorKeys => {
                                self.write_many([
                                    (section.as_str(), "major_keys", proposed.major_keys.into()),
                                    (section.as_str(), "minor_keys", proposed.minor_keys.into()),
                                ]);
                                self.reset_field(FieldId::DingMajorKeys);
                                self.reset_field(FieldId::DingMinorKeys);
                            }
                            FieldId::DingMajorKeys => {
                                self.write_many([
                                    (section.as_str(), "major_keys", proposed.major_keys.into()),
                                    (section.as_str(), "minor_keys", proposed.minor_keys.into()),
                                ]);
                                self.reset_field(FieldId::DingMajorKeys);
                                self.reset_field(FieldId::DingMinorKeys);
                            }
                            _ => {
                                self.write(&section, id.key(), proposed.pattern);
                            }
                        }
                        self.notice = Some(("code_ding", tr("notice.ding_rules_saved").to_owned()));
                    }
                    Err(err) => {
                        self.notice = Some(("code_ding", err));
                    }
                }
            }
            FieldId::SuperTipsCommitKey => {
                let mut chars = text.chars();
                match (chars.next(), chars.next()) {
                    (Some(c), None) if c.is_ascii_graphic() && !c.is_ascii_alphanumeric() => {
                        let s = c.to_string();
                        self.write("super_tips", "commit_key", s.as_str());
                        let (p0, p1) = self.config.general.page_keys();
                        if c == p0 || c == p1 {
                            self.notice = Some((
                                "super_tips",
                                tr_args(
                                    "notice.tips_key_conflict",
                                    &[("key", &c), ("p0", &p0), ("p1", &p1)],
                                ),
                            ));
                        } else {
                            self.notice = Some((
                                "super_tips",
                                tr_args("notice.tips_key_saved", &[("key", &c)]),
                            ));
                        }
                    }
                    _ => {
                        self.notice =
                            Some(("super_tips", tr("notice.tips_key_invalid").to_owned()));
                    }
                }
            }
            FieldId::ReverseMasterPrefix => {
                let mut draft = self.config.reverse_lookup.clone();
                match draft.apply_master_prefix(&text) {
                    Ok(base) => {
                        let edits = vec![
                            (
                                "reverse_lookup",
                                "master_prefix",
                                draft.master_prefix.clone().into(),
                            ),
                            (
                                "reverse_lookup",
                                "chaizi_prefix",
                                draft.chaizi_prefix.clone().into(),
                            ),
                            (
                                "reverse_lookup",
                                "stroke_prefix",
                                draft.stroke_prefix.clone().into(),
                            ),
                            (
                                "reverse_lookup",
                                "shape_prefix",
                                draft.shape_prefix.clone().into(),
                            ),
                            (
                                "reverse_lookup",
                                "standalone_pinyin_prefix",
                                draft.standalone_pinyin_prefix.clone().into(),
                            ),
                        ];
                        if self.write_many(edits) {
                            for fid in [
                                FieldId::ReverseMasterPrefix,
                                FieldId::ReverseChaiziPrefix,
                                FieldId::ReverseStrokePrefix,
                                FieldId::ReverseShapePrefix,
                                FieldId::ReverseStandalonePinyinPrefix,
                            ] {
                                self.reset_field(fid);
                            }
                            self.notice = Some((
                                "reverse_lookup",
                                format!("总引导符已改为「{base}」，已同步更新 4 路前缀"),
                            ));
                        }
                    }
                    Err(_) => {
                        self.notice = Some((
                            "reverse_lookup",
                            "总引导符需为单个可见 ASCII 字符（如 ` / \\ / ;）".to_owned(),
                        ));
                    }
                }
            }
            FieldId::LetterGuideRunvKeys => {
                let norm = text.trim();
                let chars: Vec<char> = norm.chars().collect();
                let distinct = chars.len() == 4
                    && chars.iter().all(|c| c.is_ascii_graphic())
                    && (0..4).all(|i| !chars[(i + 1)..].contains(&chars[i]));
                if distinct {
                    self.write("general", "letter_guide_runv_keys", norm);
                    self.reset_field(FieldId::LetterGuideRunvKeys);
                    self.notice = Some((
                        "reverse_lookup",
                        format!(
                            "自定义引导符已设为：{norm}（依次对应 金额 / Unicode / 日期 / 计算器）"
                        ),
                    ));
                } else {
                    self.notice = Some((
                        "reverse_lookup",
                        "引导符需为 4 个不重复的可见 ASCII 字符（默认 RUNV）".to_owned(),
                    ));
                }
            }
            FieldId::ReverseChaiziPrefix
            | FieldId::ReverseStrokePrefix
            | FieldId::ReverseShapePrefix
            | FieldId::ReverseStandalonePinyinPrefix
            | FieldId::ReversePinyinPrefix => {
                // WBI.5 / WBI.9: 保留大小写（允许大写 Y/Z 无冲突反查）；清空前缀同步关闭对应子开关。
                let norm = text.trim();
                let toggle_key = match id {
                    FieldId::ReverseChaiziPrefix => "chaizi_enabled",
                    FieldId::ReverseStrokePrefix => "stroke_enabled",
                    FieldId::ReverseShapePrefix => "shape_enabled",
                    FieldId::ReverseStandalonePinyinPrefix => "standalone_pinyin_enabled",
                    FieldId::ReversePinyinPrefix => "pinyin_enabled",
                    _ => unreachable!(),
                };
                if norm.is_empty() {
                    self.write("reverse_lookup", id.key(), "");
                    self.write("reverse_lookup", toggle_key, false);
                    self.notice = Some((
                        "reverse_lookup",
                        tr("notice.rev_prefix_disabled").to_owned(),
                    ));
                } else if !norm.chars().all(|c| c.is_ascii_graphic()) || norm.chars().count() > 2 {
                    self.notice =
                        Some(("reverse_lookup", tr("notice.rev_prefix_invalid").to_owned()));
                } else {
                    self.write("reverse_lookup", id.key(), norm);
                    self.write("reverse_lookup", toggle_key, true);
                    self.notice = Some((
                        "reverse_lookup",
                        tr_args("notice.rev_prefix_saved", &[("prefix", &norm)]),
                    ));
                }
            }
            FieldId::DownloadCustomMirror => {
                let trimmed = text.trim().trim_end_matches('/');
                if trimmed != self.config.download.custom_mirror_url {
                    self.write("download", "custom_mirror_url", trimmed);
                }
            }
            FieldId::DownloadProxy => {
                let value = if text.is_empty() {
                    "system"
                } else {
                    text.as_str()
                };
                if value != self.config.download.proxy {
                    self.write("download", "proxy", value);
                }
            }
            FieldId::PairDisabled => {
                let items: Vec<String> = text
                    .split_whitespace()
                    .filter_map(|s| s.chars().next().map(|c| c.to_string()))
                    .collect();
                if items != self.config.general.pair_disabled {
                    self.write_list("general", "pair_disabled", &items);
                }
            }
            FieldId::PairCustom => {
                let items: Vec<String> = text
                    .split_whitespace()
                    .filter(|s| s.contains('|'))
                    .map(str::to_owned)
                    .collect();
                if items != self.config.general.pair_custom {
                    self.write_list("general", "pair_custom", &items);
                }
            }
        }
        self.reset_field(id);
    }

    /// 加一条或删一条屏蔽词：`add` 为真加、为假删。列表变了才写配置。
    ///
    /// 输入框（回车）与列表上的「移除」都走这里，规则只写一份。
    /// 改之前先重读配置：设置开着时候选右键也会往这张表里加词，拿打开时的旧列表整份写回会把它冲掉。
    pub(super) fn change_blocked_word(&mut self, word: &str, add: bool) {
        let word = word.trim();
        if word.is_empty() {
            return;
        }
        self.reload();
        let mut words = self.config.dictionaries.blocked.clone();
        if add {
            if words.iter().any(|w| w == word) {
                return;
            }
            words.push(word.to_owned());
        } else {
            words.retain(|w| w != word);
        }
        self.config.dictionaries.blocked = words.clone();
        self.write_list("dictionaries", "blocked", &words);
    }

    /// 存自定义模糊音：认得出的按规范写法存、去重；删掉的规则从关着的名单里也去掉；认不出的提示一句，不存。
    fn commit_fuzzy_custom(&mut self, text: &str) {
        let (rules, bad) = parse_custom_rules(text);
        let fuzzy = &self.config.fuzzy;
        if rules != fuzzy.custom {
            let off: Vec<String> = fuzzy
                .custom_off
                .iter()
                .filter(|rule| rules.contains(rule))
                .cloned()
                .collect();
            let off_changed = off != fuzzy.custom_off;
            self.write("fuzzy", "custom", toml_edit::Array::from_iter(&rules));
            if off_changed {
                self.write("fuzzy", "custom_off", toml_edit::Array::from_iter(&off));
            }
        }
        if !bad.is_empty() {
            let rules = bad.join(" ");
            self.notice = Some((
                "fuzzy-custom",
                tr_args("input.fuzzy_custom_bad", &[("rules", &rules)]),
            ));
        }
    }
}

/// 输入框里的几条规则：认得出的（规范写法、去重）与认不出的原文。等号两边的空格、全角等号都认，
/// 规则之间空格、逗号、顿号、分号隔开都行。
fn parse_custom_rules(text: &str) -> (Vec<String>, Vec<String>) {
    let mut joined = text.replace('＝', "=");
    while joined.contains(" =") || joined.contains("= ") {
        joined = joined.replace(" =", "=").replace("= ", "=");
    }
    let mut rules = Vec::new();
    let mut bad = Vec::new();
    for item in joined
        .split(|c: char| c.is_whitespace() || matches!(c, ',' | '，' | '、' | ';' | '；'))
        .filter(|item| !item.is_empty())
    {
        match CustomRule::parse(item) {
            Some(rule) if !rules.contains(&rule.text()) => rules.push(rule.text()),
            Some(_) => {}
            None => bad.push(item.to_owned()),
        }
    }
    (rules, bad)
}

#[cfg(test)]
mod tests {
    use super::parse_custom_rules;

    #[test]
    fn custom_rules_are_normalized_and_bad_ones_reported() {
        let (rules, bad) = parse_custom_rules("ian = iang，FA=hua  ian＝iang zh=ang");
        assert_eq!(rules, ["ian=iang", "fa=hua"]);
        assert_eq!(bad, ["zh=ang"]);
    }
}
