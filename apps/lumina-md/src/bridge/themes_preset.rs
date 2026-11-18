//! Track B leaf: Exact mapping of Lumina MD's 4 signature themes into prism_core::ThemePalette.

use crate::contract::LuminaThemeId;
use prism_core::ThemePalette;
use prism_math::Color;

fn hex(code: &str) -> Color {
    Color::from_hex(code).unwrap_or(Color::BLACK)
}

pub const fn theme_tagline(id: LuminaThemeId) -> &'static str {
    match id {
        LuminaThemeId::InkNight => "纯色墨夜 #16181D · 零毛玻璃零发光 · 雾蓝 #7AA2F7",
        LuminaThemeId::NordicFrost => "冷调雾白 #F1F5F9 · 冰川蓝 #0284C7 结构标线",
        LuminaThemeId::KyotoEditorial => "温润和纸 #FAF7F2 · 朱红印章 #D93829 + 绀青墨",
        LuminaThemeId::LatexAcademic => "纯白纸面 #FFFFFF · 铅字黑 #111827 · 牛津蓝",
    }
}

pub fn palette_for_theme(id: LuminaThemeId) -> ThemePalette {
    match id {
        LuminaThemeId::InkNight => ThemePalette::ink_night(),
        LuminaThemeId::NordicFrost => ThemePalette::nordic_frost(),
        LuminaThemeId::KyotoEditorial => ThemePalette {
            bg_canvas: hex("#FAF7F2"),
            bg_card: hex("#FFFDF9"),
            bg_elevated: hex("#F4EFE6"),
            bg_subtle: hex("#F5F0E7"),
            bg_hover: hex("#ECE5D8"),
            bg_pressed: hex("#E5DDD0"),
            bg_code_inline: hex("#F4EFE6"),
            bg_code_block: hex("#F4EFE6"),
            accent_primary: hex("#D93829"),
            accent_hover: hex("#B92B1E"),
            accent_pressed: hex("#991B1B"),
            accent_subtle: hex("#FBEAE8"),
            accent_muted: hex("#F4C7C3"),
            accent_on_primary: hex("#FAF7F2"),
            border_subtle: hex("#E5DDD0"),
            border_default: hex("#D7CCB9"),
            border_strong: hex("#C9BFAE"),
            border_focus: hex("#D93829"),
            text_primary: hex("#243447"),
            text_secondary: hex("#3B4959"),
            text_muted: hex("#7A746C"),
            text_disabled: hex("#ACA59B"),
            text_inverse: hex("#FAF7F2"),
            status_success: hex("#4A6B53"),
            status_warning: hex("#B7791F"),
            status_danger: hex("#C53030"),
            shadow_card: Color::rgba(0.141, 0.204, 0.278, 0.065),
        },
        LuminaThemeId::LatexAcademic => ThemePalette {
            bg_canvas: hex("#FFFFFF"),
            bg_card: hex("#FFFFFF"),
            bg_elevated: hex("#F8FAFC"),
            bg_subtle: hex("#F9FAFB"),
            bg_hover: hex("#F1F5F9"),
            bg_pressed: hex("#E5E7EB"),
            bg_code_inline: hex("#F1F5F9"),
            bg_code_block: hex("#F8FAFC"),
            accent_primary: hex("#1D4ED8"),
            accent_hover: hex("#1E40AF"),
            accent_pressed: hex("#1E3A8A"),
            accent_subtle: hex("#EFF6FF"),
            accent_muted: hex("#BFDBFE"),
            accent_on_primary: hex("#FFFFFF"),
            border_subtle: hex("#E5E7EB"),
            border_default: hex("#D1D5DB"),
            border_strong: hex("#9CA3AF"),
            border_focus: hex("#1D4ED8"),
            text_primary: hex("#111827"),
            text_secondary: hex("#1F2937"),
            text_muted: hex("#6B7280"),
            text_disabled: hex("#9CA3AF"),
            text_inverse: hex("#FFFFFF"),
            status_success: hex("#047857"),
            status_warning: hex("#B45309"),
            status_danger: hex("#B91C1C"),
            shadow_card: Color::rgba(0.067, 0.094, 0.153, 0.04),
        },
    }
}
