//! 「曜石石板（ObsidianSlate）」与「画廊白璃（GalleryWhite）」极简高对比液态光追主题令牌
//!
//! 源自 `v1.8.0-spectral-fluid-lab` 极简摄影棚视觉基线：
//! - 窗口底层：极简深石板（`#0B0F17 -> #121824`）或纯净美术馆银白（`#F4F6FA -> #E9EEF6`）+ 克制 `curved_glass: 0.38`；
//! - 面板与气泡：干净中性、低干扰、高对比的石板/画廊玻璃容器 + 锐利 5 色代码高亮；
//! - 交互控件：精致克制的 3D 光追水滴折射，突出 7 波段柯西色散、光学青绿厚壁与彩色焦散阴影。

use crate::theme::liquid_backdrop::cached_gallery_backdrop_bmp;
use crate::theme::tokens::{
    hex, rgba, DesignTheme, MetricsTokens, SemanticTokens, SurfaceTokens, SyntaxTokens,
};
use prism_core::{SceneBackdrop, ThemePalette};
use prism_math::Color;

/// 极简石板/画廊预设的克制 2.5D 曲面微反光强度（与 `v1.8.0-spectral-fluid-lab` 对齐）
pub const GALLERY_CURVED_GLASS: f32 = 0.38;

pub(crate) fn resolve_liquid_slate(blur: f32) -> DesignTheme {
    let (wp_key, wp_bytes) = cached_gallery_backdrop_bmp(true);
    let backdrop = SceneBackdrop {
        base_top: hex(11, 15, 23),
        base_bottom: hex(18, 24, 36),
        orb_a: rgba(94, 234, 212, 0.14),
        orb_b: rgba(103, 216, 249, 0.12),
        orb_c: rgba(18, 24, 36, 0.96),
        blur_radius_px: blur,
        grain_strength: 0.0,
        window_opacity: 1.0,
        saturation_boost: 1.08,
        refraction_scale: 1.25,
        contrast_boost: 1.04,
        curved_glass: GALLERY_CURVED_GLASS,
        ..Default::default()
    }
    .with_wallpaper(wp_key, Some(wp_bytes));

    let accent = hex(37, 148, 242);
    let syntax = SyntaxTokens {
        code_fg: hex(226, 232, 240),
        keyword: hex(196, 161, 255),
        function: hex(103, 216, 249),
        number: hex(251, 191, 114),
        string: hex(94, 234, 212),
        comment: hex(148, 163, 184),
    };

    let mut kit = ThemePalette::ink_night();
    kit.accent_primary = accent;
    kit.accent_on_primary = hex(255, 255, 255);
    kit.text_primary = hex(248, 250, 252);
    kit.text_secondary = hex(203, 213, 225);
    kit.text_muted = hex(148, 163, 184);
    kit.border_subtle = rgba(148, 163, 184, 0.11);
    kit.border_default = rgba(148, 163, 184, 0.20);
    kit.border_focus = accent;

    let agent_bubble_bg = rgba(19, 25, 38, 0.78);
    let surface_elevated = rgba(23, 30, 46, 0.84);

    DesignTheme {
        is_light: false,
        is_glass: true,
        metrics: MetricsTokens::SHADCN,
        surface: SurfaceTokens {
            backdrop: Some(backdrop),
            glass_strength: 0.86,
            bubble_glass: 0.84,
            popover_glass: 0.94,
            hover_sheen: 0.62,
            specular_rim: 0.22,
            composer_rim: 0.24,
            popover_rim: 0.26,
            user_rim: 0.10,
            blur_radius_px: blur,
            window_opacity: 1.0,
            curved_glass: GALLERY_CURVED_GLASS,
            liquid_lens: 0.78,
        },
        semantic: SemanticTokens {
            root_bg: Color::TRANSPARENT,
            topbar_bg: rgba(13, 18, 28, 0.72),
            sidebar_bg: rgba(12, 16, 25, 0.68),
            inspector_bg: rgba(12, 16, 25, 0.70),
            canvas_wash: rgba(11, 15, 23, 0.18),
            footer_bg: rgba(13, 18, 28, 0.78),
            surface: agent_bubble_bg,
            surface_elevated,
            popover_bg: rgba(16, 22, 34, 0.92),
            popover_border: rgba(148, 163, 184, 0.20),
            popover_shadow: rgba(0, 4, 12, 0.56),
            input_bg: rgba(9, 13, 21, 0.54),
            input_border: rgba(148, 163, 184, 0.14),
            composer_border: rgba(148, 163, 184, 0.18),
            hover_fill: rgba(226, 232, 240, 0.08),
            active_fill: rgba(56, 189, 248, 0.16),
            topbar_active_fill: rgba(226, 232, 240, 0.12),
            tab_track_bg: rgba(8, 12, 20, 0.52),
            tab_active_bg: rgba(226, 238, 255, 0.16),
            tab_active_shadow: rgba(0, 4, 12, 0.36),
            secondary_btn_bg: rgba(226, 238, 255, 0.09),
            secondary_btn_hover_bg: rgba(226, 238, 255, 0.16),
            secondary_btn_border: rgba(203, 224, 245, 0.22),
            secondary_btn_shadow: rgba(0, 5, 14, 0.38),
            user_bubble_bg: rgba(26, 46, 78, 0.82),
            user_bubble_fg: hex(248, 250, 252),
            user_bubble_border: rgba(103, 216, 249, 0.26),
            agent_bubble_bg,
            agent_bubble_border: rgba(148, 163, 184, 0.14),
            code_bg: rgba(10, 14, 23, 0.84),
            code_header_bg: rgba(226, 232, 240, 0.05),
            code_border: rgba(148, 163, 184, 0.12),
            code_fg: syntax.code_fg,
            code_inline_fg: hex(186, 218, 244),
            accent,
            accent_hover: hex(66, 174, 255),
            accent_fg: hex(255, 255, 255),
            accent_soft: rgba(56, 189, 248, 0.18),
            accent_border: rgba(103, 216, 249, 0.52),
            accent_ring: rgba(56, 189, 248, 0.26),
            text_primary: hex(248, 250, 252),
            text_secondary: hex(203, 213, 225),
            text_muted: hex(148, 163, 184),
            tool_fg: hex(94, 234, 212),
            status_success: hex(52, 211, 153),
            status_danger: hex(251, 113, 133),
            hairline: rgba(148, 163, 184, 0.11),
            bubble_shadow: rgba(0, 4, 14, 0.44),
            scrollbar_thumb: rgba(148, 163, 184, 0.26),
            close_hover_bg: rgba(244, 63, 94, 0.24),
            close_hover_fg: hex(253, 164, 175),
        },
        syntax,
        kit_palette: kit,
    }
}

