//! 「琉璃 Liuli」v0.6 纯 GPU 毛玻璃主题 Token 构建器（5 套完整色阶 × 3 档通透磨砂，锁死模式 A）

use crate::glass_palettes::{hex, rgba, spec_for};
use prism_core::{SceneBackdrop, ThemePalette};
use prism_math::Color;

pub const MIN_BLUR_RADIUS_PX: f32 = 10.0;
pub const MAX_BLUR_RADIUS_PX: f32 = 36.0;
pub const BLUR_PRESETS_PX: [u32; 5] = [12, 18, 22, 28, 32];

/// 5 套完整琉璃主题（默认 `TwilightInk` 微光夜璃 + 4 套明亮日间琉璃）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GlassPalette {
    TwilightInk,
    IceSky,
    SakuraDay,
    MorningAmber,
    NordicFrost,
}

impl GlassPalette {
    #[cfg(test)]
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

    pub const fn full_label_zh(self) -> &'static str {
        match self {
            Self::TwilightInk => "微光夜璃",
            Self::IceSky => "晴空冰璃",
            Self::SakuraDay => "晴樱粉璃",
            Self::MorningAmber => "晨光和纸",
            Self::NordicFrost => "北欧浅霜",
        }
    }

    pub const fn popover_label_zh(self) -> &'static str {
        match self {
            Self::TwilightInk => "微光夜璃（柔和深色）",
            _ => self.full_label_zh(),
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

    pub fn from_cli(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "twilight-ink" | "twilight" | "ink" | "dark" => Some(Self::TwilightInk),
            "ice-sky" | "mist-slate" | "ice-cyan" | "ice" | "cyan" | "sky" => Some(Self::IceSky),
            "sakura-day" | "dusk-sakura" | "sakura-mist" | "sakura" | "pink" => Some(Self::SakuraDay),
            "morning-amber" | "smoked-amber" | "amber-sunset" | "amber" | "sunset" | "paper" => Some(Self::MorningAmber),
            "nordic-frost" | "nordic" | "frost" | "emerald-glade" | "emerald" => Some(Self::NordicFrost),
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
        match self { Self::Airy => "airy", Self::Balanced => "balanced", Self::Frosted => "frosted" }
    }

    pub const fn short_label_zh(self) -> &'static str {
        match self { Self::Airy => "清透", Self::Balanced => "平衡", Self::Frosted => "浓霜" }
    }

    pub const fn blur_radius_px(self) -> f32 {
        match self { Self::Airy => 12.0, Self::Balanced => 22.0, Self::Frosted => 32.0 }
    }

    pub const fn grain_strength(self) -> f32 {
        match self { Self::Airy => 0.16, Self::Balanced => 0.24, Self::Frosted => 0.34 }
    }

    pub fn from_cli(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "airy" | "light" | "clear" => Some(Self::Airy),
            "balanced" | "default" | "medium" => Some(Self::Balanced),
            "frosted" | "heavy" | "deep" => Some(Self::Frosted),
            _ => None,
        }
    }
}

/// 轻量语法高亮 5 色表（对应 HTML `--syn-kw/fn/num/str/cmt` + `--code-fg`）
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SyntaxColors {
    pub code_fg: Color,
    pub kw: Color,
    pub func: Color,
    pub num: Color,
    pub str_lit: Color,
    pub cmt: Color,
}

/// 单套 `(GlassPalette, GlassTier, blur_radius_px)` 精确视觉 Token
#[derive(Debug, Clone, Copy)]
pub struct GlassThemeTokens {
    pub glass_enabled: bool,
    pub is_light: bool,
    pub backdrop: SceneBackdrop,
    pub ui_palette: ThemePalette,
    pub root_bg: Color,
    pub accent: Color,
    pub accent_hover: Color,
    pub accent_fg: Color,
    pub accent_soft: Color,
    pub accent_soft_border: Color,
    pub focus_shadow: Color,
    pub card_hover_sheen: f32,
    pub hairline: Color,
    pub text_primary: Color,
    pub text_secondary: Color,
    pub text_muted: Color,
    pub hover_fill: Color,
    pub active_fill: Color,
    pub topbar_active_fill: Color,
    pub input_subtle: Color,
    pub input_border: Color,
    pub tab_track_bg: Color,
    pub tab_active_bg: Color,
    pub tab_active_shadow: Color,
    pub secondary_btn_bg: Color,
    pub secondary_btn_hover_bg: Color,
    pub secondary_btn_border: Color,
    pub secondary_btn_shadow: Color,
    pub scrollbar_thumb: Color,
    pub close_hover_bg: Color,
    pub close_hover_fg: Color,
    pub topbar_bg: Color,
    pub sidebar_bg: Color,
    pub inspector_bg: Color,
    pub canvas_wash: Color,
    pub footer_bg: Color,
    pub surface_glass: f32,
    pub user_bubble_bg: Color,
    pub user_bubble_fg: Color,
    pub user_bubble_border: Color,
    pub user_bubble_glass: f32,
    pub user_bubble_rim: f32,
    pub agent_bubble_bg: Color,
    pub agent_bubble_border: Color,
    pub agent_bubble_glass: f32,
    pub agent_bubble_rim: f32,
    pub bubble_shadow: Color,
    pub composer_bg: Color,
    pub composer_border: Color,
    pub composer_glass: f32,
    pub composer_rim: f32,
    pub popover_bg: Color,
    pub popover_border: Color,
    pub popover_glass: f32,
    pub popover_rim: f32,
    pub popover_shadow: Color,
    pub tool_fg: Color,
    pub status_green: Color,
    pub status_err: Color,
    pub code_inline_fg: Color,
    pub code_block_bg: Color,
    pub code_header_bg: Color,
    pub code_block_border: Color,
    pub syntax: SyntaxColors,
}

