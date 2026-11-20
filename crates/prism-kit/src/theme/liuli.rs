//! 「琉璃 Liuli」纯 GPU 毛玻璃家族（5 套精雕色阶 × 3 档通透磨砂，锁死模式 A `window_opacity = 1.0`）

use crate::theme::liuli_data::spec_for;
use crate::theme::tokens::{
    hex, rgba, DesignTheme, MetricsTokens, SemanticTokens, SurfaceTokens, MAX_BLUR_RADIUS_PX,
    MIN_BLUR_RADIUS_PX,
};
use prism_core::{SceneBackdrop, ThemePalette};
use prism_math::Color;

/// 5 套完整琉璃色阶（默认 `TwilightInk` 微光夜璃 + 4 套明亮日间琉璃）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LiuliPalette {
    TwilightInk,
    IceSky,
    SakuraDay,
    MorningAmber,
    NordicFrost,
}

impl LiuliPalette {
    pub const ALL: [Self; 5] = [
        Self::TwilightInk,
        Self::IceSky,
        Self::SakuraDay,
        Self::MorningAmber,
        Self::NordicFrost,
    ];

    pub const fn slug(self) -> &'static str {
        match self {
            Self::TwilightInk => "twilight-ink",
            Self::IceSky => "ice-sky",
            Self::SakuraDay => "sakura-day",
            Self::MorningAmber => "morning-amber",
            Self::NordicFrost => "nordic-frost",
        }
    }

    pub const fn is_light(self) -> bool {
        !matches!(self, Self::TwilightInk)
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::TwilightInk => "微光夜璃",
            Self::IceSky => "晴空冰璃",
            Self::SakuraDay => "晴樱粉璃",
            Self::MorningAmber => "晨光和纸",
            Self::NordicFrost => "北欧浅霜",
        }
    }

    pub const fn popover_label(self) -> &'static str {
        match self {
            Self::TwilightInk => "微光夜璃（柔和深色）",
            _ => self.label(),
        }
    }

    pub const fn swatch_gradient(self) -> (Color, Color, Color) {
        match self {
            Self::TwilightInk => (hex(90, 125, 160), hex(35, 49, 66), rgba(148, 163, 184, 0.38)),
            Self::IceSky => (hex(224, 245, 254), hex(103, 200, 235), rgba(56, 189, 248, 0.43)),
            Self::SakuraDay => (hex(255, 240, 246), hex(244, 166, 196), rgba(244, 114, 182, 0.50)),
            Self::MorningAmber => (hex(255, 249, 235), hex(242, 195, 130), rgba(251, 191, 36, 0.50)),
            Self::NordicFrost => (hex(248, 250, 252), hex(186, 230, 253), rgba(148, 163, 184, 0.43)),
        }
    }

    pub fn from_cli_name(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "twilight-ink" | "twilight" | "ink" | "dark" => Some(Self::TwilightInk),
            "ice-sky" | "mist-slate" | "ice-cyan" | "ice" | "cyan" | "sky" => Some(Self::IceSky),
            "sakura-day" | "dusk-sakura" | "sakura-mist" | "sakura" | "pink" => Some(Self::SakuraDay),
            "morning-amber" | "smoked-amber" | "amber-sunset" | "amber" | "sunset" => {
                Some(Self::MorningAmber)
            }
            "nordic-frost" | "frost" | "emerald-glade" | "emerald" => Some(Self::NordicFrost),
            _ => None,
        }
    }
}

/// 3 档通透与磨砂强度（全档位锁死 `window_opacity = 1.0` 模式 A，0 桌面透穿）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GlassTier {
    Airy,
    Balanced,
    Frosted,
}

impl GlassTier {
    pub const ALL: [Self; 3] = [Self::Airy, Self::Balanced, Self::Frosted];

