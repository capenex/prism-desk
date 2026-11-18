//! 有界撤销栈：相邻同类单字符编辑合并为一个撤销步（TextEditState 的下层纯数据子模块）。

/// 编辑动作类别（用于撤销合并判定）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditKind {
    Insert,
    Delete,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Snapshot {
    pub(super) text: String,
    pub(super) cursor: usize,
    pub(super) anchor: Option<usize>,
}

/// 有界撤销栈：相邻同类单字符编辑合并为一个撤销步。
#[derive(Debug, Clone)]
pub struct UndoStack {
    pub(super) undo: Vec<Snapshot>,
    pub(super) redo: Vec<Snapshot>,
    capacity: usize,
    last_kind: EditKind,
    last_cursor: Option<usize>,
}

impl UndoStack {
    pub fn new(capacity: usize) -> Self {
        Self {
            undo: Vec::new(),
            redo: Vec::new(),
            capacity: capacity.max(1),
            last_kind: EditKind::Other,
            last_cursor: None,
        }
    }

    pub fn undo_len(&self) -> usize {
        self.undo.len()
    }

    pub fn redo_len(&self) -> usize {
        self.redo.len()
    }

    /// 打断合并链（光标移动、失焦等场景调用）。
    pub fn break_merge(&mut self) {
        self.last_kind = EditKind::Other;
        self.last_cursor = None;
    }

    pub(super) fn record(&mut self, before: Snapshot, kind: EditKind, mergeable: bool) {
        let can_merge = mergeable
            && kind != EditKind::Other
            && kind == self.last_kind
            && self.last_cursor == Some(before.cursor)
            && !self.undo.is_empty();
        if !can_merge {
            self.undo.push(before);
            if self.undo.len() > self.capacity {
                self.undo.remove(0);
            }
        }
        self.redo.clear();
        self.last_kind = if mergeable { kind } else { EditKind::Other };
    }

    pub(super) fn set_after_cursor(&mut self, cursor: usize) {
        if self.last_kind != EditKind::Other {
            self.last_cursor = Some(cursor);
        }
    }
}

impl Default for UndoStack {
    fn default() -> Self {
        Self::new(100)
    }
}
