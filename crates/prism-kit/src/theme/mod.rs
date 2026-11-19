//! L3 设计系统主题层门面（三层正交 Token + 4 大开箱预设家族）

pub mod liuli;
mod liuli_data;
pub mod presets;
pub mod tokens;
pub mod tuning;

#[cfg(test)]
mod tests;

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
