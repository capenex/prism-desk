//! 极简高级实验室 UI 视图构建（摄影棚主舞台 + Smooth-Min 双水滴液桥浮层 + 精简光追按钮行）

use crate::metaball::{DROP_A_RX, DROP_A_RY, DROP_B_RX, DROP_B_RY};
use crate::{
    LiquidGlassDemo, ACT_BTN_BASE, ACT_CHOREO_TRIGGER, ACT_DROPLET_A_CLICK, ACT_DROPLET_B_CLICK,
    ACT_FLOW_DEC, ACT_FLOW_INC, ACT_FLOW_TOGGLE, ACT_REFRACT_DEC, ACT_REFRACT_INC,
    ACT_THEME_TOGGLE, DRAG_DROPLET_A, DRAG_DROPLET_B, DRAG_FLOW_SLIDER, DRAG_REFRACT_SLIDER,
    ID_DROPLET_A, ID_DROPLET_B, ID_REFRACT_TRACK, SLIDER_TRACK_W,
};
use prism_core::{
    col, overlay_at, row, spacer, Align, CursorIcon, Div, Element, EngineFrameMetrics, Justify,
    SpanStyle, Text, TextSpan, UiContext, WidgetId,
};
use prism_kit::{
    kit_icon, liquid_glass_button_with_motion, liquid_glass_icon_button, KitIcon,
    LiquidGlassMotion, LiquidGlassSize, LiquidGlassVariant,
};
use prism_math::{Color, LogicalPx, Point};

