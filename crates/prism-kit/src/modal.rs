//! 居中模态对话框配方：半透明遮罩 + 卡片骨架（铁律 2：Div + Text 拼装；铁律 7：弹簧驱动）
//!
//! - `ModalInput` + `should_dismiss`：ESC / 点击遮罩（卡片外）关闭判定，纯函数；
//! - `modal_card_rect`：视口居中并钳制到安全边距内的卡片矩形；
//! - `ModalMotion`：由弹簧进度 `open_t∈[0,1+]` 派生缩放与遮罩透明度（`MODAL_SPRING` 接入）；
//! - `modal_view`：输出覆盖全视口的遮罩层，卡片居中；遮罩可点击回报 `backdrop_tag`。

use crate::theme::DesignTheme;
use prism_core::{BoxStyle, Div, Element, Text, ThemePalette, WidgetId};
use prism_math::{LogicalPx, Point, Rect, Size, SpringConfig};

/// 模态卡片弹出用的轻微过冲弹簧（ζ≈0.83）。
pub const MODAL_SPRING: SpringConfig = SpringConfig {
    mass: 1.0,
    stiffness: 420.0,
    damping: 34.0,
    rest_displacement: 0.002,
    rest_velocity: 0.01,
};

#[derive(Debug, Clone, PartialEq)]
pub struct ModalSpec {
    pub title: String,
    pub width: f32,
    pub min_height: f32,
    pub dismiss_on_escape: bool,
    pub dismiss_on_backdrop: bool,
    pub viewport_margin: f32,
}

impl ModalSpec {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            width: 420.0,
            min_height: 160.0,
            dismiss_on_escape: true,
            dismiss_on_backdrop: true,
            viewport_margin: 24.0,
        }
    }

    pub fn width(mut self, w: f32) -> Self {
        self.width = w;
        self
    }

    /// 强制确认型对话框：禁用 ESC 与遮罩关闭。
    pub fn blocking(mut self) -> Self {
        self.dismiss_on_escape = false;
        self.dismiss_on_backdrop = false;
        self
    }
}

/// 关闭判定输入（宿主把平台事件翻译成该纯数据）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ModalInput {
    EscapePressed,
    PointerDown(Point<LogicalPx>),
}

/// 关闭原因。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DismissReason {
    Escape,
    Backdrop,
}

/// 判定输入是否应关闭模态框；点击卡片内部永不关闭。
pub fn should_dismiss(
    spec: &ModalSpec,
    card: Rect<LogicalPx>,
    input: ModalInput,
) -> Option<DismissReason> {
    match input {
        ModalInput::EscapePressed if spec.dismiss_on_escape => Some(DismissReason::Escape),
        ModalInput::PointerDown(p) if spec.dismiss_on_backdrop && !card.contains(p) => {
            Some(DismissReason::Backdrop)
        }
        _ => None,
    }
}

/// 视口居中卡片矩形（宽度超出时收缩到安全边距内）。
pub fn modal_card_rect(
    spec: &ModalSpec,
    content_height: f32,
    viewport: Size<LogicalPx>,
) -> Rect<LogicalPx> {
    let m = spec.viewport_margin;
    let w = spec.width.min((viewport.width.0 - m * 2.0).max(0.0));
    let h = content_height
        .max(spec.min_height)
        .min((viewport.height.0 - m * 2.0).max(0.0));
    Rect::logical_xywh(
        (viewport.width.0 - w) * 0.5,
        (viewport.height.0 - h) * 0.5,
        w,
        h,
    )
}

/// 由弹簧进度派生的动效参数。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModalMotion {
    /// 卡片缩放（0.94 → 1.0，允许弹簧过冲但钳制在 1.03 内）
    pub scale: f32,
    /// 遮罩不透明度（0 → max_backdrop_alpha）
    pub backdrop_alpha: f32,
    /// 卡片内容不透明度
    pub content_alpha: f32,
}

impl ModalMotion {
    pub fn from_progress(open_t: f32, dark: bool) -> Self {
        let t = open_t.clamp(0.0, 1.0);
        let max_backdrop = if dark { 0.55 } else { 0.32 };
        Self {
            scale: (0.94 + 0.06 * open_t).clamp(0.94, 1.03),
            backdrop_alpha: max_backdrop * t,
            content_alpha: t,
        }
    }

    /// 完全收起（可从树中移除）。
    pub fn is_hidden(&self) -> bool {
        self.content_alpha <= 0.001
    }
}

/// 卡片骨架：标题栏 + 内容区 + 可选底部操作区。
pub fn modal_card(
    pal: &ThemePalette,
    spec: &ModalSpec,
    motion: ModalMotion,
    body: Element,
    footer: Option<Element>,
) -> Div {
    let a = motion.content_alpha;
    Div::col()
        .apply(
            &BoxStyle::popup(pal)
                .radius(12.0)
                .padding_all(20.0 * motion.scale)
                .gap(14.0),
        )
        .bg(pal.bg_card.with_alpha(pal.bg_card.a * a))
        .width(spec.width * motion.scale)
        .min_height(spec.min_height * motion.scale)
        .immune_to_punch_hole(true)
        .child(
            Text::new(spec.title.as_str())
                .size(15.0)
                .semibold()
                .color(pal.text_primary.with_alpha(a)),
        )
        .child(Div::col().flex_grow(1.0).child(body))
        .child_opt(footer.map(|f| {
            prism_core::row()
                .justify(prism_core::Justify::End)
                .gap(8.0)
                .child(f)
        }))
}

