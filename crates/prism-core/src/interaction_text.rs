//! 多行文本框（`TextArea`）与只读划词选中（`SelectableText`）交互逻辑子模块

use crate::context::{TextInputState, TextSelectionState, UiContext};
use crate::interaction::{HitTarget, InteractiveKind};
use crate::system_action::{ClipboardProvider, SystemClipboard};
use prism_math::{LogicalPx, Point, Rect, ScaleFactor};
use prism_platform_win32::{KeyCode, Modifiers};
use prism_renderer_d3d11::{DirectWriteTextEngine, FontRole};

pub(crate) const TEXT_INPUT_PAD_X: f32 = 12.0;
pub(crate) const TEXT_AREA_PAD_Y: f32 = 10.0;

#[allow(clippy::too_many_arguments)]
fn hit_test_text_input(
    state: &TextInputState,
    rect: Rect<LogicalPx>,
    position: Point<LogicalPx>,
    font_size_tenths: u32,
    multiline: bool,
    font_role: FontRole,
    inner_width_tenths: u32,
    text_engine: &mut DirectWriteTextEngine,
    scale: ScaleFactor,
) -> usize {
    let font_sz = LogicalPx((font_size_tenths as f32) / 10.0);
    if multiline {
        let inner_w = ((inner_width_tenths as f32) / 10.0).max(4.0);
        let local_x = LogicalPx((position.x.0 - rect.x.0 - TEXT_INPUT_PAD_X).max(0.0));
        let local_y =
            LogicalPx((position.y.0 - rect.y.0 - TEXT_AREA_PAD_Y + state.scroll_y).max(0.0));
        text_engine.hit_test_point_wrapped(
            &state.text,
            local_x,
            local_y,
            font_role,
            font_sz,
            Some(LogicalPx(inner_w)),
            scale,
        )
    } else {
        let local_x =
            LogicalPx((position.x.0 - rect.x.0 - TEXT_INPUT_PAD_X + state.scroll_x).max(0.0));
        text_engine.char_index_at_x(&state.text, local_x, font_role, font_sz, scale)
    }
}

pub(crate) fn handle_text_input_pointer_down(
    hit: &HitTarget,
    position: Point<LogicalPx>,
    modifiers: Modifiers,
    ctx: &mut UiContext,
    text_engine: &mut DirectWriteTextEngine,
    scale: ScaleFactor,
) {
    let InteractiveKind::TextInput {
        font_size_tenths,
        multiline,
        font_role,
        inner_width_tenths,
    } = hit.kind
    else {
        return;
    };

    ctx.captured_widget = Some(hit.id);
    ctx.focused_widget = Some(hit.id);

    let state = ctx.text_input(hit.id, "");
    state.multiline = multiline;
    state.clamp_invariants();

    let idx = hit_test_text_input(
        state,
        hit.rect,
        position,
        font_size_tenths,
        multiline,
        font_role,
        inner_width_tenths,
        text_engine,
        scale,
    );

    if modifiers.contains(Modifiers::SHIFT) {
        if state.selection_anchor.is_none() {
            state.selection_anchor = Some(state.cursor_chars);
        }
    } else {
        // 将锚点置为落点：单击时 anchor == cursor（选区为空），按住拖动时立即形成实时选区
        state.selection_anchor = Some(idx);
    }
    state.cursor_chars = idx;
    state.preferred_caret_x = None;
    state.caret_scroll_dirty = true;
    state.blink_visible = true;
}

pub(crate) fn handle_text_input_pointer_drag(
    hit: &HitTarget,
    position: Point<LogicalPx>,
    ctx: &mut UiContext,
    text_engine: &mut DirectWriteTextEngine,
    scale: ScaleFactor,
) {
    let InteractiveKind::TextInput {
        font_size_tenths,
        multiline,
        font_role,
        inner_width_tenths,
    } = hit.kind
    else {
        return;
    };

    let Some(state) = ctx.text_inputs.get_mut(&hit.id) else {
        return;
    };
    state.multiline = multiline;
    state.clamp_invariants();

    let idx = hit_test_text_input(
        state,
        hit.rect,
        position,
        font_size_tenths,
        multiline,
        font_role,
        inner_width_tenths,
        text_engine,
        scale,
    );
    if state.selection_anchor.is_none() {
        state.selection_anchor = Some(state.cursor_chars);
    }
    state.cursor_chars = idx;
    state.preferred_caret_x = None;
    state.caret_scroll_dirty = true;
    state.blink_visible = true;
}