pub fn build_main_view(
    app: &LiquidGlassDemo,
    ctx: &mut UiContext,
    metrics: &EngineFrameMetrics,
) -> Element {
    let theme = app.theme_engine.theme().clone();
    let (heading_col, muted_col) = if app.is_light {
        (
            Color::from_rgba8(15, 23, 42, 246),
            Color::from_rgba8(71, 85, 105, 212),
        )
    } else {
        (
            Color::from_rgba8(241, 245, 249, 248),
            Color::from_rgba8(148, 163, 184, 216),
        )
    };

    let header = row()
        .align(Align::Center)
        .gap(10.0)
        .child(
            col()
                .gap(2.0)
                .child(
                    Text::new("Spectral Liquid Glass · 光学流体实验室")
                        .size(18.0)
                        .semibold()
                        .color(heading_col),
                )
                .child(
                    Text::new("7 波段柯西色散 · 多重 TIR · 纳米薄膜镀膜 · 2D 波动/冷凝水雾 · Smooth-Min 液桥断裂")
                        .size(11.2)
                        .color(muted_col),
                ),
        )
        .child(spacer())
        .child(liquid_glass_button_with_motion(
            ctx,
            &theme,
            WidgetId::raw(0x1004),
            ACT_CHOREO_TRIGGER,
            if app.metaball.is_choreo_running() {
                "演示进行中…"
            } else {
                "融合 ↔ 拉丝断裂"
            },
            Some(KitIcon::Sparkles),
            if app.metaball.is_choreo_running() {
                LiquidGlassVariant::Accent
            } else {
                LiquidGlassVariant::Tinted
            },
            LiquidGlassSize::Sm,
            LiquidGlassMotion::jelly(),
        ))
        .child(liquid_glass_button_with_motion(
            ctx,
            &theme,
            WidgetId::raw(0x1003),
            ACT_FLOW_TOGGLE,
            if app.flow_enabled {
                "物理场 ON"
            } else {
                "物理场 OFF"
            },
            Some(KitIcon::Activity),
            if app.flow_enabled {
                LiquidGlassVariant::Tinted
            } else {
                LiquidGlassVariant::Clear
            },
            LiquidGlassSize::Sm,
            LiquidGlassMotion::jelly(),
        ))
        .child(liquid_glass_button_with_motion(
            ctx,
            &theme,
            WidgetId::raw(0x1001),
            ACT_THEME_TOGGLE,
            if app.is_light {
                "深色石板"
            } else {
                "浅色画廊"
            },
            Some(if app.is_light {
                KitIcon::Moon
            } else {
                KitIcon::Sun
            }),
            LiquidGlassVariant::Clear,
            LiquidGlassSize::Sm,
            LiquidGlassMotion::jelly(),
        ));

    let stage = build_refraction_stage(app);

    let variants_row = row()
        .align(Align::Center)
        .gap(14.0)
        .child(liquid_glass_button_with_motion(
            ctx,
            &theme,
            WidgetId::raw(0x2001),
            ACT_BTN_BASE + 1,
            "光学水晶 Clear",
            Some(KitIcon::Sparkles),
            LiquidGlassVariant::Clear,
            LiquidGlassSize::Md,
            LiquidGlassMotion::jelly(),
        ))
        .child(liquid_glass_button_with_motion(
            ctx,
            &theme,
            WidgetId::raw(0x2002),
            ACT_BTN_BASE + 2,
            "蓝琉璃 Tinted",
            Some(KitIcon::Layers),
            LiquidGlassVariant::Tinted,
            LiquidGlassSize::Md,
            LiquidGlassMotion::jelly(),
        ))
        .child(liquid_glass_button_with_motion(
            ctx,
            &theme,
            WidgetId::raw(0x2003),
            ACT_BTN_BASE + 3,
            "钴蓝棱镜 Accent",
            Some(KitIcon::Play),
            LiquidGlassVariant::Accent,
            LiquidGlassSize::Md,
            LiquidGlassMotion::jelly(),
        ))
        .child(liquid_glass_button_with_motion(
            ctx,
            &theme,
            WidgetId::raw(0x2004),
            ACT_BTN_BASE + 4,
            "绯红宝石 Danger",
            Some(KitIcon::Trash2),
            LiquidGlassVariant::Danger,
            LiquidGlassSize::Md,
            LiquidGlassMotion::jelly(),
        ));

    let sliders_row = row()
        .align(Align::Center)
        .gap(16.0)
        .child(build_slider_pill(
            app,
            ctx,
            "柯西折射",
            app.refraction_scale,
            ID_REFRACT_TRACK,
            DRAG_REFRACT_SLIDER,
            0x7101,
            ACT_REFRACT_DEC,
            0x7102,
            ACT_REFRACT_INC,
            Color::from_rgba8(56, 189, 248, 228),
            Color::from_rgba8(99, 102, 241, 228),
        ))
        .child(spacer())
        .child(build_slider_pill(
            app,
            ctx,
            "波纹强度",
            app.fluid_intensity,
            0x7200,
            DRAG_FLOW_SLIDER,
            0x7201,
            ACT_FLOW_DEC,
            0x7202,
            ACT_FLOW_INC,
            Color::from_rgba8(45, 212, 191, 228),
            Color::from_rgba8(56, 189, 248, 228),
        ));

    let topology_status = if app.metaball.has_active_beads() {
        "Rayleigh-Plateau 断裂 · 3 微珠弹跳回吸"
    } else if app.metaball.is_bridged {
        "Smooth-Min 液桥已融合 · 拖开触发拉丝断裂"
    } else {
        "独立双水滴 · 拖近自动拉出液桥融合"
    };

    let footer = row()
        .align(Align::Center)
        .justify(Justify::SpaceBetween)
        .child(
            Text::new(format!(
                "状态：{topology_status}  ·  鼠标划过留冷凝水雾（~3.5s 边缘蒸发）  ·  点击按钮注入 2D 真波动方程"
            ))
            .size(11.0)
            .color(muted_col),
        )
        .child(
            Text::new(format!(
                "Prism-Desk · D3D11 Pure-GPU · {} DC",
                metrics.draw_calls.max(6)
            ))
            .size(11.0)
            .mono()
            .color(muted_col),
        );

    col()
        .width_full()
        .height_full()
        .padding_xy(30.0, 20.0)
        .gap(16.0)
        .child(header)
        .child(stage)
        .child(
            col()
                .gap(10.0)
                .child(
                    row()
                        .align(Align::Center)
                        .gap(10.0)
                        .child(
                            Text::new("3D 光追液态按键 · 点击激起 2D 波动方程与边界反射")
                                .size(12.2)
                                .semibold()
                                .color(heading_col),
                        )
                        .child(
                            Text::new("多弹射 TIR · 光学青绿厚壁 · 彩色焦散阴影")
                                .size(11.2)
                                .color(muted_col),
                        ),
                )
                .child(variants_row),
        )
        .child(sliders_row)
        .child(spacer())
        .child(footer)
        .into()
}

