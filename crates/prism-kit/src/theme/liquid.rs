//! 「液态光追（Liquid Crystal）」一等公民预设家族（2.5D 曲面微反光玻璃背景 + 3D 解析光追按钮）
//!
//! 视觉层次严格克制分层：
//! - 窗口底层：2.5D 曲面微反光玻璃 + 丝绸极光/晨曦光学流光（缓存 `Arc<[u8]>` 零重复开销）；
//! - 大面积容器（侧栏 / 聊天气泡 / 代码框）：稳重通透的高可读磨砂琉璃，确保文字与语法高亮锐利清晰；
//! - 交互焦点（主按钮 / 次级按钮 / 分段激活胶囊 / 顶栏外观胶囊）：启用 3D 解析光追水滴透镜折射。

use crate::theme::liquid_backdrop::cached_liquid_backdrop_bmp;
use crate::theme::liquid_gallery::{resolve_liquid_gallery, resolve_liquid_slate};
use crate::theme::tokens::{
    hex, rgba, DesignTheme, MetricsTokens, SemanticTokens, SurfaceTokens, SyntaxTokens,
    MAX_BLUR_RADIUS_PX, MIN_BLUR_RADIUS_PX,
};
use prism_core::{SceneBackdrop, ThemePalette};
use prism_math::Color;

/// 液态光追预设默认高斯模糊半径（保留 2.5D 曲面光学流光层次，同时不干扰前景文字阅读）
pub const LIQUID_DEFAULT_BLUR_PX: f32 = 16.0;

/// 4 套液态光追色阶（「极光光追」「晨曦光追」「曜石石板」「画廊白璃」）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LiquidPalette {
    /// 极光光追（深色午夜极光流光 + 冰蓝/钴蓝 3D 光追水滴）
    Aurora,
    /// 晨曦光追（浅色清透晨曦流光 + 水晶白/湛蓝 3D 光追水滴）
    Daylight,
    /// 曜石石板（极简深石板摄影台 + 中性高对比玻璃 + 7 波段柯西色散光追）
    ObsidianSlate,
    /// 画廊白璃（纯净美术馆银白台面 + 轻盈画廊玻璃 + 7 波段柯西色散光追）
    GalleryWhite,
}

impl LiquidPalette {
    pub const ALL: [Self; 4] = [
        Self::Aurora,
        Self::Daylight,
        Self::ObsidianSlate,
        Self::GalleryWhite,
    ];

    pub const fn slug(self) -> &'static str {
        match self {
            Self::Aurora => "liquid-aurora",
            Self::Daylight => "liquid-daylight",
            Self::ObsidianSlate => "liquid-slate",
            Self::GalleryWhite => "liquid-gallery",
        }
    }

    pub const fn is_light(self) -> bool {
        matches!(self, Self::Daylight | Self::GalleryWhite)
    }

    pub const fn is_dark(self) -> bool {
        !self.is_light()
    }

    /// 是否使用极简石板/画廊摄影棚共享底图（`cached_gallery_backdrop_bmp`）
    #[inline]
    pub const fn uses_gallery_backdrop(self) -> bool {
        matches!(self, Self::ObsidianSlate | Self::GalleryWhite)
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Aurora => "极光光追",
            Self::Daylight => "晨曦光追",
            Self::ObsidianSlate => "曜石石板",
            Self::GalleryWhite => "画廊白璃",
        }
    }

    pub const fn short_tag(self) -> &'static str {
        match self {
            Self::Aurora => "光追·极光",
            Self::Daylight => "光追·晨曦",
            Self::ObsidianSlate => "光追·石板",
            Self::GalleryWhite => "光追·白璃",
        }
    }

    pub const fn swatch_gradient(self) -> (Color, Color, Color) {
        match self {
            Self::Aurora => (hex(56, 189, 248), hex(109, 40, 217), rgba(147, 197, 253, 0.62)),
            Self::Daylight => (hex(224, 246, 255), hex(147, 197, 253), rgba(56, 189, 248, 0.58)),
            Self::ObsidianSlate => (hex(30, 41, 59), hex(11, 15, 23), rgba(103, 216, 249, 0.56)),
            Self::GalleryWhite => (hex(250, 252, 255), hex(226, 234, 244), rgba(56, 152, 214, 0.52)),
        }
    }

    pub fn from_cli_name(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "liquid-aurora" | "liquid:aurora" | "aurora" | "liquid-dark" | "liquid-crystal"
            | "liquid-crystal-dark" | "liquid" => Some(Self::Aurora),
            "liquid-daylight" | "liquid:daylight" | "daylight" | "liquid-light"
            | "liquid-crystal-light" => Some(Self::Daylight),
            "liquid-slate" | "liquid:slate" | "obsidian-slate" | "liquid-obsidian" | "slate"
            | "曜石石板" => Some(Self::ObsidianSlate),
            "liquid-gallery" | "liquid:gallery" | "gallery-white" | "gallery" | "画廊白璃" => {
                Some(Self::GalleryWhite)
            }
            _ => None,
        }
    }
}

