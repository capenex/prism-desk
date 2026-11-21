//! 极光流彩（Aurora Beam）组件级原生 GPU 特效控件库
//!
//! 全部控件本体直接挂载 `WidgetFxMode::AuroraBeam(...)`（0 额外 DrawCall / 0 额外顶点字节），
//! 在清透磨砂卡片、开关与滑块轮廓上实时渲染反向旋转多色极光光束与光标聚光追光弧。

use crate::aurora::AuroraMood;
use prism_core::{col, row, Align, Div, UiContext, WidgetFxMode, WidgetId};
use prism_math::{Color, Edges, LogicalPx, SpringConfig};

#[inline]
const fn aurora_w_subkey(id: WidgetId, channel: u64) -> WidgetId {
    let mixed = id.0.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    WidgetId::raw(mixed ^ (channel << 48))
}

/// 带旋转多色极光流光绕边与光标聚光的清透磨砂浮卡
pub fn aurora_beam_card(mood: AuroraMood, radius: f32, beam_strength: f32) -> Div {
    let [c0, c1, _] = mood.swatches();
    let (top, bot) = match mood {
        AuroraMood::MidnightAurora => (
            Color::from_rgba8(7, 13, 28, 102),
            Color::from_rgba8(4, 9, 22, 126),
        ),
        AuroraMood::DeepOcean => (
            Color::from_rgba8(5, 14, 30, 102),
            Color::from_rgba8(3, 9, 22, 126),
        ),
        AuroraMood::SunsetGlow => (
            Color::from_rgba8(18, 9, 30, 104),
            Color::from_rgba8(11, 6, 20, 128),
        ),
    };
    let rim_col = c0.lerp_linear(c1, 0.25).with_alpha(0.54);
    let fx_s = if beam_strength.is_finite() {
        beam_strength.clamp(0.01, 1.0)
    } else {
        0.85
    };

    col()
        .padding_xy(22.0, 20.0)
        .gap(12.0)
        .radius(radius.clamp(12.0, 32.0))
        .bg_gradient(top, bot)
        .border(1.25, rim_col)
        .shadow(28.0, 12.0, Color::from_rgba8(2, 4, 14, 138))
        .backdrop_glass(0.86)
        .specular_rim(0.92)
        .hover_sheen(0.40)
        .widget_fx(WidgetFxMode::AuroraBeam(fx_s))
        .clip()
}

/// 内部流淌极光渐变光带与发光圆点的交互开关
pub fn aurora_glow_switch(
    ctx: &mut UiContext,
    id: WidgetId,
    action_tag: u32,
    checked: bool,
    mood: AuroraMood,
) -> Div {
    let hovered = ctx.hovered_widget == Some(id);
    let slide = ctx.spring_value(
        aurora_w_subkey(id, 1),
        if checked { 1.0 } else { 0.0 },
        SpringConfig::default(),
    );
    let c = slide.clamp(0.0, 1.0);
    let left_pad = (3.0 + slide * 20.0).clamp(1.5, 24.5);
    let [c0, c1, _] = mood.swatches();

    let track_top = Color::from_rgba8(12, 20, 38, 178).lerp_linear(c0.with_alpha(0.84), c);
    let track_bot = Color::from_rgba8(8, 14, 28, 198).lerp_linear(c1.with_alpha(0.88), c);
    let track_border = Color::from_rgba8(255, 255, 255, if hovered { 105 } else { 56 })
        .lerp_linear(c0.lerp_linear(Color::WHITE, 0.30).with_alpha(0.92), c);

    let beam_s = if checked {
        0.92
    } else if hovered {
        0.58
    } else {
        0.34
    };

    row()
        .align(Align::Center)
        .width(46.0)
        .height(24.0)
        .padding(Edges {
            top: LogicalPx(0.0),
            right: LogicalPx(0.0),
            bottom: LogicalPx(0.0),
            left: LogicalPx(left_pad),
        })
        .radius(999.0)
        .bg_gradient(track_top, track_bot)
        .border(1.0, track_border)
        .shadow(
            if checked { 14.0 } else { 8.0 },
            2.0,
            if checked {
                c0.with_alpha(0.45)
            } else {
                Color::from_rgba8(0, 0, 0, 72)
            },
        )
        .backdrop_glass(if checked { 0.30 } else { 0.65 })
        .widget_fx(WidgetFxMode::AuroraBeam(beam_s))
        .on_click(id, action_tag)
        .child(
            Div::new()
                .width(18.0)
                .height(18.0)
                .radius(999.0)
                .bg_gradient(Color::WHITE, c0.lerp_linear(Color::WHITE, 0.72))
                .shadow(10.0, 1.0, c0.with_alpha(if checked { 0.75 } else { 0.22 })),
        )
}

/// 可连续拖拽的极光霓虹滑块（三色流光槽 + 绕边极光发光圆珠拖把）
pub fn aurora_glow_slider(
    ctx: &mut UiContext,
    id: WidgetId,
    drag_tag: u32,
    value: f32,
    mood: AuroraMood,
    width_px: f32,
) -> Div {
    let v = if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.5
    };
    let w = if width_px.is_finite() {
        width_px.clamp(96.0, 420.0)
    } else {
        180.0
    };
    let knob = 19.0;
    let track_span = (w - knob).max(16.0);
    let fill_w = (track_span * v).max(0.0);
    let [c0, c1, _] = mood.swatches();
    let active = ctx.hovered_widget == Some(id) || ctx.captured_widget == Some(id);

    row()
        .width(w)
        .height(26.0)
        .align(Align::Center)
        .on_drag(id, drag_tag)
        .child(
            Div::new()
                .width(fill_w)
                .height(6.0)
                .radius(999.0)
                .bg_gradient(c0, c1)
                .shadow(12.0, 0.0, c0.with_alpha(0.62)),
        )
        .child(
            Div::new()
                .width(knob)
                .height(knob)
                .radius(999.0)
                .bg_gradient(Color::WHITE, c0.lerp_linear(Color::WHITE, 0.65))
                .border(1.25, c0.with_alpha(0.95))
                .shadow(12.0, 2.0, c0.with_alpha(0.72))
                .widget_fx(WidgetFxMode::AuroraBeam(if active { 1.0 } else { 0.88 })),
        )
        .child(
            Div::new()
                .flex_grow(1.0)
                .height(5.0)
                .radius(999.0)
                .bg(Color::from_rgba8(226, 238, 255, 44)),
        )
}
