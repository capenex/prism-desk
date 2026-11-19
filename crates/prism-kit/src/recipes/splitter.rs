//! 可拖拽分栏分隔条配方（`SplitterAxis` + `SplitterState` + `splitter_handle`）
//!
//! 100% 由 `Div` 原子原语拼装：6px 透明命中热区 + 居中 1px `hairline`，
//! 悬停或拖拽捕获时自动切换 `ColResize`/`RowResize` 光标并高亮为 2px `accent` 线条。

use crate::theme::DesignTheme;
use prism_core::{col, row, Align, CursorIcon, Div, DragEvent, DragPhase, Justify, UiContext, WidgetId};

/// 分隔条拖拽方向轴
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitterAxis {
    /// 水平拖拽（调整左右相邻分栏宽度，使用 `ColResize` 光标）
    Horizontal,
    /// 垂直拖拽（调整上下相邻分栏高度，使用 `RowResize` 光标）
    Vertical,
}

/// 分栏尺寸状态：基于 `drag_start_size + total_delta` 计算目标尺寸，彻底消除增量累积浮点误差
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SplitterState {
    pub size: f32,
    pub min_size: f32,
    pub max_size: f32,
    pub drag_start_size: f32,
}

impl SplitterState {
    pub fn new(initial: f32, min_size: f32, max_size: f32) -> Self {
        let lo = min_size.min(max_size);
        let hi = min_size.max(max_size);
        let clamped = initial.clamp(lo, hi);
        Self {
            size: clamped,
            min_size: lo,
            max_size: hi,
            drag_start_size: clamped,
        }
    }

    /// 消费 `DragEvent` 更新分栏尺寸；`invert = true` 用于右侧栏/底栏反向拉伸。
    /// 返回尺寸是否发生实际变化。
    pub fn apply_drag(&mut self, drag: &DragEvent, axis: SplitterAxis, invert: bool) -> bool {
        match drag.phase {
            DragPhase::Start => {
                self.drag_start_size = self.size;
                false
            }
            DragPhase::Move | DragPhase::End => {
                let raw = match axis {
                    SplitterAxis::Horizontal => drag.total_delta.0,
                    SplitterAxis::Vertical => drag.total_delta.1,
                };
                let signed = if invert { -raw } else { raw };
                let next = (self.drag_start_size + signed).clamp(self.min_size, self.max_size);
                let changed = (next - self.size).abs() > 0.01;
                self.size = next;
                changed
            }
        }
    }
}

/// 6px 命中热区可拖拽分栏手柄：常态居中 1px `hairline`，悬停或拖拽中点亮为 2px `accent` 线条
pub fn splitter_handle(
    ctx: &UiContext,
    theme: &DesignTheme,
    id: WidgetId,
    drag_tag: u32,
    axis: SplitterAxis,
) -> Div {
    let active = ctx.is_hovered(id) || ctx.is_captured(id);
    let thickness = if active { 2.0 } else { 1.0 };
    let line_color = if active {
        theme.semantic.accent
    } else {
        theme.semantic.hairline
    };

    match axis {
        SplitterAxis::Horizontal => row()
            .width(6.0)
            .height_full()
            .flex_shrink(0.0)
            .justify(Justify::Center)
            .align(Align::Stretch)
            .on_drag(id, drag_tag)
            .cursor(CursorIcon::ColResize)
            .child(Div::new().width(thickness).height_full().bg(line_color)),
        SplitterAxis::Vertical => col()
            .width_full()
            .height(6.0)
            .flex_shrink(0.0)
            .justify(Justify::Center)
            .align(Align::Stretch)
            .on_drag(id, drag_tag)
            .cursor(CursorIcon::RowResize)
            .child(Div::new().width_full().height(thickness).bg(line_color)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::StylePreset;
    use prism_core::ThemeId;
    use prism_math::{LogicalPx, Point, Rect};

    fn make_drag(phase: DragPhase, total_dx: f32, total_dy: f32) -> DragEvent {
        DragEvent {
            widget_id: WidgetId::from_label("test_splitter"),
            drag_tag: 1,
            phase,
            position: Point::new(LogicalPx(240.0 + total_dx), LogicalPx(100.0 + total_dy)),
            delta: (0.0, 0.0),
            total_delta: (total_dx, total_dy),
            target_rect: Rect::<LogicalPx>::from_xywh(237.0, 0.0, 6.0, 600.0),
        }
    }

    #[test]
    fn splitter_state_clamps_and_avoids_accumulated_drift() {
        let mut left = SplitterState::new(240.0, 180.0, 380.0);
        assert!(!left.apply_drag(&make_drag(DragPhase::Start, 0.0, 0.0), SplitterAxis::Horizontal, false));
        assert!(left.apply_drag(&make_drag(DragPhase::Move, 45.5, 10.0), SplitterAxis::Horizontal, false));
        assert!((left.size - 285.5).abs() < 1e-4);
        // 越过上界后回拉仍基于 drag_start_size，无漂移
        assert!(left.apply_drag(&make_drag(DragPhase::Move, 500.0, 0.0), SplitterAxis::Horizontal, false));
        assert_eq!(left.size, 380.0);
        assert!(left.apply_drag(&make_drag(DragPhase::End, -30.0, 0.0), SplitterAxis::Horizontal, false));
        assert!((left.size - 210.0).abs() < 1e-4);

        // 右侧抽屉 invert = true：向左拖（负 dx）增大宽度
        let mut right = SplitterState::new(340.0, 260.0, 520.0);
        let _ = right.apply_drag(&make_drag(DragPhase::Start, 0.0, 0.0), SplitterAxis::Horizontal, true);
        assert!(right.apply_drag(&make_drag(DragPhase::Move, -60.0, 0.0), SplitterAxis::Horizontal, true));
        assert!((right.size - 400.0).abs() < 1e-4);
        assert!(right.apply_drag(&make_drag(DragPhase::End, 200.0, 0.0), SplitterAxis::Horizontal, true));
        assert_eq!(right.size, 260.0);

        // 垂直轴使用 total_delta.1
        let mut bottom = SplitterState::new(200.0, 120.0, 360.0);
        let _ = bottom.apply_drag(&make_drag(DragPhase::Start, 0.0, 0.0), SplitterAxis::Vertical, true);
        assert!(bottom.apply_drag(&make_drag(DragPhase::Move, 99.0, -50.0), SplitterAxis::Vertical, true));
        assert!((bottom.size - 250.0).abs() < 1e-4);
    }

    #[test]
    fn splitter_handle_switches_cursor_and_highlights_on_hover_or_capture() {
        let mut ctx = UiContext::new(ThemeId::InkNight);
        let theme = StylePreset::default().resolve(None);
        let id = WidgetId::from_label("sp_h");

        let idle = splitter_handle(&ctx, &theme, id, 42, SplitterAxis::Horizontal);
        assert_eq!(idle.cursor, CursorIcon::ColResize);
        assert_eq!(idle.drag_tag, Some(42));
        assert_eq!(idle.layout.width, Some(LogicalPx(6.0)));

        ctx.captured_widget = Some(id);
        let active = splitter_handle(&ctx, &theme, id, 42, SplitterAxis::Vertical);
        assert_eq!(active.cursor, CursorIcon::RowResize);
        assert_eq!(active.layout.height, Some(LogicalPx(6.0)));
        if let Some(prism_core::Element::Div(line)) = active.children.first() {
            assert_eq!(line.layout.height, Some(LogicalPx(2.0)));
            assert_eq!(line.bg_top, Some(theme.semantic.accent));
        } else {
            panic!("splitter_handle must contain inner line Div");
        }
    }
}
