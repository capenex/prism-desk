//! 自绘轻量悬浮提示气泡配方（禁原生系统 title 提示，铁律 2：Div + Text 拼装）
//!
//! - `estimate_bubble_size`：按 CJK 全角 / ASCII 半角估算气泡尺寸（无需排版引擎往返）；
//! - `place_tooltip`：上下左右四向智能避让，首选方向放不下时依次尝试对侧与侧向，
//!   最终沿交叉轴钳制到视口安全边距内；
//! - `tooltip_view`：输出视口级叠加层 Div，宿主作为独立叠加根节点渲染。

use crate::theme::DesignTheme;
use prism_core::{overlay_at, BoxStyle, Div, Text, ThemePalette};
use prism_math::{LogicalPx, Point, Rect, Size};

/// 气泡相对锚点的弹出方向。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placement {
    Top,
    Bottom,
    Left,
    Right,
}

impl Placement {
    pub const fn opposite(self) -> Self {
        match self {
            Self::Top => Self::Bottom,
            Self::Bottom => Self::Top,
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }

    const fn is_vertical(self) -> bool {
        matches!(self, Self::Top | Self::Bottom)
    }
}

/// 气泡外观与排布参数。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TooltipStyle {
    pub font_size: f32,
    pub padding_x: f32,
    pub padding_y: f32,
    pub max_width: f32,
    /// 气泡与锚点之间的间距
    pub gap: f32,
    /// 与视口边缘的最小安全距离
    pub viewport_margin: f32,
    /// 悬停多久后显示（秒）
    pub show_delay_secs: f32,
}

impl Default for TooltipStyle {
    fn default() -> Self {
        Self {
            font_size: 12.0,
            padding_x: 9.0,
            padding_y: 5.0,
            max_width: 260.0,
            gap: 6.0,
            viewport_margin: 6.0,
            show_delay_secs: 0.45,
        }
    }
}

/// 悬停已持续 `hover_secs` 秒时是否应显示气泡。
pub fn should_show(hover_secs: Option<f32>, style: &TooltipStyle) -> bool {
    hover_secs.is_some_and(|t| t >= style.show_delay_secs)
}

fn char_advance(c: char, font: f32) -> f32 {
    if c.is_ascii() {
        font * 0.56
    } else {
        font
    }
}

/// 估算气泡尺寸：超过 `max_width` 时按行折算高度。
pub fn estimate_bubble_size(text: &str, style: &TooltipStyle) -> Size<LogicalPx> {
    let inner_max = (style.max_width - style.padding_x * 2.0).max(style.font_size);
    let line_h = style.font_size * 1.45;
    let mut lines = 1u32;
    let mut cur = 0.0_f32;
    let mut widest = 0.0_f32;
    for c in text.chars() {
        let w = char_advance(c, style.font_size);
        if cur + w > inner_max && cur > 0.0 {
            widest = widest.max(cur);
            lines += 1;
            cur = 0.0;
        }
        cur += w;
    }
    widest = widest.max(cur);
    Size::new(
        LogicalPx(widest + style.padding_x * 2.0),
        LogicalPx(line_h * lines as f32 + style.padding_y * 2.0),
    )
}

fn origin_for(p: Placement, a: Rect<LogicalPx>, b: Size<LogicalPx>, gap: f32) -> Point<LogicalPx> {
    let cx = a.x.0 + (a.width.0 - b.width.0) * 0.5;
    let cy = a.y.0 + (a.height.0 - b.height.0) * 0.5;
    let (x, y) = match p {
        Placement::Top => (cx, a.y.0 - gap - b.height.0),
        Placement::Bottom => (cx, a.bottom().0 + gap),
        Placement::Left => (a.x.0 - gap - b.width.0, cy),
        Placement::Right => (a.right().0 + gap, cy),
    };
    Point::new(LogicalPx(x), LogicalPx(y))
}

fn fits_main_axis(
    p: Placement,
    o: Point<LogicalPx>,
    b: Size<LogicalPx>,
    vp: Size<LogicalPx>,
    m: f32,
) -> bool {
    if p.is_vertical() {
        o.y.0 >= m && o.y.0 + b.height.0 <= vp.height.0 - m
    } else {
        o.x.0 >= m && o.x.0 + b.width.0 <= vp.width.0 - m
    }
}

fn clamp_axis(v: f32, len: f32, vp_len: f32, m: f32) -> f32 {
    let max = (vp_len - m - len).max(m);
    v.clamp(m, max)
}

/// 计算气泡最终方向与左上角坐标（逻辑像素）。
pub fn place_tooltip(
    anchor: Rect<LogicalPx>,
    bubble: Size<LogicalPx>,
    viewport: Size<LogicalPx>,
    preferred: Placement,
    style: &TooltipStyle,
) -> (Placement, Point<LogicalPx>) {
    let m = style.viewport_margin;
    let side = if preferred.is_vertical() {
        [Placement::Right, Placement::Left]
    } else {
        [Placement::Bottom, Placement::Top]
    };
    let order = [preferred, preferred.opposite(), side[0], side[1]];
    let chosen = order
        .iter()
        .copied()
        .find(|&p| {
            fits_main_axis(
                p,
                origin_for(p, anchor, bubble, style.gap),
                bubble,
                viewport,
                m,
            )
        })
        .unwrap_or(preferred);
    let o = origin_for(chosen, anchor, bubble, style.gap);
    let x = clamp_axis(o.x.0, bubble.width.0, viewport.width.0, m);
    let y = clamp_axis(o.y.0, bubble.height.0, viewport.height.0, m);
    (chosen, Point::new(LogicalPx(x), LogicalPx(y)))
}