pub(crate) fn finalize_text_input_pointer_up(widget_id: crate::context::WidgetId, ctx: &mut UiContext) {
    if let Some(state) = ctx.text_inputs.get_mut(&widget_id) {
        if state.selection_anchor == Some(state.cursor_chars) {
            state.selection_anchor = None;
        }
    }
}

pub(crate) fn handle_text_input_wheel(
    hit: &HitTarget,
    delta_y: f32,
    ctx: &mut UiContext,
    text_engine: &mut DirectWriteTextEngine,
    scale: ScaleFactor,
) -> bool {
    let InteractiveKind::TextInput {
        font_size_tenths,
        multiline: true,
        font_role,
        inner_width_tenths,
    } = hit.kind
    else {
        return false;
    };

    let Some(state) = ctx.text_inputs.get_mut(&hit.id) else {
        return false;
    };
    let font_sz = LogicalPx((font_size_tenths as f32) / 10.0);
    let inner_w = ((inner_width_tenths as f32) / 10.0).max(4.0);
    let content_h = text_engine
        .measure_text_height_wrapped(
            &state.text,
            font_role,
            font_sz,
            Some(LogicalPx(inner_w)),
            scale,
        )
        .0;
    let viewport_h = (hit.rect.height.0 - 2.0 * TEXT_AREA_PAD_Y).max(4.0);
    let max_scroll = (content_h - viewport_h).max(0.0);
    if max_scroll <= 0.5 {
        state.scroll_y = 0.0;
        return false;
    }

    let step = (font_sz.0 * 3.0).max(28.0);
    state.scroll_y = (state.scroll_y - delta_y * step).clamp(0.0, max_scroll);
    state.caret_scroll_dirty = false;
    true
}

pub(crate) fn handle_text_input_keydown(
    input: &mut TextInputState,
    hit: Option<&HitTarget>,
    key: KeyCode,
    mods: Modifiers,
    text_engine: &mut DirectWriteTextEngine,
    scale: ScaleFactor,
) {
    input.clamp_invariants();
    let ctrl = mods.contains(Modifiers::CTRL);
    let shift = mods.contains(Modifiers::SHIFT);

    if ctrl {
        match key {
            KeyCode::CharA => {
                input.selection_anchor = Some(0);
                input.cursor_chars = input.char_len();
                input.preferred_caret_x = None;
                input.caret_scroll_dirty = true;
                input.blink_visible = true;
                return;
            }
            KeyCode::CharC => {
                let mut clip = SystemClipboard;
                if let Some(sel) = input.selected_text() {
                    let _ = clip.set_text(&sel);
                } else if !input.text.is_empty() {
                    let _ = clip.set_text(&input.text);
                }
                return;
            }
            KeyCode::CharX => {
                let mut clip = SystemClipboard;
                if let Some(sel) = input.selected_text() {
                    let _ = clip.set_text(&sel);
                    input.delete_selection();
                    input.blink_visible = true;
                }
                return;
            }
            KeyCode::CharV => {
                let mut clip = SystemClipboard;
                if let Some(text) = clip.get_text() {
                    input.insert_str(&text);
                }
                return;
            }
            KeyCode::CharZ => {
                input.undo();
                return;
            }
            KeyCode::Home => {
                apply_selection_modifier(input, shift);
                input.cursor_chars = 0;
                input.preferred_caret_x = None;
                input.caret_scroll_dirty = true;
                input.blink_visible = true;
                return;
            }
            KeyCode::End => {
                apply_selection_modifier(input, shift);
                input.cursor_chars = input.char_len();
                input.preferred_caret_x = None;
                input.caret_scroll_dirty = true;
                input.blink_visible = true;
                return;
            }
            _ => {}
        }
    }

    match key {
        KeyCode::Enter if input.multiline => {
            input.insert_str("\n");
        }
        KeyCode::Backspace => input.backspace(),
        KeyCode::Delete => input.delete_forward(),
        KeyCode::Left => {
            if shift {
                if input.selection_anchor.is_none() {
                    input.selection_anchor = Some(input.cursor_chars);
                }
                input.cursor_chars = input.cursor_chars.saturating_sub(1);
            } else if let Some((start, _)) = input.selected_range() {
                input.cursor_chars = start;
                input.selection_anchor = None;
            } else {
                input.cursor_chars = input.cursor_chars.saturating_sub(1);
            }
            input.preferred_caret_x = None;
            input.caret_scroll_dirty = true;
            input.blink_visible = true;
        }
        KeyCode::Right => {
            let len = input.char_len();
            if shift {
                if input.selection_anchor.is_none() {
                    input.selection_anchor = Some(input.cursor_chars);
                }
                input.cursor_chars = (input.cursor_chars + 1).min(len);
            } else if let Some((_, end)) = input.selected_range() {
                input.cursor_chars = end;
                input.selection_anchor = None;
            } else {
                input.cursor_chars = (input.cursor_chars + 1).min(len);
            }
            input.preferred_caret_x = None;
            input.caret_scroll_dirty = true;
            input.blink_visible = true;
        }
        KeyCode::Up if input.multiline => {
            move_caret_vertical(input, hit, -1, shift, text_engine, scale);
        }
        KeyCode::Down if input.multiline => {
            move_caret_vertical(input, hit, 1, shift, text_engine, scale);
        }
        KeyCode::Home => {
            apply_selection_modifier(input, shift);
            input.cursor_chars = if input.multiline {
                current_line_bounds(&input.text, input.cursor_chars).0
            } else {
                0
            };
            input.preferred_caret_x = None;
            input.caret_scroll_dirty = true;
            input.blink_visible = true;
        }
        KeyCode::End => {
            apply_selection_modifier(input, shift);
            input.cursor_chars = if input.multiline {
                current_line_bounds(&input.text, input.cursor_chars).1
            } else {
                input.char_len()
            };
            input.preferred_caret_x = None;
            input.caret_scroll_dirty = true;
            input.blink_visible = true;
        }
        KeyCode::Escape => {
            input.selection_anchor = None;
            input.preferred_caret_x = None;
        }
        _ => {}
    }
}

