//! macOS 快捷键与自定义上屏键匹配（对齐 Windows v1.2.7 能力表）：
//! 简繁切换、单字模式、以词定字、发音朗读、方案轮切、字集过滤、超级 Tips、顶功切换、显式造词、手动排序与自定义上屏键。

use yiime_core::SequenceAction;
use yiime_platform::{CommitKey, CommitKeys, CommitRoute, KeyCombo, Modifiers};

use super::{TextClient, YimaInputController, host};

/// 把 macOS 虚拟键码与 `charactersIgnoringModifiers` 归一化为 `KeyCombo::key` 所用的字符表示。
pub(super) fn macos_combo_key(key_code: u16, typed: Option<char>) -> Option<char> {
    match key_code {
        48 => Some(KeyCombo::KEY_TAB),
        49 => Some(' '),
        53 => Some(KeyCombo::KEY_ESCAPE),
        122 => Some(KeyCombo::KEY_F1),
        120 => Some(KeyCombo::KEY_F2),
        99 => Some(KeyCombo::KEY_F3),
        118 => Some(KeyCombo::KEY_F4),
        96 => Some(KeyCombo::KEY_F5),
        97 => Some(KeyCombo::KEY_F6),
        98 => Some(KeyCombo::KEY_F7),
        100 => Some(KeyCombo::KEY_F8),
        101 => Some(KeyCombo::KEY_F9),
        109 => Some(KeyCombo::KEY_F10),
        103 => Some(KeyCombo::KEY_F11),
        111 => Some(KeyCombo::KEY_F12),
        115 => Some(KeyCombo::KEY_HOME),
        119 => Some(KeyCombo::KEY_END),
        116 => Some(KeyCombo::KEY_PAGE_UP),
        121 => Some(KeyCombo::KEY_PAGE_DOWN),
        126 => Some(KeyCombo::KEY_UP),
        125 => Some(KeyCombo::KEY_DOWN),
        123 => Some(KeyCombo::KEY_LEFT),
        124 => Some(KeyCombo::KEY_RIGHT),
        _ => typed.map(|c| c.to_ascii_lowercase()),
    }
}

/// 精确匹配一条 `KeyCombo`（修饰键与归一化键码完全一致）。
pub(super) fn matches_combo(
    combo: KeyCombo,
    pressed: Modifiers,
    key_code: u16,
    typed: Option<char>,
) -> bool {
    pressed == combo.modifiers && macos_combo_key(key_code, typed) == Some(combo.key)
}

/// 匹配以词定字快捷键：允许纯组合（取首字）或额外按住 Shift（取尾字）。返回 `Some(pick_last)`。
pub(super) fn matches_pick_char(
    combo: KeyCombo,
    pressed: Modifiers,
    key_code: u16,
    typed: Option<char>,
) -> Option<bool> {
    if macos_combo_key(key_code, typed) != Some(combo.key) {
        return None;
    }
    if pressed == combo.modifiers {
        return Some(false);
    }
    let shifted = Modifiers {
        shift: true,
        ..combo.modifiers
    };
    if pressed == shifted {
        return Some(true);
    }
    None
}

/// 匹配单个自定义上屏键（不含 Cmd / Ctrl / Opt，只看 Shift 与键码/符号字符）。
pub(super) fn matches_commit_key(
    commit: CommitKey,
    key_code: u16,
    character: Option<char>,
    pressed: Modifiers,
) -> bool {
    if pressed.command || pressed.control || pressed.option {
        return false;
    }
    match commit {
        CommitKey::Space { shift } => key_code == 49 && pressed.shift == shift,
        CommitKey::Enter { shift } => matches!(key_code, 36 | 76) && pressed.shift == shift,
        CommitKey::Symbol(symbol) => character == Some(symbol),
    }
}

/// 组句中自定义上屏键路由（与 `CommitKeys::route` 同语义，适配 macOS keyCode）。
pub(super) fn route_commit_keys(
    keys: CommitKeys,
    key_code: u16,
    character: Option<char>,
    pressed: Modifiers,
) -> CommitRoute {
    let space = matches_commit_key(CommitKey::SPACE, key_code, character, pressed);
    let enter = matches_commit_key(CommitKey::ENTER, key_code, character, pressed);
    if matches_commit_key(keys.candidate, key_code, character, pressed) {
        if space {
            CommitRoute::Keep
        } else {
            CommitRoute::Candidate
        }
    } else if matches_commit_key(keys.raw, key_code, character, pressed) {
        if enter {
            CommitRoute::Keep
        } else {
            CommitRoute::Raw
        }
    } else if space || enter {
        CommitRoute::Unbound
    } else {
        CommitRoute::Keep
    }
}

