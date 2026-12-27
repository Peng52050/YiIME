//! 命令键（回车、退格、方向键、Tab、Esc 等）的处理。

use super::*;
use yiime_core::Backspace;
use yiime_core::candidate::arrows::Arrow;

impl YimaInputController {
    /// 组句期间所有编辑动作都由我们接管；不认识的一律吞掉，否则应用会动光标、丢 marked text。
    /// `repeat` 是这一记是不是按住不放的自动重复（`NSEvent.isARepeat()`）。
    /// 退格用它区分「手一直按着」和「手一下一下点」，见 issue #932。
    pub(super) fn handle_command(
        &self,
        selector: Sel,
        repeat: bool,
        client: TextClient<'_>,
    ) -> bool {
        tracing::debug!(selector = %selector, "didCommandBySelector");
        self.note_application(&client);
        let composing = host::with(|h| !h.engine.composition().is_empty()).unwrap_or(false);
        if !composing {
            // 英文/数字后暂存的半角标点：退格或 Esc 直接丢弃并保留前文上下文；其余命令键先落实该半角标点。
            if selector == sel!(deleteBackward:) {
                if self.discard_pending_alnum_punct(client) {
                    return true;
                }
                let verdict =
                    host::with(|h| h.engine.backspace(repeat)).unwrap_or(Backspace::Released);
                return match verdict {
                    Backspace::Released => {
                        self.pair_backspace_forward_delete(repeat, client);
                        // WBH.1：通知内核空闲退格已删去前次上屏字数，同码重打改选另一候选时自动触发撤回与混淆纠错学习。
                        host::with(|h| h.engine.note_backspace());
                        false
                    }
                    Backspace::Deleted | Backspace::Held => true,
                };
            }
            if (selector == sel!(cancelOperation:) || selector == sel!(complete:))
                && self.discard_pending_alnum_punct(client)
            {
                return true;
            }
            self.flush_pending_alnum_punct(client);
            if selector == sel!(deleteWordBackward:)
                || selector == sel!(deleteToBeginningOfLine:)
                || selector == sel!(moveLeft:)
                || selector == sel!(moveRight:)
                || selector == sel!(moveUp:)
                || selector == sel!(moveDown:)
                || selector == sel!(moveWordLeft:)
                || selector == sel!(moveWordRight:)
                || selector == sel!(moveToBeginningOfLine:)
                || selector == sel!(moveToEndOfLine:)
                || selector == sel!(moveToLeftEndOfLine:)
                || selector == sel!(moveToRightEndOfLine:)
                || selector == sel!(pageUp:)
                || selector == sel!(pageDown:)
            {
                host::with(|h| h.engine.break_chain());
            } else if selector == sel!(insertNewline:) {
                // 回车交给应用：文本流里是一个段落边界
                host::with(|h| h.engine.note_passthrough('\n'));
            }
            return false;
        }
        if selector == sel!(deleteBackward:) {
            host::with(|h| h.engine.backspace(repeat));
            self.refresh(client);
        } else if selector == sel!(deleteWordBackward:) {
            // ⌥⌫：删光标前一个音节
            host::with(|h| h.engine.delete_syllable_backward());
            self.refresh(client);
        } else if selector == sel!(deleteToBeginningOfLine:) {
            // ⌘⌫：删光标前的全部拼音
            host::with(|h| h.engine.delete_to_start());
            self.refresh(client);
        } else if selector != sel!(cancelOperation:)
            && selector != sel!(complete:)
            && self.restore_bare_question(client)
        {
            // 只有一个 ? 时按了回车：回车就是「把这个 ? 上屏」，吞掉，否则聊天框里会连消息一起发出去；
            // 方向键等其他键还原后交给应用
            return selector == sel!(insertNewline:);
        } else if selector == sel!(insertNewline:) {
            if host::with(|h| h.engine.is_zhuyin_mode()).unwrap_or(false) {
                self.commit_highlighted(client);
            } else {
                self.commit_raw(client);
            }
        } else if selector == sel!(cancelOperation:) || selector == sel!(complete:) {
            // TextEdit 等应用把 Esc 绑成 complete:（自动补全），也当作取消。矩阵展开着时第一下 Esc 只收回单行
            if host::with(|h| h.session.collapse()).unwrap_or(false) {
                self.render(client);
                return true;
            }
            // 辅码态里 Esc 只清码段，拼音留着
            host::with(|h| {
                if h.engine.in_aux() {
                    h.engine.clear_aux();
                } else {
                    h.engine.clear();
                    h.cancel_prediction();
                }
            });
            self.refresh(client);
        } else if selector == sel!(insertTab:) {
            // 英文模式 Tab 选中高亮的词；中文模式优先采纳云端整句或本地零延迟完整续写（WBH.2）；
            // 开启 tab_grid 时展开多行网格（展开后 Tab 逐项后移），否则翻页。
            if host::with(|h| h.engine.english_mode()).unwrap_or(false) {
                self.commit_highlighted(client);
            } else if !self.accept_continuation(false, client) {
                let expanded_or_stepped = host::with(|h| {
                    if h.session.grid.is_some() {
                        Some(h.session.move_cells(1))
                    } else if h.tab_grid && !h.session.layout.is_empty() {
                        Some(h.session.move_rows(1))
                    } else {
                        None
                    }
                })
                .flatten();
                match expanded_or_stepped {
                    Some(true) => self.render(client),
                    Some(false) => {}
                    None => {
                        self.turn_page(1, client);
                    }
                }
            }
        } else if selector == sel!(insertBacktab:) {
            // WBH.2：无网格且无云端整句时，Shift+Tab 仅采纳首个本地续写词；否则保持网格后退或翻上一页。
            if !self.accept_continuation(true, client) {
                let stepped = host::with(|h| {
                    if h.session.grid.is_some() {
                        Some(h.session.move_cells(-1))
                    } else {
                        None
                    }
                })
                .flatten();
                match stepped {
                    Some(true) => self.render(client),
                    Some(false) => {}
                    None => {
                        self.turn_page(-1, client);
                    }
                }
            }
        } else if selector == sel!(deleteForward:) {
            host::with(|h| h.engine.delete_forward());
            self.refresh(client);
        } else if selector == sel!(moveDown:) {
            if !self.two_area_arrow(Arrow::Down, client) {
                let reversed = host::with(|h| h.candidates_reversed()).unwrap_or(false);
                self.move_highlight(vertical_arrow_step(true, reversed), client);
            }
        } else if selector == sel!(moveUp:) {
            if !self.two_area_arrow(Arrow::Up, client) {
                let reversed = host::with(|h| h.candidates_reversed()).unwrap_or(false);
                self.move_highlight(vertical_arrow_step(false, reversed), client);
            }
        } else if selector == sel!(moveLeft:) {
            // 横排、高亮移动键选 ← / →：分两区走；横排矩阵开着：左右键在候选之间移动高亮；否则照旧移动拼音光标
            if !self.two_area_arrow(Arrow::Left, client) && !self.move_cells(-1, client) {
                host::with(|h| h.engine.move_cursor_left());
                self.refresh(client);
            }
        } else if selector == sel!(moveRight:) {
            if !self.two_area_arrow(Arrow::Right, client) && !self.move_cells(1, client) {
                host::with(|h| h.engine.move_cursor_right());
                self.refresh(client);
            }
        } else if selector == sel!(moveWordLeft:) {
            // ⌥←：光标往左跳一个音节
            host::with(|h| h.engine.move_cursor_syllable_left());
            self.refresh(client);
        } else if selector == sel!(moveWordRight:) {
            // ⌥→：光标往右跳一个音节
            host::with(|h| h.engine.move_cursor_syllable_right());
            self.refresh(client);
        } else if selector == sel!(moveToBeginningOfLine:) || selector == sel!(moveToLeftEndOfLine:)
        {
            host::with(|h| h.engine.move_cursor_home());
            self.refresh(client);
        } else if selector == sel!(moveToEndOfLine:) || selector == sel!(moveToRightEndOfLine:) {
            host::with(|h| h.engine.move_cursor_end());
            self.refresh(client);
        } else if selector == sel!(pageDown:) || selector == sel!(scrollPageDown:) {
            self.turn_page(1, client);
        } else if selector == sel!(pageUp:) || selector == sel!(scrollPageUp:) {
            self.turn_page(-1, client);
        }
        true
    }
}
