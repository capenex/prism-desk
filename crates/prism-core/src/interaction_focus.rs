//! 键盘焦点环导航（`Tab`/`Shift+Tab`）、焦点容器 `Enter`/`Space` 激活与离焦 IME 取消

use crate::context::{UiContext, WidgetId};
use crate::interaction::{DispatchedAction, HitTarget, InteractiveKind};
use prism_platform_win32::{KeyCode, Modifiers, WindowCommand};

#[inline]
fn push_cancel_ime_once(window_commands: &mut Vec<WindowCommand>) {
    if !window_commands.contains(&WindowCommand::CancelIme) {
        window_commands.push(WindowCommand::CancelIme);
    }
}

/// 焦点离开原 `TextInput` 时：清空其预编辑串/光标偏移并下发 `WindowCommand::CancelIme`
pub(crate) fn on_focus_transition(
    prev_focus: Option<WidgetId>,
    next_focus: Option<WidgetId>,
    ctx: &mut UiContext,
    window_commands: &mut Vec<WindowCommand>,
) {
    if prev_focus != next_focus {
        if let Some(prev_id) = prev_focus {
            if ctx.text_inputs.contains_key(&prev_id) {
                ctx.clear_ime_preedit_for(prev_id);
                push_cancel_ime_once(window_commands);
            }
        }
    }
}

/// 窗口失去系统焦点（`FocusChanged(false)`）时：清理当前激活输入框预编辑串并通知 OS 取消 IME 组合
pub(crate) fn on_window_focus_lost(ctx: &mut UiContext, window_commands: &mut Vec<WindowCommand>) {
    if let Some(focus_id) = ctx.focused_widget {
        if ctx.text_inputs.contains_key(&focus_id) {
            ctx.clear_ime_preedit_for(focus_id);
            push_cancel_ime_once(window_commands);
        }
    }
}

/// 处理纯 `Tab` / `Shift+Tab` 焦点遍历；`Ctrl+Tab` / `Alt+Tab` 原样放行（返回 `false`）
pub(crate) fn handle_tab_focus_navigation(
    key: KeyCode,
    modifiers: Modifiers,
    focus_order: &[WidgetId],
    ctx: &mut UiContext,
    window_commands: &mut Vec<WindowCommand>,
) -> bool {
    if key != KeyCode::Tab
        || modifiers.contains(Modifiers::CTRL)
        || modifiers.contains(Modifiers::ALT)
        || focus_order.is_empty()
    {
        return false;
    }

    let prev_focus = ctx.focused_widget;
    let cur_pos = prev_focus.and_then(|id| focus_order.iter().position(|&x| x == id));
    let len = focus_order.len();
    let backward = modifiers.contains(Modifiers::SHIFT);
    let next_idx = match (cur_pos, backward) {
        (Some(i), false) => (i + 1) % len,
        (Some(i), true) => (i + len - 1) % len,
        (None, false) => 0,
        (None, true) => len - 1,
    };
    let next_focus = Some(focus_order[next_idx]);
    ctx.focused_widget = next_focus;
    ctx.focus_via_keyboard = true;
    on_focus_transition(prev_focus, next_focus, ctx, window_commands);
    true
}

