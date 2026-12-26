//! 主题自定义 120 步拖拽合批 Undo / Redo 历史栈（`WBJ.4`）。

use yiime_render::ThemeStudioModel;

/// 最大保留历史快照数。
pub const MAX_STUDIO_HISTORY: usize = 120;

#[derive(Debug, Clone, Default)]
pub struct StudioHistory {
    undo_stack: Vec<ThemeStudioModel>,
    redo_stack: Vec<ThemeStudioModel>,
    dragging: bool,
}

impl StudioHistory {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.dragging = false;
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    /// 离散操作（输入回车、开关、重置、填充两端等）立即记录一步快照。
    pub fn record_snapshot(&mut self, before: &ThemeStudioModel) {
        self.push_undo(before.clone());
        self.redo_stack.clear();
    }

    /// 拖拽开始：仅在会话起始记录 1 次快照，后续 `Move` 帧零重复入栈。
    pub fn begin_drag(&mut self, before: &ThemeStudioModel) {
        if !self.dragging {
            self.push_undo(before.clone());
            self.redo_stack.clear();
            self.dragging = true;
        }
    }

    /// 拖拽结束：闭合会话。
    pub fn end_drag(&mut self) {
        self.dragging = false;
    }

    pub fn undo(&mut self, current: &ThemeStudioModel) -> Option<ThemeStudioModel> {
        let prev = self.undo_stack.pop()?;
        self.dragging = false;
        self.redo_stack.push(current.clone());
        if self.redo_stack.len() > MAX_STUDIO_HISTORY {
            self.redo_stack.remove(0);
        }
        Some(prev)
    }

    pub fn redo(&mut self, current: &ThemeStudioModel) -> Option<ThemeStudioModel> {
        let next = self.redo_stack.pop()?;
        self.dragging = false;
        self.push_undo(current.clone());
        Some(next)
    }

    fn push_undo(&mut self, snapshot: ThemeStudioModel) {
        self.undo_stack.push(snapshot);
        if self.undo_stack.len() > MAX_STUDIO_HISTORY {
            self.undo_stack.remove(0);
        }
    }
}