/// 一次 macOS 按键事件归一化后的输入上下文。
pub(super) struct KeyInput {
    pub key: u16,
    pub typed: Option<char>,
    pub character: Option<char>,
    pub pressed: Modifiers,
    pub repeat: bool,
    pub composing: bool,
}

impl YimaInputController {
    /// 处理 macOS 新增的功能快捷键（返回 `true` 表示事件已消费）。
    pub(super) fn try_extended_shortcuts(&self, input: KeyInput, client: TextClient<'_>) -> bool {
        let KeyInput {
            key,
            typed,
            character,
            pressed,
            repeat,
            composing,
        } = input;
        // 1. 简繁切换（全局可用，组句中也实时生效）
        if host::with(|h| {
            h.toggle_traditional_keys
                .is_some_and(|combo| matches_combo(combo, pressed, key, typed))
        })
        .unwrap_or(false)
        {
            if !repeat {
                host::with(|h| h.toggle_traditional());
                if composing {
                    self.refresh(client);
                }
            }
            return true;
        }

        // 2. 方案一键轮切（全局可用）
        if host::with(|h| {
            h.switch_scheme_keys
                .is_some_and(|combo| matches_combo(combo, pressed, key, typed))
        })
        .unwrap_or(false)
        {
            if !repeat {
                if composing {
                    self.commit_raw(client);
                }
                if let Some(notice) = host::with(|h| h.cycle_scheme()).flatten() {
                    host::with(|h| h.status = Some(notice));
                }
            }
            return true;
        }

        // 3. 顶功 42顶 ↔ 3定 热切换（空闲时切换）
        if host::with(|h| {
            h.toggle_ding_mode_keys
                .is_some_and(|combo| matches_combo(combo, pressed, key, typed))
                && h.engine.supports_ding_toggle()
                && !h.engine.is_private()
                && !h.english_mode()
        })
        .unwrap_or(false)
        {
            if !repeat {
                if composing {
                    host::with(|h| {
                        h.status = Some("请先结束组字，再切换顶功".to_owned());
                        h.render();
                    });
                } else if let Some((_, tip)) =
                    host::with(|h| h.engine.toggle_ding_42_fixed3()).flatten()
                {
                    host::with(|h| h.osd.show(tip));
                }
            }
            return true;
        }

        if !composing {
            return false;
        }

        // 4. 发音快捷键（朗读当前高亮候选或英文译词，带音标才发声）
        if host::with(|h| {
            !h.engine.is_private()
                && h.pronounce_keys
                    .is_some_and(|combo| matches_combo(combo, pressed, key, typed))
        })
        .unwrap_or(false)
        {
            let spoken = host::with(|h| {
                let candidate = h.session.candidate(h.session.highlighted)?;
                let translation = h.engine.candidate_translation(&candidate.text);
                let translated = translation
                    .as_ref()
                    .and_then(|t| t.senses().first())
                    .map(|sense| sense.text.trim().to_owned());
                let lookup_ipa = |word: &str| {
                    let lowered = word.trim().to_ascii_lowercase();
                    h.engine
                        .english_pronunciations()
                        .and_then(|table| table.pronunciation(&lowered))
                        .is_some()
                };
                let has_translated_ipa = translated.as_deref().is_some_and(lookup_ipa);
                let has_own_ipa = lookup_ipa(&candidate.text);
                translated
                    .filter(|_| has_translated_ipa)
                    .or_else(|| has_own_ipa.then_some(candidate.text))
            })
            .flatten();
            if let Some(word) = spoken {
                host::speech::speak(&word);
            }
            return true;
        }

        // 5. 组句中切换纯单字模式
        if host::with(|h| {
            h.single_chars_keys
                .is_some_and(|combo| matches_combo(combo, pressed, key, typed))
        })
        .unwrap_or(false)
        {
            if !repeat {
                let locked = host::with(|h| h.engine.toggle_single_char_lock()).unwrap_or(false);
                self.refresh(client);
                host::with(|h| {
                    h.status = Some(if locked {
                        "已切换：纯单".to_owned()
                    } else {
                        "已切换：字词模式".to_owned()
                    });
                    h.render();
                });
            }
            return true;
        }

        // 6. 字集过滤（小字集 / 全字集）
        if host::with(|h| {
            h.charset_filter_keys
                .is_some_and(|combo| matches_combo(combo, pressed, key, typed))
        })
        .unwrap_or(false)
        {
            if !repeat {
                let filtered = host::with(|h| h.engine.toggle_charset_filter()).unwrap_or(false);
                self.refresh(client);
                host::with(|h| {
                    h.status = Some(if filtered {
                        "字集过滤：小字集（常用字）".to_owned()
                    } else {
                        "字集过滤：大字集（全字集）".to_owned()
                    });
                    h.render();
                });
            }
            return true;
        }

        // 7. 超级 Tips 开关
        if host::with(|h| {
            h.super_tips_toggle_keys
                .is_some_and(|combo| matches_combo(combo, pressed, key, typed))
        })
        .unwrap_or(false)
        {
            if !repeat {
                let on = host::with(|h| h.engine.toggle_tips()).unwrap_or(false);
                self.refresh(client);
                host::with(|h| {
                    h.status = Some(if on {
                        "超级 Tips：已开启".to_owned()
                    } else {
                        "超级 Tips：已关闭".to_owned()
                    });
                    h.render();
                });
            }
            return true;
        }

        // 8. 显式造词（如 Shift+Space）
        if host::with(|h| {
            h.commit_make_word_keys
                .is_some_and(|combo| matches_combo(combo, pressed, key, typed))
        })
        .unwrap_or(false)
        {
            if !repeat {
                let result = host::with(|h| {
                    let candidate = h.session.candidate(h.session.highlighted);
                    h.engine.try_commit_explicit_word(candidate.as_ref())
                });
                match result {
                    Some(Ok((committed, made))) => {
                        if !committed.is_empty() {
                            client.insert_text(&committed);
                        }
                        self.refresh(client);
                        host::with(|h| {
                            h.osd.show(&format!("已造词：{}", made.text));
                        });
                    }
                    Some(Err(_)) => {
                        host::with(|h| {
                            h.status = Some("当前候选不可造词".to_owned());
                            h.render();
                        });
                    }
                    None => {}
                }
            }
            return true;
        }

        // 9. 以词定字快捷键（不带 Shift 取首字，带 Shift 取尾字）
        if let Some(pick_last) = host::with(|h| {
            h.pick_char_keys
                .and_then(|combo| matches_pick_char(combo, pressed, key, typed))
        })
        .flatten()
        {
            return self.commit_picked_char(pick_last, client);
        }

        // 10. 以词定字内置键对（如 `[` 取首字、`]` 取尾字；避开反查、符号引导与 30+ 键形码）
        if pressed.is_empty()
            && let Some(ch) = character
            && let Some(pick_last) = host::with(|h| {
                if h.engine.in_rime_choices()
                    || h.engine.in_custom_reverse()
                    || h.engine.in_symbol_guide()
                    || h.engine.expression_mode()
                    || h.engine.question_mode()
                    || h.engine.raw_mode()
                    || h.engine.code_accepts_extra_key(ch)
                {
                    return None;
                }
                let (first, last) = h.pick_char_pair?;
                if ch == first {
                    Some(false)
                } else if ch == last {
                    Some(true)
                } else {
                    None
                }
            })
            .flatten()
        {
            return self.commit_picked_char(pick_last, client);
        }

        // 11. 手动排序（Super Sequence：前移 / 后移 / 恢复默认 / 置顶）
        if let Some((seq_action, verb)) = host::with(|h| {
            [
                (
                    h.sequence_forward_keys,
                    SequenceAction::MoveForward,
                    "已前移",
                ),
                (
                    h.sequence_backward_keys,
                    SequenceAction::MoveBackward,
                    "已后移",
                ),
                (
                    h.sequence_reset_keys,
                    SequenceAction::Reset,
                    "已恢复默认排序",
                ),
                (h.sequence_pin_keys, SequenceAction::PinTop, "已置顶"),
            ]
            .into_iter()
            .find_map(|(combo, act, verb)| {
                combo
                    .filter(|c| matches_combo(*c, pressed, key, typed))
                    .map(|_| (act, verb))
            })
        })
        .flatten()
        {
            let word = host::with(|h| {
                let candidate = h.session.candidate(h.session.highlighted)?;
                let word = candidate.text.clone();
                h.engine
                    .adjust_sequence(&candidate, seq_action)
                    .then_some(word)
            })
            .flatten();
            if let Some(word) = word {
                self.refresh(client);
                host::with(|h| {
                    h.status = Some(format!("「{word}」{verb}"));
                    h.render();
                });
            }
            return true;
        }

        // 12. 自定义上屏键（`[shortcut] commit_candidate` / `commit_raw`）
        if let Some(route) = host::with(|h| {
            if h.engine.in_rime_choices() {
                return None;
            }
            if h.engine.is_zhuyin_mode() {
                if h.engine.zhuyin_needs_tone()
                    && matches_commit_key(CommitKey::SPACE, key, character, pressed)
                {
                    return None;
                }
                if h.commit_keys == CommitKeys::default() {
                    return None;
                }
            }
            let route = route_commit_keys(h.commit_keys, key, character, pressed);
            (route != CommitRoute::Keep).then_some(route)
        })
        .flatten()
        {
            if route != CommitRoute::Unbound && self.restore_bare_question(client) {
                return true;
            }
            match route {
                CommitRoute::Candidate => {
                    self.commit_highlighted(client);
                }
                CommitRoute::Raw => {
                    self.commit_raw(client);
                }
                CommitRoute::Unbound | CommitRoute::Keep => {}
            }
            return true;
        }

        false
    }

