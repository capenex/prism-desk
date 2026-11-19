//! 声明式流式 Builder 糖层（铁律 2：零新原语，100% 编译收敛到 6 大原子原语节点树）
//!
//! - `BoxStyle`：可复用、可叠加的外观 Token 包（背景/圆角/描边/阴影/内边距/间距），
//!   通过 `Div::apply(&style)` 一次性下发，消灭组件配方中的重复链式样板；
//! - `Div` 扩展：条件组合 `when` / `when_some`、可选子元素、批量子元素、悬停标记等；
//! - 自由函数 `row()` / `col()` / `spacer()` / `divider()` / `label()` / `overlay_at()`。

use crate::context::WidgetId;
use crate::primitives::{Align, Axis, Div, Element, Justify, Text};
use crate::theme::ThemePalette;
use prism_math::{Color, Corners, Edges, LogicalPx, Point};

/// 可复用外观 Token 包；`None` 字段表示“不覆盖”，便于多层叠加（`merge`）。
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct BoxStyle {
    pub bg: Option<Color>,
    pub radius: Option<LogicalPx>,
    pub border: Option<(LogicalPx, Color)>,
    /// (blur, offset_y, color)
    pub shadow: Option<(LogicalPx, LogicalPx, Color)>,
    pub padding: Option<Edges<LogicalPx>>,
    pub gap: Option<LogicalPx>,
    pub glass_strength: Option<f32>,
    pub specular_rim: Option<f32>,
    pub hover_sheen: Option<f32>,
    pub opacity: Option<f32>,
    pub visual_offset: Option<(f32, f32)>,
    pub visual_scale: Option<f32>,
}

impl BoxStyle {
    pub const fn new() -> Self {
        Self {
            bg: None,
            radius: None,
            border: None,
            shadow: None,
            padding: None,
            gap: None,
            glass_strength: None,
            specular_rim: None,
            hover_sheen: None,
            opacity: None,
            visual_offset: None,
            visual_scale: None,
        }
    }

    pub fn bg(mut self, c: Color) -> Self {
        self.bg = Some(c);
        self
    }

    pub fn radius(mut self, r: f32) -> Self {
        self.radius = Some(LogicalPx(r));
        self
    }

    pub fn border(mut self, width: f32, c: Color) -> Self {
        self.border = Some((LogicalPx(width), c));
        self
    }

    pub fn shadow(mut self, blur: f32, offset_y: f32, c: Color) -> Self {
        self.shadow = Some((LogicalPx(blur), LogicalPx(offset_y), c));
        self
    }

    pub fn padding_xy(mut self, x: f32, y: f32) -> Self {
        self.padding = Some(Edges::xy_px(x, y));
        self
    }

    pub fn padding_all(mut self, p: f32) -> Self {
        self.padding = Some(Edges::all_px(p));
        self
    }

    pub fn gap(mut self, g: f32) -> Self {
        self.gap = Some(LogicalPx(g));
        self
    }

    pub fn backdrop_glass(mut self, strength: f32) -> Self {
        self.glass_strength = Some(strength.clamp(0.0, 1.0));
        self
    }

    pub fn specular_rim(mut self, strength: f32) -> Self {
        self.specular_rim = Some(strength.clamp(0.0, 1.0));
        self
    }

    pub fn hover_sheen(mut self, strength: f32) -> Self {
        self.hover_sheen = Some(strength.clamp(0.0, 1.0));
        self
    }

    pub fn opacity(mut self, alpha: f32) -> Self {
        self.opacity = Some(alpha.clamp(0.0, 1.0));
        self
    }

    pub fn visual_offset(mut self, dx: f32, dy: f32) -> Self {
        self.visual_offset = Some((dx, dy));
        self
    }

    pub fn visual_scale(mut self, scale: f32) -> Self {
        self.visual_scale = Some(scale.clamp(0.01, 4.0));
        self
    }

    /// 以 `top` 覆盖 `self` 中被显式设置的字段（右侧优先）。
    pub fn merge(self, top: BoxStyle) -> Self {
        Self {
            bg: top.bg.or(self.bg),
            radius: top.radius.or(self.radius),
            border: top.border.or(self.border),
            shadow: top.shadow.or(self.shadow),
            padding: top.padding.or(self.padding),
            gap: top.gap.or(self.gap),
            glass_strength: top.glass_strength.or(self.glass_strength),
            specular_rim: top.specular_rim.or(self.specular_rim),
            hover_sheen: top.hover_sheen.or(self.hover_sheen),
            opacity: top.opacity.or(self.opacity),
            visual_offset: top.visual_offset.or(self.visual_offset),
            visual_scale: top.visual_scale.or(self.visual_scale),
        }
    }

    /// 主题浮卡 Token（与 `prism-kit::surface_card` 同源）。
    pub fn card(pal: &ThemePalette) -> Self {
        Self::new()
            .bg(pal.bg_card)
            .radius(12.0)
            .border(1.0, pal.border_subtle)
            .shadow(14.0, 4.0, pal.shadow_card)
            .padding_all(18.0)
            .gap(12.0)
    }