/// 生成完整琉璃主题 Token（5 配色 × 3 档位 × 独立微调模糊半径 `10..=36`）
pub fn build_glass_tokens(
    palette: GlassPalette,
    tier: GlassTier,
    blur_radius_px: f32,
) -> GlassThemeTokens {
    let s = spec_for(palette);
    let blur = blur_radius_px.clamp(MIN_BLUR_RADIUS_PX, MAX_BLUR_RADIUS_PX);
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
    };
    let mut ui_palette = if s.is_light { ThemePalette::nordic_frost() } else { ThemePalette::ink_night() };
    ui_palette.accent_primary = s.accent;
    ui_palette.accent_on_primary = s.accent_fg;
    ui_palette.text_primary = s.text_primary;
    ui_palette.text_secondary = s.text_secondary;
    ui_palette.text_muted = s.text_muted;
    ui_palette.border_subtle = s.hairline;
    ui_palette.border_default = s.popover_border;
    ui_palette.border_focus = s.accent;

    let accent_hover = if s.is_light {
        s.accent.lerp_linear(Color::BLACK, 0.08)
    } else {
        s.accent.lerp_linear(Color::WHITE, 0.14)
    };
    let (user_rim, agent_rim, comp_rim, pop_rim) = if s.is_light {
        (0.00_f32, 0.05_f32, 0.06_f32, 0.08_f32)
    } else {
        (0.08_f32, 0.16_f32, 0.18_f32, 0.20_f32)
    };
    let (
        topbar_active_fill, input_border, tab_track_bg, tab_active_bg, tab_active_shadow,
        secondary_btn_bg, secondary_btn_hover_bg, secondary_btn_border, secondary_btn_shadow,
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

    GlassThemeTokens {
        glass_enabled: true, is_light: s.is_light,
        backdrop, ui_palette, root_bg: Color::TRANSPARENT,
        accent: s.accent, accent_hover, accent_fg: s.accent_fg,
        accent_soft: s.accent_soft, accent_soft_border: s.accent_soft_border,
        focus_shadow: s.focus_shadow, card_hover_sheen: if s.is_light { 0.48 } else { 0.58 },
        hairline: s.hairline,
        text_primary: s.text_primary, text_secondary: s.text_secondary, text_muted: s.text_muted,
        hover_fill: s.hover_fill, active_fill: s.active_fill, topbar_active_fill,
        input_subtle: s.input_subtle, input_border,
        tab_track_bg, tab_active_bg, tab_active_shadow,
        secondary_btn_bg, secondary_btn_hover_bg, secondary_btn_border, secondary_btn_shadow,
        scrollbar_thumb,
        close_hover_bg: rgba(244, 63, 94, 0.22),
        close_hover_fg: if s.is_light { hex(190, 18, 60) } else { hex(253, 164, 175) },
        topbar_bg: rgba(s.topbar_rgb[0], s.topbar_rgb[1], s.topbar_rgb[2], a.topbar),
        sidebar_bg: rgba(s.sidebar_rgb[0], s.sidebar_rgb[1], s.sidebar_rgb[2], a.sidebar),
        inspector_bg: rgba(s.inspector_rgb[0], s.inspector_rgb[1], s.inspector_rgb[2], a.inspector),
        canvas_wash: rgba(s.canvas_rgb[0], s.canvas_rgb[1], s.canvas_rgb[2], a.canvas),
        footer_bg: s.footer_bg, surface_glass: 0.90,
        user_bubble_bg: rgba(s.user_rgb[0], s.user_rgb[1], s.user_rgb[2], a.user),
        user_bubble_fg: s.user_fg, user_bubble_border: s.user_border,
        user_bubble_glass: 0.88, user_bubble_rim: user_rim,
        agent_bubble_bg: rgba(s.agent_rgb[0], s.agent_rgb[1], s.agent_rgb[2], a.agent),
        agent_bubble_border: s.agent_border, agent_bubble_glass: 0.88, agent_bubble_rim: agent_rim,
        bubble_shadow: s.bubble_shadow,
        composer_bg: rgba(s.composer_rgb[0], s.composer_rgb[1], s.composer_rgb[2], a.composer),
        composer_border: s.composer_border, composer_glass: 0.90, composer_rim: comp_rim,
        popover_bg: s.popover_bg, popover_border: s.popover_border,
        popover_glass: 0.95, popover_rim: pop_rim,
        popover_shadow: rgba(0, 0, 0, if s.is_light { 0.18 } else { 0.42 }),
        tool_fg: s.tool_fg, status_green: hex(52, 211, 153),
        status_err: if s.is_light { hex(225, 29, 72) } else { hex(251, 113, 133) },
        code_inline_fg: s.code_inline_fg, code_block_bg: s.code_block_bg,
        code_header_bg: s.code_header_bg, code_block_border: s.code_block_border, syntax: s.syntax,
    }
}

