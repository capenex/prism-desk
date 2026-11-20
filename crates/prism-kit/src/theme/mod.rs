//! L3 设计系统主题层门面（三层正交 Token + 5 大开箱预设家族）

pub mod liquid;
pub mod liquid_backdrop;
mod liquid_gallery;
pub mod liuli;
mod liuli_data;
pub mod presets;
pub mod tokens;
pub mod tuning;

#[cfg(test)]
mod tests;

pub use liquid::{resolve_liquid_theme, LiquidPalette, LIQUID_DEFAULT_BLUR_PX};
pub use liquid_backdrop::{
    cached_gallery_backdrop_bmp, cached_liquid_backdrop_bmp, generate_gallery_wallpaper_bmp,
    generate_gallery_wallpaper_bmp_sized, generate_optical_wallpaper_bmp,
    LIQUID_AURORA_WALLPAPER_KEY, LIQUID_DAYLIGHT_WALLPAPER_KEY, LIQUID_GALLERY_WALLPAPER_KEY,
    LIQUID_SLATE_WALLPAPER_KEY, PRESET_OPTICAL_WP_H, PRESET_OPTICAL_WP_W,
};
pub use liuli::{resolve_liuli_theme, GlassTier, LiuliPalette};
pub use presets::StylePreset;
pub use tokens::{
    DesignTheme, MetricsTokens, SemanticTokens, SurfaceTokens, SyntaxTokens, BLUR_PRESETS_PX,
    MAX_BLUR_RADIUS_PX, MIN_BLUR_RADIUS_PX,
};
pub use tuning::{
    apply_visual_tuning, ContrastProfile, VisualTuning, CONTRAST_RANGE, EDGE_REFRACTION_RANGE,
    PANEL_OPACITY_RANGE, SATURATION_RANGE, TEXT_CONTRAST_RANGE,
};