    /// 以词定字：取当前高亮候选的首字（`pick_last = false`）或尾字（`pick_last = true`）并上屏。
    fn commit_picked_char(&self, pick_last: bool, client: TextClient<'_>) -> bool {
        let committed = host::with(|h| {
            let candidate = h.session.candidate(h.session.highlighted)?;
            let index = if pick_last {
                candidate.text.chars().count().saturating_sub(1)
            } else {
                0
            };
            let single = h.engine.pick_char(&candidate, index)?;
            Some(h.engine.commit(&single))
        })
        .flatten();
        if let Some(text) = committed {
            if !text.is_empty() {
                client.insert_text(&text);
            }
            self.refresh(client);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use yiime_platform::{CommitKey, CommitKeys, CommitRoute, KeyCombo, Modifiers};

    use super::{matches_combo, matches_pick_char, route_commit_keys};

    #[test]
    fn matches_standard_and_function_key_combos() {
        let combo: KeyCombo = "control+shift+f".parse().unwrap();
        let mods = Modifiers {
            control: true,
            shift: true,
            ..Modifiers::default()
        };
        assert!(matches_combo(combo, mods, 3, Some('f')));
        assert!(matches_combo(combo, mods, 3, Some('F')));
        assert!(!matches_combo(combo, Modifiers::CONTROL, 3, Some('f')));

        let space_combo = KeyCombo::COMMIT_MAKE_WORD_DEFAULT;
        assert!(matches_combo(
            space_combo,
            Modifiers {
                shift: true,
                ..Modifiers::default()
            },
            49,
            Some(' '),
        ));
    }

    #[test]
    fn pick_char_accepts_plain_for_first_and_shift_for_last() {
        let combo: KeyCombo = "control+u".parse().unwrap();
        assert_eq!(
            matches_pick_char(combo, Modifiers::CONTROL, 32, Some('u')),
            Some(false)
        );
        assert_eq!(
            matches_pick_char(
                combo,
                Modifiers {
                    control: true,
                    shift: true,
                    ..Modifiers::default()
                },
                32,
                Some('u'),
            ),
            Some(true)
        );
        assert_eq!(
            matches_pick_char(combo, Modifiers::OPTION, 32, Some('u')),
            None
        );
    }

    #[test]
    fn rebound_commit_keys_route_and_swallow_freed_defaults() {
        let swapped = CommitKeys {
            candidate: CommitKey::ENTER,
            raw: CommitKey::Enter { shift: true },
        };
        assert_eq!(
            route_commit_keys(swapped, 36, Some('\r'), Modifiers::default()),
            CommitRoute::Candidate
        );
        assert_eq!(
            route_commit_keys(
                swapped,
                36,
                Some('\r'),
                Modifiers {
                    shift: true,
                    ..Modifiers::default()
                },
            ),
            CommitRoute::Raw
        );
        assert_eq!(
            route_commit_keys(swapped, 49, Some(' '), Modifiers::default()),
            CommitRoute::Unbound
        );
        assert_eq!(
            route_commit_keys(CommitKeys::default(), 49, Some(' '), Modifiers::default()),
            CommitRoute::Keep
        );
    }
}
