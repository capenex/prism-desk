//! 「琉璃 Liuli」纯 GPU 毛玻璃多主题 Token 系统（4 组配色 × 3 档透明度/磨砂强度）

use prism_core::{SceneBackdrop, ThemePalette};
use prism_math::Color;

/// 4 组「琉璃」纯 GPU 氛围配色方案
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GlassPalette {
    IceCyan,
    SakuraMist,
    AmberSunset,
    EmeraldGlade,
}

impl GlassPalette {
    pub const ALL: [Self; 4] = [Self::IceCyan, Self::SakuraMist, Self::AmberSunset, Self::EmeraldGlade];

    pub const fn slug(self) -> &'static str {
        match self {
            Self::IceCyan => "ice-cyan",
            Self::SakuraMist => "sakura-mist",
            Self::AmberSunset => "amber-sunset",
            Self::EmeraldGlade => "emerald-glade",
        }
    }

    pub const fn short_label_zh(self) -> &'static str {
        match self {
            Self::IceCyan => "冰川",
            Self::SakuraMist => "樱雾",
            Self::AmberSunset => "琥珀",
            Self::EmeraldGlade => "翠林",
        }
    }

    pub const fn full_label_zh(self) -> &'static str {
        match self {
            Self::IceCyan => "冰川琉璃",
            Self::SakuraMist => "樱雾琉璃",
            Self::AmberSunset => "琥珀晚霞",
            Self::EmeraldGlade => "翠林微光",
        }
    }

    pub const fn swatch_color(self) -> Color {
        match self {
            Self::IceCyan => Color::from_rgba8(39, 178, 198, 255),
            Self::SakuraMist => Color::from_rgba8(232, 130, 168, 255),
            Self::AmberSunset => Color::from_rgba8(230, 155, 86, 255),
            Self::EmeraldGlade => Color::from_rgba8(74, 184, 122, 255),
        }
    }

    pub fn from_cli(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "ice-cyan" | "ice" | "cyan" => Some(Self::IceCyan),
            "sakura-mist" | "sakura" | "pink" => Some(Self::SakuraMist),
            "amber-sunset" | "amber" | "sunset" => Some(Self::AmberSunset),
            "emerald-glade" | "emerald" | "green" => Some(Self::EmeraldGlade),
            _ => None,
        }
    }
}