/// 键盘聚焦到可点击 `Div` 时，响应 `Enter` 或 `Space` 派发 `DispatchedAction`
pub(crate) fn try_activate_focused_clickable(
    focus_id: WidgetId,
    key: KeyCode,
    modifiers: Modifiers,
    hit_targets: &[HitTarget],
    out_actions: &mut Vec<DispatchedAction>,
) -> bool {
    if modifiers.contains(Modifiers::CTRL)
        || modifiers.contains(Modifiers::ALT)
        || (key != KeyCode::Enter && !key.is_space())
    {
        return false;
    }
    let Some(hit) = hit_targets.iter().rev().find(|h| h.id == focus_id) else {
        return false;
    };
    let action_tag = match hit.kind {
        InteractiveKind::Clickable { action_tag } => Some(action_tag),
        InteractiveKind::Draggable { click_tag, .. } => click_tag,
        _ => None,
    };
    if let Some(tag) = action_tag {
        out_actions.push(DispatchedAction { widget_id: focus_id, action_tag: tag });
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builder::{col, label, row};
    use crate::headless_render::render_element_headless_png;
    use crate::interaction::InteractionSystem;
    use crate::primitives::{Align, Div, Element, Justify, TextInput};
    use crate::shortcuts::{KeyChord, ShortcutKey};
    use crate::theme::ThemeId;
    use prism_math::{Color, LogicalPx, Point, Rect, ScaleFactor};
    use prism_platform_win32::{CursorIcon, MouseButton, PlatformEvent};
    use prism_renderer_d3d11::DirectWriteTextEngine;

    #[test]
    fn tab_shift_tab_ctrl_tab_activation_and_ime_cancel_work() {
        let mut text_engine = DirectWriteTextEngine::new().expect("dwrite");
        let mut ctx = UiContext::new(ThemeId::InkNight);
        let (id_input, id_btn1, id_btn2) = (WidgetId::raw(10), WidgetId::raw(20), WidgetId::raw(30));
        let ti = ctx.text_input(id_input, "hello");
        ti.preedit_text = "zhongwen".into();
        ti.preedit_cursor_utf16 = 4;
        ctx.focused_widget = Some(id_input);

        let mut sys = InteractionSystem::default();
        sys.focus_order = vec![id_input, id_btn1, id_btn2];
        sys.hit_targets.push(HitTarget {
            id: id_btn1,
            rect: Rect::<LogicalPx>::from_xywh(10.0, 10.0, 120.0, 36.0),
            cursor: CursorIcon::Pointer,
            kind: InteractiveKind::Clickable { action_tag: 77 },
        });
        let scale = ScaleFactor::new(1.0);

        let r0 = sys.process_events(&[PlatformEvent::KeyDown { key: KeyCode::Tab, modifiers: Modifiers::CTRL }], &mut ctx, &mut text_engine, scale);
        assert_eq!(ctx.focused_widget, Some(id_input));
        assert!(!ctx.focus_via_keyboard);
        assert!(r0.window_commands.is_empty());

        let r1 = sys.process_events(&[PlatformEvent::KeyDown { key: KeyCode::Tab, modifiers: Modifiers::empty() }], &mut ctx, &mut text_engine, scale);
        assert_eq!(ctx.focused_widget, Some(id_btn1));
        assert!(ctx.focus_via_keyboard);
        assert!(ctx.text_input(id_input, "").preedit_text.is_empty());
        assert_eq!(r1.window_commands, vec![WindowCommand::CancelIme]);

        let r2 = sys.process_events(&[
            PlatformEvent::KeyDown { key: KeyCode::Enter, modifiers: Modifiers::empty() },
            PlatformEvent::KeyDown { key: KeyCode::Other(KeyCode::VK_SPACE), modifiers: Modifiers::empty() },
        ], &mut ctx, &mut text_engine, scale);
        assert_eq!(r2.actions.len(), 2);
        assert_eq!(r2.actions[0].action_tag, 77);
        assert_eq!(r2.actions[1].action_tag, 77);

        let _ = sys.process_events(&[
            PlatformEvent::KeyDown { key: KeyCode::Tab, modifiers: Modifiers::SHIFT },
            PlatformEvent::KeyDown { key: KeyCode::Tab, modifiers: Modifiers::SHIFT },
        ], &mut ctx, &mut text_engine, scale);
        assert_eq!(ctx.focused_widget, Some(id_btn2));

        ctx.focused_widget = Some(id_input);
        ctx.text_input(id_input, "").preedit_text = "abc".into();
        let r3 = sys.process_events(&[PlatformEvent::FocusChanged(false)], &mut ctx, &mut text_engine, scale);
        assert!(ctx.text_input(id_input, "").preedit_text.is_empty());
        assert_eq!(r3.window_commands, vec![WindowCommand::CancelIme]);

        ctx.text_input(id_input, "").preedit_text = "xyz".into();
        let r4 = sys.process_events(&[PlatformEvent::PointerDown { position: Point::new(LogicalPx(500.0), LogicalPx(500.0)), button: MouseButton::Left, modifiers: Modifiers::empty() }], &mut ctx, &mut text_engine, scale);
        assert_eq!(ctx.focused_widget, None);
        assert!(!ctx.focus_via_keyboard);
        assert!(ctx.text_input(id_input, "").preedit_text.is_empty());
        assert_eq!(r4.window_commands, vec![WindowCommand::CancelIme]);
    }

    #[test]
    fn b1_interaction_visual_proof_png() {
        let mut ctx = UiContext::new(ThemeId::InkNight);
        let pal = ctx.palette();
        let (btn_new, btn_build, btn_export, ti_ime) = (WidgetId::raw(101), WidgetId::raw(102), WidgetId::raw(103), WidgetId::raw(104));
        ctx.focused_widget = Some(btn_build);
        ctx.focus_via_keyboard = true;
        let ti_state = ctx.text_input(ti_ime, "搜索组件：");
        ti_state.cursor_chars = ti_state.text.chars().count();
        ti_state.preedit_text = "中文输入法预编辑".into();
        ti_state.preedit_cursor_utf16 = 8;

        let mk_btn = |id: WidgetId, title: &str, tag: u32, primary: bool| -> Element {
            Div::new().on_click(id, tag).focusable(true).padding_xy(18.0, 10.0).radius(10.0)
                .bg(if primary { pal.accent_primary.with_alpha(0.22) } else { pal.bg_elevated })
                .border(1.0, if primary { pal.accent_primary.with_alpha(0.65) } else { pal.border_subtle })
                .child(label(title, 14.0, pal.text_primary)).into()
        };
        let mk_badge = |chord: KeyChord, desc: &str| -> Element {
            row().gap(8.0).align(Align::Center).padding_xy(12.0, 7.0).radius(8.0)
                .bg(pal.bg_elevated).border(1.0, pal.border_subtle)
                .child(Div::new().padding_xy(8.0, 3.0).radius(5.0).bg(pal.accent_primary.with_alpha(0.18))
                    .border(1.0, pal.accent_primary.with_alpha(0.45))
                    .child(label(chord.label(), 12.0, pal.accent_primary)))
                .child(label(desc, 12.5, pal.text_secondary)).into()
        };

        let root: Element = col().width_full().height_full().padding_all(28.0).gap(18.0).bg(pal.bg_canvas)
            .child(row().width_full().justify(Justify::SpaceBetween).align(Align::Center)
                .child(col().gap(4.0)
                    .child(label("Prism-Desk B1 · Native IME, Focus Ring & File Drop", 20.0, pal.text_primary))
                    .child(label("Tab / Shift+Tab 键盘焦点环 · IMM32 预编辑跟随与离焦撤销 · WM_DROPFILES 原生拖入", 12.5, pal.text_secondary)))
                .child(Div::new().padding_xy(10.0, 5.0).radius(999.0).bg(pal.accent_primary.with_alpha(0.18)).border(1.0, pal.accent_primary.with_alpha(0.5))
                    .child(label("v1.18.0", 12.0, pal.accent_primary))))
            .child(col().width_full().padding_all(18.0).gap(12.0).radius(14.0).bg(pal.bg_card).border(1.0, pal.border_subtle)
                .child(label("1. Keyboard Focus Ring (Tab / Shift+Tab + Enter / Space)", 13.0, pal.text_secondary))
                .child(row().gap(16.0).align(Align::Center)
                    .child(mk_btn(btn_new, "New Document", 1, false))
                    .child(mk_btn(btn_build, "Run Release Build  [Focused]", 2, true))
                    .child(mk_btn(btn_export, "Export Bundle", 3, false))))
            .child(col().width_full().padding_all(18.0).gap(10.0).radius(14.0).bg(pal.bg_card).border(1.0, pal.border_subtle)
                .child(label("2. Windows IMM32 Preedit Composition & Caret Anchor", 13.0, pal.text_secondary))
                .child(TextInput::new(ti_ime).width(868.0).height(42.0).font_size(14.5).radius(10.0)
                    .style_colors(pal.bg_elevated, pal.accent_primary.with_alpha(0.55), pal.accent_primary, pal.text_primary, pal.text_muted, pal.accent_primary)
                    .placeholder("输入关键字...")))
            .child(row().width_full().gap(16.0).flex_grow(1.0)
                .child(col().flex_grow(1.0).padding_all(16.0).gap(10.0).radius(14.0).bg(pal.bg_card).border(1.0, pal.border_subtle)
                    .child(label("3. Declarative Shortcut Router", 13.0, pal.text_secondary))
                    .child(row().gap(10.0).child(mk_badge(KeyChord::ctrl(ShortcutKey::S), "Save")).child(mk_badge(KeyChord::ctrl_shift(ShortcutKey::P), "Palette")))
                    .child(row().gap(10.0).child(mk_badge(KeyChord::shift(ShortcutKey::Tab), "Prev Focus")).child(mk_badge(KeyChord::alt(ShortcutKey::Left), "Back"))))
                .child(col().flex_grow(1.0).padding_all(16.0).gap(8.0).radius(14.0).bg(pal.bg_card).border(1.0, pal.accent_primary.with_alpha(0.35))
                    .child(label("4. WM_DROPFILES Dropzone (2 files)", 13.0, pal.text_secondary))
                    .child(Div::new().width_full().padding_xy(12.0, 8.0).radius(8.0).bg(Color::from_rgba8(22, 34, 52, 180)).border(1.0, pal.border_subtle)
                        .child(label("README.md   ·   14.2 KB", 12.5, pal.text_primary)))
                    .child(Div::new().width_full().padding_xy(12.0, 8.0).radius(8.0).bg(Color::from_rgba8(22, 34, 52, 180)).border(1.0, pal.border_subtle)
                        .child(label("design_spec_v1.18.png   ·   286 KB", 12.5, pal.text_primary)))))
            .into();

        let out = std::env::var("PRISM_B1_DEMO_OUT").map(std::path::PathBuf::from)
            .unwrap_or_else(|_| std::env::temp_dir().join("prism_b1_interaction_demo.png"));
        render_element_headless_png(&root, &mut ctx, 960, 540, ScaleFactor::new(1.0), true, &out).expect("render b1 visual proof png");
        assert!(out.exists());
    }
}