/// 顶层 Smooth-Min 双水滴液桥光追舞台 + 双独立拖拽热区（0 视觉遮挡，自由抓取任意水滴）
pub fn build_metaball_overlays(
    app: &LiquidGlassDemo,
    metrics: &EngineFrameMetrics,
) -> Vec<Element> {
    let vp_w = metrics.viewport_logical.width.0.max(960.0);
    let vp_h = metrics.viewport_logical.height.0.max(600.0);

    let (fill_top, fill_bot, shadow_col) = if app.is_light {
        (
            Color::from_rgba8(255, 255, 255, 24),
            Color::from_rgba8(226, 240, 248, 12),
            Color::from_rgba8(15, 32, 56, 62),
        )
    } else {
        (
            Color::from_rgba8(236, 248, 255, 16),
            Color::from_rgba8(192, 224, 240, 6),
            Color::from_rgba8(0, 4, 12, 178),
        )
    };

    // 单一 Overlay SDF 实例绘制完整 Smooth-Min 液桥 + 双水滴 + 3 颗 Rayleigh-Plateau 微珠
    let metaball_stage = Div::new()
        .width(vp_w)
        .height(vp_h)
        .bg_gradient(fill_top, fill_bot)
        .shadow(22.0, 9.0, shadow_col)
        .backdrop_glass(0.99)
        .liquid_lens(1.0)
        .liquid_metaball_stage(true)
        .specular_rim(0.96)
        .hover_sheen(0.86);

    // 水滴 A 透明拖拽热区
    let a_w = DROP_A_RX * 2.0 * app.metaball.a_scale.position;
    let a_h = DROP_A_RY * 2.0 * app.metaball.a_scale.position;
    let handle_a = overlay_at(
        Point::new(
            LogicalPx(app.metaball.ax.position - a_w * 0.5),
            LogicalPx(app.metaball.ay.position - a_h * 0.5),
        ),
        Div::new()
            .width(a_w)
            .height(a_h)
            .radius(999.0)
            .cursor(CursorIcon::Grab)
            .on_drag(WidgetId::raw(ID_DROPLET_A), DRAG_DROPLET_A)
            .on_click(WidgetId::raw(ID_DROPLET_A), ACT_DROPLET_A_CLICK),
    );

    // 水滴 B 透明拖拽热区
    let b_w = DROP_B_RX * 2.0 * app.metaball.b_scale.position;
    let b_h = DROP_B_RY * 2.0 * app.metaball.b_scale.position;
    let handle_b = overlay_at(
        Point::new(
            LogicalPx(app.metaball.bx.position - b_w * 0.5),
            LogicalPx(app.metaball.by.position - b_h * 0.5),
        ),
        Div::new()
            .width(b_w)
            .height(b_h)
            .radius(999.0)
            .cursor(CursorIcon::Grab)
            .on_drag(WidgetId::raw(ID_DROPLET_B), DRAG_DROPLET_B)
            .on_click(WidgetId::raw(ID_DROPLET_B), ACT_DROPLET_B_CLICK),
    );

    vec![metaball_stage.into(), handle_a.into(), handle_b.into()]
}

