//! 增强型单行/轻量文本编辑状态机（纯数据，UTF-8 字符边界绝对安全）
//!
//! - 内部以**字节索引**存储光标与选区锚点，所有移动均经 `prev/next_boundary` 校正，
//!   任何外部传入的字符索引都会被钳制到合法边界，永不在多字节字符中间切片；
//! - 选区 = `anchor..cursor`（可反向），支持全选、词跳转、Shift 扩展、鼠标命中定位；
//! - Copy / Cut / Paste 为纯函数式操作，可直连 `prism_core::ClipboardProvider`；
//! - `UndoStack` 有界，相邻单字符输入/删除智能合并为一步。

use prism_core::{ClipboardProvider, SystemAction};

mod boundary;
mod undo;

pub use boundary::hit_test_char_index;
use boundary::{classify, CharClass};
use undo::Snapshot;
pub use undo::{EditKind, UndoStack};

/// 文本编辑状态机。
#[derive(Debug, Clone)]
pub struct TextEditState {
    text: String,
    cursor: usize,
    anchor: Option<usize>,
    pub allow_newline: bool,
    pub max_chars: Option<usize>,
    pub history: UndoStack,
}

impl TextEditState {
    pub fn new(initial: &str) -> Self {
        Self {
            text: initial.replace(['\r', '\n'], " "),
            cursor: 0,
            anchor: None,
            allow_newline: false,
            max_chars: None,
            history: UndoStack::default(),
        }
        .with_cursor_at_end()
    }