    /// 弹出层（菜单 / 气泡 / 对话框）抬升 Token：更强描边与更深阴影。
    pub fn popup(pal: &ThemePalette) -> Self {
        Self::new()
            .bg(pal.bg_elevated)
            .radius(8.0)
            .border(1.0, pal.border_default)
            .shadow(
                18.0,
                6.0,
                pal.shadow_card.with_alpha(pal.shadow_card.a * 2.0),
            )
    }
}

impl Div {
    /// 一次性下发 `BoxStyle` 中所有被设置的字段。
    pub fn apply(mut self, style: &BoxStyle) -> Self {
        if let Some(c) = style.bg {
            self = self.bg(c);
        }
        if let Some(r) = style.radius {
            self.corners = Corners::all(r);
        }
        if let Some((w, c)) = style.border {
            self.border_width = w;
            self.border_color = c;
        }
        if let Some((blur, off, c)) = style.shadow {
            self.shadow_blur = blur;
            self.shadow_offset_y = off;
            self.shadow_color = c;
        }
        if let Some(p) = style.padding {
            self.layout.padding = p;
        }
        if let Some(g) = style.gap {
            self.layout.gap = g;
        }
        if let Some(gs) = style.glass_strength {
            self.glass_strength = gs;
        }
        if let Some(sr) = style.specular_rim {
            self.specular_rim = sr;
        }
        if let Some(hs) = style.hover_sheen {
            self.hover_sheen = hs;
        }
        if let Some(op) = style.opacity {
            self.opacity = op.clamp(0.0, 1.0);
        }
        if let Some(off) = style.visual_offset {
            self.visual_offset = off;
        }
        if let Some(sc) = style.visual_scale {
            self.visual_scale = sc.clamp(0.01, 4.0);
        }
        self
    }

    /// 条件组合：`cond` 为真时执行变换。
    pub fn when(self, cond: bool, f: impl FnOnce(Self) -> Self) -> Self {
        if cond {
            f(self)
        } else {
            self
        }
    }

    /// 可选值组合：`Some(v)` 时执行变换。
    pub fn when_some<T>(self, value: Option<T>, f: impl FnOnce(Self, T) -> Self) -> Self {
        match value {
            Some(v) => f(self, v),
            None => self,
        }
    }

    /// 推入可选子元素（`None` 时静默跳过）。
    pub fn child_opt<E: Into<Element>>(mut self, el: Option<E>) -> Self {
        if let Some(e) = el {
            self.children.push(e.into());
        }
        self
    }

    /// 批量推入任意可转 `Element` 的子元素。
    pub fn children<I, E>(mut self, iter: I) -> Self
    where
        I: IntoIterator<Item = E>,
        E: Into<Element>,
    {
        self.children.extend(iter.into_iter().map(Into::into));
        self
    }

    /// 仅登记悬停命中 ID（无点击 action），供 hover 弹簧/Tooltip 触发判定。
    pub fn hoverable(mut self, id: WidgetId) -> Self {
        self.id = Some(id);
        self
    }

    /// 四边独立内边距（逻辑像素）。
    pub fn padding_ltrb(mut self, left: f32, top: f32, right: f32, bottom: f32) -> Self {
        self.layout.padding = Edges {
            top: LogicalPx(top),
            right: LogicalPx(right),
            bottom: LogicalPx(bottom),
            left: LogicalPx(left),
        };
        self
    }

    /// 主轴/交叉轴同时居中。
    pub fn center(self) -> Self {
        self.justify(Justify::Center).align(Align::Center)
    }

    /// 子元素数量（测试与调试辅助）。
    pub fn child_count(&self) -> usize {
        self.children.len()
    }
}

/// 横向 Flex 容器。
pub fn row() -> Div {
    Div::new().direction(Axis::Row)
}

/// 纵向 Flex 容器。
pub fn col() -> Div {
    Div::new().direction(Axis::Column)
}

/// 吃掉剩余主轴空间的弹性占位。
pub fn spacer() -> Div {
    Div::new().flex_grow(1.0)
}

/// 1px 分割线；`vertical` 为真时为竖线（宽 1 高满），否则为横线。
pub fn divider(color: Color, vertical: bool) -> Div {
    let d = Div::new().bg(color).flex_shrink(0.0);
    if vertical {
        d.width(1.0).height_full()
    } else {
        d.height(1.0).width_full()
    }
}

/// 快捷文本节点。
pub fn label(content: impl Into<String>, size: f32, color: Color) -> Text {
    Text::new(content).size(size).color(color)
}

