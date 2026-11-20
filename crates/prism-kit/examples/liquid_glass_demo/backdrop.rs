//! 极简高级摄影棚底板生成器（专供 `liquid_glass_demo` 实验室，不改动 `prism-agent` 公共壁纸）
//!
//! - 深色模式：微冷深石板渐变（`#0B0F17 -> #121824`）+ 单道柔光雾面层次 + 极细暗调排版微点；
//! - 浅色模式：纯净美术馆银白台面（`#F4F6FA -> #E9EEF6`）+ 自然柔和顶光 + 极淡参考微点；
//! - 彻底克制不抢镜，让 7 波段彩虹色散、薄膜镀膜、液桥融合与冷凝水雾轨迹成为绝对视觉主角。

use std::sync::Arc;

pub const WP_W: u32 = 1440;
pub const WP_H: u32 = 900;

/// 生成极简摄影棚 32-bit BMP 底图字节流
pub fn generate_studio_backdrop_bmp(w: u32, h: u32, is_light: bool) -> Arc<[u8]> {
    let w = w.max(1);
    let h = h.max(1);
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

    let inv_w = 1.0 / w as f32;
    let inv_h = 1.0 / h as f32;
    let aspect = w as f32 / h as f32;

    for y in 0..h {
        let v = (y as f32 + 0.5) * inv_h;
        for x in 0..w {
            let u = (x as f32 + 0.5) * inv_w;
            let [r, g, b] = eval_studio_pixel(u, v, x as f32, y as f32, aspect, is_light);
            buf.push((b.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
            buf.push((g.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
            buf.push((r.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
            buf.push(255);
        }
    }
    Arc::from(buf)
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

#[inline]
fn smooth_falloff(dist: f32, radius: f32) -> f32 {
    let r = (dist / radius.max(1e-4)).clamp(0.0, 1.0);
    let inv = 1.0 - r * r;
    inv * inv
}

fn eval_studio_pixel(u: f32, v: f32, px: f32, py: f32, aspect: f32, is_light: bool) -> [f32; 3] {
    // 极细极克制的摄影台排版微点（54px 间距，1.0px 软点）+ 极淡单根居中参考暗线
    let gx = ((px + 27.0) % 54.0) - 27.0;
    let gy = ((py + 27.0) % 54.0) - 27.0;
    let dot_r = (gx * gx + gy * gy).sqrt();
    let micro_dot = (1.0 - (dot_r / 1.35).min(1.0)).powi(2);

    let h_axis = (1.0 - (((v - 0.34).abs() * 900.0) / 1.1).min(1.0)).powi(2);
    let v_axis = (1.0 - (((u - 0.50).abs() * 1440.0) / 1.1).min(1.0)).powi(2);
    let hairline = (h_axis + v_axis * 0.75).min(1.0);

    // 单道克制的顶棚柔光雾面层次（自然聚焦于上方展示舞台，绝无多余彩斑）
    let dx_key = (u - 0.48) * aspect * 0.68;
    let dy_key = (v - 0.14) * 1.15;
    let key_softbox = smooth_falloff((dx_key * dx_key + dy_key * dy_key).sqrt(), 0.78);

    // 轻柔的四角摄影棚自然暗角，增强画面纵深与高级感
    let cx = (u - 0.5) * 1.85;
    let cy = (v - 0.5) * 1.85;
    let vignette = ((cx * cx + cy * cy) * 0.28).clamp(0.0, 0.35);

    // 极轻度斜向雾面折光柔带（仅 3~5% 亮度差，绝不花哨）
    let diag_veil = (-((v - 0.32 + (u - 0.50) * 0.24) / 0.26).powi(2)).exp();

    if is_light {
        // 浅色美术馆暖白/银灰摄影台：#F4F6FA -> #E9EEF6
        let top_col = [244.0 / 255.0, 246.0 / 255.0, 250.0 / 255.0];
        let bot_col = [233.0 / 255.0, 238.0 / 255.0, 246.0 / 255.0];
        let mut col = lerp3(top_col, bot_col, (v * 0.78 + u * 0.22).clamp(0.0, 1.0));
        col = lerp3(col, [0.992, 0.996, 1.000], key_softbox * 0.42);
        col = lerp3(col, [0.965, 0.975, 0.992], diag_veil * 0.14);
        col = lerp3(col, [0.875, 0.900, 0.938], vignette * 0.48);
        col = lerp3(col, [0.64, 0.70, 0.79], micro_dot * 0.13);
        lerp3(col, [0.72, 0.77, 0.85], hairline * 0.09)
    } else {
        // 深色暗调高级石板/曜石微光：#0B0F17 -> #121824
        let top_col = [11.0 / 255.0, 15.0 / 255.0, 23.0 / 255.0];
        let bot_col = [18.0 / 255.0, 24.0 / 255.0, 36.0 / 255.0];
        let mut col = lerp3(top_col, bot_col, (v * 0.74 + u * 0.26).clamp(0.0, 1.0));
        col = lerp3(col, [0.115, 0.155, 0.228], key_softbox * 0.42);
        col = lerp3(col, [0.105, 0.140, 0.202], diag_veil * 0.16);
        col = lerp3(col, [0.025, 0.036, 0.058], vignette * 0.56);
        col = lerp3(col, [0.30, 0.39, 0.54], micro_dot * 0.12);
        lerp3(col, [0.24, 0.32, 0.46], hairline * 0.08)
    }
}
