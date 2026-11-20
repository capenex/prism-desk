//! 极简高级摄影棚底板桥接层（直接复用 `prism_kit::theme::liquid_backdrop` 单一真源）

use prism_kit::theme::generate_gallery_wallpaper_bmp_sized;
use std::sync::Arc;

pub const WP_W: u32 = 1440;
pub const WP_H: u32 = 900;

/// 生成极简摄影棚 32-bit BMP 底图字节流（`is_light = true` 对应画廊白，`false` 对应深石板）
pub fn generate_studio_backdrop_bmp(w: u32, h: u32, is_light: bool) -> Arc<[u8]> {
    generate_gallery_wallpaper_bmp_sized(w, h, !is_light)
}