fn apply_selection_modifier(input: &mut TextInputState, shift: bool) {
    if shift {
        if input.selection_anchor.is_none() {
            input.selection_anchor = Some(input.cursor_chars);
        }
    } else {
        input.selection_anchor = None;
    }
}

fn move_caret_vertical(
    input: &mut TextInputState,
    hit: Option<&HitTarget>,
    dir: i32,
    shift: bool,
    text_engine: &mut DirectWriteTextEngine,
    scale: ScaleFactor,
) {
    if shift {
        if input.selection_anchor.is_none() {
            input.selection_anchor = Some(input.cursor_chars);
        }
    } else if let Some((start, end)) = input.selected_range() {
        input.cursor_chars = if dir < 0 { start } else { end };
        input.selection_anchor = None;
    }

    let (font_role, font_sz, max_w) = match hit.map(|h| h.kind) {
        Some(InteractiveKind::TextInput {
            font_size_tenths,
            font_role,
            inner_width_tenths,
            ..
        }) => (
            font_role,
            LogicalPx((font_size_tenths as f32) / 10.0),
            Some(LogicalPx(((inner_width_tenths as f32) / 10.0).max(4.0))),
        ),
        _ => (FontRole::UiRegular, LogicalPx(14.5), None),
    };

    let (cx, cy, line_h) = text_engine.caret_rect_wrapped(
        &input.text,
        input.cursor_chars,
        font_role,
        font_sz,
        max_w,
        scale,
    );
    let target_x = *input.preferred_caret_x.get_or_insert(cx);

    if dir < 0 {
        if cy <= line_h * 0.4 {
            input.cursor_chars = 0;
        } else {
            let probe_y = (cy - line_h * 0.5).max(0.0);
            input.cursor_chars = text_engine.hit_test_point_wrapped(
                &input.text,
                LogicalPx(target_x),
                LogicalPx(probe_y),
                font_role,
                font_sz,
                max_w,
                scale,
            );
        }
    } else {
        let total_h = text_engine
            .measure_text_height_wrapped(&input.text, font_role, font_sz, max_w, scale)
            .0;
        if cy + line_h * 1.1 >= total_h {
            input.cursor_chars = input.char_len();
        } else {
            let probe_y = cy + line_h * 1.5;
            input.cursor_chars = text_engine.hit_test_point_wrapped(
                &input.text,
                LogicalPx(target_x),
                LogicalPx(probe_y),
                font_role,
                font_sz,
                max_w,
                scale,
            );
        }
    }
    input.caret_scroll_dirty = true;
    input.blink_visible = true;
}

