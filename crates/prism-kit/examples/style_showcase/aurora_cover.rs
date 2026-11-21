//! 极光流彩专辑封面球体（随音频低音鼓点呼吸脉动的丝绸极光弧带与星核）

use prism_core::{col, Div, ShaderCanvas};
use prism_kit::AuroraMood;
use prism_math::{Color, LogicalPx, Point, Rect};

pub fn build_aurora_orb_cover(mood: AuroraMood, phase: f32, audio_pulse: f32) -> Div {
    let [c0, c1, c2] = mood.swatches();
    let beat = audio_pulse.clamp(0.0, 1.5);
    let art = ShaderCanvas::new(move |p| {
        let w = p.bounds_logical.width.0.max(40.0);
        let h = p.bounds_logical.height.0.max(40.0);
        let cx = w * 0.5;
        let cy = h * 0.5;
        let r_max = w.min(h) * 0.45;

        // 1. 多层极光光晕底座（随低音鼓点轻柔鼓胀提亮）
        let ox = (phase * 0.85).sin() * 14.0;
        let oy = (phase * 0.65).cos() * 12.0;
        let swell = beat * 8.0;
        p.fill_rounded_rect(
            Rect::<LogicalPx>::from_xywh(
                cx - 58.0 + ox - swell * 0.5,
                cy - 54.0 + oy - swell * 0.5,
                100.0 + swell,
                100.0 + swell,
            ),
            50.0 + swell * 0.5,
            c0.with_alpha((0.46 + beat * 0.14).clamp(0.0, 0.85)),
            c1.with_alpha(0.24),
        );
        p.fill_rounded_rect(
            Rect::<LogicalPx>::from_xywh(
                cx - 34.0 - ox * 0.75,
                cy - 28.0 - oy * 0.7,
                90.0 + swell * 0.6,
                90.0 + swell * 0.6,
            ),
            45.0 + swell * 0.3,
            c2.with_alpha((0.44 + beat * 0.12).clamp(0.0, 0.85)),
            c1.with_alpha(0.20),
        );

        // 2. 迷你动态丝绸极光弧带（双条交错，振幅与音频脉冲联动）
        let segs = 28usize;
        let ribbon_amp = 1.0 + beat * 0.28;
        for ribbon in 0..2usize {
            let mut prev = Point::new(LogicalPx(8.0), LogicalPx(cy));
            let base_y = if ribbon == 0 { cy + 8.0 } else { cy - 12.0 };
            let col_a = if ribbon == 0 { c0 } else { c1 };
            let col_b = if ribbon == 0 { c1 } else { c2 };
            for i in 0..=segs {
                let u = i as f32 / segs as f32;
                let x = 8.0 + (w - 16.0) * u;
                let wave = ((u * 5.2 + phase * (1.3 - 0.3 * ribbon as f32) + ribbon as f32 * 2.1)
                    .sin()
                    * (16.0 - ribbon as f32 * 4.0)
                    + (u * 9.0 - phase * 1.1).cos() * 5.0)
                    * ribbon_amp;
                let y = base_y - (u - 0.5) * 26.0 + wave;
                let cur = Point::new(LogicalPx(x), LogicalPx(y));
                if i > 0 {
                    let ca = col_a.lerp_linear(col_b, (i - 1) as f32 / segs as f32);
                    let cb = col_a.lerp_linear(col_b, u);
                    p.draw_gradient_line(prev, cur, 9.0, ca.with_alpha(0.26), cb.with_alpha(0.26));
                    p.draw_gradient_line(
                        prev,
                        cur,
                        2.6 + beat * 0.6,
                        ca.lerp_linear(Color::WHITE, 0.38),
                        cb.lerp_linear(Color::WHITE, 0.38),
                    );
                }
                prev = cur;
            }
        }

        // 3. 极光星轨细环
        let ring_segs = 36usize;
        for (ring, col, alpha) in [
            (0.92 + beat * 0.04, c0, 0.48_f32),
            (0.64 + beat * 0.03, Color::WHITE, 0.30),
        ] {
            let rad = r_max * ring;
            for i in 0..ring_segs {
                let a0 = (i as f32 / ring_segs as f32) * core::f32::consts::TAU + phase * 0.28;
                let a1 = ((i + 1) as f32 / ring_segs as f32) * core::f32::consts::TAU + phase * 0.28;
                p.draw_line(
                    Point::new(LogicalPx(cx + a0.cos() * rad), LogicalPx(cy + a0.sin() * rad)),
                    Point::new(LogicalPx(cx + a1.cos() * rad), LogicalPx(cy + a1.sin() * rad)),
                    1.15,
                    col.with_alpha(alpha),
                );
            }
        }

        // 4. 中心发光星核与 4 颗微星尘（随低音节拍爆亮脉冲）
        let halo_r = 18.0 + beat * 6.5;
        let core_r = 10.0 + beat * 2.2;
        p.fill_rounded_rect(
            Rect::<LogicalPx>::from_xywh(cx - halo_r, cy - halo_r, halo_r * 2.0, halo_r * 2.0),
            halo_r,
            c0.with_alpha((0.40 + beat * 0.24).clamp(0.0, 0.90)),
            c1.with_alpha(0.24),
        );
        p.fill_rounded_rect(
            Rect::<LogicalPx>::from_xywh(cx - core_r, cy - core_r, core_r * 2.0, core_r * 2.0),
            core_r,
            Color::WHITE,
            c0.lerp_linear(Color::WHITE, 0.55),
        );
        for &(sx, sy, sr) in &[
            (28.0_f32, 26.0_f32, 2.2_f32),
            (112.0, 34.0, 2.5),
            (34.0, 114.0, 2.0),
            (108.0, 106.0, 2.4),
        ] {
            let r = sr + beat * 0.7;
            p.fill_rounded_rect(
                Rect::<LogicalPx>::from_xywh(sx - r, sy - r, r * 2.0, r * 2.0),
                r,
                Color::WHITE.with_alpha(0.88),
                c0.with_alpha(0.78),
            );
        }
    })
    .height(142.0)
    .flex_grow(1.0);

    col()
        .width(142.0)
        .height(142.0)
        .radius(22.0)
        .bg_gradient(
            Color::from_rgba8(6, 12, 28, 224),
            Color::from_rgba8(10, 18, 38, 232),
        )
        .border(1.25, c0.lerp_linear(Color::WHITE, 0.4).with_alpha(0.56))
        .shadow(24.0, 10.0, c0.with_alpha(0.36))
        .clip()
        .child(art)
}
