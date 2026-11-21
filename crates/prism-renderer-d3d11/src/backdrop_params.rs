//! 氛围毛玻璃与 3D 体积物理极光底图参数结构体与常量缓冲编码

use prism_math::Color;
use std::sync::Arc;

/// 场景级纯 GPU 氛围毛玻璃底图参数（支持 3D 体积极光、三层山脊底图或自定义 WIC 本地壁纸）
#[derive(Debug, Clone)]
pub struct SceneBackdrop {
    pub base_top: Color,
    pub base_bottom: Color,
    pub orb_a: Color,
    pub orb_b: Color,
    pub orb_c: Color,
    pub blur_radius_px: f32,
    pub grain_strength: f32,
    pub window_opacity: f32,
    /// 实时光学色彩饱和提纯倍率（默认 `1.28`，范围 `0.70..=1.80`）
    pub saturation_boost: f32,
    /// 实时光学边缘凸透镜折射 / 色散 / 高光与追光倍率（默认 `1.20`，范围 `0.0..=2.0`）
    pub refraction_scale: f32,
    /// 实时光学底图与磨砂玻璃微对比度倍率（默认 `1.18`，范围 `0.70..=1.60`）
    pub contrast_boost: f32,
    /// 曲面微反光玻璃屏背景强度（默认 `0.0` 关闭，保持向后兼容；`1.0` 开启 1800R 曲面玻璃光学着色）
    pub curved_glass: f32,
    /// GPU 实时极光强度（默认 `0.0` 关闭，保持 100% 原静态缓存零开销；`1.0` 开启极光）
    pub aurora_mesh: f32,
    /// 极光色盘编号（`0 = 午夜极光 / 1 = 深海潮汐 / 2 = 琥珀日落`）
    pub aurora_mood: u8,
    /// 极光漂移速度倍率（默认 `1.0`，`0.0` 静态冻结）
    pub aurora_speed: f32,
    /// 地磁暴 Kp 指数归一化值（`0.0..=1.0` 映射 `Kp 2..Kp 9`，默认 `0.35`）
    pub kp_index: f32,
    /// 真 HDR `RGBA16F` 无截断辐射度输出 + ACES 光晕溢出开关（默认 `false` 零回归）
    pub aurora_hdr: bool,
    /// GPU 15,000 颗太阳风粒子与卡片 SDF 绕流电离火花强度（`0.0..=1.5`，默认 `0.0` 零显存/零 DC）
    pub solar_wind: f32,
    /// 音频低音鼓点共振脉冲（`0.0..=2.0`，默认 `0.0` 零开销零回归；透传至 `aurora_extra.w` 与太阳风粒子）
    pub audio_pulse: f32,
    pub wallpaper_bytes: Option<Arc<[u8]>>,
    pub wallpaper_key: u64,
}

impl SceneBackdrop {
    pub fn with_wallpaper(mut self, key: u64, bytes: Option<Arc<[u8]>>) -> Self {
        self.wallpaper_key = key;
        self.wallpaper_bytes = bytes;
        self
    }
}

impl PartialEq for SceneBackdrop {
    fn eq(&self, other: &Self) -> bool {
        self.base_top == other.base_top
            && self.base_bottom == other.base_bottom
            && self.orb_a == other.orb_a
            && self.orb_b == other.orb_b
            && self.orb_c == other.orb_c
            && self.blur_radius_px == other.blur_radius_px
            && self.grain_strength == other.grain_strength
            && self.window_opacity == other.window_opacity
            && self.saturation_boost == other.saturation_boost
            && self.refraction_scale == other.refraction_scale
            && self.contrast_boost == other.contrast_boost
            && self.curved_glass == other.curved_glass
            && self.aurora_mesh == other.aurora_mesh
            && self.aurora_mood == other.aurora_mood
            && self.aurora_speed == other.aurora_speed
            && self.kp_index == other.kp_index
            && self.aurora_hdr == other.aurora_hdr
            && self.solar_wind == other.solar_wind
            && self.audio_pulse == other.audio_pulse
            && self.wallpaper_key == other.wallpaper_key
            && self.wallpaper_bytes.is_some() == other.wallpaper_bytes.is_some()
    }
}

