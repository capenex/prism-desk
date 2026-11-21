//! 极光流彩（Aurora Beam + 物理电离控件）组件级原生 GPU 特效控件库
//!
//! 全部控件本体直接挂载 `WidgetFxMode::AuroraBeam(...)` 与 `ShaderCanvas` 纯 SDF 原语
//! （0 额外 DrawCall / 0 字形图集冲刷），提供旋转色差极光浮卡、地磁刻度星芒滑块、
//! 磁重联相变开关与等离子体呼吸自发光大数字。

use crate::aurora::AuroraMood;
use prism_core::{
    col, row, Align, Div, Justify, ShaderCanvas, Text, UiContext, WidgetFxMode, WidgetId,
};
use prism_math::{Color, Edges, LogicalPx, Point, Rect, SpringConfig};

#[inline]
const fn aurora_w_subkey(id: WidgetId, channel: u64) -> WidgetId {
    let mixed = id.0.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    WidgetId::raw(mixed ^ (channel << 48))
}

#[inline]
fn storm_magenta(mood: AuroraMood) -> Color {
    match mood {
        AuroraMood::MidnightAurora => Color::from_rgba8(245, 42, 162, 255),
        AuroraMood::DeepOcean => Color::from_rgba8(184, 62, 255, 255),
        AuroraMood::SunsetGlow => Color::from_rgba8(255, 68, 128, 255),
    }
}