    pub const fn slug(self) -> &'static str {
        match self {
            Self::Airy => "airy",
            Self::Balanced => "balanced",
            Self::Frosted => "frosted",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Airy => "清透",
            Self::Balanced => "平衡",
            Self::Frosted => "浓霜",
        }
    }

    pub const fn blur_radius_px(self) -> f32 {
        match self {
            Self::Airy => 12.0,
            Self::Balanced => 22.0,
            Self::Frosted => 32.0,
        }
    }

    pub const fn grain_strength(self) -> f32 {
        match self {
            Self::Airy => 0.16,
            Self::Balanced => 0.24,
            Self::Frosted => 0.34,
        }
    }

    pub fn from_cli_name(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "airy" | "light" | "clear" => Some(Self::Airy),
            "balanced" | "default" | "medium" => Some(Self::Balanced),
            "frosted" | "heavy" | "deep" => Some(Self::Frosted),
            _ => None,
        }
    }
}

/// 将指定琉璃色阶、通透档位与可选独立模糊半径解析为完整 `DesignTheme`
pub fn resolve_liuli_theme(
    palette: LiuliPalette,
    tier: GlassTier,
    blur_override: Option<f32>,
) -> DesignTheme {
    let s = spec_for(palette);
    let blur = blur_override
        .unwrap_or_else(|| tier.blur_radius_px())
        .clamp(MIN_BLUR_RADIUS_PX, MAX_BLUR_RADIUS_PX);
    let a = match tier {
        GlassTier::Airy => s.airy,
        GlassTier::Balanced => s.balanced,
        GlassTier::Frosted => s.frosted,
    };

    let backdrop = SceneBackdrop {
        base_top: s.sky_top,
        base_bottom: s.sky_bot,
        orb_a: s.glow1,
        orb_b: s.glow2,
        orb_c: s.ridge,
        blur_radius_px: blur,
        grain_strength: tier.grain_strength(),
        window_opacity: 1.0,
        ..Default::default()
    };

    let mut kit_palette = if s.is_light {
        ThemePalette::nordic_frost()
    } else {
        ThemePalette::ink_night()
    };
    kit_palette.accent_primary = s.accent;
    kit_palette.accent_on_primary = s.accent_fg;
    kit_palette.text_primary = s.text_primary;
    kit_palette.text_secondary = s.text_secondary;
    kit_palette.text_muted = s.text_muted;
    kit_palette.border_subtle = s.hairline;
    kit_palette.border_default = s.popover_border;
    kit_palette.border_focus = s.accent;

    let accent_hover = if s.is_light {
        s.accent.lerp_linear(Color::BLACK, 0.08)
    } else {
        s.accent.lerp_linear(Color::WHITE, 0.14)
    };
    let (user_rim, specular_rim, composer_rim, popover_rim) = if s.is_light {
        (0.00_f32, 0.05_f32, 0.06_f32, 0.08_f32)
    } else {
        (0.08_f32, 0.16_f32, 0.18_f32, 0.20_f32)
    };
    let (
        topbar_active_fill,
        input_border,
        tab_track_bg,
        tab_active_bg,
        tab_active_shadow,
        secondary_btn_bg,
        secondary_btn_hover_bg,
        secondary_btn_border,
        secondary_btn_shadow,
        scrollbar_thumb,
    ) = if s.is_light {
        (
            rgba(15, 23, 42, 0.075),
            rgba(15, 23, 42, 0.055),
            rgba(15, 23, 42, 0.05),
            rgba(255, 255, 255, 0.88),
            rgba(15, 23, 42, 0.09),
            rgba(255, 255, 255, 0.68),
            rgba(255, 255, 255, 0.84),
            rgba(15, 23, 42, 0.065),
            rgba(15, 23, 42, 0.06),
            rgba(15, 23, 42, 0.16),
        )
    } else {
        (
            rgba(255, 255, 255, 0.085),
            rgba(226, 240, 252, 0.065),
            rgba(0, 0, 0, 0.22),
            rgba(255, 255, 255, 0.11),
            rgba(0, 0, 0, 0.24),
            rgba(255, 255, 255, 0.08),
            rgba(255, 255, 255, 0.13),
            rgba(226, 240, 252, 0.08),
            rgba(0, 0, 0, 0.18),
            rgba(226, 240, 252, 0.18),
        )
    };

    let surface_elevated = rgba(s.composer_rgb[0], s.composer_rgb[1], s.composer_rgb[2], a.composer);
    let agent_bubble_bg = rgba(s.agent_rgb[0], s.agent_rgb[1], s.agent_rgb[2], a.agent);

    DesignTheme {
        is_light: s.is_light,
        is_glass: true,
        metrics: MetricsTokens::SHADCN,
        surface: SurfaceTokens {
            backdrop: Some(backdrop),
            glass_strength: 0.90,
            bubble_glass: 0.88,
            popover_glass: 0.95,
            hover_sheen: if s.is_light { 0.48 } else { 0.58 },
            specular_rim,
            composer_rim,
            popover_rim,
            user_rim,
            blur_radius_px: blur,
            window_opacity: 1.0,
            curved_glass: 0.0,
            liquid_lens: 0.0,
        },
        semantic: SemanticTokens {
            root_bg: Color::TRANSPARENT,
            topbar_bg: rgba(s.topbar_rgb[0], s.topbar_rgb[1], s.topbar_rgb[2], a.topbar),
            sidebar_bg: rgba(s.sidebar_rgb[0], s.sidebar_rgb[1], s.sidebar_rgb[2], a.sidebar),
            inspector_bg: rgba(s.inspector_rgb[0], s.inspector_rgb[1], s.inspector_rgb[2], a.inspector),
            canvas_wash: rgba(s.canvas_rgb[0], s.canvas_rgb[1], s.canvas_rgb[2], a.canvas),
            footer_bg: s.footer_bg,
            surface: agent_bubble_bg,
            surface_elevated,
            popover_bg: s.popover_bg,
            popover_border: s.popover_border,
            popover_shadow: rgba(0, 0, 0, if s.is_light { 0.18 } else { 0.42 }),
            input_bg: s.input_bg,
            input_border,
            composer_border: s.composer_border,
            hover_fill: s.hover_fill,
            active_fill: s.active_fill,
            topbar_active_fill,
            tab_track_bg,
            tab_active_bg,
            tab_active_shadow,
            secondary_btn_bg,
            secondary_btn_hover_bg,
            secondary_btn_border,
            secondary_btn_shadow,
            user_bubble_bg: rgba(s.user_rgb[0], s.user_rgb[1], s.user_rgb[2], a.user),
            user_bubble_fg: s.user_fg,
            user_bubble_border: s.user_border,
            agent_bubble_bg,
            agent_bubble_border: s.agent_border,
            code_bg: s.code_bg,
            code_header_bg: s.code_header_bg,
            code_border: s.code_border,
            code_fg: s.syntax.code_fg,
            code_inline_fg: s.code_inline_fg,
            accent: s.accent,
            accent_hover,
            accent_fg: s.accent_fg,
            accent_soft: s.accent_soft,
            accent_border: s.accent_border,
            accent_ring: s.accent_ring,
            text_primary: s.text_primary,
            text_secondary: s.text_secondary,
            text_muted: s.text_muted,
            tool_fg: s.tool_fg,
            status_success: if s.is_light { hex(15, 138, 95) } else { hex(52, 211, 153) },
            status_danger: if s.is_light { hex(225, 29, 72) } else { hex(251, 113, 133) },
            hairline: s.hairline,
            bubble_shadow: s.bubble_shadow,
            scrollbar_thumb,
            close_hover_bg: rgba(244, 63, 94, 0.22),
            close_hover_fg: if s.is_light { hex(190, 18, 60) } else { hex(253, 164, 175) },
        },
        syntax: s.syntax,
        kit_palette,
    }
}