pub(crate) fn resolve_liquid_gallery(blur: f32) -> DesignTheme {
    let (wp_key, wp_bytes) = cached_gallery_backdrop_bmp(false);
    let backdrop = SceneBackdrop {
        base_top: hex(244, 246, 250),
        base_bottom: hex(233, 238, 246),
        orb_a: rgba(56, 189, 248, 0.12),
        orb_b: rgba(148, 163, 184, 0.14),
        orb_c: rgba(233, 238, 246, 0.96),
        blur_radius_px: blur,
        grain_strength: 0.0,
        window_opacity: 1.0,
        saturation_boost: 1.06,
        refraction_scale: 1.20,
        contrast_boost: 1.03,
        curved_glass: GALLERY_CURVED_GLASS,
        ..Default::default()
    }
    .with_wallpaper(wp_key, Some(wp_bytes));

    let accent = hex(14, 116, 224);
    let syntax = SyntaxTokens {
        code_fg: hex(15, 23, 42),
        keyword: hex(109, 40, 217),
        function: hex(3, 105, 161),
        number: hex(180, 83, 9),
        string: hex(15, 118, 110),
        comment: hex(100, 116, 139),
    };

    let mut kit = ThemePalette::nordic_frost();
    kit.accent_primary = accent;
    kit.accent_on_primary = hex(255, 255, 255);
    kit.text_primary = hex(15, 23, 42);
    kit.text_secondary = hex(51, 65, 85);
    kit.text_muted = hex(100, 116, 139);
    kit.border_subtle = rgba(15, 23, 42, 0.075);
    kit.border_default = rgba(15, 23, 42, 0.13);
    kit.border_focus = accent;

    let agent_bubble_bg = rgba(255, 255, 255, 0.84);
    let surface_elevated = rgba(255, 255, 255, 0.90);

    DesignTheme {
        is_light: true,
        is_glass: true,
        metrics: MetricsTokens::SHADCN,
        surface: SurfaceTokens {
            backdrop: Some(backdrop),
            glass_strength: 0.86,
            bubble_glass: 0.84,
            popover_glass: 0.95,
            hover_sheen: 0.56,
            specular_rim: 0.12,
            composer_rim: 0.14,
            popover_rim: 0.16,
            user_rim: 0.0,
            blur_radius_px: blur,
            window_opacity: 1.0,
            curved_glass: GALLERY_CURVED_GLASS,
            liquid_lens: 0.74,
        },
        semantic: SemanticTokens {
            root_bg: Color::TRANSPARENT,
            topbar_bg: rgba(248, 250, 253, 0.78),
            sidebar_bg: rgba(245, 248, 252, 0.74),
            inspector_bg: rgba(245, 248, 252, 0.76),
            canvas_wash: rgba(242, 245, 250, 0.14),
            footer_bg: rgba(246, 249, 253, 0.82),
            surface: agent_bubble_bg,
            surface_elevated,
            popover_bg: rgba(252, 253, 255, 0.93),
            popover_border: rgba(15, 23, 42, 0.11),
            popover_shadow: rgba(15, 23, 42, 0.14),
            input_bg: rgba(15, 23, 42, 0.05),
            input_border: rgba(15, 23, 42, 0.09),
            composer_border: rgba(15, 23, 42, 0.12),
            hover_fill: rgba(15, 23, 42, 0.055),
            active_fill: rgba(14, 116, 224, 0.11),
            topbar_active_fill: rgba(255, 255, 255, 0.72),
            tab_track_bg: rgba(15, 23, 42, 0.065),
            tab_active_bg: rgba(255, 255, 255, 0.82),
            tab_active_shadow: rgba(15, 23, 42, 0.10),
            secondary_btn_bg: rgba(255, 255, 255, 0.56),
            secondary_btn_hover_bg: rgba(255, 255, 255, 0.80),
            secondary_btn_border: rgba(203, 213, 225, 0.78),
            secondary_btn_shadow: rgba(15, 23, 42, 0.09),
            user_bubble_bg: rgba(219, 234, 254, 0.86),
            user_bubble_fg: hex(12, 24, 44),
            user_bubble_border: rgba(14, 116, 224, 0.18),
            agent_bubble_bg,
            agent_bubble_border: rgba(15, 23, 42, 0.08),
            code_bg: rgba(246, 248, 252, 0.90),
            code_header_bg: rgba(15, 23, 42, 0.045),
            code_border: rgba(15, 23, 42, 0.08),
            code_fg: syntax.code_fg,
            code_inline_fg: hex(30, 58, 95),
            accent,
            accent_hover: hex(10, 94, 196),
            accent_fg: hex(255, 255, 255),
            accent_soft: rgba(14, 116, 224, 0.12),
            accent_border: rgba(14, 116, 224, 0.48),
            accent_ring: rgba(14, 116, 224, 0.20),
            text_primary: hex(15, 23, 42),
            text_secondary: hex(51, 65, 85),
            text_muted: hex(100, 116, 139),
            tool_fg: hex(15, 118, 110),
            status_success: hex(15, 138, 95),
            status_danger: hex(225, 29, 72),
            hairline: rgba(15, 23, 42, 0.075),
            bubble_shadow: rgba(15, 23, 42, 0.08),
            scrollbar_thumb: rgba(15, 23, 42, 0.18),
            close_hover_bg: rgba(244, 63, 94, 0.16),
            close_hover_fg: hex(190, 18, 60),
        },
        syntax,
        kit_palette: kit,
    }
}