/// 带色差菲涅尔极光绕边、光标磁暴电弧与倒角 SSLR 反射的清透磨砂浮卡
pub fn aurora_beam_card(mood: AuroraMood, radius: f32, beam_strength: f32) -> Div {
    let [c0, c1, _] = mood.swatches();
    let (top, bot) = match mood {
        AuroraMood::MidnightAurora => (
            Color::from_rgba8(7, 13, 28, 108),
            Color::from_rgba8(4, 9, 22, 136),
        ),
        AuroraMood::DeepOcean => (
            Color::from_rgba8(5, 14, 30, 108),
            Color::from_rgba8(3, 9, 22, 136),
        ),
        AuroraMood::SunsetGlow => (
            Color::from_rgba8(18, 9, 30, 110),
            Color::from_rgba8(11, 6, 20, 138),
        ),
    };
    let rim_col = c0.lerp_linear(c1, 0.25).with_alpha(0.56);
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
        .shadow(28.0, 12.0, Color::from_rgba8(2, 4, 14, 145))
        .backdrop_glass(0.86)
        .specular_rim(0.95)
        .hover_sheen(0.45)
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

/// 地磁刻度星芒滑块（极细地磁纬度刻度线 + 极光渐进能量条 + 双层偏振十字星芒指针）
pub fn aurora_geomagnetic_slider(
    ctx: &mut UiContext,
    id: WidgetId,
    drag_tag: u32,
    kp_norm: f32,
    mood: AuroraMood,
    width_px: f32,
    phase: f32,
) -> Div {
    let v = if kp_norm.is_finite() {
        kp_norm.clamp(0.0, 1.0)
    } else {
        0.35
    };
    let w = if width_px.is_finite() {
        width_px.clamp(120.0, 440.0)
    } else {
        228.0
    };
    let active = ctx.hovered_widget == Some(id) || ctx.captured_widget == Some(id);
    let glow_s = ctx
        .spring_value(
            aurora_w_subkey(id, 3),
            if active { 1.0 } else { 0.0 },
            SpringConfig::MICRO_HOVER,
        )
        .clamp(0.0, 1.0);

    let [c0, c1, _] = mood.swatches();
    let c_mag = storm_magenta(mood);
    let h = 30.0_f32;

    let canvas = ShaderCanvas::new(move |p| {
        let bw = p.bounds_logical.width.0.max(60.0);
        let bh = p.bounds_logical.height.0.max(24.0);
        let pad_x = 12.0_f32;
        let span = (bw - pad_x * 2.0).max(24.0);
        let mid_y = bh * 0.54;
        let thumb_x = pad_x + span * v;

        // 1. 底层极细地磁纬度刻度线（Kp 2 ~ Kp 9 共 8 个主刻度 + 中间微刻度）
        let total_ticks = 21usize;
        for i in 0..=total_ticks {
            let u = i as f32 / total_ticks as f32;
            let x = pad_x + span * u;
            let is_major = i % 3 == 0;
            let lit = u <= v + 0.015;
            let tick_h = if is_major { 6.5 } else { 3.2 };
            let tick_col = if lit {
                let c_u = if u < 0.55 {
                    c0.lerp_linear(c1, u / 0.55)
                } else {
                    c1.lerp_linear(c_mag, (u - 0.55) / 0.45)
                };
                c_u.with_alpha(if is_major { 0.88 } else { 0.52 })
            } else {
                Color::from_rgba8(206, 224, 250, if is_major { 92 } else { 44 })
            };
            p.draw_line(
                Point::new(LogicalPx(x), LogicalPx(mid_y - 9.0 - tick_h * 0.5)),
                Point::new(LogicalPx(x), LogicalPx(mid_y - 9.0 + tick_h * 0.5)),
                if is_major { 1.15 } else { 0.85 },
                tick_col,
            );
        }

        // 2. 轨道底槽（深空磁力线基轨）
        p.fill_rounded_rect(
            Rect::<LogicalPx>::from_xywh(pad_x, mid_y - 2.0, span, 4.0),
            2.0,
            Color::from_rgba8(180, 210, 255, 42),
            Color::from_rgba8(140, 180, 240, 28),
        );

        // 3. 极光渐进能量条（低 Kp 翡翠青 -> 中 Kp 电光蓝 -> 高 Kp 紫红磁暴！）
        let segs = 12usize;
        let fill_span = (thumb_x - pad_x).max(0.0);
        if fill_span > 1.0 {
            let mut prev = Point::new(LogicalPx(pad_x), LogicalPx(mid_y));
            let mut prev_c = c0;
            for s in 1..=segs {
                let frac_s = s as f32 / segs as f32;
                let u_val = frac_s * v;
                let cur_x = pad_x + fill_span * frac_s;
                let cur = Point::new(LogicalPx(cur_x), LogicalPx(mid_y));
                let cur_c = if u_val < 0.55 {
                    c0.lerp_linear(c1, u_val / 0.55)
                } else {
                    c1.lerp_linear(c_mag, (u_val - 0.55) / 0.45)
                };
                // 外层柔光能带 + 锐利亮芯
                p.draw_gradient_line(prev, cur, 9.5, prev_c.with_alpha(0.24), cur_c.with_alpha(0.24));
                p.draw_gradient_line(prev, cur, 4.2, prev_c.with_alpha(0.92), cur_c.with_alpha(0.92));
                p.draw_gradient_line(
                    prev,
                    cur,
                    1.6,
                    prev_c.lerp_linear(Color::WHITE, 0.42),
                    cur_c.lerp_linear(Color::WHITE, 0.42),
                );
                prev = cur;
                prev_c = cur_c;
            }
        }

        // 4. 双层偏振十字星芒指针（外层星云柔晕 + 正交长星芒 + 45° 偏振次星芒 + 锐利亮芯）
        let star_col = if v < 0.55 {
            c0.lerp_linear(c1, v / 0.55)
        } else {
            c1.lerp_linear(c_mag, (v - 0.55) / 0.45)
        };
        let pulse = 0.92 + 0.08 * (phase * 3.4).sin();
        let scale = (1.0 + 0.16 * glow_s) * pulse;

        // 外层发光星晕
        for &(rad, alpha) in &[(13.5_f32, 0.22_f32), (8.2, 0.48)] {
            let rr = rad * scale;
            p.fill_rounded_rect(
                Rect::<LogicalPx>::from_xywh(thumb_x - rr, mid_y - rr, rr * 2.0, rr * 2.0),
                rr,
                star_col.with_alpha(alpha),
                c_mag.lerp_linear(star_col, 0.5).with_alpha(alpha * 0.7),
            );
        }

        // 第一层：正交偏振主十字星芒（横向宽展 + 纵向挺拔）
        let arm_h = 11.5 * scale;
        let arm_v = 10.5 * scale;
        let core_w = Color::WHITE;
        p.draw_gradient_line(
            Point::new(LogicalPx(thumb_x - arm_h), LogicalPx(mid_y)),
            Point::new(LogicalPx(thumb_x + arm_h), LogicalPx(mid_y)),
            2.2,
            star_col.with_alpha(0.15),
            star_col.with_alpha(0.15),
        );
        p.draw_gradient_line(
            Point::new(LogicalPx(thumb_x - arm_h * 0.85), LogicalPx(mid_y)),
            Point::new(LogicalPx(thumb_x), LogicalPx(mid_y)),
            1.6,
            star_col.with_alpha(0.35),
            core_w,
        );
        p.draw_gradient_line(
            Point::new(LogicalPx(thumb_x), LogicalPx(mid_y)),
            Point::new(LogicalPx(thumb_x + arm_h * 0.85), LogicalPx(mid_y)),
            1.6,
            core_w,
            star_col.with_alpha(0.35),
        );
        p.draw_gradient_line(
            Point::new(LogicalPx(thumb_x), LogicalPx(mid_y - arm_v * 0.9)),
            Point::new(LogicalPx(thumb_x), LogicalPx(mid_y)),
            1.6,
            star_col.with_alpha(0.35),
            core_w,
        );
        p.draw_gradient_line(
            Point::new(LogicalPx(thumb_x), LogicalPx(mid_y)),
            Point::new(LogicalPx(thumb_x), LogicalPx(mid_y + arm_v * 0.9)),
            1.6,
            core_w,
            star_col.with_alpha(0.35),
        );

        // 第二层：45° 偏振斜向微星芒（营造双层偏振光学晶体质感）
        let diag = 5.8 * scale;
        for &(dx, dy) in &[(-diag, -diag), (diag, -diag), (-diag, diag), (diag, diag)] {
            p.draw_gradient_line(
                Point::new(LogicalPx(thumb_x), LogicalPx(mid_y)),
                Point::new(LogicalPx(thumb_x + dx), LogicalPx(mid_y + dy)),
                1.15,
                core_w.with_alpha(0.92),
                c_mag.lerp_linear(star_col, 0.5).with_alpha(0.18),
            );
        }

        // 锐利白炽星核
        p.fill_rounded_rect(
            Rect::<LogicalPx>::from_xywh(thumb_x - 3.2, mid_y - 3.2, 6.4, 6.4),
            3.2,
            Color::WHITE,
            star_col.lerp_linear(Color::WHITE, 0.65),
        );
    })
    .height(h)
    .flex_grow(1.0);

    row()
        .width(w)
        .height(h)
        .align(Align::Center)
        .on_drag(id, drag_tag)
        .child(canvas)
}

/// 磁重联相变开关（切换脉冲 `reconn_t` 0..1 期间：两侧光斑向中央挤压重联，炸出青紫色能量环再锁定！）
pub fn aurora_reconnection_switch(
    ctx: &mut UiContext,
    id: WidgetId,
    action_tag: u32,
    checked: bool,
    reconn_t: f32,
    mood: AuroraMood,
) -> Div {
    let hovered = ctx.hovered_widget == Some(id);
    let slide = ctx
        .spring_value(
            aurora_w_subkey(id, 5),
            if checked { 1.0 } else { 0.0 },
            SpringConfig::default(),
        )
        .clamp(0.0, 1.0);
    let rt = if reconn_t.is_finite() {
        reconn_t.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let [c0, c1, _] = mood.swatches();
    let c_mag = storm_magenta(mood);

    let track_top = Color::from_rgba8(10, 18, 36, 192).lerp_linear(c0.with_alpha(0.36), slide);
    let track_bot = Color::from_rgba8(6, 11, 24, 212).lerp_linear(c1.with_alpha(0.42), slide);
    let track_border = Color::from_rgba8(255, 255, 255, if hovered { 112 } else { 62 })
        .lerp_linear(c0.lerp_linear(Color::WHITE, 0.35).with_alpha(0.95), slide);

    let beam_s = if rt > 0.01 && rt < 0.99 {
        1.0
    } else if checked {
        0.92
    } else if hovered {
        0.62
    } else {
        0.34
    };

    let canvas = ShaderCanvas::new(move |p| {
        let bw = p.bounds_logical.width.0.max(40.0);
        let bh = p.bounds_logical.height.0.max(20.0);
        let cx = bw * 0.5;
        let cy = bh * 0.5;
        let left_x = 12.0_f32;
        let right_x = (bw - 12.0).max(left_x + 4.0);
        let knob_x = left_x + (right_x - left_x) * slide;

        // 激活态内部极光等离子体通量线
        if slide > 0.05 {
            p.draw_gradient_line(
                Point::new(LogicalPx(left_x - 2.0), LogicalPx(cy)),
                Point::new(LogicalPx(knob_x), LogicalPx(cy)),
                5.5,
                c0.with_alpha(0.30 * slide),
                c1.with_alpha(0.55 * slide),
            );
            p.draw_gradient_line(
                Point::new(LogicalPx(left_x), LogicalPx(cy)),
                Point::new(LogicalPx(knob_x), LogicalPx(cy)),
                1.8,
                c0.lerp_linear(Color::WHITE, 0.4).with_alpha(0.85 * slide),
                Color::WHITE.with_alpha(0.9 * slide),
            );
        }

        // 磁重联相变动画（reconn_t in 0.01..0.99）：
        if rt > 0.005 && rt < 0.995 {
            // 阶段 1 (0..0.42)：左右两团磁通光斑向滑轨中央高速挤压！
            if rt < 0.46 {
                let pinch = (rt / 0.42).clamp(0.0, 1.0);
                let ease = pinch * pinch * (3.0 - 2.0 * pinch);
                let lx = left_x + (cx - left_x) * ease;
                let rx = right_x - (right_x - cx) * ease;
                let fade = 1.0 - ((rt - 0.36) / 0.10).clamp(0.0, 1.0);
                let r_blob = 5.8 + 2.2 * ease;
                p.fill_rounded_rect(
                    Rect::<LogicalPx>::from_xywh(lx - r_blob, cy - r_blob, r_blob * 2.0, r_blob * 2.0),
                    r_blob,
                    c0.with_alpha(0.85 * fade),
                    Color::WHITE.with_alpha(0.65 * fade),
                );
                p.fill_rounded_rect(
                    Rect::<LogicalPx>::from_xywh(rx - r_blob, cy - r_blob, r_blob * 2.0, r_blob * 2.0),
                    r_blob,
                    c_mag.with_alpha(0.85 * fade),
                    Color::WHITE.with_alpha(0.65 * fade),
                );
            }

            // 阶段 2 (0.30..1.0)：中央磁重联炸出一圈青紫色高能冲击波能量环！
            if rt >= 0.28 {
                let burst = ((rt - 0.28) / 0.72).clamp(0.0, 1.0);
                let ease_out = 1.0 - (1.0 - burst).powi(3);
                let ring_r = 2.5 + ease_out * 21.0;
                let fade = (1.0 - burst).powi(2);
                let segs = 24usize;
                for i in 0..segs {
                    let a0 = (i as f32 / segs as f32) * core::f32::consts::TAU;
                    let a1 = ((i + 1) as f32 / segs as f32) * core::f32::consts::TAU;
                    let mix = 0.5 + 0.5 * a0.sin();
                    let col = c0.lerp_linear(c_mag, mix);
                    let p0 = Point::new(LogicalPx(cx + a0.cos() * ring_r), LogicalPx(cy + a0.sin() * ring_r));
                    let p1 = Point::new(LogicalPx(cx + a1.cos() * ring_r), LogicalPx(cy + a1.sin() * ring_r));
                    p.draw_line(p0, p1, 3.4 * fade + 1.0, col.with_alpha(0.45 * fade));
                    p.draw_line(p0, p1, 1.4, col.lerp_linear(Color::WHITE, 0.55).with_alpha(0.95 * fade));
                }
                // 重联中心白炽闪光点
                let flash = (1.0 - (burst * 2.4).clamp(0.0, 1.0)).powi(2);
                if flash > 0.02 {
                    let fr = 6.5 * flash;
                    p.fill_rounded_rect(
                        Rect::<LogicalPx>::from_xywh(cx - fr, cy - fr, fr * 2.0, fr * 2.0),
                        fr,
                        Color::WHITE.with_alpha(0.95 * flash),
                        c0.with_alpha(0.65 * flash),
                    );
                }
            }
        }

        // 锁定态发光等离子体圆珠拖把
        let halo_r = if checked { 10.5 } else { 8.5 };
        let core_r = 7.6_f32;
        p.fill_rounded_rect(
            Rect::<LogicalPx>::from_xywh(knob_x - halo_r, cy - halo_r, halo_r * 2.0, halo_r * 2.0),
            halo_r,
            c0.with_alpha(if checked { 0.45 } else { 0.18 }),
            c_mag.with_alpha(if checked { 0.24 } else { 0.08 }),
        );
        p.fill_rounded_rect(
            Rect::<LogicalPx>::from_xywh(knob_x - core_r, cy - core_r, core_r * 2.0, core_r * 2.0),
            core_r,
            Color::WHITE,
            c0.lerp_linear(Color::WHITE, 0.68),
        );
        p.fill_rounded_rect(
            Rect::<LogicalPx>::from_xywh(knob_x - 2.6, cy - 2.6, 5.2, 5.2),
            2.6,
            if checked { c0 } else { Color::from_rgba8(148, 174, 210, 220) },
            if checked { c1 } else { Color::from_rgba8(120, 145, 185, 220) },
        );
    })
    .height(24.0)
    .flex_grow(1.0);

    row()
        .align(Align::Center)
        .width(48.0)
        .height(24.0)
        .radius(999.0)
        .bg_gradient(track_top, track_bot)
        .border(1.0, track_border)
        .shadow(
            if checked { 14.0 } else { 8.0 },
            2.0,
            if checked {
                c0.with_alpha(0.46)
            } else {
                Color::from_rgba8(0, 0, 0, 72)
            },
        )
        .backdrop_glass(if checked { 0.34 } else { 0.65 })
        .widget_fx(WidgetFxMode::AuroraBeam(beam_s))
        .on_click(id, action_tag)
        .clip()
        .child(canvas)
}

/// 等离子体呼吸自发光大数字（纯 SDF 大气辉光呼吸层 + 稳定字重零图集冲刷）
pub fn aurora_plasma_readout(
    text: impl Into<String>,
    mood: AuroraMood,
    phase: f32,
    kp_norm: f32,
) -> Div {
    let [c0, c1, _] = mood.swatches();
    let c_mag = storm_magenta(mood);
    let kp = if kp_norm.is_finite() {
        kp_norm.clamp(0.0, 1.0)
    } else {
        0.35
    };
    let breath = 0.5 + 0.5 * (phase * (2.1 + kp * 1.4)).sin();
    let glow_a = 0.12 + 0.14 * breath + 0.10 * kp;
    let rim_a = 0.26 + 0.24 * breath + 0.16 * kp;
    let tint = c0.lerp_linear(c_mag, kp * 0.45);
    let text_col = Color::WHITE.lerp_linear(c0.lerp_linear(Color::WHITE, 0.78), 0.18 + 0.16 * breath);

    row()
        .align(Align::Center)
        .justify(Justify::SpaceBetween)
        .padding_xy(14.0, 6.0)
        .radius(16.0)
        .bg_gradient(tint.with_alpha(glow_a), c1.with_alpha(glow_a * 0.55))
        .border(1.0, tint.lerp_linear(Color::WHITE, 0.35).with_alpha(rim_a))
        .shadow(22.0 + 10.0 * breath, 0.0, tint.with_alpha(0.32 + 0.22 * breath))
        .child(Text::new(text).mono().size(48.0).color(text_col))
        .child(
            col()
                .align(Align::End)
                .gap(3.0)
                .child(
                    Div::new()
                        .width(34.0)
                        .height(3.0)
                        .radius(999.0)
                        .bg_gradient(c0.with_alpha(0.85), c_mag.with_alpha(0.45 + 0.45 * kp))
                        .shadow(8.0, 0.0, c0.with_alpha(0.65)),
                )
                .child(
                    Text::new(format!("Kp {:.1}", 2.0 + kp * 7.0))
                        .mono()
                        .size(11.5)
                        .semibold()
                        .color(tint.lerp_linear(Color::WHITE, 0.45)),
                ),
        )
}
