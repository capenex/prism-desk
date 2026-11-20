//! 轻量零依赖光学极光 / 晨曦 & 极简石板 / 画廊程序化底图生成器（`OnceLock<Arc<[u8]>>` 单次生成缓存复用）
//!
//! - 供 `StylePreset::LiquidCrystal` 四套预设默认装配 2.5D 曲面微反光底图：
//!   - `Aurora` / `Daylight`：丝绸极光 / 晨曦光学流光；
//!   - `ObsidianSlate` / `GalleryWhite`：极简深石板（`#0B0F17 -> #121824`）/ 纯净画廊白（`#F4F6FA -> #E9EEF6`）；
//! - 供 `liquid_glass_demo` 实验室直接复用同一公共函数，保持单一真源。

use std::sync::{Arc, OnceLock};

/// 「极光光追」内置光学底图稳定缓存键（供 D3D11 纹理缓存去重）
pub const LIQUID_AURORA_WALLPAPER_KEY: u64 = 0x5052_4C51_0001;
/// 「晨曦光追」内置光学底图稳定缓存键（供 D3D11 纹理缓存去重）
pub const LIQUID_DAYLIGHT_WALLPAPER_KEY: u64 = 0x5052_4C51_0002;
/// 「曜石石板」内置极简深石板底图稳定缓存键
pub const LIQUID_SLATE_WALLPAPER_KEY: u64 = 0x5052_4C51_0003;
/// 「画廊白璃」内置纯净画廊白底图稳定缓存键
pub const LIQUID_GALLERY_WALLPAPER_KEY: u64 = 0x5052_4C51_0004;

/// 预设内置光学流光底图默认缓存分辨率（16:10，连续平滑光带无硬边，约 2.3 MB）
pub const PRESET_OPTICAL_WP_W: u32 = 960;
pub const PRESET_OPTICAL_WP_H: u32 = 600;

static CACHED_AURORA_BMP: OnceLock<Arc<[u8]>> = OnceLock::new();
static CACHED_DAYLIGHT_BMP: OnceLock<Arc<[u8]>> = OnceLock::new();
static CACHED_SLATE_BMP: OnceLock<Arc<[u8]>> = OnceLock::new();
static CACHED_GALLERY_BMP: OnceLock<Arc<[u8]>> = OnceLock::new();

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

/// 获取缓存的「曜石石板 / 画廊白璃」极简摄影棚 32-bit BMP 底图（`dark = true` 为深石板，`false` 为画廊白）
pub fn cached_gallery_backdrop_bmp(dark: bool) -> (u64, Arc<[u8]>) {
    if dark {
        let bmp = CACHED_SLATE_BMP.get_or_init(|| generate_gallery_wallpaper_bmp(true));
        (LIQUID_SLATE_WALLPAPER_KEY, Arc::clone(bmp))
    } else {
        let bmp = CACHED_GALLERY_BMP.get_or_init(|| generate_gallery_wallpaper_bmp(false));
        (LIQUID_GALLERY_WALLPAPER_KEY, Arc::clone(bmp))
    }
}

/// 生成默认预设分辨率的极简石板/画廊 32-bit BMP 底图（`dark = true` 为 `#0B0F17 -> #121824`，`false` 为 `#F4F6FA -> #E9EEF6`）
pub fn generate_gallery_wallpaper_bmp(dark: bool) -> Arc<[u8]> {
    generate_gallery_wallpaper_bmp_sized(PRESET_OPTICAL_WP_W, PRESET_OPTICAL_WP_H, dark)
}

/// 生成指定尺寸的极简深石板/纯净画廊白 32-bit BMP 底图（供预设缓存与 `liquid_glass_demo` 实验室复用）
pub fn generate_gallery_wallpaper_bmp_sized(w: u32, h: u32, dark: bool) -> Arc<[u8]> {
    let wf = w.max(1) as f32;
    let hf = h.max(1) as f32;
    encode_bmp32(w, h, |u, v, px, py, aspect| {
        eval_gallery_pixel(u, v, px, py, wf, hf, aspect, dark)
    })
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
    encode_bmp32(w, h, |u, v, px, py, aspect| {
        eval_pixel(u, v, px, py, aspect, is_light, with_calibration_grid)
    })
}

