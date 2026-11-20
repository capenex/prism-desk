//! 轻量零依赖光学极光 / 晨曦程序化底图生成器（`OnceLock<Arc<[u8]>>` 单次生成缓存复用）
//!
//! - 供 `StylePreset::LiquidCrystal`（「极光光追」深色 / 「晨曦光追」浅色）默认装配 2.5D 曲面微反光底图；
//! - 供 `liquid_glass_demo` 复用（开启 `with_calibration_grid = true` 输出 54px 折射校准参考网格）。

use std::sync::{Arc, OnceLock};

/// 「极光光追」内置光学底图稳定缓存键（供 D3D11 纹理缓存去重）
pub const LIQUID_AURORA_WALLPAPER_KEY: u64 = 0x5052_4C51_0001;
/// 「晨曦光追」内置光学底图稳定缓存键（供 D3D11 纹理缓存去重）
pub const LIQUID_DAYLIGHT_WALLPAPER_KEY: u64 = 0x5052_4C51_0002;

/// 预设内置光学流光底图默认缓存分辨率（16:10，连续平滑光带无硬边，约 2.3 MB）
pub const PRESET_OPTICAL_WP_W: u32 = 960;
pub const PRESET_OPTICAL_WP_H: u32 = 600;

static CACHED_AURORA_BMP: OnceLock<Arc<[u8]>> = OnceLock::new();
static CACHED_DAYLIGHT_BMP: OnceLock<Arc<[u8]>> = OnceLock::new();

/// 获取缓存的「液态光追」内置光学极光/晨曦 32-bit BMP 底图（只生成一次，后续 `O(1)` 零拷贝复用）
pub fn cached_liquid_backdrop_bmp(is_light: bool) -> (u64, Arc<[u8]>) {
    if is_light {
        let bmp = CACHED_DAYLIGHT_BMP.get_or_init(|| {
            generate_optical_wallpaper_bmp(PRESET_OPTICAL_WP_W, PRESET_OPTICAL_WP_H, true, false)
        });
        (LIQUID_DAYLIGHT_WALLPAPER_KEY, Arc::clone(bmp))
    } else {
        let bmp = CACHED_AURORA_BMP.get_or_init(|| {
            generate_optical_wallpaper_bmp(PRESET_OPTICAL_WP_W, PRESET_OPTICAL_WP_H, false, false)
        });
        (LIQUID_AURORA_WALLPAPER_KEY, Arc::clone(bmp))
    }
}

/// 生成含丝绸极光光带与光学环的 32-bit BMP 字节流
///
/// - `with_calibration_grid = false`：面向专业工具预设的纯净丝绸光学流光底图（0 干扰网格）；
/// - `with_calibration_grid = true`：附带 54px 参考网格与高频折射条纹，供光学折射实验室使用。
pub fn generate_optical_wallpaper_bmp(
    w: u32,
    h: u32,
    is_light: bool,
    with_calibration_grid: bool,
) -> Arc<[u8]> {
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
            let [r, g, b] = eval_pixel(
                u,
                v,
                x as f32,
                y as f32,
                aspect,
                is_light,
                with_calibration_grid,
            );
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

fn eval_pixel(
    u: f32,
    v: f32,
    px: f32,
    py: f32,
    aspect: f32,
    is_light: bool,
    with_grid: bool,
) -> [f32; 3] {
    let diag_a = (v - 0.26) + (u - 0.42) * 0.38 + (u * 4.8).sin() * 0.050;
    let diag_b = (v - 0.60) - (u - 0.50) * 0.34 + (u * 4.2 + 1.5).cos() * 0.056;
    let diag_c = (v - 0.80) + (u - 0.28) * 0.28 - (u * 5.6 + 0.5).sin() * 0.036;

    let (grid, stripe) = if with_grid {
        let gx = ((px % 54.0) - 27.0).abs();
        let gy = ((py % 54.0) - 27.0).abs();
        let g = ((1.0 - (gx / 1.25).min(1.0)).max(1.0 - (gy / 1.25).min(1.0))).powi(2);
        let stripe_phase = ((px * 0.54 + py * 0.84) % 148.0) - 74.0;
        (g, smooth_band(stripe_phase, 3.2))
    } else {
        (0.0, 0.0)
    };

    let rad = (((u - 0.66) * aspect).powi(2) + (v - 0.52).powi(2)).sqrt();
    let ring = if with_grid {
        smooth_band(rad - 0.27, 0.0068) + smooth_band(rad - 0.42, 0.0056) * 0.78
    } else {
        smooth_band(rad - 0.29, 0.022) * 0.28 + smooth_band(rad - 0.46, 0.026) * 0.22
    };

    if is_light {
        let mut col = lerp3(
            [0.92, 0.96, 1.00],
            [0.96, 0.92, 0.99],
            (u * 0.60 + v * 0.40).clamp(0.0, 1.0),
        );
        col = lerp3(col, [0.87, 0.95, 0.99], smooth_band(v - 0.86, 0.38) * 0.62);
        let core_scale = if with_grid { 1.0 } else { 0.62 };
        col = lerp3(col, [0.16, 0.68, 0.98], smooth_band(diag_a, 0.16) * 0.50);
        col = lerp3(col, [0.04, 0.50, 0.94], smooth_band(diag_a, 0.032) * 0.56 * core_scale);
        col = lerp3(col, [0.94, 0.42, 0.72], smooth_band(diag_b, 0.17) * 0.44);
        col = lerp3(col, [0.86, 0.24, 0.58], smooth_band(diag_b, 0.034) * 0.48 * core_scale);
        col = lerp3(col, [0.98, 0.62, 0.26], smooth_band(diag_c, 0.15) * 0.40);
        col = lerp3(col, [0.08, 0.76, 0.66], smooth_band(diag_c, 0.030) * 0.48 * core_scale);
        if with_grid {
            col = lerp3(col, [0.22, 0.38, 0.68], grid * 0.20);
            col = lerp3(col, [0.08, 0.46, 0.90], stripe * 0.26);
        }
        lerp3(col, [0.88, 0.28, 0.62], ring.min(1.0) * 0.34)
    } else {
        let mut col = lerp3(
            [0.028, 0.048, 0.122],
            [0.056, 0.032, 0.142],
            (u * 0.55 + v * 0.45).clamp(0.0, 1.0),
        );
        let core_scale = if with_grid { 1.0 } else { 0.76 };
        let (ra, rac) = (smooth_band(diag_a, 0.16), smooth_band(diag_a, 0.028) * core_scale);
        let (rb, rbc) = (smooth_band(diag_b - 0.05, 0.16), smooth_band(diag_b - 0.05, 0.028) * core_scale);
        let (rc, rcc) = (smooth_band(diag_c, 0.15), smooth_band(diag_c, 0.026) * core_scale);
        col = [
            col[0] + ra * 0.04 + rac * 0.12 + rb * 0.36 + rbc * 0.15 + rc * 0.40 + rcc * 0.16,
            col[1] + ra * 0.44 + rac * 0.24 + rb * 0.10 + rbc * 0.06 + rc * 0.20 + rcc * 0.28,
            col[2] + ra * 0.70 + rac * 0.28 + rb * 0.54 + rbc * 0.18 + rc * 0.16 + rcc * 0.24,
        ];
        if with_grid {
            col = lerp3(col, [0.46, 0.80, 1.00], grid * 0.23);
        }
        [
            (col[0] + stripe * 0.12 + ring * 0.18).min(0.76),
            (col[1] + stripe * 0.32 + ring * 0.30).min(0.78),
            (col[2] + stripe * 0.46 + ring * 0.40).min(0.86),
        ]
    }
}
