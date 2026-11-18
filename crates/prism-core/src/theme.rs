//! 响应式主题上下文与设计系统 Token 解析（严格对齐 assets/themes/nordic-frost.toml 与 ink-night.toml）

use prism_math::Color;
use std::collections::HashMap;

const NORDIC_FROST_TOML: &str = include_str!("../../../assets/themes/nordic-frost.toml");
const INK_NIGHT_TOML: &str = include_str!("../../../assets/themes/ink-night.toml");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ThemeId {
    NordicFrost,
    InkNight,
}

impl ThemeId {
    pub const fn slug(self) -> &'static str {
        match self {
            Self::NordicFrost => "nordic-frost",
            Self::InkNight => "ink-night",
        }
    }

    pub const fn display_name_zh(self) -> &'static str {
        match self {
            Self::NordicFrost => "北欧冷雾",
            Self::InkNight => "墨夜纯读",
        }
    }

    pub const fn is_dark(self) -> bool {
        matches!(self, Self::InkNight)
    }

    pub const fn toggle(self) -> Self {
        match self {
            Self::NordicFrost => Self::InkNight,
            Self::InkNight => Self::NordicFrost,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub bg_canvas: Color,
    pub bg_card: Color,
    pub bg_elevated: Color,
    pub bg_subtle: Color,
    pub bg_hover: Color,
    pub bg_pressed: Color,
    pub bg_code_inline: Color,
    pub bg_code_block: Color,

    pub accent_primary: Color,
    pub accent_hover: Color,
    pub accent_pressed: Color,
    pub accent_subtle: Color,
    pub accent_muted: Color,
    pub accent_on_primary: Color,

    pub border_subtle: Color,
    pub border_default: Color,
    pub border_strong: Color,
    pub border_focus: Color,

    pub text_primary: Color,
    pub text_secondary: Color,
    pub text_muted: Color,
    pub text_disabled: Color,
    pub text_inverse: Color,

    pub status_success: Color,
    pub status_warning: Color,
    pub status_danger: Color,
    pub shadow_card: Color,
}

impl ThemePalette {
    pub fn nordic_frost() -> Self {
        Self::from_toml(NORDIC_FROST_TOML, false)
    }

    pub fn ink_night() -> Self {
        Self::from_toml(INK_NIGHT_TOML, true)
    }

    fn from_toml(raw: &str, is_dark: bool) -> Self {
        let map = parse_flat_toml_strings(raw);
        let get_c = |key: &str, fallback: &str| -> Color {
            map.get(key)
                .and_then(|s| Color::from_hex(s))
                .or_else(|| Color::from_hex(fallback))
                .unwrap_or(Color::BLACK)
        };

        Self {
            bg_canvas: get_c("palette.bg_canvas", if is_dark { "#16181D" } else { "#F1F5F9" }),
            bg_card: get_c("palette.bg_card", if is_dark { "#1B1E25" } else { "#FFFFFF" }),
            bg_elevated: get_c("palette.bg_elevated", if is_dark { "#21252E" } else { "#FFFFFF" }),
            bg_subtle: get_c("palette.bg_subtle", if is_dark { "#20242D" } else { "#E8EEF5" }),
            bg_hover: get_c("palette.bg_hover", if is_dark { "#262B36" } else { "#E2E8F0" }),
            bg_pressed: get_c("palette.bg_pressed", if is_dark { "#2E3442" } else { "#CBD5E1" }),
            bg_code_inline: get_c("palette.bg_code_inline", if is_dark { "#252934" } else { "#E2E8F0" }),
            bg_code_block: get_c("palette.bg_code_block", if is_dark { "#13151A" } else { "#F8FAFC" }),

            accent_primary: get_c("palette.accent_primary", if is_dark { "#7AA2F7" } else { "#0284C7" }),
            accent_hover: get_c("palette.accent_hover", if is_dark { "#89B4FA" } else { "#0369A1" }),
            accent_pressed: get_c("palette.accent_pressed", if is_dark { "#5D87E0" } else { "#075985" }),
            accent_subtle: get_c("palette.accent_subtle", if is_dark { "#1F2940" } else { "#E0F2FE" }),
            accent_muted: get_c("palette.accent_muted", if is_dark { "#2B3B5E" } else { "#BAE6FD" }),
            accent_on_primary: get_c("palette.accent_on_primary", if is_dark { "#111318" } else { "#FFFFFF" }),

            border_subtle: get_c("palette.border_subtle", if is_dark { "#252932" } else { "#E2E8F0" }),
            border_default: get_c("palette.border_default", if is_dark { "#2E3440" } else { "#CBD5E1" }),
            border_strong: get_c("palette.border_strong", if is_dark { "#434C5E" } else { "#94A3B8" }),
            border_focus: get_c("palette.border_focus", if is_dark { "#7AA2F7" } else { "#0284C7" }),

            text_primary: get_c("palette.text_primary", if is_dark { "#D8DCE3" } else { "#0F172A" }),
            text_secondary: get_c("palette.text_secondary", if is_dark { "#A6B0C0" } else { "#334155" }),
            text_muted: get_c("palette.text_muted", if is_dark { "#758094" } else { "#64748B" }),
            text_disabled: get_c("palette.text_disabled", if is_dark { "#4E5666" } else { "#94A3B8" }),
            text_inverse: get_c("palette.text_inverse", if is_dark { "#16181D" } else { "#F8FAFC" }),

            status_success: get_c("palette.status_success", if is_dark { "#73DACA" } else { "#0D9488" }),
            status_warning: get_c("palette.status_warning", if is_dark { "#E0AF68" } else { "#D97706" }),
            status_danger: get_c("palette.status_danger", if is_dark { "#F7768E" } else { "#DC2626" }),
            shadow_card: if is_dark {
                Color::rgba(0.0, 0.0, 0.0, 0.30)
            } else {
                Color::rgba(0.059, 0.090, 0.165, 0.055)
            },
        }
    }

    /// 铁律 7：在线性光强空间内对整套主题调色板执行弹簧平滑过渡插值
    pub fn lerp_linear(a: &Self, b: &Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        if t <= 0.0001 {
            return *a;
        }
        if t >= 0.9999 {
            return *b;
        }
        Self {
            bg_canvas: a.bg_canvas.lerp_linear(b.bg_canvas, t),
            bg_card: a.bg_card.lerp_linear(b.bg_card, t),
            bg_elevated: a.bg_elevated.lerp_linear(b.bg_elevated, t),
            bg_subtle: a.bg_subtle.lerp_linear(b.bg_subtle, t),
            bg_hover: a.bg_hover.lerp_linear(b.bg_hover, t),
            bg_pressed: a.bg_pressed.lerp_linear(b.bg_pressed, t),
            bg_code_inline: a.bg_code_inline.lerp_linear(b.bg_code_inline, t),
            bg_code_block: a.bg_code_block.lerp_linear(b.bg_code_block, t),
            accent_primary: a.accent_primary.lerp_linear(b.accent_primary, t),
            accent_hover: a.accent_hover.lerp_linear(b.accent_hover, t),
            accent_pressed: a.accent_pressed.lerp_linear(b.accent_pressed, t),
            accent_subtle: a.accent_subtle.lerp_linear(b.accent_subtle, t),
            accent_muted: a.accent_muted.lerp_linear(b.accent_muted, t),
            accent_on_primary: a.accent_on_primary.lerp_linear(b.accent_on_primary, t),
            border_subtle: a.border_subtle.lerp_linear(b.border_subtle, t),
            border_default: a.border_default.lerp_linear(b.border_default, t),
            border_strong: a.border_strong.lerp_linear(b.border_strong, t),
            border_focus: a.border_focus.lerp_linear(b.border_focus, t),
            text_primary: a.text_primary.lerp_linear(b.text_primary, t),
            text_secondary: a.text_secondary.lerp_linear(b.text_secondary, t),
            text_muted: a.text_muted.lerp_linear(b.text_muted, t),
            text_disabled: a.text_disabled.lerp_linear(b.text_disabled, t),
            text_inverse: a.text_inverse.lerp_linear(b.text_inverse, t),
            status_success: a.status_success.lerp_linear(b.status_success, t),
            status_warning: a.status_warning.lerp_linear(b.status_warning, t),
            status_danger: a.status_danger.lerp_linear(b.status_danger, t),
            shadow_card: a.shadow_card.lerp_linear(b.shadow_card, t),
        }
    }
}

fn parse_flat_toml_strings(src: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let mut section = String::new();
    for raw_line in src.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if let Some(sec) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            section = sec.trim().to_string();
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            let key = k.trim();
            let val = v.trim().trim_matches('"');
            let full_key = if section.is_empty() {
                key.to_string()
            } else {
                format!("{section}.{key}")
            };
            out.insert(full_key, val.to_string());
        }
    }
    out
}
