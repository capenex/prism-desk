//! Hit-Test 命中树、Pointer Capture 拖拽锁定、焦点环与输入分发

use crate::context::{UiContext, WidgetId};
use crate::interaction_focus::{
    handle_tab_focus_navigation, on_focus_transition, on_window_focus_lost,
    try_activate_focused_clickable,
};
use crate::interaction_text::{
    finalize_text_input_pointer_up, handle_selectable_text_keydown,
    handle_selectable_text_pointer_down, handle_selectable_text_pointer_drag,
    handle_text_input_keydown, handle_text_input_pointer_down, handle_text_input_pointer_drag,
    handle_text_input_wheel,
};
use prism_math::{LogicalPx, Point, Rect, ScaleFactor};
use prism_platform_win32::{
    CursorIcon, KeyCode, MouseButton, PlatformEvent, WindowCommand,
};
use prism_renderer_d3d11::{DirectWriteTextEngine, FontRole};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InteractiveKind {
    HoverOnly,
    Clickable { action_tag: u32 },
    Draggable { drag_tag: u32, click_tag: Option<u32> },
    TextInput {
        font_size_tenths: u32,
        multiline: bool,
        font_role: FontRole,
        inner_width_tenths: u32,
    },
    SelectableText {
        font_role: FontRole,
        font_size_tenths: u32,
        wrap: bool,
    },
    VirtualListViewport { total_rows: usize, row_height_tenths: u32 },
    VirtualListThumb { total_rows: usize, row_height_tenths: u32, viewport_rect_idx: usize },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DragPhase {
    Start,
    Move,
    End,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DragEvent {
    pub widget_id: WidgetId,
    pub drag_tag: u32,
    pub phase: DragPhase,
    /// 当前逻辑像素指针坐标
    pub position: Point<LogicalPx>,
    /// 相对上一次拖拽事件的增量（逻辑像素，`Start` 阶段为 `(0.0, 0.0)`）
    pub delta: (f32, f32),
    /// 相对拖拽起点的累计位移（逻辑像素）
    pub total_delta: (f32, f32),
    /// 拖拽发起瞬间命中的目标逻辑矩形（便于滑块等控件直接归一化 `ratio`）
    pub target_rect: Rect<LogicalPx>,
}

#[derive(Debug, Clone, Copy)]
struct ActiveDrag {
    widget_id: WidgetId,
    drag_tag: u32,
    click_tag: Option<u32>,
    start_pos: Point<LogicalPx>,
    last_pos: Point<LogicalPx>,
    target_rect: Rect<LogicalPx>,
    moved_far: bool,
}

#[derive(Debug, Clone)]
pub struct HitTarget {
    pub id: WidgetId,
    pub rect: Rect<LogicalPx>,
    pub cursor: CursorIcon,
    pub kind: InteractiveKind,
}

#[derive(Debug, Clone)]
pub struct DispatchedAction {
    pub widget_id: WidgetId,
    pub action_tag: u32,
}

#[derive(Default)]
pub struct InteractionFrameResult {
    pub actions: Vec<DispatchedAction>,
    pub drags: Vec<DragEvent>,
    pub window_commands: Vec<WindowCommand>,
    pub pointer_pos: Option<Point<LogicalPx>>,
    pub pointer_down: bool,
}

pub struct InteractionSystem {
    pub pointer_pos: Option<Point<LogicalPx>>,
    pub pointer_down: bool,
    pub hit_targets: Vec<HitTarget>,
    pub focus_order: Vec<WidgetId>,
    active_drag: Option<ActiveDrag>,
}

impl Default for InteractionSystem {
    fn default() -> Self {
        Self {
            pointer_pos: None,
            pointer_down: false,
            hit_targets: Vec::with_capacity(64),
            focus_order: Vec::with_capacity(16),
            active_drag: None,
        }
    }
}

impl InteractionSystem {
    pub fn top_hit(&self, pt: Point<LogicalPx>) -> Option<&HitTarget> {
        self.hit_targets
            .iter()
            .rev()
            .find(|h| !matches!(h.kind, InteractiveKind::HoverOnly) && h.rect.contains(pt))
    }

    pub fn top_hover_hit(&self, pt: Point<LogicalPx>) -> Option<&HitTarget> {
        self.hit_targets.iter().rev().find(|h| h.rect.contains(pt))
    }

    pub fn current_cursor(&self, ctx: &UiContext) -> CursorIcon {
        if let Some(cap_id) = ctx.captured_widget {
            if let Some(t) = self.hit_targets.iter().find(|h| h.id == cap_id) {
                return t.cursor;
            }
        }
        if let Some(pt) = self.pointer_pos {
            if let Some(t) = self.top_hit(pt) {
                return t.cursor;
            }
        }
        CursorIcon::Default
    }

    pub fn process_events(
        &mut self,
        events: &[PlatformEvent],
        ctx: &mut UiContext,
        text_engine: &mut DirectWriteTextEngine,
        scale: ScaleFactor,
    ) -> InteractionFrameResult {
        let mut out = InteractionFrameResult::default();

        for ev in events {
            match ev {
                PlatformEvent::PointerMoved { position, .. } => {
                    self.pointer_pos = Some(*position);
                    ctx.hovered_widget = self.top_hover_hit(*position).map(|t| t.id);

                    // 处理通用指针拖拽（Splitter / 滑块等）
                    if let Some(drag) = self.active_drag.as_mut() {
                        let dx = position.x.0 - drag.last_pos.x.0;
                        let dy = position.y.0 - drag.last_pos.y.0;
                        let total_dx = position.x.0 - drag.start_pos.x.0;
                        let total_dy = position.y.0 - drag.start_pos.y.0;
                        if total_dx.abs() > 3.0 || total_dy.abs() > 3.0 {
                            drag.moved_far = true;
                        }
                        drag.last_pos = *position;
                        out.drags.push(DragEvent {
                            widget_id: drag.widget_id,
                            drag_tag: drag.drag_tag,
                            phase: DragPhase::Move,
                            position: *position,
                            delta: (dx, dy),
                            total_delta: (total_dx, total_dy),
                            target_rect: drag.target_rect,
                        });
                    }

                    // 处理输入框 / 只读划词文本实时拖选与虚拟列表滚动条拖拽
                    if let Some(cap_id) = ctx.captured_widget {
                        if self.pointer_down {
                            if let Some(cap_hit) = self
                                .hit_targets
                                .iter()
                                .rev()
                                .find(|h| h.id == cap_id)
                                .cloned()
                            {
                                match cap_hit.kind {
                                    InteractiveKind::TextInput { .. } => {
                                        handle_text_input_pointer_drag(
                                            &cap_hit,
                                            *position,
                                            ctx,
                                            text_engine,
                                            scale,
                                        );
                                    }
                                    InteractiveKind::SelectableText { .. } => {
                                        handle_selectable_text_pointer_drag(
                                            &cap_hit,
                                            *position,
                                            ctx,
                                            text_engine,
                                            scale,
                                        );
                                    }
                                    _ => {}
                                }
                            }
                        }

                        if let Some(thumb_hit) = self
                            .hit_targets
                            .iter()
                            .find(|h| h.id == cap_id && matches!(h.kind, InteractiveKind::VirtualListThumb { .. }))
                        {
                            if let InteractiveKind::VirtualListThumb {
                                total_rows,
                                row_height_tenths,
                                viewport_rect_idx,
                            } = thumb_hit.kind
                            {
                                if let Some(vp_hit) = self.hit_targets.get(viewport_rect_idx) {
                                    let list_id = vp_hit.id;
                                    let vp_rect = vp_hit.rect;
                                    let thumb_h = thumb_hit.rect.height.0;
                                    let track_travel = (vp_rect.height.0 - thumb_h - 8.0).max(1.0);
                                    let vl = ctx.virtual_list(list_id);
                                    let (max_scroll, _) = resolve_vlist_scroll_metrics(
                                        vl,
                                        total_rows,
                                        row_height_tenths,
                                        vp_rect.height.0,
                                    );
                                    if vl.dragging_thumb && max_scroll > 0.0 {
                                        let rel_y = (position.y.0 - vp_rect.y.0 - 4.0 - vl.drag_grab_offset_y)
                                            .clamp(0.0, track_travel);
                                        let ratio = rel_y / track_travel;
                                        vl.scroll_spring.snap_to(ratio * max_scroll);
                                    }
                                }
                            }
                        }
                    }
                }

                PlatformEvent::PointerLeft => {
                    self.pointer_pos = None;
                    ctx.hovered_widget = None;
                }

                PlatformEvent::PointerDown {
                    position,
                    button: MouseButton::Left,
                    modifiers,
                } => {
                    self.pointer_pos = Some(*position);
                    self.pointer_down = true;
                    let prev_focus = ctx.focused_widget;
                    ctx.focus_via_keyboard = false;

                    if let Some(hit) = self.top_hit(*position).cloned() {
                        match hit.kind {
                            InteractiveKind::HoverOnly => {
                                ctx.captured_widget = None;
                                ctx.focused_widget = None;
                            }
                            InteractiveKind::Clickable { .. } => {
                                ctx.captured_widget = Some(hit.id);
                                if self.focus_order.contains(&hit.id) {
                                    ctx.focused_widget = Some(hit.id);
                                }
                            }
                            InteractiveKind::Draggable {
                                drag_tag,
                                click_tag,
                            } => {
                                ctx.captured_widget = Some(hit.id);
                                self.active_drag = Some(ActiveDrag {
                                    widget_id: hit.id,
                                    drag_tag,
                                    click_tag,
                                    start_pos: *position,
                                    last_pos: *position,
                                    target_rect: hit.rect,
                                    moved_far: false,
                                });
                                out.drags.push(DragEvent {
                                    widget_id: hit.id,
                                    drag_tag,
                                    phase: DragPhase::Start,
                                    position: *position,
                                    delta: (0.0, 0.0),
                                    total_delta: (0.0, 0.0),
                                    target_rect: hit.rect,
                                });
                            }
                            InteractiveKind::TextInput { .. } => {
                                handle_text_input_pointer_down(
                                    &hit,
                                    *position,
                                    *modifiers,
                                    ctx,
                                    text_engine,
                                    scale,
                                );
                            }
                            InteractiveKind::SelectableText { .. } => {
                                handle_selectable_text_pointer_down(
                                    &hit,
                                    *position,
                                    *modifiers,
                                    ctx,
                                    text_engine,
                                    scale,
                                );
                            }
                            InteractiveKind::VirtualListThumb {
                                viewport_rect_idx, ..
                            } => {
                                ctx.captured_widget = Some(hit.id);
                                if let Some(vp_hit) = self.hit_targets.get(viewport_rect_idx) {
                                    let list_id = vp_hit.id;
                                    let vl = ctx.virtual_list(list_id);
                                    vl.dragging_thumb = true;
                                    vl.drag_grab_offset_y = (position.y.0 - hit.rect.y.0).max(0.0);
                                }
                            }
                            InteractiveKind::VirtualListViewport { .. } => {
                                ctx.captured_widget = Some(hit.id);
                                ctx.focused_widget = Some(hit.id);
                            }
                        }
                    } else {
                        ctx.focused_widget = None;
                        for sel in ctx.text_selections.values_mut() {
                            sel.clear();
                        }
                    }
                    on_focus_transition(prev_focus, ctx.focused_widget, ctx, &mut out.window_commands);
                }

                PlatformEvent::PointerUp {
                    position,
                    button: MouseButton::Left,
                    ..
                } => {
                    self.pointer_pos = Some(*position);
                    self.pointer_down = false;

                    for vl in ctx.virtual_lists.values_mut() {
                        vl.dragging_thumb = false;
                    }

                    if let Some(drag) = self.active_drag.take() {
                        let dx = position.x.0 - drag.last_pos.x.0;
                        let dy = position.y.0 - drag.last_pos.y.0;
                        let total_dx = position.x.0 - drag.start_pos.x.0;
                        let total_dy = position.y.0 - drag.start_pos.y.0;
                        out.drags.push(DragEvent {
                            widget_id: drag.widget_id,
                            drag_tag: drag.drag_tag,
                            phase: DragPhase::End,
                            position: *position,
                            delta: (dx, dy),
                            total_delta: (total_dx, total_dy),
                            target_rect: drag.target_rect,
                        });
                        ctx.captured_widget = None;
                        if !drag.moved_far {
                            if let Some(action_tag) = drag.click_tag {
                                if let Some(hit) = self.top_hit(*position) {
                                    if hit.id == drag.widget_id {
                                        out.actions.push(DispatchedAction {
                                            widget_id: drag.widget_id,
                                            action_tag,
                                        });
                                    }
                                }
                            }
                        }
                    } else if let Some(cap_id) = ctx.captured_widget.take() {
                        finalize_text_input_pointer_up(cap_id, ctx);
                        if let Some(hit) = self.top_hit(*position) {
                            if hit.id == cap_id {
                                if let InteractiveKind::Clickable { action_tag } = hit.kind {
                                    out.actions.push(DispatchedAction {
                                        widget_id: cap_id,
                                        action_tag,
                                    });
                                }
                            }
                        }
                    }
                }

                PlatformEvent::MouseWheel {
                    position, delta_y, ..
                } => {
                    // 优先处理悬停在多行 TextArea 上的滚轮滚动
                    if let Some(ta_hit) = self
                        .hit_targets
                        .iter()
                        .rev()
                        .find(|h| {
                            h.rect.contains(*position)
                                && matches!(
                                    h.kind,
                                    InteractiveKind::TextInput {
                                        multiline: true,
                                        ..
                                    }
                                )
                        })
                        .cloned()
                    {
                        if handle_text_input_wheel(&ta_hit, *delta_y, ctx, text_engine, scale) {
                            continue;
                        }
                    }

                    // 查找光标所在虚拟列表容器并施加物理弹簧滚动冲量
                    if let Some(vp_hit) = self.hit_targets.iter().rev().find(|h| {
                        h.rect.contains(*position)
                            && matches!(h.kind, InteractiveKind::VirtualListViewport { .. })
                    }) {
                        if let InteractiveKind::VirtualListViewport {
                            total_rows,
                            row_height_tenths,
                        } = vp_hit.kind
                        {
                            let vl = ctx.virtual_list(vp_hit.id);
                            let (max_scroll, step_h) = resolve_vlist_scroll_metrics(
                                vl,
                                total_rows,
                                row_height_tenths,
                                vp_hit.rect.height.0,
                            );
                            let next = (vl.scroll_spring.target - delta_y * step_h * 4.5)
                                .clamp(0.0, max_scroll);
                            vl.scroll_spring.set_target(next);
                        }
                    }
                }

                PlatformEvent::KeyDown { key, modifiers } => {
                    if *key == KeyCode::F12 {
                        ctx.inspector_open = !ctx.inspector_open;
                        continue;
                    }

                    if handle_tab_focus_navigation(
                        *key,
                        *modifiers,
                        &self.focus_order,
                        ctx,
                        &mut out.window_commands,
                    ) {
                        continue;
                    }

                    if let Some(focus_id) = ctx.focused_widget {
                        let focus_hit = self
                            .hit_targets
                            .iter()
                            .rev()
                            .find(|h| h.id == focus_id)
                            .cloned();
                        if let Some(input) = ctx.text_inputs.get_mut(&focus_id) {
                            if !input.preedit_text.is_empty() {
                                continue;
                            }
                            handle_text_input_keydown(
                                input,
                                focus_hit.as_ref(),
                                *key,
                                *modifiers,
                                text_engine,
                                scale,
                            );
                        } else if let Some(sel) = ctx.text_selections.get_mut(&focus_id) {
                            handle_selectable_text_keydown(sel, *key, *modifiers);
                        } else if let Some(vp_hit) = self.hit_targets.iter().find(|h| {
                            h.id == focus_id
                                && matches!(h.kind, InteractiveKind::VirtualListViewport { .. })
                        }) {
                            if let InteractiveKind::VirtualListViewport {
                                total_rows,
                                row_height_tenths,
                            } = vp_hit.kind
                            {
                                let vl = ctx.virtual_list(focus_id);
                                let (max_scroll, step_h) = resolve_vlist_scroll_metrics(
                                    vl,
                                    total_rows,
                                    row_height_tenths,
                                    vp_hit.rect.height.0,
                                );
                                let page = (vp_hit.rect.height.0 - step_h).max(step_h);
                                match key {
                                    KeyCode::PageDown => {
                                        let t = (vl.scroll_spring.target + page).min(max_scroll);
                                        vl.scroll_spring.set_target(t);
                                    }
                                    KeyCode::PageUp => {
                                        let t = (vl.scroll_spring.target - page).max(0.0);
                                        vl.scroll_spring.set_target(t);
                                    }
                                    KeyCode::Home => vl.scroll_spring.set_target(0.0),
                                    KeyCode::End => vl.scroll_spring.set_target(max_scroll),
                                    _ => {}
                                }
                            }
                        } else {
                            try_activate_focused_clickable(
                                focus_id,
                                *key,
                                *modifiers,
                                &self.hit_targets,
                                &mut out.actions,
                            );
                        }
                    }
                }

                PlatformEvent::CharInput(ch) => {
                    if let Some(focus_id) = ctx.focused_widget {
                        if let Some(input) = ctx.text_inputs.get_mut(&focus_id) {
                            let mut buf = [0u8; 4];
                            input.insert_str(ch.encode_utf8(&mut buf));
                        }
                    }
                }

                PlatformEvent::ImePreedit { text, cursor_utf16 } => {
                    if let Some(focus_id) = ctx.focused_widget {
                        if let Some(input) = ctx.text_inputs.get_mut(&focus_id) {
                            input.preedit_text = text.clone();
                            input.preedit_cursor_utf16 = *cursor_utf16;
                            input.blink_visible = true;
                        }
                    }
                }

                PlatformEvent::ImeCommit(committed) => {
                    if let Some(focus_id) = ctx.focused_widget {
                        if let Some(input) = ctx.text_inputs.get_mut(&focus_id) {
                            input.preedit_text.clear();
                            input.preedit_cursor_utf16 = 0;
                            input.insert_str(committed);
                        }
                    }
                }

                PlatformEvent::ImeEnd => {
                    if let Some(focus_id) = ctx.focused_widget {
                        if let Some(input) = ctx.text_inputs.get_mut(&focus_id) {
                            input.preedit_text.clear();
                            input.preedit_cursor_utf16 = 0;
                        }
                    }
                }

                PlatformEvent::BlinkTick => {
                    if let Some(focus_id) = ctx.focused_widget {
                        if let Some(input) = ctx.text_inputs.get_mut(&focus_id) {
                            input.blink_visible = !input.blink_visible;
                        }
                    }
                }

                PlatformEvent::FocusChanged(focused) if !focused => {
                    self.pointer_down = false;
                    ctx.captured_widget = None;
                    on_window_focus_lost(ctx, &mut out.window_commands);
                    if let Some(drag) = self.active_drag.take() {
                        let pos = self.pointer_pos.unwrap_or(drag.last_pos);
                        out.drags.push(DragEvent {
                            widget_id: drag.widget_id,
                            drag_tag: drag.drag_tag,
                            phase: DragPhase::End,
                            position: pos,
                            delta: (0.0, 0.0),
                            total_delta: (pos.x.0 - drag.start_pos.x.0, pos.y.0 - drag.start_pos.y.0),
                            target_rect: drag.target_rect,
                        });
                    }
                }

                _ => {}
            }
        }

        ctx.pointer_pos = self.pointer_pos;
        out.pointer_pos = self.pointer_pos;
        out.pointer_down = self.pointer_down;
        out
    }
}

fn resolve_vlist_scroll_metrics(
    vl: &crate::context::VirtualListState,
    total_rows: usize,
    row_height_tenths: u32,
    viewport_h: f32,
) -> (f32, f32) {
    let fallback_row_h = ((row_height_tenths as f32) / 10.0).max(16.0);
    let total_h = vl
        .last_total_height
        .unwrap_or((total_rows as f32) * fallback_row_h);
    let step_h = if vl.last_step_height > 0.0 {
        vl.last_step_height
    } else {
        fallback_row_h
    };
    let max_scroll = (total_h - viewport_h).max(0.0);
    (max_scroll, step_h)
}