/// 气泡本体（主题 Token 跟随：抬升底色 + 默认描边 + 次级文字）。
pub fn tooltip_bubble(pal: &ThemePalette, text: &str, style: &TooltipStyle) -> Div {
    let size = estimate_bubble_size(text, style);
    Div::col()
        .apply(
            &BoxStyle::popup(pal)
                .radius(6.0)
                .padding_xy(style.padding_x, style.padding_y),
        )
        .width(size.width.0)
        .child(
            Text::new(text)
                .size(style.font_size)
                .color(pal.text_primary)
                .wrap(),
        )
}

/// 一站式：估算 + 避让 + 叠加层输出。返回 (实际方向, 叠加层)。
pub fn tooltip_view(
    pal: &ThemePalette,
    text: &str,
    anchor: Rect<LogicalPx>,
    viewport: Size<LogicalPx>,
    preferred: Placement,
    style: &TooltipStyle,
) -> (Placement, Div) {
    let size = estimate_bubble_size(text, style);
    let (p, origin) = place_tooltip(anchor, size, viewport, preferred, style);
    (p, overlay_at(origin, tooltip_bubble(pal, text, style)))
}

/// 统一 `&DesignTheme` 版本的悬浮提示气泡叠加层（严格不透明 `popover_bg`，`liquid_lens = 0.0` 防穿透）
pub fn tooltip_view_themed(
    theme: &DesignTheme,
    text: &str,
    anchor: Rect<LogicalPx>,
    viewport: Size<LogicalPx>,
    preferred: Placement,
    style: &TooltipStyle,
) -> (Placement, Div) {
    let s = &theme.semantic;
    let size = estimate_bubble_size(text, style);
    let (p, origin) = place_tooltip(anchor, size, viewport, preferred, style);
    let bubble = Div::col()
        .bg(s.popover_bg)
        .border(1.0, s.popover_border)
        .radius(theme.metrics.radius_sm)
        .shadow(14.0, 6.0, s.popover_shadow)
        .padding_xy(style.padding_x, style.padding_y)
        .width(size.width.0)
        .immune_to_punch_hole(true)
        .child(
            Text::new(text)
                .size(style.font_size)
                .color(s.text_primary)
                .wrap(),
        );
    (p, overlay_at(origin, bubble))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vp() -> Size<LogicalPx> {
        Size::new(LogicalPx(400.0), LogicalPx(300.0))
    }

    fn bubble() -> Size<LogicalPx> {
        Size::new(LogicalPx(80.0), LogicalPx(24.0))
    }

    #[test]
    fn prefers_requested_side_when_it_fits() {
        let a = Rect::logical_xywh(160.0, 140.0, 80.0, 20.0);
        let s = TooltipStyle::default();
        let (p, o) = place_tooltip(a, bubble(), vp(), Placement::Top, &s);
        assert_eq!(p, Placement::Top);
        assert_eq!(o.y.0, 140.0 - 6.0 - 24.0);
        assert_eq!(o.x.0, 160.0);
    }

    #[test]
    fn flips_to_opposite_near_top_edge() {
        let a = Rect::logical_xywh(160.0, 4.0, 80.0, 20.0);
        let (p, o) = place_tooltip(a, bubble(), vp(), Placement::Top, &TooltipStyle::default());
        assert_eq!(p, Placement::Bottom);
        assert_eq!(o.y.0, 30.0);
    }

    #[test]
    fn flips_horizontal_and_clamps_cross_axis() {
        let s = TooltipStyle::default();
        let a = Rect::logical_xywh(360.0, 290.0, 30.0, 8.0);
        let (p, o) = place_tooltip(a, bubble(), vp(), Placement::Right, &s);
        assert_eq!(p, Placement::Left);
        assert!(o.y.0 + 24.0 <= 300.0 - s.viewport_margin);
    }

    #[test]
    fn falls_back_and_clamps_inside_tiny_viewport() {
        let tiny = Size::new(LogicalPx(60.0), LogicalPx(20.0));
        let a = Rect::logical_xywh(10.0, 5.0, 10.0, 10.0);
        let (p, o) = place_tooltip(
            a,
            bubble(),
            tiny,
            Placement::Bottom,
            &TooltipStyle::default(),
        );
        assert_eq!(p, Placement::Bottom);
        assert_eq!(o.x.0, 6.0);
        assert_eq!(o.y.0, 6.0);
    }

    #[test]
    fn size_estimate_wraps_long_text() {
        let s = TooltipStyle::default();
        let short = estimate_bubble_size("Hi", &s);
        let long = estimate_bubble_size(&"长".repeat(60), &s);
        assert!(short.width.0 < 40.0);
        assert!(long.width.0 <= s.max_width + 0.01);
        assert!(long.height.0 > short.height.0 * 2.0);
    }

    #[test]
    fn delay_gate_and_view_builds() {
        let s = TooltipStyle::default();
        assert!(!should_show(None, &s));
        assert!(!should_show(Some(0.1), &s));
        assert!(should_show(Some(0.5), &s));
        let pal = ThemePalette::ink_night();
        let a = Rect::logical_xywh(10.0, 100.0, 40.0, 20.0);
        let (p, d) = tooltip_view(&pal, "复制", a, vp(), Placement::Top, &s);
        assert_eq!(p, Placement::Top);
        assert_eq!(d.child_count(), 1);
    }
}