/// 3 档毛玻璃透明度与磨砂半径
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
        match self { Self::Airy => 12.0, Self::Balanced => 20.0, Self::Frosted => 30.0 }
    }

    pub const fn grain_strength(self) -> f32 {
        match self { Self::Airy => 0.18, Self::Balanced => 0.34, Self::Frosted => 0.48 }
    }

    pub const fn window_opacity(self) -> f32 {
        match self { Self::Airy => 0.90, Self::Balanced => 0.96, Self::Frosted => 0.99 }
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

/// 单套 `(GlassPalette, GlassTier)` 完整视觉与毛玻璃材质 Token
#[derive(Debug, Clone, Copy)]
pub struct GlassThemeTokens {
    pub glass_enabled: bool,
    pub palette: GlassPalette,
    pub tier: GlassTier,
    pub backdrop: SceneBackdrop,
    pub ui_palette: ThemePalette,
    pub root_bg: Color,
    pub titlebar_bg_top: Color,
    pub titlebar_bg_bottom: Color,
    pub panel_bg_top: Color,
    pub panel_bg_bottom: Color,
    pub composer_bg_top: Color,
    pub composer_bg_bottom: Color,
    pub statusbar_bg: Color,
    pub sub_surface: Color,
    pub sub_surface_hover: Color,
    pub sub_surface_active: Color,
    pub panel_border: Color,
    pub panel_border_strong: Color,
    pub panel_glass: f32,
    pub panel_rim: f32,
    pub panel_shadow: Color,
    pub user_bubble_top: Color,
    pub user_bubble_bottom: Color,
    pub user_bubble_border: Color,
    pub user_bubble_glass: f32,
    pub user_bubble_rim: f32,
    pub user_text: Color,
    pub user_pill_bg: Color,
    pub user_pill_border: Color,
    pub user_pill_text: Color,
    pub ai_bubble_top: Color,
    pub ai_bubble_bottom: Color,
    pub ai_bubble_border: Color,
    pub ai_bubble_glass: f32,
    pub ai_bubble_rim: f32,
    pub ai_text_primary: Color,
    pub ai_text_secondary: Color,
    pub ai_text_muted: Color,
    pub ai_badge_bg: Color,
    pub ai_badge_border: Color,
    pub ai_badge_text: Color,
    pub ai_inline_code: Color,
    pub ai_bold_color: Color,
    pub ai_italic_color: Color,
    pub code_card_bg: Color,
    pub code_card_header: Color,
    pub code_card_border: Color,
    pub code_text: Color,
    pub tool_pill_bg: Color,
    pub tool_pill_border: Color,
    pub tool_pill_dot: Color,
    pub tool_pill_text: Color,
    pub tool_err_border: Color,
    pub tool_err_dot: Color,
    pub tool_err_text: Color,
    pub input_bg: Color,
    pub input_border: Color,
    pub input_focus: Color,
    pub input_text: Color,
    pub input_placeholder: Color,
    pub send_btn_bg: Color,
    pub send_btn_hover: Color,
    pub send_btn_border: Color,
    pub send_btn_text: Color,
}

struct PaletteSpec {
    base_top: Color, base_bottom: Color, orb_a: Color, orb_b: Color, orb_c: Color,
    smoke_top: Color, smoke_bottom: Color, code_base: Color,
    accent: Color, accent_bright: Color, accent_on: Color,
    user_top: Color, user_bottom: Color, user_ink: Color, user_pill_bg: Color, user_pill_border: Color,
    text_primary: Color, text_secondary: Color, text_muted: Color,
    badge_bg: Color, badge_border: Color, badge_text: Color, border_tint: Color, tool_base: Color,
}

fn spec_for(palette: GlassPalette) -> PaletteSpec {
    const fn c(r: u8, g: u8, b: u8, a: u8) -> Color { Color::from_rgba8(r, g, b, a) }
    match palette {
        GlassPalette::IceCyan => PaletteSpec {
            base_top: c(14, 42, 62, 255), base_bottom: c(8, 22, 36, 255),
            orb_a: c(56, 212, 232, 224), orb_b: c(118, 184, 248, 204), orb_c: c(39, 178, 198, 212),
            smoke_top: c(11, 29, 43, 255), smoke_bottom: c(7, 20, 32, 255), code_base: c(6, 16, 26, 255),
            accent: c(39, 178, 198, 255), accent_bright: c(104, 232, 246, 255), accent_on: c(7, 24, 34, 255),
            user_top: c(204, 243, 250, 255), user_bottom: c(178, 230, 245, 255), user_ink: c(12, 35, 48, 255),
            user_pill_bg: c(152, 216, 232, 215), user_pill_border: c(92, 186, 208, 190),
            text_primary: c(242, 250, 255, 255), text_secondary: c(194, 222, 236, 255), text_muted: c(142, 180, 198, 255),
            badge_bg: c(24, 72, 92, 225), badge_border: c(96, 224, 240, 170), badge_text: c(138, 242, 252, 255),
            border_tint: c(174, 236, 248, 255), tool_base: c(12, 46, 38, 255),
        },
        GlassPalette::SakuraMist => PaletteSpec {
            base_top: c(44, 22, 54, 255), base_bottom: c(22, 12, 32, 255),
            orb_a: c(244, 144, 184, 224), orb_b: c(180, 130, 242, 204), orb_c: c(232, 130, 168, 210),
            smoke_top: c(32, 18, 42, 255), smoke_bottom: c(22, 12, 31, 255), code_base: c(17, 10, 25, 255),
            accent: c(232, 130, 168, 255), accent_bright: c(252, 178, 208, 255), accent_on: c(42, 14, 30, 255),
            user_top: c(253, 222, 236, 255), user_bottom: c(245, 198, 221, 255), user_ink: c(44, 16, 34, 255),
            user_pill_bg: c(236, 174, 204, 215), user_pill_border: c(212, 128, 168, 190),
            text_primary: c(253, 244, 249, 255), text_secondary: c(228, 202, 220, 255), text_muted: c(184, 152, 178, 255),
            badge_bg: c(74, 32, 62, 225), badge_border: c(244, 160, 198, 175), badge_text: c(255, 204, 226, 255),
            border_tint: c(250, 204, 228, 255), tool_base: c(18, 44, 36, 255),
        },
        GlassPalette::AmberSunset => PaletteSpec {
            base_top: c(52, 28, 18, 255), base_bottom: c(26, 14, 10, 255),
            orb_a: c(246, 168, 94, 226), orb_b: c(232, 122, 98, 198), orb_c: c(230, 155, 86, 214),
            smoke_top: c(38, 23, 16, 255), smoke_bottom: c(26, 15, 11, 255), code_base: c(20, 12, 9, 255),
            accent: c(230, 155, 86, 255), accent_bright: c(252, 198, 134, 255), accent_on: c(44, 22, 8, 255),
            user_top: c(254, 234, 204, 255), user_bottom: c(246, 214, 174, 255), user_ink: c(46, 24, 10, 255),
            user_pill_bg: c(238, 196, 146, 215), user_pill_border: c(210, 148, 86, 190),
            text_primary: c(254, 247, 238, 255), text_secondary: c(232, 210, 188, 255), text_muted: c(188, 160, 136, 255),
            badge_bg: c(78, 44, 20, 225), badge_border: c(246, 184, 116, 175), badge_text: c(255, 220, 168, 255),
            border_tint: c(252, 214, 174, 255), tool_base: c(18, 44, 30, 255),
        },
        GlassPalette::EmeraldGlade => PaletteSpec {
            base_top: c(14, 44, 32, 255), base_bottom: c(8, 24, 18, 255),
            orb_a: c(84, 210, 140, 218), orb_b: c(88, 198, 206, 196), orb_c: c(74, 184, 122, 212),
            smoke_top: c(12, 33, 24, 255), smoke_bottom: c(8, 23, 17, 255), code_base: c(6, 18, 13, 255),
            accent: c(74, 184, 122, 255), accent_bright: c(126, 238, 174, 255), accent_on: c(8, 32, 18, 255),
            user_top: c(208, 245, 222, 255), user_bottom: c(180, 234, 202, 255), user_ink: c(11, 38, 24, 255),
            user_pill_bg: c(152, 220, 182, 215), user_pill_border: c(84, 186, 132, 190),
            text_primary: c(240, 252, 245, 255), text_secondary: c(192, 228, 208, 255), text_muted: c(138, 184, 158, 255),
            badge_bg: c(20, 68, 44, 225), badge_border: c(108, 228, 162, 175), badge_text: c(154, 248, 196, 255),
            border_tint: c(176, 244, 206, 255), tool_base: c(12, 50, 34, 255),
        },
    }
}

/// 生成完整「琉璃 Liuli」毛玻璃主题 Token（4 配色 × 3 透明档位）
pub fn build_glass_tokens(palette: GlassPalette, tier: GlassTier) -> GlassThemeTokens {
    let s = spec_for(palette);
    let (panel_a, ai_a, user_a, code_a, glass_str, rim_str) = match tier {
        GlassTier::Airy => (0.34_f32, 0.52_f32, 0.80_f32, 0.58_f32, 0.92_f32, 0.84_f32),
        GlassTier::Balanced => (0.58, 0.74, 0.88, 0.78, 0.96, 0.68),
        GlassTier::Frosted => (0.82, 0.89, 0.94, 0.90, 1.00, 0.50),
    };
    let backdrop = SceneBackdrop {
        base_top: s.base_top, base_bottom: s.base_bottom,
        orb_a: s.orb_a, orb_b: s.orb_b, orb_c: s.orb_c,
        blur_radius_px: tier.blur_radius_px(),
        grain_strength: tier.grain_strength(),
        window_opacity: tier.window_opacity(),
    };
    let mut ui_palette = ThemePalette::ink_night();
    ui_palette.bg_canvas = s.base_bottom;
    ui_palette.bg_card = s.smoke_top.with_alpha(0.94);
    ui_palette.bg_elevated = s.smoke_top.lerp_linear(Color::WHITE, 0.08).with_alpha(0.96);
    ui_palette.bg_subtle = s.smoke_bottom.lerp_linear(Color::WHITE, 0.06).with_alpha(0.84);
    ui_palette.bg_hover = s.smoke_top.lerp_linear(s.accent, 0.22).with_alpha(0.90);
    ui_palette.bg_pressed = s.smoke_top.lerp_linear(s.accent, 0.34).with_alpha(0.94);
    ui_palette.bg_code_inline = s.code_base.with_alpha(0.88);
    ui_palette.bg_code_block = s.code_base.with_alpha(code_a);
    ui_palette.accent_primary = s.accent_bright;
    ui_palette.accent_hover = s.accent_bright.lerp_linear(Color::WHITE, 0.14);
    ui_palette.accent_pressed = s.accent;
    ui_palette.accent_subtle = s.accent.with_alpha(0.24);
    ui_palette.accent_muted = s.accent_bright.with_alpha(0.55);
    ui_palette.accent_on_primary = s.accent_on;
    ui_palette.border_subtle = s.border_tint.with_alpha(0.22);
    ui_palette.border_default = s.border_tint.with_alpha(0.34);
    ui_palette.border_strong = s.border_tint.with_alpha(0.52);
    ui_palette.border_focus = s.accent_bright;
    ui_palette.text_primary = s.text_primary;
    ui_palette.text_secondary = s.text_secondary;
    ui_palette.text_muted = s.text_muted;
    ui_palette.status_success = Color::from_rgba8(96, 232, 162, 255);
    ui_palette.status_warning = Color::from_rgba8(248, 198, 108, 255);
    ui_palette.status_danger = Color::from_rgba8(252, 128, 142, 255);

    GlassThemeTokens {
        glass_enabled: true, palette, tier, backdrop, ui_palette,
        root_bg: Color::TRANSPARENT,
        titlebar_bg_top: s.smoke_top.with_alpha((panel_a + 0.06).min(0.92)),
        titlebar_bg_bottom: s.smoke_bottom.with_alpha((panel_a + 0.02).min(0.88)),
        panel_bg_top: s.smoke_top.with_alpha(panel_a),
        panel_bg_bottom: s.smoke_bottom.with_alpha((panel_a + 0.06).min(0.92)),
        composer_bg_top: s.smoke_top.with_alpha((panel_a + 0.12).min(0.92)),
        composer_bg_bottom: s.smoke_bottom.with_alpha((panel_a + 0.16).min(0.94)),
        statusbar_bg: s.smoke_bottom.with_alpha((panel_a + 0.08).min(0.92)),
        sub_surface: s.smoke_bottom.with_alpha((panel_a * 0.72).clamp(0.24, 0.72)),
        sub_surface_hover: s.smoke_top.lerp_linear(s.accent, 0.22).with_alpha((panel_a + 0.14).min(0.84)),
        sub_surface_active: s.accent.with_alpha(0.32),
        panel_border: s.border_tint.with_alpha(0.24),
        panel_border_strong: s.border_tint.with_alpha(0.42),
        panel_glass: glass_str, panel_rim: rim_str,
        panel_shadow: Color::from_rgba8(4, 8, 16, 105),
        user_bubble_top: s.user_top.with_alpha(user_a),
        user_bubble_bottom: s.user_bottom.with_alpha((user_a + 0.04).min(0.97)),
        user_bubble_border: Color::WHITE.with_alpha(0.68),
        user_bubble_glass: (glass_str * 0.88).clamp(0.70, 0.96),
        user_bubble_rim: (rim_str + 0.12).min(0.95),
        user_text: s.user_ink, user_pill_bg: s.user_pill_bg,
        user_pill_border: s.user_pill_border, user_pill_text: s.user_ink,
        ai_bubble_top: s.smoke_top.with_alpha(ai_a),
        ai_bubble_bottom: s.smoke_bottom.with_alpha((ai_a + 0.06).min(0.94)),
        ai_bubble_border: s.border_tint.with_alpha(0.28),
        ai_bubble_glass: glass_str, ai_bubble_rim: rim_str,
        ai_text_primary: s.text_primary, ai_text_secondary: s.text_secondary, ai_text_muted: s.text_muted,
        ai_badge_bg: s.badge_bg, ai_badge_border: s.badge_border, ai_badge_text: s.badge_text,
        ai_inline_code: s.accent_bright, ai_bold_color: Color::WHITE, ai_italic_color: s.text_secondary,
        code_card_bg: s.code_base.with_alpha(code_a),
        code_card_header: s.smoke_top.with_alpha((code_a - 0.04).clamp(0.48, 0.92)),
        code_card_border: s.border_tint.with_alpha(0.26), code_text: s.text_primary,
        tool_pill_bg: s.tool_base.with_alpha((ai_a - 0.06).clamp(0.44, 0.86)),
        tool_pill_border: Color::from_rgba8(96, 232, 162, 128),
        tool_pill_dot: Color::from_rgba8(96, 232, 162, 255),
        tool_pill_text: Color::from_rgba8(204, 248, 224, 255),
        tool_err_border: Color::from_rgba8(252, 128, 142, 185),
        tool_err_dot: Color::from_rgba8(252, 128, 142, 255),
        tool_err_text: Color::from_rgba8(255, 206, 212, 255),
        input_bg: s.code_base.with_alpha((panel_a + 0.14).clamp(0.40, 0.88)),
        input_border: s.border_tint.with_alpha(0.32), input_focus: s.accent_bright,
        input_text: s.text_primary, input_placeholder: s.text_muted,
        send_btn_bg: s.accent, send_btn_hover: s.accent_bright,
        send_btn_border: s.accent_bright.with_alpha(0.75), send_btn_text: s.accent_on,
    }
}

/// 传统纯色模式降级 Token（用于用户切回纯色模式或 `--light` 兼容）
pub fn build_solid_fallback_tokens(pal: &ThemePalette, palette: GlassPalette, tier: GlassTier) -> GlassThemeTokens {
    GlassThemeTokens {
        glass_enabled: false, palette, tier, backdrop: SceneBackdrop::default(), ui_palette: *pal,
        root_bg: pal.bg_canvas, titlebar_bg_top: pal.bg_card, titlebar_bg_bottom: pal.bg_card,
        panel_bg_top: pal.bg_card, panel_bg_bottom: pal.bg_card,
        composer_bg_top: pal.bg_card, composer_bg_bottom: pal.bg_card, statusbar_bg: pal.bg_card,
        sub_surface: pal.bg_subtle, sub_surface_hover: pal.bg_hover, sub_surface_active: pal.accent_subtle,
        panel_border: pal.border_subtle, panel_border_strong: pal.border_default,
        panel_glass: 0.0, panel_rim: 0.0, panel_shadow: pal.shadow_card,
        user_bubble_top: pal.accent_subtle, user_bubble_bottom: pal.accent_subtle,
        user_bubble_border: pal.accent_muted, user_bubble_glass: 0.0, user_bubble_rim: 0.0,
        user_text: pal.text_primary, user_pill_bg: pal.bg_card,
        user_pill_border: pal.border_default, user_pill_text: pal.accent_primary,
        ai_bubble_top: pal.bg_card, ai_bubble_bottom: pal.bg_card, ai_bubble_border: pal.border_subtle,
        ai_bubble_glass: 0.0, ai_bubble_rim: 0.0, ai_text_primary: pal.text_primary,
        ai_text_secondary: pal.text_secondary, ai_text_muted: pal.text_muted,
        ai_badge_bg: pal.accent_subtle, ai_badge_border: pal.accent_muted, ai_badge_text: pal.accent_primary,
        ai_inline_code: pal.accent_primary, ai_bold_color: pal.text_primary, ai_italic_color: pal.text_secondary,
        code_card_bg: pal.bg_code_block, code_card_header: pal.bg_subtle,
        code_card_border: pal.border_default, code_text: pal.text_primary,
        tool_pill_bg: pal.bg_card, tool_pill_border: pal.border_subtle,
        tool_pill_dot: pal.status_success, tool_pill_text: pal.text_secondary,
        tool_err_border: pal.status_danger, tool_err_dot: pal.status_danger, tool_err_text: pal.status_danger,
        input_bg: pal.bg_subtle, input_border: pal.border_default, input_focus: pal.border_focus,
        input_text: pal.text_primary, input_placeholder: pal.text_muted,
        send_btn_bg: pal.accent_primary, send_btn_hover: pal.accent_hover,
        send_btn_border: pal.accent_primary, send_btn_text: pal.accent_on_primary,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_twelve_glass_combinations_have_valid_optics_and_contrast() {
        for pal in GlassPalette::ALL {
            for tier in GlassTier::ALL {
                let tk = build_glass_tokens(pal, tier);
                assert!(tk.glass_enabled);
                assert_eq!(tk.backdrop.blur_radius_px, tier.blur_radius_px());
                assert_eq!(tk.backdrop.grain_strength, tier.grain_strength());
                assert_eq!(tk.backdrop.window_opacity, tier.window_opacity());
                assert!(tk.panel_glass > 0.85 && tk.panel_rim >= 0.5);
                assert!(tk.user_bubble_top.r > 0.70 && tk.user_text.r < 0.25);
                assert!(tk.ai_bubble_top.r < 0.20 && tk.ai_text_primary.r > 0.90);
            }
        }
    }

    #[test]
    fn cli_parsers_cover_all_palettes_and_tiers() {
        assert_eq!(GlassPalette::from_cli("ice-cyan"), Some(GlassPalette::IceCyan));
        assert_eq!(GlassPalette::from_cli("sakura-mist"), Some(GlassPalette::SakuraMist));
        assert_eq!(GlassPalette::from_cli("amber-sunset"), Some(GlassPalette::AmberSunset));
        assert_eq!(GlassPalette::from_cli("emerald-glade"), Some(GlassPalette::EmeraldGlade));
        assert_eq!(GlassPalette::from_cli("unknown"), None);
        assert_eq!(GlassTier::from_cli("airy"), Some(GlassTier::Airy));
        assert_eq!(GlassTier::from_cli("balanced"), Some(GlassTier::Balanced));
        assert_eq!(GlassTier::from_cli("frosted"), Some(GlassTier::Frosted));
        assert_eq!(GlassTier::from_cli("unknown"), None);
    }
}
