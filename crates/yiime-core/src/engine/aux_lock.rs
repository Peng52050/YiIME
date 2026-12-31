//! 长句直接辅码字位约束完整状态机（`Stage 3`｜对齐 `Trellis` 指南 4.5 节）。
//!
//! 关键契约：
//! - 确认汉字后保存独立的 [`LockedSlot`]（绑定 `atom_id` 与原键区间，绝不把目标重算成“动态末位”）；
//! - 后续键即使也属于辅码键集，依然进入下一音节，不会覆盖或解除已确认字位；
//! - 退格先删后缀、退到边界撤销最近一次确认；部分提交时按消费长度平移剩余区间。

/// 已确认的独立单字辅码锁定记录。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LockedSlot {
    /// 逻辑音节位置（从 0 开始）。
    pub atom_id: usize,
    /// 在当前未提交原键串内的半开区间 `[span_start, span_end)`。
    pub span_start: usize,
    pub span_end: usize,
    /// 用户显式确认或无歧义唯一锁定的汉字。
    pub ch: char,
    /// 该字锁定时使用的规范读音。
    pub reading: String,
    /// 锁定所依据的辅码表版本号。
    pub table_ver: u64,
}

/// 长句直接辅码阶段。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum AuxLockPhase {
    #[default]
    Normal,
    /// 出现候选歧义辅码，保存无辅码恢复分支。
    Trial { target_atom: usize },
    /// 多字同码显式筛选态。
    Filtering { target_atom: usize },
    /// 已有字位被确认锁定，后续按键直入下一音节。
    Continuing,
}

/// 内聚在会话内的直接辅码字位约束集合。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AuxLockState {
    pub phase: AuxLockPhase,
    slots: Vec<LockedSlot>,
}

impl AuxLockState {
    pub fn slots(&self) -> &[LockedSlot] {
        &self.slots
    }

    pub fn is_empty(&self) -> bool {
        self.slots.is_empty() && matches!(self.phase, AuxLockPhase::Normal)
    }

    /// 进入歧义试筛态，固定本次目标 `atom_id`。
    pub fn begin_trial(&mut self, target_atom: usize) {
        self.phase = AuxLockPhase::Trial { target_atom };
    }

    /// 多字同码时进入显式筛选态。
    pub fn enter_filtering(&mut self, target_atom: usize) {
        self.phase = AuxLockPhase::Filtering { target_atom };
    }

    /// 确认锁定一个字位，替换同 `atom_id` 的旧约束并转入 `Continuing` 态。
    pub fn confirm_slot(&mut self, slot: LockedSlot) {
        self.slots.retain(|s| s.atom_id != slot.atom_id);
        self.slots.push(slot);
        self.slots.sort_by_key(|s| s.atom_id);
        self.phase = AuxLockPhase::Continuing;
    }

    /// 校验跨越某段音节 `[word_start, word_start + word.chars().count())` 的词边是否符合全部已锁字位。
    pub fn matches_word_edge(&self, word_start: usize, word: &str) -> bool {
        let chars: Vec<char> = word.chars().collect();
        let word_end = word_start + chars.len();
        for slot in &self.slots {
            if slot.atom_id >= word_start && slot.atom_id < word_end {
                let offset = slot.atom_id - word_start;
                if chars[offset] != slot.ch {
                    return false;
                }
            }
        }
        true
    }

    /// 退格到新键长 `new_key_len` 时：仅撤销与编辑范围重叠的约束（`span_end > new_key_len`）。
    pub fn on_backspace(&mut self, new_key_len: usize) {
        self.slots.retain(|s| s.span_end <= new_key_len);
        if self.slots.is_empty() {
            self.phase = AuxLockPhase::Normal;
        }
    }

    /// 部分提交消费了 `consumed_atoms` 个音节和 `consumed_bytes` 原键后平移剩余锁字区间。
    pub fn shift_after_partial_commit(&mut self, consumed_atoms: usize, consumed_bytes: usize) {
        let mut next = Vec::with_capacity(self.slots.len());
        for mut slot in self.slots.drain(..) {
            if slot.atom_id < consumed_atoms || slot.span_end <= consumed_bytes {
                continue;
            }
            if slot.span_start < consumed_bytes {
                // 部分重叠导致无法精确定位时解除该约束，避免误锁。
                continue;
            }
            slot.atom_id -= consumed_atoms;
            slot.span_start -= consumed_bytes;
            slot.span_end -= consumed_bytes;
            next.push(slot);
        }
        self.slots = next;
        if self.slots.is_empty() {
            self.phase = AuxLockPhase::Normal;
        }
    }

    /// 切换方案或清空会话时安全重置。
    pub fn clear(&mut self) {
        self.phase = AuxLockPhase::Normal;
        self.slots.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fifth_char_lock_persists_across_subsequent_keys_and_word_matching() {
        let mut state = AuxLockState::default();
        state.begin_trial(4);
        state.enter_filtering(4);
        state.confirm_slot(LockedSlot {
            atom_id: 4,
            span_start: 10,
            span_end: 13,
            ch: '试',
            reading: "shi".to_owned(),
            table_ver: 1,
        });
        assert_eq!(state.phase, AuxLockPhase::Continuing);

        // 模拟继续键入后续 9 键（即使属于辅码键集），第 5 位仍锁「试」
        assert!(state.matches_word_edge(0, "我们今天试用新功能"));
        assert!(!state.matches_word_edge(0, "我们今天使用新功能"));
        assert!(state.matches_word_edge(4, "试用"));
        assert!(!state.matches_word_edge(4, "使用"));

        // 退格仅删后缀（20 -> 13）不解除锁定；再退一格（12 < 13）精准撤销
        state.on_backspace(13);
        assert_eq!(state.slots().len(), 1);
        state.on_backspace(12);
        assert!(state.slots().is_empty());
        assert_eq!(state.phase, AuxLockPhase::Normal);
    }

    #[test]
    fn partial_commit_shifts_remaining_locked_slots() {
        let mut state = AuxLockState::default();
        state.confirm_slot(LockedSlot {
            atom_id: 1,
            span_start: 2,
            span_end: 5,
            ch: '是',
            reading: "shi".to_owned(),
            table_ver: 1,
        });
        state.confirm_slot(LockedSlot {
            atom_id: 4,
            span_start: 10,
            span_end: 13,
            ch: '试',
            reading: "shi".to_owned(),
            table_ver: 1,
        });
        state.shift_after_partial_commit(2, 6);
        assert_eq!(state.slots().len(), 1);
        assert_eq!(state.slots()[0].atom_id, 2);
        assert_eq!(state.slots()[0].span_start, 4);
        assert_eq!(state.slots()[0].span_end, 7);
        assert_eq!(state.slots()[0].ch, '试');
    }
}
