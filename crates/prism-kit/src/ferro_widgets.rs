//! 液态水银磁流体（Ferrofluid）原生 GPU 组件库
//!
//! 所有控件本体均直接挂载 `WidgetFxMode::Ferrofluid(...)`（0 额外 DrawCall / 0 额外顶点字节），
//! 赋予按钮、开关、分段栏与滑块真实的 3D 液态铬银镜面与光标诱发 Rosensweig 磁尖刺。

use crate::icons::{kit_icon, KitIcon};
use prism_core::{row, Align, Div, Justify, Text, UiContext, WidgetFxMode, WidgetId};
use prism_math::{Color, Edges, LogicalPx, SpringConfig};

#[inline]
const fn ferro_subkey(id: WidgetId, channel: u64) -> WidgetId {
    let mixed = id.0.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    WidgetId::raw(mixed ^ (channel << 48))
}

/// 液态铬银水银长刺按钮（边缘带 3D Rosensweig 磁尖刺，中央柔压保文字锐利清晰）
pub fn ferro_liquid_button(
    ctx: &mut UiContext,
    id: WidgetId,
    action_tag: u32,
    label: impl Into<String>,
    icon: Option<KitIcon>,
    primary: bool,
) -> Div {
    let hovered = ctx.hovered_widget == Some(id);
    let pressed = ctx.captured_widget == Some(id) && hovered;
    let hover_t = ctx
        .spring_value(
            ferro_subkey(id, 1),
            if pressed {
                1.25
            } else if hovered {
                1.0
            } else {
                0.0
            },
            SpringConfig::MICRO_HOVER,
        )
        .clamp(0.0, 1.25);
    let t = hover_t.clamp(0.0, 1.0);
    let target_scale = if pressed {
        0.96
    } else if hovered {
        1.032
    } else {
        1.0
    };
    let scale = ctx.spring_value(ferro_subkey(id, 2), target_scale, SpringConfig::MICRO_HOVER);

    let (fill_top, fill_bot, rim, fg, fx_s) = if primary {
        (
            Color::from_rgba8(62, 86, 118, 255),
            Color::from_rgba8(22, 30, 44, 255),
            Color::from_rgba8(136, 214, 255, 220),
            Color::from_rgba8(246, 251, 255, 255),
            (0.88 + 0.12 * t).clamp(0.01, 1.0),
        )
    } else {
        (
            Color::from_rgba8(34, 40, 52, 255),
            Color::from_rgba8(18, 22, 30, 255),
            Color::from_rgba8(188, 210, 238, 175),
            Color::from_rgba8(228, 236, 248, 250),
            (0.66 + 0.26 * t).clamp(0.01, 1.0),
        )
    };

    let mut btn = row()
        .align(Align::Center)
        .justify(Justify::Center)
        .gap(6.0)
        .height(36.0)
        .padding_xy(15.0, 0.0)
        .radius(10.0)
        .bg_gradient(fill_top, fill_bot)
        .border(1.0, rim)
        .shadow(14.0, 5.0, Color::from_rgba8(0, 0, 0, 138))
        .widget_fx(WidgetFxMode::Ferrofluid(fx_s))
        .visual_scale(scale)
        .on_click(id, action_tag);

    if let Some(ic) = icon {
        btn = btn.child(kit_icon(ic, 14.0, fg));
    }
    btn.child(Text::new(label).size(12.5).semibold().color(fg))
}

/// 黑亮水银珠磁力开关（二阶弹簧顺滑拨动 + 磁光亮槽 + 3D 尖刺水银圆珠）
pub fn ferro_liquid_switch(
    ctx: &mut UiContext,
    id: WidgetId,
    action_tag: u32,
    checked: bool,
) -> Div {
    let hovered = ctx.hovered_widget == Some(id);
    let slide = ctx.spring_value(
        ferro_subkey(id, 3),
        if checked { 1.0 } else { 0.0 },
        SpringConfig::default(),
    );
    let c = slide.clamp(0.0, 1.0);
    let left_pad = (3.0 + slide * 22.0).clamp(1.5, 26.5);

    let track_top =
        Color::from_rgba8(16, 20, 28, 240).lerp_linear(Color::from_rgba8(28, 72, 108, 245), c);
    let track_bot =
        Color::from_rgba8(10, 13, 19, 248).lerp_linear(Color::from_rgba8(18, 44, 72, 250), c);
    let track_border = Color::from_rgba8(180, 198, 224, if hovered { 88 } else { 44 })
        .lerp_linear(Color::from_rgba8(118, 208, 255, 195), c);

    let bead_fx = if checked {
        1.0
    } else if hovered {
        0.86
    } else {
        0.72
    };
    let bead_rim = if checked {
        Color::from_rgba8(130, 218, 255, 240)
    } else {
        Color::from_rgba8(196, 212, 232, 180)
    };

    row()
        .align(Align::Center)
        .width(50.0)
        .height(26.0)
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
            if checked { 12.0 } else { 6.0 },
            2.0,
            if checked {
                Color::from_rgba8(72, 178, 255, 68)
            } else {
                Color::from_rgba8(0, 0, 0, 95)
            },
        )
        .on_click(id, action_tag)
        .child(
            Div::new()
                .width(20.0)
                .height(20.0)
                .radius(999.0)
                .bg(Color::from_rgba8(64, 86, 118, 255))
                .border(1.0, bead_rim)
                .shadow(8.0, 2.0, Color::from_rgba8(0, 0, 0, 145))
                .widget_fx(WidgetFxMode::Ferrofluid(bead_fx)),
        )
}