/// 视口级覆盖层：以左上内边距把 `content` 平移到 `origin`（布局树无绝对定位，
/// 由宿主作为独立叠加根节点渲染）。负坐标会被钳制到 0。
pub fn overlay_at(origin: Point<LogicalPx>, content: impl Into<Element>) -> Div {
    Div::col()
        .width_full()
        .height_full()
        .align(Align::Start)
        .padding_ltrb(origin.x.0.max(0.0), origin.y.0.max(0.0), 0.0, 0.0)
        .child(content)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::ThemePalette;

    #[test]
    fn apply_writes_only_set_fields() {
        let s = BoxStyle::new().radius(6.0).border(1.0, Color::BLACK);
        let d = Div::new().bg(Color::WHITE).gap(3.0).apply(&s);
        assert_eq!(d.corners, Corners::all(LogicalPx(6.0)));
        assert_eq!(d.border_width, LogicalPx(1.0));
        assert_eq!(d.bg_top, Some(Color::WHITE));
        assert_eq!(d.layout.gap, LogicalPx(3.0));
    }

    #[test]
    fn merge_is_right_biased() {
        let base = BoxStyle::new().radius(4.0).gap(2.0);
        let top = BoxStyle::new().radius(9.0);
        let m = base.merge(top);
        assert_eq!(m.radius, Some(LogicalPx(9.0)));
        assert_eq!(m.gap, Some(LogicalPx(2.0)));
    }

    #[test]
    fn card_token_matches_palette() {
        let pal = ThemePalette::nordic_frost();
        let d = col().apply(&BoxStyle::card(&pal));
        assert_eq!(d.bg_top, Some(pal.bg_card));
        assert_eq!(d.layout.padding, Edges::all_px(18.0));
        assert!(d.shadow_blur.0 > 0.0);
    }

    #[test]
    fn conditional_and_optional_children() {
        let d = row()
            .when(true, |d| d.gap(5.0))
            .when(false, |d| d.gap(99.0))
            .when_some(Some(7.0), |d, w| d.width(w))
            .child_opt(Some(label("a", 12.0, Color::WHITE)))
            .child_opt(None::<Text>)
            .children((0..3).map(|i| label(format!("{i}"), 12.0, Color::WHITE)));
        assert_eq!(d.layout.gap, LogicalPx(5.0));
        assert_eq!(d.layout.width, Some(LogicalPx(7.0)));
        assert_eq!(d.child_count(), 4);
        assert_eq!(d.layout.direction, Axis::Row);
    }

    #[test]
    fn hoverable_sets_id_without_action() {
        let id = WidgetId::raw(42);
        let d = Div::new().hoverable(id);
        assert_eq!(d.id, Some(id));
        assert!(d.action_tag.is_none());
    }

    #[test]
    fn divider_and_spacer_shapes() {
        let h = divider(Color::BLACK, false);
        assert_eq!(h.layout.height, Some(LogicalPx(1.0)));
        assert_eq!(h.layout.width_percent, Some(1.0));
        let v = divider(Color::BLACK, true);
        assert_eq!(v.layout.width, Some(LogicalPx(1.0)));
        assert_eq!(spacer().layout.flex_grow, 1.0);
    }

    #[test]
    fn overlay_at_offsets_and_clamps() {
        let o = overlay_at(Point::new(LogicalPx(30.0), LogicalPx(-5.0)), Div::new());
        assert_eq!(o.layout.padding.left, LogicalPx(30.0));
        assert_eq!(o.layout.padding.top, LogicalPx(0.0));
        assert_eq!(o.child_count(), 1);
    }

    #[test]
    fn glass_style_builder_and_div_propagation() {
        let base = BoxStyle::new().backdrop_glass(0.82).specular_rim(0.65);
        let top = BoxStyle::new().specular_rim(0.95);
        let merged = base.merge(top);
        assert_eq!(merged.glass_strength, Some(0.82));
        assert_eq!(merged.specular_rim, Some(0.95));

        let d = Div::new().apply(&merged);
        assert!((d.glass_strength - 0.82).abs() < 1e-6);
        assert!((d.specular_rim - 0.95).abs() < 1e-6);

        let clamped = Div::new().backdrop_glass(1.8).specular_rim(-0.5);
        assert_eq!(clamped.glass_strength, 1.0);
        assert_eq!(clamped.specular_rim, 0.0);
    }

    #[test]
    fn compositor_style_merge_apply_and_clamp() {
        let base = BoxStyle::new()
            .opacity(0.6)
            .visual_offset(10.0, -4.0)
            .visual_scale(0.95);
        let top = BoxStyle::new().opacity(0.35).visual_scale(1.2);
        let merged = base.merge(top);
        assert_eq!(merged.opacity, Some(0.35));
        assert_eq!(merged.visual_offset, Some((10.0, -4.0)));
        assert_eq!(merged.visual_scale, Some(1.2));

        let d = Div::new().apply(&merged);
        assert!((d.opacity - 0.35).abs() < 1e-6);
        assert_eq!(d.visual_offset, (10.0, -4.0));
        assert!((d.visual_scale - 1.2).abs() < 1e-6);

        let clamped = Div::new().opacity(2.5).visual_scale(0.0);
        assert_eq!(clamped.opacity, 1.0);
        assert_eq!(clamped.visual_scale, 0.01);
        let clamped_hi = Div::new().opacity(-1.0).visual_scale(9.0);
        assert_eq!(clamped_hi.opacity, 0.0);
        assert_eq!(clamped_hi.visual_scale, 4.0);
    }
}
