//! 内存程序化光学丝绸极光壁纸生成器（0 外部文件依赖，兼顾深色极光与浅色晨曦双主题）

use std::sync::Arc;

pub const WP_W: u32 = 1440;
pub const WP_H: u32 = 900;

/// 生成含丝绸极光光带、清晰参考网格与光学折射线环的 32-bit BMP 字节流
pub fn generate_optical_wallpaper_bmp(w: u32, h: u32, is_light: bool) -> Arc<[u8]> {
    let pixel_bytes = (w as usize) * (h as usize) * 4;
    let mut buf = Vec::with_capacity(54 + pixel_bytes);
    buf.extend_from_slice(b"BM");
    buf.extend_from_slice(&((54 + pixel_bytes) as u32).to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&54u32.to_le_bytes());
    buf.extend_from_slice(&40u32.to_le_bytes());
    buf.extend_from_slice(&(w as i32).to_le_bytes());
    buf.extend_from_slice(&(-(h as i32)).to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes());
    buf.extend_from_slice(&32u16.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&(pixel_bytes as u32).to_le_bytes());
    buf.extend_from_slice(&[0u8; 16]);

    let inv_w = 1.0 / w.max(1) as f32;
    let inv_h = 1.0 / h.max(1) as f32;
    let aspect = w as f32 / h.max(1) as f32;

    for y in 0..h {
        let v = (y as f32 + 0.5) * inv_h;
        for x in 0..w {
            let u = (x as f32 + 0.5) * inv_w;
            let [r, g, b] = eval_pixel(u, v, x as f32, y as f32, aspect, is_light);
            buf.push((b.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
            buf.push((g.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
            buf.push((r.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
            buf.push(255);
        }
    }
    Arc::from(buf)
}

#[inline]
fn smooth_band(dist: f32, half_w: f32) -> f32 {
    let t = (1.0 - (dist.abs() / half_w)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn eval_pixel(u: f32, v: f32, px: f32, py: f32, aspect: f32, is_light: bool) -> [f32; 3] {
    let diag_a = (v - 0.26) + (u - 0.42) * 0.38 + (u * 4.8).sin() * 0.050;
    let diag_b = (v - 0.60) - (u - 0.50) * 0.34 + (u * 4.2 + 1.5).cos() * 0.056;
    let diag_c = (v - 0.80) + (u - 0.28) * 0.28 - (u * 5.6 + 0.5).sin() * 0.036;

    // 54px 参考网格：透过水滴与液态按钮边缘发生真实凸透镜弯曲
    let gx = ((px % 54.0) - 27.0).abs();
    let gy = ((py % 54.0) - 27.0).abs();
    let grid = ((1.0 - (gx / 1.25).min(1.0)).max(1.0 - (gy / 1.25).min(1.0))).powi(2);

    // 丝绸折射光带（148px 周期，让流动法线波动在按钮内一眼可见）
    let stripe_phase = ((px * 0.54 + py * 0.84) % 148.0) - 74.0;
    let stripe = smooth_band(stripe_phase, 3.2);

    // 同心光学环
    let rad = (((u - 0.66) * aspect).powi(2) + (v - 0.52).powi(2)).sqrt();
    let ring = smooth_band(rad - 0.27, 0.0068) + smooth_band(rad - 0.42, 0.0056) * 0.78;

    if is_light {
        let mut col = lerp3([0.92, 0.96, 1.00], [0.96, 0.92, 0.99], (u * 0.60 + v * 0.40).clamp(0.0, 1.0));
        col = lerp3(col, [0.87, 0.95, 0.99], smooth_band(v - 0.86, 0.38) * 0.62);
        col = lerp3(col, [0.16, 0.68, 0.98], smooth_band(diag_a, 0.14) * 0.54);
        col = lerp3(col, [0.04, 0.50, 0.94], smooth_band(diag_a, 0.026) * 0.66);
        col = lerp3(col, [0.94, 0.42, 0.72], smooth_band(diag_b, 0.15) * 0.50);
        col = lerp3(col, [0.86, 0.24, 0.58], smooth_band(diag_b, 0.028) * 0.58);
        col = lerp3(col, [0.98, 0.62, 0.26], smooth_band(diag_c, 0.13) * 0.46);
        col = lerp3(col, [0.08, 0.76, 0.66], smooth_band(diag_c, 0.024) * 0.56);
        col = lerp3(col, [0.22, 0.38, 0.68], grid * 0.20);
        col = lerp3(col, [0.08, 0.46, 0.90], stripe * 0.26);
        lerp3(col, [0.88, 0.28, 0.62], ring.min(1.0) * 0.36)
    } else {
        let mut col = lerp3([0.028, 0.048, 0.122], [0.056, 0.032, 0.142], (u * 0.55 + v * 0.45).clamp(0.0, 1.0));
        let (ra, rac) = (smooth_band(diag_a, 0.15), smooth_band(diag_a, 0.024));
        let (rb, rbc) = (smooth_band(diag_b - 0.05, 0.15), smooth_band(diag_b - 0.05, 0.024));
        let (rc, rcc) = (smooth_band(diag_c, 0.14), smooth_band(diag_c, 0.022));
        col = [
            col[0] + ra * 0.04 + rac * 0.12 + rb * 0.38 + rbc * 0.16 + rc * 0.44 + rcc * 0.18,
            col[1] + ra * 0.46 + rac * 0.26 + rb * 0.10 + rbc * 0.06 + rc * 0.22 + rcc * 0.32,
            col[2] + ra * 0.72 + rac * 0.30 + rb * 0.56 + rbc * 0.20 + rc * 0.16 + rcc * 0.26,
        ];
        col = lerp3(col, [0.46, 0.80, 1.00], grid * 0.23);
        [
            (col[0] + stripe * 0.12 + ring * 0.18).min(0.78),
            (col[1] + stripe * 0.32 + ring * 0.32).min(0.80),
            (col[2] + stripe * 0.46 + ring * 0.42).min(0.88),
        ]
    }
}