fn encode_bmp32<F>(w: u32, h: u32, eval: F) -> Arc<[u8]>
where
    F: Fn(f32, f32, f32, f32, f32) -> [f32; 3],
{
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
            let [r, g, b] = eval(u, v, x as f32, y as f32, aspect);
            buf.push((b.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
            buf.push((g.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
            buf.push((r.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
            buf.push(255);
        }
    }
    Arc::from(buf)
}

#[inline]
fn smooth_falloff(dist: f32, radius: f32) -> f32 {
    let r = (dist / radius.max(1e-4)).clamp(0.0, 1.0);
    let inv = 1.0 - r * r;
    inv * inv
}

#[allow(clippy::too_many_arguments)]
fn eval_gallery_pixel(
    u: f32,
    v: f32,
    px: f32,
    py: f32,
    w_f: f32,
    h_f: f32,
    aspect: f32,
    dark: bool,
) -> [f32; 3] {
    // 极细极克制的摄影台排版微点（按 1440px 基准等比适配 3K HiDPI）+ 极淡单根居中参考暗线
    let s = (w_f / 1440.0).max(1.0);
    let pitch = 54.0 * s;
    let half_pitch = 27.0 * s;
    let gx = ((px + half_pitch) % pitch) - half_pitch;
    let gy = ((py + half_pitch) % pitch) - half_pitch;
    let dot_r = (gx * gx + gy * gy).sqrt();
    let micro_dot = (1.0 - (dot_r / (1.35 * s)).min(1.0)).powi(2);

    let axis_w = 1.1 * s;
    let h_axis = (1.0 - (((v - 0.34).abs() * h_f) / axis_w).min(1.0)).powi(2);
    let v_axis = (1.0 - (((u - 0.50).abs() * w_f) / axis_w).min(1.0)).powi(2);
    let hairline = (h_axis + v_axis * 0.75).min(1.0);

    // 单道克制的顶棚柔光雾面层次（绝无多余彩斑）
    let dx_key = (u - 0.48) * aspect * 0.68;
    let dy_key = (v - 0.14) * 1.15;
    let key_softbox = smooth_falloff((dx_key * dx_key + dy_key * dy_key).sqrt(), 0.78);

    // 轻柔的四角摄影棚自然暗角，增强画面纵深与高级感
    let cx = (u - 0.5) * 1.85;
    let cy = (v - 0.5) * 1.85;
    let vignette = ((cx * cx + cy * cy) * 0.28).clamp(0.0, 0.35);

    // 极轻度斜向雾面折光柔带（仅 3~5% 亮度差，绝不花哨）
    let diag_veil = (-((v - 0.32 + (u - 0.50) * 0.24) / 0.26).powi(2)).exp();

    if dark {
        // 深色暗调高级石板/曜石微光：#0B0F17 -> #121824
        let top_col = [11.0 / 255.0, 15.0 / 255.0, 23.0 / 255.0];
        let bot_col = [18.0 / 255.0, 24.0 / 255.0, 36.0 / 255.0];
        let mut col = lerp3(top_col, bot_col, (v * 0.74 + u * 0.26).clamp(0.0, 1.0));
        col = lerp3(col, [0.115, 0.155, 0.228], key_softbox * 0.42);
        col = lerp3(col, [0.105, 0.140, 0.202], diag_veil * 0.16);
        col = lerp3(col, [0.025, 0.036, 0.058], vignette * 0.56);
        col = lerp3(col, [0.30, 0.39, 0.54], micro_dot * 0.12);
        lerp3(col, [0.24, 0.32, 0.46], hairline * 0.08)
    } else {
        // 浅色美术馆暖白/银灰摄影台：#F4F6FA -> #E9EEF6
        let top_col = [244.0 / 255.0, 246.0 / 255.0, 250.0 / 255.0];
        let bot_col = [233.0 / 255.0, 238.0 / 255.0, 246.0 / 255.0];
        let mut col = lerp3(top_col, bot_col, (v * 0.78 + u * 0.22).clamp(0.0, 1.0));
        col = lerp3(col, [0.992, 0.996, 1.000], key_softbox * 0.42);
        col = lerp3(col, [0.965, 0.975, 0.992], diag_veil * 0.14);
        col = lerp3(col, [0.875, 0.900, 0.938], vignette * 0.48);
        col = lerp3(col, [0.64, 0.70, 0.79], micro_dot * 0.13);
        lerp3(col, [0.72, 0.77, 0.85], hairline * 0.09)
    }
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