/// 纯色降级 Token（用于 `--light` 无毛玻璃兼容验证）
pub fn build_solid_fallback_tokens(
    pal: &ThemePalette,
    palette: GlassPalette,
    tier: GlassTier,
    blur_radius_px: f32,
) -> GlassThemeTokens {
    let mut tk = build_glass_tokens(palette, tier, blur_radius_px);
    tk.glass_enabled = false;
    tk.ui_palette = *pal;
    tk.root_bg = pal.bg_canvas;
    tk.topbar_bg = pal.bg_card;
    tk.sidebar_bg = pal.bg_card;
    tk.inspector_bg = pal.bg_card;
    tk.canvas_wash = pal.bg_canvas;
    tk.footer_bg = pal.bg_card;
    tk.composer_bg = pal.bg_card;
    tk.agent_bubble_bg = pal.bg_card;
    tk.user_bubble_bg = pal.accent_subtle;
    tk.user_bubble_fg = pal.text_primary;
    tk.popover_bg = pal.bg_elevated;
    tk.surface_glass = 0.0;
    tk.user_bubble_glass = 0.0;
    tk.user_bubble_rim = 0.0;
    tk.agent_bubble_glass = 0.0;
    tk.agent_bubble_rim = 0.0;
    tk.composer_glass = 0.0;
    tk.composer_rim = 0.0;
    tk.popover_glass = 0.0;
    tk.popover_rim = 0.0;
    tk.card_hover_sheen = 0.0;
    tk
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_fifteen_combinations_lock_mode_a_and_restrained_rim() {
        for pal in GlassPalette::ALL {
            for tier in GlassTier::ALL {
                let tk = build_glass_tokens(pal, tier, tier.blur_radius_px());
                assert!(tk.glass_enabled);
                assert_eq!(tk.backdrop.window_opacity, 1.0);
                assert_eq!(tk.backdrop.blur_radius_px, tier.blur_radius_px());
                if tk.is_light {
                    assert!(tk.user_bubble_rim <= 0.06);
                    assert!(tk.user_bubble_border.a <= 0.125);
                    assert!(tk.agent_bubble_border.a <= 0.045);
                    assert!(tk.hairline.a <= 0.03);
                } else {
                    assert!(tk.user_bubble_rim <= 0.12);
                    assert!(tk.agent_bubble_rim <= 0.20);
                    assert!(tk.hairline.a <= 0.05);
                }
                assert!(tk.card_hover_sheen >= 0.45 && tk.card_hover_sheen <= 0.60);
            }
        }
    }

    #[test]
    fn cli_parsers_cover_all_five_palettes_and_legacy_aliases() {
        assert_eq!(GlassPalette::from_cli("twilight-ink"), Some(GlassPalette::TwilightInk));
        assert_eq!(GlassPalette::from_cli("ice-sky"), Some(GlassPalette::IceSky));
        assert_eq!(GlassPalette::from_cli("ice-cyan"), Some(GlassPalette::IceSky));
        assert_eq!(GlassPalette::from_cli("sakura-day"), Some(GlassPalette::SakuraDay));
        assert_eq!(GlassPalette::from_cli("sakura-mist"), Some(GlassPalette::SakuraDay));
        assert_eq!(GlassPalette::from_cli("morning-amber"), Some(GlassPalette::MorningAmber));
        assert_eq!(GlassPalette::from_cli("amber-sunset"), Some(GlassPalette::MorningAmber));
        assert_eq!(GlassPalette::from_cli("nordic-frost"), Some(GlassPalette::NordicFrost));
        assert_eq!(GlassPalette::from_cli("unknown"), None);
        assert_eq!(GlassTier::from_cli("airy"), Some(GlassTier::Airy));
        assert_eq!(GlassTier::from_cli("balanced"), Some(GlassTier::Balanced));
        assert_eq!(GlassTier::from_cli("frosted"), Some(GlassTier::Frosted));
    }
}
