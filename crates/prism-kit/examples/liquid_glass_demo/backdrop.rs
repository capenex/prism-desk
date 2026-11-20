//! 复用 `prism_kit::theme::liquid_backdrop` 公共光学壁纸生成器（启用 54px 校准网格供实验室折射观测）

use std::sync::Arc;

pub const WP_W: u32 = 1440;
pub const WP_H: u32 = 900;

/// 生成含丝绸极光光带、54px 参考网格与光学折射线环的 32-bit BMP 字节流
pub fn generate_optical_wallpaper_bmp(w: u32, h: u32, is_light: bool) -> Arc<[u8]> {
    prism_kit::generate_optical_wallpaper_bmp(w, h, is_light, true)
}