/// 返回多行文本中 `cursor_chars` 所在逻辑行（按 `\n` 划分）的 `(line_start, line_end)` 字符索引
pub(crate) fn current_line_bounds(text: &str, cursor_chars: usize) -> (usize, usize) {
    let mut line_start = 0usize;
    let mut line_end = None;
    let mut total = 0usize;

    for (idx, ch) in text.chars().enumerate() {
        total = idx + 1;
        if ch == '\n' {
            if idx < cursor_chars {
                line_start = idx + 1;
            } else if line_end.is_none() {
                line_end = Some(idx);
            }
        }
    }

    (line_start.min(total), line_end.unwrap_or(total))
}

fn hit_test_selectable(
    sel: &TextSelectionState,
    hit: &HitTarget,
    position: Point<LogicalPx>,
    text_engine: &mut DirectWriteTextEngine,
    scale: ScaleFactor,
) -> usize {
    let InteractiveKind::SelectableText {
        font_role,
        font_size_tenths,
        wrap,
    } = hit.kind
    else {
        return 0;
    };
    let font_sz = LogicalPx((font_size_tenths as f32) / 10.0);
    let max_w = if wrap {
        Some(LogicalPx(hit.rect.width.0.max(4.0)))
    } else {
        None
    };
    let local_x = LogicalPx((position.x.0 - hit.rect.x.0).max(0.0));
    let local_y = LogicalPx((position.y.0 - hit.rect.y.0).max(0.0));
    if let Some(spans) = &sel.spans_snapshot {
        text_engine.hit_test_point_rich_wrapped(
            spans,
            &sel.text_snapshot,
            local_x,
            local_y,
            font_role,
            font_sz,
            max_w,
            scale,
        )
    } else {
        text_engine.hit_test_point_wrapped(
            &sel.text_snapshot,
            local_x,
            local_y,
            font_role,
            font_sz,
            max_w,
            scale,
        )
    }
}

pub(crate) fn handle_selectable_text_pointer_down(
    hit: &HitTarget,
    position: Point<LogicalPx>,
    modifiers: Modifiers,
    ctx: &mut UiContext,
    text_engine: &mut DirectWriteTextEngine,
    scale: ScaleFactor,
) {
    if !matches!(hit.kind, InteractiveKind::SelectableText { .. }) {
        return;
    }

    for (&other_id, other_sel) in ctx.text_selections.iter_mut() {
        if other_id != hit.id {
            other_sel.clear();
        }
    }
    ctx.captured_widget = Some(hit.id);
    ctx.focused_widget = Some(hit.id);

    let sel = ctx.text_selection(hit.id);
    sel.clamp_invariants();
    let idx = hit_test_selectable(sel, hit, position, text_engine, scale);
    if modifiers.contains(Modifiers::SHIFT) {
        sel.focus_chars = idx;
    } else {
        sel.anchor_chars = idx;
        sel.focus_chars = idx;
    }
}

pub(crate) fn handle_selectable_text_pointer_drag(
    hit: &HitTarget,
    position: Point<LogicalPx>,
    ctx: &mut UiContext,
    text_engine: &mut DirectWriteTextEngine,
    scale: ScaleFactor,
) {
    if !matches!(hit.kind, InteractiveKind::SelectableText { .. }) {
        return;
    }

    let Some(sel) = ctx.text_selections.get_mut(&hit.id) else {
        return;
    };
    sel.clamp_invariants();
    sel.focus_chars = hit_test_selectable(sel, hit, position, text_engine, scale);
}

pub(crate) fn handle_selectable_text_keydown(
    sel: &mut TextSelectionState,
    key: KeyCode,
    mods: Modifiers,
) {
    sel.clamp_invariants();
    let ctrl = mods.contains(Modifiers::CTRL);
    if ctrl {
        match key {
            KeyCode::CharA => {
                sel.anchor_chars = 0;
                sel.focus_chars = sel.text_snapshot.chars().count();
            }
            KeyCode::CharC => {
                if let Some(selected) = sel.selected_text() {
                    let mut clip = SystemClipboard;
                    let _ = clip.set_text(&selected);
                }
            }
            _ => {}
        }
        return;
    }
    if key == KeyCode::Escape {
        sel.clear();
    }
}