    fn with_cursor_at_end(mut self) -> Self {
        self.cursor = self.text.len();
        self
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn char_len(&self) -> usize {
        self.text.chars().count()
    }

    pub fn cursor_byte(&self) -> usize {
        self.cursor
    }

    pub fn cursor_char(&self) -> usize {
        self.text[..self.cursor].chars().count()
    }

    pub fn has_selection(&self) -> bool {
        self.anchor.is_some_and(|a| a != self.cursor)
    }

    /// 选区字节区间（有序，`start < end`）。
    pub fn selection_bytes(&self) -> Option<(usize, usize)> {
        let a = self.anchor?;
        (a != self.cursor).then(|| (a.min(self.cursor), a.max(self.cursor)))
    }

    /// 选区字符区间（有序）。
    pub fn selection_chars(&self) -> Option<(usize, usize)> {
        let (s, e) = self.selection_bytes()?;
        let cs = self.text[..s].chars().count();
        Some((cs, cs + self.text[s..e].chars().count()))
    }

    pub fn selected_text(&self) -> Option<&str> {
        self.selection_bytes().map(|(s, e)| &self.text[s..e])
    }

    // ---------- 边界工具 ----------

    fn prev_boundary(&self, i: usize) -> usize {
        self.text[..i]
            .char_indices()
            .next_back()
            .map_or(0, |(b, _)| b)
    }

    fn next_boundary(&self, i: usize) -> usize {
        self.text[i..]
            .chars()
            .next()
            .map_or(self.text.len(), |c| i + c.len_utf8())
    }

    fn char_to_byte(&self, char_idx: usize) -> usize {
        self.text
            .char_indices()
            .nth(char_idx)
            .map_or(self.text.len(), |(b, _)| b)
    }

    fn word_left(&self, mut i: usize) -> usize {
        while i > 0 {
            let p = self.prev_boundary(i);
            if self.text[p..i].chars().all(char::is_whitespace) {
                i = p;
            } else {
                break;
            }
        }
        let class = self.text[..i].chars().next_back().map(classify);
        while i > 0 {
            let p = self.prev_boundary(i);
            if self.text[p..i].chars().next().map(classify) == class {
                i = p;
            } else {
                break;
            }
        }
        i
    }

    fn word_right(&self, mut i: usize) -> usize {
        let len = self.text.len();
        let class = self.text[i..].chars().next().map(classify);
        if class != Some(CharClass::Space) {
            while i < len && self.text[i..].chars().next().map(classify) == class {
                i = self.next_boundary(i);
            }
        }
        while i < len && self.text[i..].chars().next().map(classify) == Some(CharClass::Space) {
            i = self.next_boundary(i);
        }
        i
    }

    fn move_to(&mut self, target: usize, extend: bool) {
        if extend {
            if self.anchor.is_none() {
                self.anchor = Some(self.cursor);
            }
        } else {
            self.anchor = None;
        }
        self.cursor = target;
        self.history.break_merge();
    }

    // ---------- 光标与选区 ----------

    pub fn move_left(&mut self, extend: bool) {
        let t = match (extend, self.selection_bytes()) {
            (false, Some((s, _))) => s,
            _ => self.prev_boundary(self.cursor),
        };
        self.move_to(t, extend);
    }

    pub fn move_right(&mut self, extend: bool) {
        let t = match (extend, self.selection_bytes()) {
            (false, Some((_, e))) => e,
            _ => self.next_boundary(self.cursor),
        };
        self.move_to(t, extend);
    }

    pub fn move_word_left(&mut self, extend: bool) {
        let t = self.word_left(self.cursor);
        self.move_to(t, extend);
    }

    pub fn move_word_right(&mut self, extend: bool) {
        let t = self.word_right(self.cursor);
        self.move_to(t, extend);
    }

    pub fn move_home(&mut self, extend: bool) {
        self.move_to(0, extend);
    }

    pub fn move_end(&mut self, extend: bool) {
        self.move_to(self.text.len(), extend);
    }

    pub fn select_all(&mut self) {
        self.anchor = Some(0);
        self.cursor = self.text.len();
        self.history.break_merge();
    }

    /// 按字符索引定位光标（越界自动钳制），`extend` 对应 Shift+点击 / 拖拽。
    pub fn set_cursor_char(&mut self, char_idx: usize, extend: bool) {
        let b = self.char_to_byte(char_idx);
        self.move_to(b, extend);
    }

    /// 双击选词：选中 `char_idx` 所在的同类字符连续段。
    pub fn select_word_at(&mut self, char_idx: usize) {
        let b = self.char_to_byte(char_idx);
        let end = if b < self.text.len() {
            let class = self.text[b..].chars().next().map(classify);
            let mut e = b;
            while e < self.text.len() && self.text[e..].chars().next().map(classify) == class {
                e = self.next_boundary(e);
            }
            let mut s = b;
            while s > 0 && self.text[..s].chars().next_back().map(classify) == class {
                s = self.prev_boundary(s);
            }
            self.anchor = Some(s);
            e
        } else {
            self.anchor = None;
            b
        };
        self.cursor = end;
        self.history.break_merge();
    }

    // ---------- 编辑 ----------

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            text: self.text.clone(),
            cursor: self.cursor,
            anchor: self.anchor,
        }
    }

    fn restore(&mut self, s: Snapshot) {
        self.text = s.text;
        self.cursor = s.cursor;
        self.anchor = s.anchor;
    }

    fn remove_selection_raw(&mut self) -> bool {
        match self.selection_bytes() {
            Some((s, e)) => {
                self.text.replace_range(s..e, "");
                self.cursor = s;
                self.anchor = None;
                true
            }
            None => {
                self.anchor = None;
                false
            }
        }
    }

    fn sanitize(&self, s: &str) -> String {
        let mut out: String = if self.allow_newline {
            s.replace("\r\n", "\n").replace('\r', "\n")
        } else {
            s.replace("\r\n", " ").replace(['\r', '\n'], " ")
        };
        if let Some(max) = self.max_chars {
            let sel = self.selection_chars().map_or(0, |(a, b)| b - a);
            let room = max.saturating_sub(self.char_len() - sel);
            if out.chars().count() > room {
                out = out.chars().take(room).collect();
            }
        }
        out
    }

    /// 插入文本（替换选区）。单字符非空白输入会与上一步合并撤销。
    pub fn insert_str(&mut self, s: &str) {
        let clean = self.sanitize(s);
        if clean.is_empty() && !self.has_selection() {
            return;
        }
        let single = clean.chars().count() == 1 && !clean.chars().any(char::is_whitespace);
        let mergeable = single && !self.has_selection();
        let before = self.snapshot();
        self.history.record(before, EditKind::Insert, mergeable);
        self.remove_selection_raw();
        self.text.insert_str(self.cursor, &clean);
        self.cursor += clean.len();
        self.history.set_after_cursor(self.cursor);
    }

    fn delete_range(&mut self, start: usize, end: usize, mergeable: bool) {
        if start >= end {
            return;
        }
        let before = self.snapshot();
        self.history.record(before, EditKind::Delete, mergeable);
        self.text.replace_range(start..end, "");
        self.cursor = start;
        self.anchor = None;
        self.history.set_after_cursor(self.cursor);
    }

    /// Backspace；`word` 为真时删除到上一个词首（Ctrl+Backspace）。
    pub fn backspace(&mut self, word: bool) {
        if let Some((s, e)) = self.selection_bytes() {
            return self.delete_range(s, e, false);
        }
        let start = if word {
            self.word_left(self.cursor)
        } else {
            self.prev_boundary(self.cursor)
        };
        self.delete_range(start, self.cursor, !word);
    }

    /// Delete；`word` 为真时删除到下一个词首（Ctrl+Delete）。
    pub fn delete_forward(&mut self, word: bool) {
        if let Some((s, e)) = self.selection_bytes() {
            return self.delete_range(s, e, false);
        }
        let end = if word {
            self.word_right(self.cursor)
        } else {
            self.next_boundary(self.cursor)
        };
        self.delete_range(self.cursor, end, !word);
    }

    pub fn copy(&self) -> Option<String> {
        self.selected_text().map(str::to_string)
    }

    pub fn cut(&mut self) -> Option<String> {
        let (s, e) = self.selection_bytes()?;
        let out = self.text[s..e].to_string();
        self.delete_range(s, e, false);
        Some(out)
    }

    pub fn paste(&mut self, clip: &str) {
        self.history.break_merge();
        self.insert_str(clip);
        self.history.break_merge();
    }

    /// 复制为纯数据系统动作（交由宿主落地）。
    pub fn copy_action(&self) -> Option<SystemAction> {
        self.copy().map(SystemAction::SetClipboardText)
    }

    pub fn copy_to(&self, cb: &mut dyn ClipboardProvider) -> bool {
        self.copy().is_some_and(|t| cb.set_text(&t))
    }

    pub fn cut_to(&mut self, cb: &mut dyn ClipboardProvider) -> bool {
        self.cut().is_some_and(|t| cb.set_text(&t))
    }

    pub fn paste_from(&mut self, cb: &mut dyn ClipboardProvider) -> bool {
        match cb.get_text() {
            Some(t) => {
                self.paste(&t);
                true
            }
            None => false,
        }
    }

    pub fn undo(&mut self) -> bool {
        match self.history.undo.pop() {
            Some(prev) => {
                let cur = self.snapshot();
                self.history.redo.push(cur);
                self.restore(prev);
                self.history.break_merge();
                true
            }
            None => false,
        }
    }

    pub fn redo(&mut self) -> bool {
        match self.history.redo.pop() {
            Some(next) => {
                let cur = self.snapshot();
                self.history.undo.push(cur);
                self.restore(next);
                self.history.break_merge();
                true
            }
            None => false,
        }
    }
}

#[cfg(test)]
mod tests;
