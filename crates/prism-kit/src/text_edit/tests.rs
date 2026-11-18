use super::*;
use prism_core::MemoryClipboard;
use prism_math::LogicalPx;

#[test]
fn utf8_cursor_moves_by_char_boundary() {
    let mut s = TextEditState::new("a中😀b");
    assert_eq!(s.cursor_char(), 4);
    s.move_left(false);
    s.move_left(false);
    assert_eq!(s.cursor_char(), 2);
    assert!(s.text().is_char_boundary(s.cursor_byte()));
    s.backspace(false);
    assert_eq!(s.text(), "a😀b");
    s.move_right(true);
    assert_eq!(s.selected_text(), Some("😀"));
}

#[test]
fn set_cursor_clamps_out_of_range() {
    let mut s = TextEditState::new("你好");
    s.set_cursor_char(99, false);
    assert_eq!(s.cursor_char(), 2);
    s.set_cursor_char(1, false);
    s.set_cursor_char(0, true);
    assert_eq!(s.selection_chars(), Some((0, 1)));
    assert_eq!(s.selected_text(), Some("你"));
}

#[test]
fn shift_extend_and_collapse() {
    let mut s = TextEditState::new("hello");
    s.move_home(false);
    s.move_right(true);
    s.move_right(true);
    assert_eq!(s.selected_text(), Some("he"));
    s.move_left(false);
    assert!(!s.has_selection());
    assert_eq!(s.cursor_char(), 0);
    s.move_end(true);
    s.move_right(false);
    assert_eq!(s.cursor_char(), 5);
}

#[test]
fn word_jump_skips_spaces_and_classes() {
    let mut s = TextEditState::new("foo bar.baz  qux");
    s.move_word_left(false);
    assert_eq!(s.cursor_char(), 13);
    s.move_word_left(false);
    assert_eq!(s.cursor_char(), 8);
    s.move_word_left(false);
    assert_eq!(s.cursor_char(), 7);
    s.move_home(false);
    s.move_word_right(false);
    assert_eq!(s.cursor_char(), 4);
    s.move_word_right(true);
    assert_eq!(s.selected_text(), Some("bar"));
}

#[test]
fn select_all_and_word_at() {
    let mut s = TextEditState::new("alpha beta");
    s.select_all();
    assert_eq!(s.selected_text(), Some("alpha beta"));
    s.select_word_at(7);
    assert_eq!(s.selected_text(), Some("beta"));
    s.select_word_at(2);
    assert_eq!(s.selected_text(), Some("alpha"));
}

#[test]
fn insert_replaces_selection_and_strips_newlines() {
    let mut s = TextEditState::new("abc");
    s.select_all();
    s.insert_str("x\ny");
    assert_eq!(s.text(), "x y");
    s.allow_newline = true;
    s.insert_str("\r\nz");
    assert_eq!(s.text(), "x y\nz");
}

#[test]
fn max_chars_limits_input() {
    let mut s = TextEditState::new("ab");
    s.max_chars = Some(4);
    s.insert_str("中文字");
    assert_eq!(s.text(), "ab中文");
    s.select_all();
    s.insert_str("1234567");
    assert_eq!(s.text(), "1234");
}

#[test]
fn copy_cut_paste_roundtrip() {
    let mut cb = MemoryClipboard::default();
    let mut s = TextEditState::new("hello world");
    s.select_word_at(0);
    assert!(s.copy_to(&mut cb));
    assert_eq!(
        s.copy_action(),
        Some(SystemAction::SetClipboardText("hello".into()))
    );
    assert!(s.cut_to(&mut cb));
    assert_eq!(s.text(), " world");
    s.move_end(false);
    assert!(s.paste_from(&mut cb));
    assert_eq!(s.text(), " worldhello");
    assert!(!TextEditState::new("x").copy_to(&mut cb));
}

#[test]
fn undo_merges_adjacent_chars() {
    let mut s = TextEditState::new("");
    for c in ["h", "i"] {
        s.insert_str(c);
    }
    s.insert_str(" ");
    for c in ["y", "o"] {
        s.insert_str(c);
    }
    assert_eq!(s.text(), "hi yo");
    assert!(s.undo());
    assert_eq!(s.text(), "hi ");
    assert!(s.undo());
    assert_eq!(s.text(), "hi");
    assert!(s.undo());
    assert_eq!(s.text(), "");
    assert!(!s.undo());
    assert!(s.redo());
    assert!(s.redo());
    assert!(s.redo());
    assert_eq!(s.text(), "hi yo");
    assert!(!s.redo());
}

#[test]
fn cursor_move_breaks_merge_and_new_edit_clears_redo() {
    let mut s = TextEditState::new("");
    s.insert_str("a");
    s.move_left(false);
    s.insert_str("b");
    assert_eq!(s.text(), "ba");
    assert_eq!(s.history.undo_len(), 2);
    s.undo();
    assert_eq!(s.history.redo_len(), 1);
    s.insert_str("c");
    assert_eq!(s.history.redo_len(), 0);
}

#[test]
fn backspace_merge_and_word_delete() {
    let mut s = TextEditState::new("abc def");
    s.backspace(false);
    s.backspace(false);
    assert_eq!(s.text(), "abc d");
    s.undo();
    assert_eq!(s.text(), "abc def");
    s.backspace(true);
    assert_eq!(s.text(), "abc ");
    s.move_home(false);
    s.delete_forward(true);
    assert_eq!(s.text(), "");
    s.undo();
    assert_eq!(s.text(), "abc ");
}

#[test]
fn undo_stack_is_bounded() {
    let mut s = TextEditState::new("");
    s.history = UndoStack::new(3);
    for w in ["a ", "b ", "c ", "d ", "e "] {
        s.insert_str(w);
    }
    assert_eq!(s.history.undo_len(), 3);
    while s.undo() {}
    assert_eq!(s.text(), "a b ");
}

#[test]
fn hit_test_picks_nearest_gap() {
    let adv = [LogicalPx(10.0), LogicalPx(20.0), LogicalPx(10.0)];
    assert_eq!(hit_test_char_index(LogicalPx(-3.0), &adv), 0);
    assert_eq!(hit_test_char_index(LogicalPx(4.0), &adv), 0);
    assert_eq!(hit_test_char_index(LogicalPx(6.0), &adv), 1);
    assert_eq!(hit_test_char_index(LogicalPx(21.0), &adv), 2);
    assert_eq!(hit_test_char_index(LogicalPx(99.0), &adv), 3);
}