/// 液态磁流体分段导航栏（选中项直接化为活体液态铬银尖刺胶囊）
pub fn ferro_liquid_tabs(
    ctx: &mut UiContext,
    items: &[(WidgetId, u32, &str)],
    active_idx: usize,
) -> Div {
    let mut rail = row()
        .align(Align::Center)
        .gap(5.0)
        .padding_xy(4.0, 4.0)
        .radius(12.0)
        .bg(Color::from_rgba8(11, 14, 21, 235))
        .border(1.0, Color::from_rgba8(186, 206, 232, 36));

    for (idx, &(id, act, label)) in items.iter().enumerate() {
        let active = idx == active_idx;
        let hovered = ctx.hovered_widget == Some(id);
        let fg = if active {
            Color::from_rgba8(246, 251, 255, 255)
        } else if hovered {
            Color::from_rgba8(220, 232, 248, 245)
        } else {
            Color::from_rgba8(152, 166, 190, 225)
        };

        let mut seg = row()
            .flex_grow(1.0)
            .align(Align::Center)
            .justify(Justify::Center)
            .height(30.0)
            .padding_xy(10.0, 0.0)
            .radius(9.0)
            .on_click(id, act)
            .child(Text::new(label).size(12.0).semibold().color(fg));

        if active {
            seg = seg
                .bg_gradient(
                    Color::from_rgba8(58, 82, 114, 255),
                    Color::from_rgba8(22, 30, 44, 255),
                )
                .border(1.0, Color::from_rgba8(136, 214, 255, 215))
                .shadow(10.0, 3.0, Color::from_rgba8(0, 0, 0, 128))
                .widget_fx(WidgetFxMode::Ferrofluid(0.92));
        } else if hovered {
            seg = seg
                .bg(Color::from_rgba8(255, 255, 255, 16))
                .border(1.0, Color::from_rgba8(180, 206, 236, 48));
        }
        rail = rail.child(seg);
    }
    rail
}

/// 可拖拽液态磁力滑块（磁通亮槽 + 3D 尖刺液态水银珠拖把）
pub fn ferro_liquid_slider(
    ctx: &mut UiContext,
    id: WidgetId,
    drag_tag: u32,
    value: f32,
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
        196.0
    };
    let knob = 22.0;
    let track_span = (w - knob).max(16.0);
    let fill_w = (track_span * v).max(0.0);
    let hovered = ctx.hovered_widget == Some(id) || ctx.captured_widget == Some(id);
    let knob_fx = if hovered { 1.0 } else { 0.92 };

    row()
        .width(w)
        .height(28.0)
        .align(Align::Center)
        .on_drag(id, drag_tag)
        .child(
            Div::new()
                .width(fill_w)
                .height(6.0)
                .radius(999.0)
                .bg_gradient(
                    Color::from_rgba8(116, 206, 255, 235),
                    Color::from_rgba8(44, 114, 178, 225),
                )
                .shadow(10.0, 0.0, Color::from_rgba8(82, 188, 255, 96)),
        )
        .child(
            Div::new()
                .width(knob)
                .height(knob)
                .radius(999.0)
                .bg(Color::from_rgba8(68, 92, 126, 255))
                .border(1.0, Color::from_rgba8(146, 220, 255, 235))
                .shadow(10.0, 3.0, Color::from_rgba8(0, 0, 0, 150))
                .widget_fx(WidgetFxMode::Ferrofluid(knob_fx)),
        )
        .child(
            Div::new()
                .flex_grow(1.0)
                .height(5.0)
                .radius(999.0)
                .bg(Color::from_rgba8(204, 218, 240, 32)),
        )
}