/// 全视口遮罩 + 居中卡片。遮罩以 `backdrop_id` / `backdrop_tag` 注册点击，宿主据
/// `should_dismiss` 决定是否真正关闭（卡片自身为子节点，命中优先于遮罩）。
pub fn modal_view(
    pal: &ThemePalette,
    spec: &ModalSpec,
    motion: ModalMotion,
    backdrop_id: WidgetId,
    backdrop_tag: u32,
    body: Element,
    footer: Option<Element>,
) -> Div {
    let scrim = pal.shadow_card.with_alpha(motion.backdrop_alpha);
    Div::col()
        .width_full()
        .height_full()
        .center()
        .padding_all(spec.viewport_margin)
        .bg(scrim)
        .when(spec.dismiss_on_backdrop, |d| {
            d.on_click(backdrop_id, backdrop_tag)
        })
        .child(modal_card(pal, spec, motion, body, footer))
}

/// 统一 `&DesignTheme` 版本的全视口模态对话框（严格不透明 `popover_bg`，`liquid_lens = 0.0` 防穿透）
pub fn modal_view_themed(
    theme: &DesignTheme,
    spec: &ModalSpec,
    motion: ModalMotion,
    backdrop_id: WidgetId,
    backdrop_tag: u32,
    body: Element,
    footer: Option<Element>,
) -> Div {
    let s = &theme.semantic;
    let a = motion.content_alpha;
    let card = Div::col()
        .bg(s.popover_bg.with_alpha(s.popover_bg.a * a))
        .border(1.0, s.popover_border)
        .radius(theme.metrics.radius_lg)
        .shadow(22.0, 10.0, s.popover_shadow)
        .padding_all(20.0 * motion.scale)
        .gap(14.0)
        .width(spec.width * motion.scale)
        .min_height(spec.min_height * motion.scale)
        .immune_to_punch_hole(true)
        .child(
            Text::new(spec.title.as_str())
                .size(15.0)
                .semibold()
                .color(s.text_primary.with_alpha(a)),
        )
        .child(Div::col().flex_grow(1.0).child(body))
        .child_opt(footer.map(|f| {
            prism_core::row()
                .justify(prism_core::Justify::End)
                .gap(8.0)
                .child(f)
        }));
    let scrim = s.popover_shadow.with_alpha(motion.backdrop_alpha);
    Div::col()
        .width_full()
        .height_full()
        .center()
        .padding_all(spec.viewport_margin)
        .bg(scrim)
        .when(spec.dismiss_on_backdrop, |d| {
            d.on_click(backdrop_id, backdrop_tag)
        })
        .child(card)
}

#[cfg(test)]
mod tests {
    use super::*;
    use prism_core::Text;

    fn vp() -> Size<LogicalPx> {
        Size::new(LogicalPx(800.0), LogicalPx(600.0))
    }

    #[test]
    fn card_is_centered_and_clamped() {
        let s = ModalSpec::new("t");
        let r = modal_card_rect(&s, 200.0, vp());
        assert_eq!(
            (r.x.0, r.y.0, r.width.0, r.height.0),
            (190.0, 200.0, 420.0, 200.0)
        );
        let narrow = Size::new(LogicalPx(300.0), LogicalPx(150.0));
        let r2 = modal_card_rect(&s, 50.0, narrow);
        assert_eq!(r2.width.0, 252.0);
        assert_eq!(r2.height.0, 102.0);
        assert_eq!(r2.x.0, 24.0);
    }

    #[test]
    fn escape_and_backdrop_dismiss_rules() {
        let s = ModalSpec::new("t");
        let card = modal_card_rect(&s, 200.0, vp());
        assert_eq!(
            should_dismiss(&s, card, ModalInput::EscapePressed),
            Some(DismissReason::Escape)
        );
        let outside = ModalInput::PointerDown(Point::new(LogicalPx(5.0), LogicalPx(5.0)));
        let inside = ModalInput::PointerDown(Point::new(LogicalPx(400.0), LogicalPx(300.0)));
        assert_eq!(
            should_dismiss(&s, card, outside),
            Some(DismissReason::Backdrop)
        );
        assert_eq!(should_dismiss(&s, card, inside), None);
        let b = ModalSpec::new("t").blocking();
        assert_eq!(should_dismiss(&b, card, ModalInput::EscapePressed), None);
        assert_eq!(should_dismiss(&b, card, outside), None);
    }

    #[test]
    fn motion_follows_spring_progress() {
        let closed = ModalMotion::from_progress(0.0, false);
        assert!(closed.is_hidden());
        assert_eq!(closed.scale, 0.94);
        let open = ModalMotion::from_progress(1.0, true);
        assert!((open.scale - 1.0).abs() < 1e-6);
        assert!((open.backdrop_alpha - 0.55).abs() < 1e-6);
        let overshoot = ModalMotion::from_progress(1.8, false);
        assert!(overshoot.scale <= 1.03);
        assert!((overshoot.content_alpha - 1.0).abs() < 1e-6);
        assert!(MODAL_SPRING.damping > 0.0);
    }

    #[test]
    fn view_wires_backdrop_click_only_when_dismissable() {
        let pal = ThemePalette::nordic_frost();
        let m = ModalMotion::from_progress(1.0, false);
        let id = WidgetId::raw(7);
        let body: Element = Text::new("确定删除？").into();
        let v = modal_view(
            &pal,
            &ModalSpec::new("删除"),
            m,
            id,
            99,
            body.clone(),
            Some(body.clone()),
        );
        assert_eq!(v.action_tag, Some(99));
        assert_eq!(v.child_count(), 1);
        let b = modal_view(&pal, &ModalSpec::new("x").blocking(), m, id, 99, body, None);
        assert_eq!(b.action_tag, None);
        if let Some(Element::Div(card)) = b.children.first() {
            assert_eq!(card.child_count(), 2);
        } else {
            panic!("card missing");
        }
    }
}