fn build_refraction_stage(app: &LiquidGlassDemo) -> Div {
    let (bg_t, bg_b, bdr, title_c, body_c, kw_c, fn_c, op_c, str_c, rule_c) = if app.is_light {
        (
            Color::from_rgba8(255, 255, 255, 198),
            Color::from_rgba8(248, 250, 253, 172),
            Color::from_rgba8(203, 213, 225, 165),
            Color::from_rgba8(15, 23, 42, 250),
            Color::from_rgba8(51, 65, 85, 234),
            Color::from_rgba8(109, 40, 217, 245),
            Color::from_rgba8(3, 105, 161, 248),
            Color::from_rgba8(30, 41, 59, 236),
            Color::from_rgba8(15, 118, 110, 248),
            Color::from_rgba8(203, 213, 225, 140),
        )
    } else {
        (
            Color::from_rgba8(19, 25, 38, 186),
            Color::from_rgba8(14, 20, 31, 168),
            Color::from_rgba8(148, 163, 184, 38),
            Color::from_rgba8(248, 250, 252, 252),
            Color::from_rgba8(198, 210, 226, 226),
            Color::from_rgba8(196, 161, 255, 248),
            Color::from_rgba8(103, 216, 249, 248),
            Color::from_rgba8(226, 232, 240, 238),
            Color::from_rgba8(94, 234, 212, 248),
            Color::from_rgba8(148, 163, 184, 36),
        )
    };

    let code_line_1 = Text::spans(vec![
        TextSpan::styled("let ", SpanStyle::new().color(kw_c)),
        TextSpan::styled("n_lambda ", SpanStyle::new().color(op_c)),
        TextSpan::styled("= ", SpanStyle::new().color(kw_c)),
        TextSpan::styled("cauchy_7band", SpanStyle::new().color(fn_c)),
        TextSpan::styled("(420..=665, ", SpanStyle::new().color(op_c)),
        TextSpan::styled("multi_bounce_tir(4)", SpanStyle::new().color(str_c)),
        TextSpan::styled(");", SpanStyle::new().color(op_c)),
    ])
    .size(13.5)
    .mono()
    .color(op_c);

    let code_line_2 = Text::spans(vec![
        TextSpan::styled("let ", SpanStyle::new().color(kw_c)),
        TextSpan::styled("bridge_d ", SpanStyle::new().color(op_c)),
        TextSpan::styled("= ", SpanStyle::new().color(kw_c)),
        TextSpan::styled("smin_cubic", SpanStyle::new().color(fn_c)),
        TextSpan::styled("(drop_a, drop_b, k) + ", SpanStyle::new().color(op_c)),
        TextSpan::styled("airy_thin_film(380nm)", SpanStyle::new().color(str_c)),
        TextSpan::styled(";", SpanStyle::new().color(op_c)),
    ])
    .size(13.5)
    .mono()
    .color(op_c);

    let code_line_3 = Text::spans(vec![
        TextSpan::styled("let ", SpanStyle::new().color(kw_c)),
        TextSpan::styled("surface  ", SpanStyle::new().color(op_c)),
        TextSpan::styled("= ", SpanStyle::new().color(kw_c)),
        TextSpan::styled("wave_pde_2d", SpanStyle::new().color(fn_c)),
        TextSpan::styled("(t2.rg) + ", SpanStyle::new().color(op_c)),
        TextSpan::styled("condensation_evap", SpanStyle::new().color(str_c)),
        TextSpan::styled("(t2.b, 3.5s);", SpanStyle::new().color(op_c)),
    ])
    .size(13.5)
    .mono()
    .color(op_c);

    // 极克制的细微白光校准标尺线（供透明水滴拉出清晰的 7 波段彩虹棱镜色散，绝不喧宾夺主）
    let hairline = Div::new().width_full().height(1.5).bg(rule_c);

    col()
        .width_full()
        .padding_xy(28.0, 28.0)
        .gap(14.0)
        .radius(18.0)
        .bg_gradient(bg_t, bg_b)
        .border(1.0, bdr)
        .backdrop_glass(0.58)
        .specular_rim(0.28)
        .child(
            Text::new("OPTICAL FLUID · 双水滴液桥融合与光谱色散舞台")
                .size(25.0)
                .semibold()
                .color(title_c),
        )
        .child(
            Text::new("自由拖动左右两颗液态水滴：靠近自动融合拉出液桥，拉远触发 Rayleigh-Plateau 断裂弹出微珠；划过留冷凝水雾。")
                .size(13.0)
                .medium()
                .color(body_c),
        )
        .child(hairline)
        .child(
            col()
                .gap(7.0)
                .child(code_line_1)
                .child(code_line_2)
                .child(code_line_3),
        )
}

