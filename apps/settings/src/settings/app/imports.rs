//! 导入/导出系统词库、标点、Tips、释义表与反查表消息处理（自 `app.rs` 拆分，`WBG.2`）。

use super::*;

impl Settings {
    pub(super) fn handle_import_message(&mut self, message: Message) -> bool {
        match message {
            Message::ExportSystemWords { yaml } => {
                let Some(user_dir) = crate::system::paths::user_dir() else {
                    self.notice =
                        Some(("system_words_export", tr("common.no_data_dir").to_owned()));
                    return true;
                };
                let mut words: Vec<(String, Vec<String>, u32)> = Vec::new();
                let learning_dir = user_dir.join("learning");
                let mut fnames = vec![
                    "user-words.tsv".to_owned(),
                    "user_words.dict.yaml".to_owned(),
                ];
                if let Ok(entries) = std::fs::read_dir(&learning_dir) {
                    let mut extra: Vec<String> = entries
                        .filter_map(Result::ok)
                        .filter_map(|entry| {
                            let name = entry.file_name().to_str()?.to_owned();
                            (name != "user_words.dict.yaml"
                                && yiime_core::is_user_words_yaml_name(&name))
                            .then_some(name)
                        })
                        .collect();
                    extra.sort();
                    fnames.extend(extra);
                }
                for fname in fnames {
                    let path = learning_dir.join(fname);
                    if let Ok(raw) = std::fs::read_to_string(&path) {
                        let body = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
                        let mut in_body = !body.lines().any(|l| l.trim() == "...");
                        for line in body.lines() {
                            let t = line.trim();
                            if !in_body {
                                if t == "..." {
                                    in_body = true;
                                }
                                continue;
                            }
                            if t.is_empty() || t.starts_with('#') {
                                continue;
                            }
                            let cols: Vec<&str> = t.split('\t').map(str::trim).collect();
                            if cols.len() >= 2 && !cols[0].is_empty() && !cols[1].is_empty() {
                                let syls: Vec<String> = cols[1]
                                    .split_whitespace()
                                    .map(|s| {
                                        s.split_once(|c: char| !c.is_ascii_alphanumeric())
                                            .map_or(s, |(h, _)| h)
                                            .to_ascii_lowercase()
                                    })
                                    .filter(|s| !s.is_empty())
                                    .collect();
                                let weight = cols
                                    .get(2)
                                    .and_then(|w| w.parse::<u32>().ok())
                                    .unwrap_or(100);
                                if !syls.is_empty()
                                    && !words.iter().any(|(w, s, _)| w == cols[0] && s == &syls)
                                {
                                    words.push((cols[0].to_owned(), syls, weight));
                                }
                            }
                        }
                    }
                }
                if words.is_empty() {
                    self.notice = Some((
                        "system_words_export",
                        tr("notice.no_export_words").to_owned(),
                    ));
                    return true;
                }
                let default_name = if yaml {
                    "yima_system_words.dict.yaml"
                } else {
                    "yima_system_words.tsv"
                };
                let dialog = self
                    .file_dialog()
                    .set_title(tr("notice.export_words_title"))
                    .set_file_name(default_name);
                if let Some(dst) = dialog.save_file() {
                    let sep = self.config.aux_code.separator_char();
                    let rule = self.config.general.user_word_code_rule_value();
                    let content =
                        yiime_core::export_words_with_codes(&words, yaml, |_| None, sep, rule);
                    match std::fs::write(&dst, content) {
                        Ok(()) => {
                            let count = words.len();
                            let path = dst.display();
                            self.notice = Some((
                                "system_words_export",
                                tr_args(
                                    "notice.export_words_ok",
                                    &[("count", &count), ("path", &path)],
                                ),
                            ));
                        }
                        Err(err) => {
                            self.notice = Some((
                                "system_words_export",
                                tr_args("notice.export_failed", &[("error", &err)]),
                            ));
                        }
                    }
                }
            }
            Message::OpenRimePunctuation => self.open_rime_punctuation(),
            Message::EditRimePunctuation(edit) => self.edit_rime_punctuation(&edit),
            Message::SaveRimePunctuation => self.save_rime_punctuation(),
            Message::ChooseRimePunctuation => self.choose_rime_punctuation(),
            Message::CloseRimePunctuation => self.rime_punctuation_editor = None,
            Message::CheckSymbols | Message::RestoreSymbols => {
                let Some(dir) = crate::system::paths::user_dir().map(|d| d.join("schemes")) else {
                    self.notice = Some(("semicolon-guide", tr("common.no_data_dir").to_owned()));
                    return true;
                };
                let mut lines = Vec::new();
                if matches!(message, Message::RestoreSymbols) {
                    match yiime_core::restore_symbols_backup(&dir) {
                        Ok(()) => {
                            self.notify_server_reload();
                            self.refresh_symbol_statuses();
                            lines.push(tr("input.symbol_restored").to_owned());
                        }
                        Err(err) => lines.push(tr_args(
                            "input.symbol_restore_failed",
                            &[
                                ("dir", &dir.display().to_string()),
                                ("error", &err.to_string()),
                            ],
                        )),
                    }
                }
                let general = &self.config.general;
                let (word_making, _) = yiime_core::symbol_shortcut_conflicts(
                    &dir,
                    general.symbol_guide_key(),
                    general.word_making_key(),
                );
                if word_making {
                    lines.push(tr("input.symbol_word_conflict").to_owned());
                }
                lines.extend(self.symbol_guide_conflicts(&dir));
                for issue in yiime_core::symbol_file_issues(&dir) {
                    use yiime_core::SymbolFileIssueKind::{Empty, Invalid, Unreadable};
                    let key = match issue.kind {
                        Empty => "input.symbol_file_empty",
                        Invalid => "input.symbol_file_invalid",
                        Unreadable => "input.symbol_file_unreadable",
                    };
                    lines.push(tr_args(key, &[("path", &issue.path.display().to_string())]));
                }
                if lines.is_empty() {
                    lines.push(tr("input.symbol_diagnostic_ok").to_owned());
                }
                self.notice = Some(("semicolon-guide", lines.join("\n")));
            }
            Message::ImportTips => {
                let mut dialog = self
                    .file_dialog()
                    .set_title(tr("notice.import_tips_title"))
                    .add_filter(tr("notice.import_tips_filter"), &["txt", "yaml", "yml"]);
                if let Some(schemes) = crate::system::paths::user_dir().map(|d| d.join("schemes"))
                    && schemes.is_dir()
                {
                    dialog = dialog.set_directory(schemes);
                }
                if let Some(src) = dialog.pick_file() {
                    let Some(schemes) = crate::system::paths::user_dir().map(|d| d.join("schemes"))
                    else {
                        self.notice = Some(("super_tips", tr("common.no_data_dir").to_owned()));
                        return true;
                    };
                    let dst = schemes
                        .join(yiime_core::SYMBOLS_SHARED_DIR)
                        .join(yiime_core::TIPS_BIN_FILE);
                    match yiime_core::compile_tips_to_bin(&src, &dst) {
                        Ok(count) => {
                            self.write("super_tips", "enabled", true);
                            self.notify_server_reload();
                            self.notice = Some((
                                "super_tips",
                                tr_args(
                                    "notice.import_tips_ok",
                                    &[("count", &count), ("file", &yiime_core::TIPS_BIN_FILE)],
                                ),
                            ));
                        }
                        Err(err) => {
                            self.notice = Some((
                                "super_tips",
                                tr_args("notice.import_tips_failed", &[("error", &err)]),
                            ));
                        }
                    }
                }
            }
            Message::ImportGlossary => {
                let dialog = self.file_dialog().set_title("导入本地释义表").add_filter(
                    "释义表文件 (*.tsv;*.txt;*.yi;*.yiz;*.qj;*.qjz)",
                    &["tsv", "txt", "yi", "yiz", "qj", "qjz"],
                );
                if let Some(src) = dialog.pick_file() {
                    let Some(dl) = crate::jobs::download::downloads_dir() else {
                        self.notice = Some(("dicts_download", tr("common.no_data_dir").to_owned()));
                        return true;
                    };
                    let gloss_dir = dl.join(yiime_translate::DOWNLOADED_DIR);
                    if let Err(err) = std::fs::create_dir_all(&gloss_dir) {
                        self.notice =
                            Some(("dicts_download", format!("创建释义表目录失败：{err}")));
                        return true;
                    }
                    let lang = (!self.config.general.learning_language_off())
                        .then(|| {
                            self.config
                                .general
                                .learning_language
                                .parse::<yiime_core::Language>()
                                .ok()
                        })
                        .flatten()
                        .unwrap_or(yiime_core::Language::English);
                    let raw_stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("");
                    let detected_lang = raw_stem
                        .strip_prefix("glossary-")
                        .unwrap_or(raw_stem)
                        .split('-')
                        .next()
                        .and_then(|code| code.parse::<yiime_core::Language>().ok())
                        .unwrap_or(lang);
                    let dst_name = format!("glossary-{}.yi", detected_lang.code());
                    let dst = gloss_dir.join(&dst_name);
                    let ext = src
                        .extension()
                        .and_then(|s| s.to_str())
                        .map(str::to_ascii_lowercase)
                        .unwrap_or_default();
                    let result: Result<String, String> =
                        if ext == "yiz" || ext == "qjz" || yiime_format::qjz::is_qjz(&src) {
                            yiime_format::qjz::unpack(&src, &dst, yiime_format::Kind::Glossary)
                                .map(|_| format!("已解包并导入释义表：{dst_name}"))
                                .map_err(|e| format!("解包释义表失败：{e}"))
                        } else if matches!(ext.as_str(), "yi" | "qj" | "ym")
                            || yiime_format::Container::is_qj(&src)
                        {
                            yiime_format::Container::open(&src, yiime_format::Kind::Glossary)
                                .map_err(|e| format!("不是有效的释义表容器：{e}"))
                                .and_then(|_| {
                                    std::fs::copy(&src, &dst)
                                        .map_err(|e| format!("复制释义表失败：{e}"))?;
                                    let _ = yiime_format::upgrade_legacy_container(
                                        &dst,
                                        yiime_format::Kind::Glossary,
                                    );
                                    Ok(format!("已导入释义表：{dst_name}"))
                                })
                        } else {
                            std::fs::read_to_string(&src)
                                .map_err(|e| format!("读取 UTF-8 文本失败：{e}"))
                                .and_then(|text| {
                                    let glossary =
                                        yiime_translate::Glossary::parse(detected_lang, &text)
                                            .map_err(|e| format!("TSV 格式解析失败：{e}"))?;
                                    let count = glossary.len();
                                    let meta = yiime_format::Metadata {
                                        name: raw_stem.to_owned(),
                                        version: "local".to_owned(),
                                        entries: count as u64,
                                        license: "User".to_owned(),
                                        source: src.display().to_string(),
                                        ..yiime_format::Metadata::default()
                                    };
                                    glossary
                                        .write_qj(&dst, &meta)
                                        .map_err(|e| format!("写入释义表失败：{e}"))?;
                                    Ok(format!("已转换并导入 {count} 条释义：{dst_name}"))
                                })
                        };
                    match result {
                        Ok(msg) => {
                            self.library = Library::scan_for(&self.config);
                            self.notify_server_reload();
                            self.notice = Some(("dicts_download", msg));
                        }
                        Err(err) => {
                            self.notice = Some(("dicts_download", err));
                        }
                    }
                }
            }
            Message::ImportReverse { global } => {
                let mut dialog = self
                    .file_dialog()
                    .set_title(tr("notice.import_reverse_title"))
                    .add_filter(
                        tr("notice.import_reverse_filter"),
                        &["yaml", "yml", "tsv", "txt"],
                    );
                if let Some(schemes) = crate::system::paths::user_dir().map(|d| d.join("schemes"))
                    && schemes.is_dir()
                {
                    dialog = dialog.set_directory(schemes);
                }
                if let Some(src) = dialog.pick_file() {
                    let Some(user_dir) = crate::system::paths::user_dir() else {
                        self.notice = Some(("reverse_lookup", tr("common.no_data_dir").to_owned()));
                        return true;
                    };
                    let raw_name = src
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("reverse");
                    let stem = raw_name
                        .strip_suffix(".dict.yaml")
                        .or_else(|| raw_name.strip_suffix(".yaml"))
                        .or_else(|| raw_name.strip_suffix(".yml"))
                        .or_else(|| raw_name.strip_suffix(".tsv"))
                        .or_else(|| raw_name.strip_suffix(".txt"))
                        .unwrap_or(raw_name);
                    let stem = if stem.is_empty() { "reverse" } else { stem };
                    let (dst, rel_path) = if global {
                        (
                            user_dir
                                .join("schemes")
                                .join(yiime_core::SYMBOLS_SHARED_DIR)
                                .join(format!("{stem}.yirev")),
                            format!("schemes\\{}\\{stem}.yirev", yiime_core::SYMBOLS_SHARED_DIR),
                        )
                    } else {
                        let scope = self.config.shortcode_scope();
                        if !yiime_core::ShortcodeTable::valid_scope(&scope) {
                            self.notice =
                                Some(("reverse_lookup", tr("shortcodes.invalid_scope").to_owned()));
                            return true;
                        }
                        (
                            user_dir
                                .join("schemes")
                                .join(&scope)
                                .join("build")
                                .join(format!("{stem}.yirev")),
                            format!("schemes\\{scope}\\build\\{stem}.yirev"),
                        )
                    };
                    match yiime_core::compile_reverse_to_bin(&src, &dst) {
                        Ok(count) => {
                            self.reverse_pool.invalidate();
                            // WBI.9: 导入反查库时不暗自篡改用户已关闭的总开关，改为提示开启。
                            self.notify_server_reload();
                            let key = if self.config.reverse_lookup.enabled {
                                "notice.import_reverse_scope_ok"
                            } else {
                                "notice.import_reverse_scope_ok_disabled"
                            };
                            self.notice = Some((
                                "reverse_lookup",
                                tr_args(key, &[("count", &count), ("path", &rel_path)]),
                            ));
                        }
                        Err(err) => {
                            self.notice = Some((
                                "reverse_lookup",
                                tr_args("notice.import_reverse_failed", &[("error", &err)]),
                            ));
                        }
                    }
                }
            }
            _ => return false,
        }
        true
    }
}