/// 将指定液态光追色阶与可选模糊半径覆盖解析为完整 `DesignTheme`
pub fn resolve_liquid_theme(palette: LiquidPalette, blur_override: Option<f32>) -> DesignTheme {
    let blur = blur_override
        .unwrap_or(LIQUID_DEFAULT_BLUR_PX)
        .clamp(MIN_BLUR_RADIUS_PX, MAX_BLUR_RADIUS_PX);
    match palette {
        LiquidPalette::Aurora => resolve_liquid_aurora(blur),
        LiquidPalette::Daylight => resolve_liquid_daylight(blur),
        LiquidPalette::ObsidianSlate => resolve_liquid_slate(blur),
        LiquidPalette::GalleryWhite => resolve_liquid_gallery(blur),
    }
}

fn resolve_liquid_aurora(blur: f32) -> DesignTheme {
    let (wp_key, wp_bytes) = cached_liquid_backdrop_bmp(false);
    let backdrop = SceneBackdrop {
        base_top: hex(8, 14, 30),
        base_bottom: hex(14, 18, 40),
        orb_a: rgba(56, 198, 255, 0.72),
        orb_b: rgba(168, 85, 247, 0.62),
        orb_c: rgba(24, 48, 88, 1.0),
        blur_radius_px: blur,
        grain_strength: 0.06,
        window_opacity: 1.0,
        saturation_boost: 1.14,
        refraction_scale: 1.25,
        contrast_boost: 1.05,
        curved_glass: 1.0,
        ..Default::default()
    }
    .with_wallpaper(wp_key, Some(wp_bytes));

    let accent = hex(56, 168, 255);
    let syntax = SyntaxTokens {
        code_fg: hex(240, 247, 255),
        keyword: hex(136, 212, 255),
        function: hex(120, 242, 206),
        number: hex(252, 206, 134),
        string: hex(166, 240, 162),
        comment: hex(148, 174, 204),
    };

    let mut kit = ThemePalette::ink_night();
    kit.accent_primary = accent;
    kit.accent_on_primary = hex(255, 255, 255);
    kit.text_primary = hex(250, 253, 255);
    kit.text_secondary = hex(212, 228, 246);
    kit.text_muted = hex(156, 182, 210);
    kit.border_subtle = rgba(210, 236, 255, 0.08);
    kit.border_default = rgba(210, 236, 255, 0.18);
    kit.border_focus = accent;

    let agent_bubble_bg = rgba(12, 20, 38, 0.70);
    let surface_elevated = rgba(15, 24, 46, 0.76);

    DesignTheme {
        is_light: false,
        is_glass: true,
        metrics: MetricsTokens::SHADCN,
        surface: SurfaceTokens {
            backdrop: Some(backdrop),
            glass_strength: 0.92,
            bubble_glass: 0.90,
            popover_glass: 0.96,
            hover_sheen: 0.72,
            specular_rim: 0.24,
            composer_rim: 0.28,
            popover_rim: 0.30,
            user_rim: 0.14,
            blur_radius_px: blur,
            window_opacity: 1.0,
            curved_glass: 1.0,
            liquid_lens: 0.82,
        },
        semantic: SemanticTokens {
            root_bg: Color::TRANSPARENT,
            topbar_bg: rgba(10, 18, 36, 0.62),
            sidebar_bg: rgba(9, 16, 32, 0.60),
            inspector_bg: rgba(9, 16, 32, 0.62),
            canvas_wash: rgba(8, 14, 28, 0.16),
            footer_bg: rgba(10, 17, 32, 0.74),
            surface: agent_bubble_bg,
            surface_elevated,
            popover_bg: rgba(13, 22, 42, 0.88),
            popover_border: rgba(206, 234, 255, 0.20),
            popover_shadow: rgba(0, 4, 16, 0.50),
            input_bg: rgba(4, 9, 20, 0.36),
            input_border: rgba(206, 234, 255, 0.10),
            composer_border: rgba(206, 234, 255, 0.15),
            hover_fill: rgba(214, 238, 255, 0.095),
            active_fill: rgba(56, 168, 255, 0.20),
            topbar_active_fill: rgba(214, 238, 255, 0.13),
            tab_track_bg: rgba(4, 10, 24, 0.36),
            tab_active_bg: rgba(210, 236, 255, 0.20),
            tab_active_shadow: rgba(0, 6, 20, 0.36),
            secondary_btn_bg: rgba(214, 236, 255, 0.12),
            secondary_btn_hover_bg: rgba(224, 242, 255, 0.20),
            secondary_btn_border: rgba(210, 236, 255, 0.24),
            secondary_btn_shadow: rgba(0, 6, 20, 0.32),
            user_bubble_bg: rgba(26, 62, 118, 0.84),
            user_bubble_fg: hex(246, 251, 255),
            user_bubble_border: rgba(124, 204, 255, 0.30),
            agent_bubble_bg,
            agent_bubble_border: rgba(206, 234, 255, 0.11),
            code_bg: rgba(7, 13, 25, 0.80),
            code_header_bg: rgba(214, 236, 255, 0.06),
            code_border: rgba(206, 234, 255, 0.09),
            code_fg: syntax.code_fg,
            code_inline_fg: hex(186, 218, 248),
            accent,
            accent_hover: hex(84, 186, 255),
            accent_fg: hex(255, 255, 255),
            accent_soft: rgba(56, 168, 255, 0.22),
            accent_border: rgba(86, 188, 255, 0.60),
            accent_ring: rgba(56, 168, 255, 0.30),
            text_primary: hex(250, 253, 255),
            text_secondary: hex(212, 228, 246),
            text_muted: hex(156, 182, 210),
            tool_fg: hex(114, 242, 198),
            status_success: hex(52, 211, 153),
            status_danger: hex(251, 113, 133),
            hairline: rgba(210, 236, 255, 0.075),
            bubble_shadow: rgba(0, 5, 18, 0.44),
            scrollbar_thumb: rgba(210, 236, 255, 0.22),
            close_hover_bg: rgba(244, 63, 94, 0.26),
            close_hover_fg: hex(253, 164, 175),
        },
        syntax,
        kit_palette: kit,
    }
}