impl Default for SceneBackdrop {
    fn default() -> Self {
        Self {
            base_top: Color::from_rgba8(14, 21, 38, 255),
            base_bottom: Color::from_rgba8(9, 13, 26, 255),
            orb_a: Color::from_rgba8(56, 189, 248, 175),
            orb_b: Color::from_rgba8(168, 85, 247, 155),
            orb_c: Color::from_rgba8(45, 212, 191, 145),
            blur_radius_px: 22.0,
            grain_strength: 0.35,
            window_opacity: 0.96,
            saturation_boost: 1.28,
            refraction_scale: 1.20,
            contrast_boost: 1.18,
            curved_glass: 0.0,
            aurora_mesh: 0.0,
            aurora_mood: 0,
            aurora_speed: 1.0,
            kp_index: 0.35,
            aurora_hdr: false,
            solar_wind: 0.0,
            audio_pulse: 0.0,
            wallpaper_bytes: None,
            wallpaper_key: 0,
        }
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct BackdropParamsCpu {
    pub base_top: [f32; 4],
    pub base_bottom: [f32; 4],
    pub orb_a: [f32; 4],
    pub orb_b: [f32; 4],
    pub orb_c: [f32; 4],
    pub blur_dir_step: [f32; 4],
    pub extra_params: [f32; 4],
    /// xy = normalized cursor_uv (0..1), z = cursor_active (1.0 / 0.0), w = fluid_time_secs
    pub curved_params: [f32; 4],
    /// x = aurora_mesh, y = mood (0/1/2), z = speed, w = cursor_attract
    pub aurora_params: [f32; 4],
    /// x = kp_index (0..1), y = aurora_hdr (1/0), z = solar_wind (0..1.5), w = audio_pulse (0..2.0)
    pub aurora_extra: [f32; 4],
}

const _: () = assert!(core::mem::size_of::<BackdropParamsCpu>() == 160);

pub(crate) type DirtyKey = (u32, u32, [u32; 28], u64, bool);

#[inline]
pub(crate) fn f32_bits(v: f32) -> u32 {
    if v == 0.0 {
        0.0f32.to_bits()
    } else {
        v.to_bits()
    }
}

#[inline]
fn color_to_linear_straight(c: Color) -> [f32; 4] {
    let lin = c.to_linear();
    [lin.r, lin.g, lin.b, lin.a]
}

pub(crate) fn encode_backdrop_params(
    b: &SceneBackdrop,
    width: u32,
    height: u32,
    dir_step: [f32; 2],
    cursor_pos: Option<[f32; 2]>,
    fluid_time: f32,
) -> BackdropParamsCpu {
    let (w_f, h_f) = (width.max(1) as f32, height.max(1) as f32);
    let (cx, cy, c_active) = match cursor_pos {
        Some([px, py]) => ((px / w_f).clamp(0.0, 1.0), (py / h_f).clamp(0.0, 1.0), 1.0),
        None => (0.5, 0.5, 0.0),
    };
    BackdropParamsCpu {
        base_top: color_to_linear_straight(b.base_top),
        base_bottom: color_to_linear_straight(b.base_bottom),
        orb_a: color_to_linear_straight(b.orb_a),
        orb_b: color_to_linear_straight(b.orb_b),
        orb_c: color_to_linear_straight(b.orb_c),
        blur_dir_step: [
            dir_step[0],
            dir_step[1],
            b.blur_radius_px.clamp(0.0, 64.0),
            b.window_opacity.clamp(0.0, 1.0),
        ],
        extra_params: [
            b.grain_strength.clamp(0.0, 1.0),
            w_f / h_f,
            0.0,
            b.curved_glass.clamp(0.0, 1.5),
        ],
        curved_params: [cx, cy, c_active, fluid_time],
        aurora_params: [
            b.aurora_mesh.clamp(0.0, 1.5),
            b.aurora_mood.min(2) as f32,
            b.aurora_speed.clamp(0.0, 4.0),
            1.0,
        ],
        aurora_extra: [
            b.kp_index.clamp(0.0, 1.0),
            if b.aurora_hdr { 1.0 } else { 0.0 },
            b.solar_wind.clamp(0.0, 1.5),
            b.audio_pulse.clamp(0.0, 2.0),
        ],
    }
}

pub(crate) fn build_dirty_key(width: u32, height: u32, b: &SceneBackdrop) -> DirtyKey {
    let c = [b.base_top, b.base_bottom, b.orb_a, b.orb_b, b.orb_c];
    let mut bits = [0u32; 28];
    for (i, col) in c.iter().enumerate() {
        bits[i * 4..i * 4 + 4].copy_from_slice(&[
            f32_bits(col.r),
            f32_bits(col.g),
            f32_bits(col.b),
            f32_bits(col.a),
        ]);
    }
    bits[20..28].copy_from_slice(&[
        f32_bits(b.blur_radius_px),
        f32_bits(b.aurora_mesh),
        b.aurora_mood as u32,
        f32_bits(b.aurora_speed),
        f32_bits(b.kp_index),
        u32::from(b.aurora_hdr),
        f32_bits(b.solar_wind),
        f32_bits(b.audio_pulse),
    ]);
    (width, height, bits, b.wallpaper_key, b.wallpaper_bytes.is_some())
}