#[allow(clippy::too_many_arguments)]
fn build_slider_pill(
    app: &LiquidGlassDemo,
    ctx: &mut UiContext,
    label: &str,
    value: f32,
    track_id: u64,
    drag_tag: u32,
    dec_id: u64,
    dec_act: u32,
    inc_id: u64,
    inc_act: u32,
    fill_top: Color,
    fill_bot: Color,
) -> Div {
    let theme = app.theme_engine.theme();
    let fill_w = (SLIDER_TRACK_W * (value / 2.0).clamp(0.0, 1.0)).max(10.0);
    let (t_bg, l_col, v_col, c_top, c_bot, c_bdr) = if app.is_light {
        (
            Color::from_rgba8(226, 232, 240, 180),
            Color::from_rgba8(30, 41, 59, 236),
            Color::from_rgba8(3, 105, 161, 245),
            Color::from_rgba8(255, 255, 255, 118),
            Color::from_rgba8(241, 245, 249, 76),
            Color::from_rgba8(203, 213, 225, 165),
        )
    } else {
        (
            Color::from_rgba8(255, 255, 255, 28),
            Color::from_rgba8(226, 232, 240, 228),
            Color::from_rgba8(125, 211, 252, 248),
            Color::from_rgba8(255, 255, 255, 16),
            Color::from_rgba8(196, 214, 236, 8),
            Color::from_rgba8(148, 163, 184, 42),
        )
    };

    let track = row()
        .width(SLIDER_TRACK_W)
        .height(24.0)
        .align(Align::Center)
        .on_drag(WidgetId::raw(track_id), drag_tag)
        .child(
            row()
                .width(SLIDER_TRACK_W)
                .height(6.0)
                .radius(999.0)
                .bg(t_bg)
                .clip()
                .child(
                    Div::new()
                        .width(fill_w)
                        .height(6.0)
                        .radius(999.0)
                        .bg_gradient(fill_top, fill_bot),
                ),
        );

    row()
        .align(Align::Center)
        .gap(7.0)
        .height(40.0)
        .padding_xy(12.0, 0.0)
        .flex_shrink(0.0)
        .radius(999.0)
        .bg_gradient(c_top, c_bot)
        .border(1.0, c_bdr)
        .backdrop_glass(0.92)
        .liquid_lens(0.86)
        .specular_rim(0.88)
        .hover_sheen(0.76)
        .child(kit_icon(KitIcon::Sliders, 13.5, l_col))
        .child(Text::new(label).size(12.2).medium().color(l_col))
        .child(liquid_glass_icon_button(
            ctx,
            theme,
            WidgetId::raw(dec_id),
            dec_act,
            KitIcon::Minus,
            LiquidGlassVariant::Clear,
            LiquidGlassSize::Sm,
        ))
        .child(track)
        .child(liquid_glass_icon_button(
            ctx,
            theme,
            WidgetId::raw(inc_id),
            inc_act,
            KitIcon::Plus,
            LiquidGlassVariant::Clear,
            LiquidGlassSize::Sm,
        ))
        .child(Text::new(format!("{value:.2}x")).size(12.2).mono().color(v_col))
}