fn resolve_liquid_daylight(blur: f32) -> DesignTheme {
    let (wp_key, wp_bytes) = cached_liquid_backdrop_bmp(true);
    let backdrop = SceneBackdrop {
        base_top: hex(232, 243, 255),
        base_bottom: hex(226, 238, 252),
        orb_a: rgba(56, 189, 248, 0.66),
        orb_b: rgba(236, 72, 153, 0.46),
        orb_c: rgba(96, 165, 250, 0.85),
        blur_radius_px: blur,
        grain_strength: 0.05,
        window_opacity: 1.0,
        saturation_boost: 1.12,
        refraction_scale: 1.20,
        contrast_boost: 1.04,
        curved_glass: 1.0,
        ..Default::default()
    }
    .with_wallpaper(wp_key, Some(wp_bytes));

    let accent = hex(18, 118, 240);
    let syntax = SyntaxTokens {
        code_fg: hex(10, 24, 44),
        keyword: hex(2, 84, 168),
        function: hex(4, 102, 74),
        number: hex(162, 64, 8),
        string: hex(14, 108, 48),
        comment: hex(76, 98, 126),
    };

    let mut kit = ThemePalette::nordic_frost();
    kit.accent_primary = accent;
    kit.accent_on_primary = hex(255, 255, 255);
    kit.text_primary = hex(8, 22, 42);
    kit.text_secondary = hex(34, 58, 88);
    kit.text_muted = hex(74, 98, 128);
    kit.border_subtle = rgba(12, 34, 66, 0.06);
    kit.border_default = rgba(12, 34, 66, 0.14);
    kit.border_focus = accent;

    let agent_bubble_bg = rgba(255, 255, 255, 0.78);
    let surface_elevated = rgba(255, 255, 255, 0.84);

    DesignTheme {
        is_light: true,
        is_glass: true,
        metrics: MetricsTokens::SHADCN,
        surface: SurfaceTokens {
            backdrop: Some(backdrop),
            glass_strength: 0.92,
            bubble_glass: 0.90,
            popover_glass: 0.96,
            hover_sheen: 0.62,
            specular_rim: 0.10,
            composer_rim: 0.12,
            popover_rim: 0.14,
            user_rim: 0.0,
            blur_radius_px: blur,
            window_opacity: 1.0,
            curved_glass: 1.0,
            liquid_lens: 0.78,
        },
        semantic: SemanticTokens {
            root_bg: Color::TRANSPARENT,
            topbar_bg: rgba(246, 251, 255, 0.70),
            sidebar_bg: rgba(244, 249, 255, 0.66),
            inspector_bg: rgba(244, 249, 255, 0.68),
            canvas_wash: rgba(238, 246, 255, 0.14),
            footer_bg: rgba(242, 248, 255, 0.78),
            surface: agent_bubble_bg,
            surface_elevated,
            popover_bg: rgba(252, 254, 255, 0.90),
            popover_border: rgba(14, 42, 82, 0.12),
            popover_shadow: rgba(12, 34, 72, 0.18),
            input_bg: rgba(12, 34, 68, 0.065),
            input_border: rgba(12, 34, 68, 0.09),
            composer_border: rgba(12, 34, 68, 0.12),
            hover_fill: rgba(12, 36, 72, 0.065),
            active_fill: rgba(18, 118, 240, 0.13),
            topbar_active_fill: rgba(255, 255, 255, 0.62),
            tab_track_bg: rgba(12, 36, 72, 0.075),
            tab_active_bg: rgba(255, 255, 255, 0.68),
            tab_active_shadow: rgba(14, 42, 84, 0.12),
            secondary_btn_bg: rgba(255, 255, 255, 0.44),
            secondary_btn_hover_bg: rgba(255, 255, 255, 0.66),
            secondary_btn_border: rgba(255, 255, 255, 0.76),
            secondary_btn_shadow: rgba(14, 42, 84, 0.11),
            user_bubble_bg: rgba(196, 232, 255, 0.88),
            user_bubble_fg: hex(6, 22, 44),
            user_bubble_border: rgba(18, 118, 240, 0.18),
            agent_bubble_bg,
            agent_bubble_border: rgba(14, 42, 82, 0.075),
            code_bg: rgba(242, 248, 255, 0.86),
            code_header_bg: rgba(14, 52, 98, 0.06),
            code_border: rgba(14, 52, 98, 0.075),
            code_fg: syntax.code_fg,
            code_inline_fg: hex(32, 56, 86),
            accent,
            accent_hover: hex(10, 96, 212),
            accent_fg: hex(255, 255, 255),
            accent_soft: rgba(18, 118, 240, 0.14),
            accent_border: rgba(18, 118, 240, 0.52),
            accent_ring: rgba(18, 118, 240, 0.22),
            text_primary: hex(8, 22, 42),
            text_secondary: hex(34, 58, 88),
            text_muted: hex(74, 98, 128),
            tool_fg: hex(4, 102, 74),
            status_success: hex(15, 138, 95),
            status_danger: hex(225, 29, 72),
            hairline: rgba(12, 34, 68, 0.06),
            bubble_shadow: rgba(12, 38, 78, 0.10),
            scrollbar_thumb: rgba(12, 34, 68, 0.18),
            close_hover_bg: rgba(244, 63, 94, 0.20),
            close_hover_fg: hex(190, 18, 60),
        },
        syntax,
        kit_palette: kit,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::motion::ThemeEngine;
    use crate::recipes::{
        appearance_popover, primary_button, prompt_composer, secondary_button,
        segmented_tabs_sliding, AppearanceActions, AppearanceEvent, ComposerProps, TabItem,
    };
    use crate::theme::{GlassTier, LiuliPalette, StylePreset};
    use prism_core::{Element, ThemeId, UiContext, WidgetId};
    use prism_math::{PhysicalPx, Point};
    use std::sync::Arc;

    #[test]
    fn liquid_crystal_presets_metadata_roundtrip_and_surface_tokens() {
        let presets = StylePreset::all_liquid_presets();
        assert_eq!(presets.len(), 4);

        for preset in presets {
            assert!(preset.is_glass());
            assert!(preset.is_liquid_crystal());
            assert_eq!(preset.is_dark(), !preset.is_light());
            assert_eq!(preset.display_name(), preset.label());
            assert_eq!(StylePreset::from_slug(preset.slug()), Some(preset));
            assert_eq!(StylePreset::from_cli_name(preset.slug()), Some(preset));

            let theme = preset.resolve(None);
            assert!(theme.is_glass);
            assert_eq!(theme.surface.window_opacity, 1.0);
            let expected_curve = match preset {
                StylePreset::LiquidCrystal { palette } if palette.uses_gallery_backdrop() => 0.38,
                _ => 1.0,
            };
            assert_eq!(theme.surface.curved_glass, expected_curve);
            assert!(theme.surface.liquid_lens > 0.5 && theme.surface.liquid_lens <= 1.0);
            let bd = theme.backdrop().expect("liquid preset must have optical backdrop");
            assert_eq!(bd.curved_glass, expected_curve);
            assert!(bd.wallpaper_bytes.is_some());
            assert_eq!(bd.blur_radius_px, LIQUID_DEFAULT_BLUR_PX);
        }

        assert!(StylePreset::LiquidCrystal { palette: LiquidPalette::Aurora }.is_dark());
        assert!(StylePreset::LiquidCrystal { palette: LiquidPalette::Daylight }.is_light());
        assert!(StylePreset::LiquidCrystal { palette: LiquidPalette::ObsidianSlate }.is_dark());
        assert!(StylePreset::LiquidCrystal { palette: LiquidPalette::GalleryWhite }.is_light());
        assert_eq!(
            StylePreset::from_slug("aurora"),
            Some(StylePreset::LiquidCrystal { palette: LiquidPalette::Aurora })
        );
        assert_eq!(
            StylePreset::from_slug("daylight"),
            Some(StylePreset::LiquidCrystal { palette: LiquidPalette::Daylight })
        );
        assert_eq!(
            StylePreset::from_slug("liquid-slate"),
            Some(StylePreset::LiquidCrystal { palette: LiquidPalette::ObsidianSlate })
        );
        assert_eq!(
            StylePreset::from_cli_name("slate"),
            Some(StylePreset::LiquidCrystal { palette: LiquidPalette::ObsidianSlate })
        );
        assert_eq!(
            StylePreset::from_slug("liquid-gallery"),
            Some(StylePreset::LiquidCrystal { palette: LiquidPalette::GalleryWhite })
        );
        assert_eq!(
            StylePreset::from_cli_name("gallery"),
            Some(StylePreset::LiquidCrystal { palette: LiquidPalette::GalleryWhite })
        );
        assert_eq!(
            StylePreset::LiquidCrystal { palette: LiquidPalette::ObsidianSlate }.display_name(),
            "曜石石板"
        );
        assert_eq!(
            StylePreset::LiquidCrystal { palette: LiquidPalette::GalleryWhite }.display_name(),
            "画廊白璃"
        );

        // 既有 8 套预设保持 curved_glass == 0.0 / liquid_lens == 0.0 零回归
        for pal in LiuliPalette::ALL {
            let t = StylePreset::Liuli { palette: pal, tier: GlassTier::Balanced }.resolve(None);
            assert_eq!(t.surface.curved_glass, 0.0);
            assert_eq!(t.surface.liquid_lens, 0.0);
        }
        for solid in StylePreset::all_solid_presets() {
            let t = solid.resolve(None);
            assert_eq!(t.surface.curved_glass, 0.0);
            assert_eq!(t.surface.liquid_lens, 0.0);
        }
    }

    #[test]
    fn cached_optical_backdrop_and_theme_engine_custom_wallpaper_override() {
        let (k1, b1) = cached_liquid_backdrop_bmp(false);
        let (k2, b2) = cached_liquid_backdrop_bmp(false);
        assert_eq!(k1, k2);
        assert!(Arc::ptr_eq(&b1, &b2), "optical backdrop bmp must be cached once");

        let (sk1, sb1) = crate::theme::cached_gallery_backdrop_bmp(true);
        let (sk2, sb2) = crate::theme::cached_gallery_backdrop_bmp(true);
        let (gk1, gb1) = crate::theme::cached_gallery_backdrop_bmp(false);
        assert_eq!(sk1, sk2);
        assert_ne!(sk1, gk1);
        assert!(Arc::ptr_eq(&sb1, &sb2), "gallery slate backdrop bmp must be cached once");
        assert!(gb1.starts_with(b"BM"));

        let mut engine = ThemeEngine::new(StylePreset::LiquidCrystal {
            palette: LiquidPalette::ObsidianSlate,
        });
        let default_bd = engine.scene_backdrop().expect("slate backdrop");
        assert_eq!(default_bd.curved_glass, 0.38);
        assert_eq!(default_bd.wallpaper_key, sk1);

        let custom: Arc<[u8]> = Arc::from([0x42u8, 0x4Du8, 0x00, 0x01]);
        engine.set_custom_wallpaper(777, Some(custom));
        let override_bd = engine.backdrop().expect("custom wallpaper backdrop");
        assert_eq!(override_bd.wallpaper_key, 777);
        assert_eq!(override_bd.curved_glass, 0.38);

        engine.clear_custom_wallpaper();
        let restored = engine.backdrop().expect("restored slate backdrop");
        assert_eq!(restored.wallpaper_key, sk1);

        engine.switch_preset(
            StylePreset::LiquidCrystal { palette: LiquidPalette::GalleryWhite },
            None,
        );
        let gallery_bd = engine.scene_backdrop().expect("gallery white backdrop");
        assert_eq!(gallery_bd.wallpaper_key, gk1);
        assert_eq!(gallery_bd.curved_glass, 0.38);
    }

    #[test]
    fn appearance_actions_and_standard_controls_adapt_to_liquid_crystal() {
        let actions = AppearanceActions::from_base(9000);
        assert!(actions.liquid_gallery < 9096, "AppearanceActions must stay within 96 reserved slots");
        assert_eq!(actions.liquid_slate, 9076);
        assert_eq!(actions.liquid_gallery, 9077);

        let mut engine = ThemeEngine::default();
        let origin = Point::new(PhysicalPx(880.0), PhysicalPx(44.0));
        assert_eq!(
            actions.handle_action(actions.liquid_aurora, &mut engine, Some(origin)),
            Some(AppearanceEvent::PresetChanged(StylePreset::LiquidCrystal {
                palette: LiquidPalette::Aurora
            }))
        );
        assert!(engine.needs_animation_frame(), "switching to liquid preset triggers ripple");
        assert!(engine.preset().is_liquid_crystal());

        let ctx = UiContext::new(ThemeId::InkNight);
        let theme = engine.theme().clone();
        let pri = primary_button(&ctx, &theme, WidgetId::from_label("lq_p"), 1, "保存", None);
        let sec = secondary_button(&ctx, &theme, WidgetId::from_label("lq_s"), 2, "预览", false);
        assert!(pri.liquid_lens > 0.5 && pri.glass_strength > 0.8);
        assert!(sec.liquid_lens > 0.5 && sec.glass_strength > 0.8);

        let tabs = segmented_tabs_sliding(
            &ctx,
            &theme,
            &[
                TabItem { id: WidgetId::from_label("lq_t0"), action_tag: 3, label: "预设", active: true },
                TabItem { id: WidgetId::from_label("lq_t1"), action_tag: 4, label: "调参", active: false },
            ],
            0.0,
            Some(280.0),
        );
        if let Element::Div(pill_layer) = &tabs.children[0] {
            if let Element::Div(pill) = &pill_layer.children[0] {
                assert!(pill.liquid_lens > 0.5);
            }
        }
        let _composer = prompt_composer(
            &ctx,
            &theme,
            &ComposerProps {
                input_id: WidgetId::from_label("lq_in"),
                send_btn_id: WidgetId::from_label("lq_send"),
                send_action_tag: 5,
                placeholder: "输入...",
                send_label: "发送",
                attachment_label: None,
                clear_attachment_id: None,
                clear_attachment_tag: None,
            },
        );
        let pop = appearance_popover(&ctx, &engine, 1.0, &actions);
        fn has_liquid_lens_div(el: &Element) -> bool {
            match el {
                Element::Div(d) => d.liquid_lens > 0.005 || d.children.iter().any(has_liquid_lens_div),
                _ => false,
            }
        }
        assert!(
            !has_liquid_lens_div(&Element::Div(pop)),
            "Overlay appearance popover must not emit liquid_lens controls that capture occluded Base UI text"
        );

        assert_eq!(
            actions.handle_action(actions.liquid_daylight, &mut engine, None),
            Some(AppearanceEvent::PresetChanged(StylePreset::LiquidCrystal {
                palette: LiquidPalette::Daylight
            }))
        );
        assert!(engine.theme().is_light);
        assert!(engine.theme().surface.liquid_lens > 0.5);

        assert_eq!(
            actions.handle_action(actions.liquid_slate, &mut engine, Some(origin)),
            Some(AppearanceEvent::PresetChanged(StylePreset::LiquidCrystal {
                palette: LiquidPalette::ObsidianSlate
            }))
        );
        assert!(engine.needs_animation_frame(), "switching to liquid-slate triggers ripple");
        assert!(!engine.theme().is_light);
        assert_eq!(engine.theme().surface.curved_glass, 0.38);

        assert_eq!(
            actions.handle_action(actions.liquid_gallery, &mut engine, Some(origin)),
            Some(AppearanceEvent::PresetChanged(StylePreset::LiquidCrystal {
                palette: LiquidPalette::GalleryWhite
            }))
        );
        assert!(engine.theme().is_light);
        assert_eq!(engine.theme().surface.curved_glass, 0.38);
        let pop_gallery = appearance_popover(&ctx, &engine, 1.0, &actions);
        assert!(!has_liquid_lens_div(&Element::Div(pop_gallery)));

        // 既有预设按钮不启用 liquid_lens
        let solid_theme = StylePreset::NordicClean.resolve(None);
        let solid_pri = primary_button(&ctx, &solid_theme, WidgetId::from_label("sp"), 1, "保存", None);
        assert_eq!(solid_pri.liquid_lens, 0.0);
    }
}
