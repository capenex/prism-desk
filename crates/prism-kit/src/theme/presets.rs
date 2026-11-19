//! 4 大开箱即用风格预设家族（1 套琉璃磨砂 5×3 + 3 套纯色极简 2 DrawCalls 风格）

use crate::theme::liuli::{resolve_liuli_theme, GlassTier, LiuliPalette};
use crate::theme::tokens::{
    hex, rgba, DesignTheme, MetricsTokens, SemanticTokens, SurfaceTokens, SyntaxTokens,
};
use prism_core::ThemePalette;
use prism_math::Color;

/// Prism-Desk 开箱设计系统风格预设（4 大家族）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StylePreset {
    /// 琉璃磨砂家族（5 套色阶 × 3 档通透，纯 GPU 双程模糊，3 DrawCalls）
    Liuli {
        palette: LiuliPalette,
        tier: GlassTier,
    },
    /// 北欧冷雾 · 纯色结构风（冷雾灰白 `#F1F5F9` + 纯白浮卡 + 冰川蓝 `#0284C7`，仅 2 DrawCalls）
    NordicClean,
    /// 墨夜极简 · Linear 暗色风（深炭灰 `#16181D`/`#1C1F26` + 雾蓝 `#7AA2F7`，仅 2 DrawCalls）
    InkMinimal,
    /// 京都和纸 · 温润人文风（和纸米白 `#FAF7F2`/`#F2ECE1` + 墨棕 + 朱红 `#B84A39`，仅 2 DrawCalls）
    KyotoPaper,
}

impl Default for StylePreset {
    fn default() -> Self {
        Self::Liuli {
            palette: LiuliPalette::TwilightInk,
            tier: GlassTier::Balanced,
        }
    }
}

impl StylePreset {
    /// 3 套纯色极简预设列表（`backdrop: None`，仅 2 DrawCalls）
    pub const fn all_solid_presets() -> [Self; 3] {
        [Self::NordicClean, Self::InkMinimal, Self::KyotoPaper]
    }

    /// 是否启用纯 GPU 琉璃毛玻璃
    #[inline]
    pub const fn is_glass(&self) -> bool {
        matches!(self, Self::Liuli { .. })
    }

    /// 是否为明亮主题
    #[inline]
    pub const fn is_light(&self) -> bool {
        match self {
            Self::Liuli { palette, .. } => palette.is_light(),
            Self::NordicClean | Self::KyotoPaper => true,
            Self::InkMinimal => false,
        }
    }

    /// 中文主展示名称
    pub const fn label(&self) -> &'static str {
        match self {
            Self::Liuli { palette, .. } => palette.label(),
            Self::NordicClean => "北欧冷雾",
            Self::InkMinimal => "墨夜极简",
            Self::KyotoPaper => "京都和纸",
        }
    }

    /// 紧凑短标识（适用于顶栏/底栏状态角标）
    pub const fn short_tag(&self) -> &'static str {
        match self {
            Self::Liuli { tier, .. } => tier.label(),
            Self::NordicClean => "纯色·冷雾",
            Self::InkMinimal => "纯色·暗夜",
            Self::KyotoPaper => "纯色·和纸",
        }
    }

    /// 唯一 CLI / 序列化短 slug
    pub const fn slug(&self) -> &'static str {
        match self {
            Self::Liuli { palette, .. } => palette.slug(),
            Self::NordicClean => "nordic-clean",
            Self::InkMinimal => "ink-minimal",
            Self::KyotoPaper => "kyoto-paper",
        }
    }

    /// 外观选择器使用的圆点渐变色标 `(top, bottom, border)`
    pub const fn swatch_gradient(&self) -> (Color, Color, Color) {
        match self {
            Self::Liuli { palette, .. } => palette.swatch_gradient(),
            Self::NordicClean => (hex(255, 255, 255), hex(226, 232, 240), rgba(2, 132, 199, 0.45)),
            Self::InkMinimal => (hex(38, 43, 54), hex(22, 24, 29), rgba(122, 162, 247, 0.48)),
            Self::KyotoPaper => (hex(250, 247, 242), hex(236, 226, 210), rgba(184, 74, 57, 0.45)),
        }
    }

    /// 默认高斯模糊半径（纯色预设返回 `0.0`）
    #[inline]
    pub const fn default_blur_px(&self) -> f32 {
        match self {
            Self::Liuli { tier, .. } => tier.blur_radius_px(),
            Self::NordicClean | Self::InkMinimal | Self::KyotoPaper => 0.0,
        }
    }

    /// 解析 CLI / 配置文件预设名称（支持 `nordic-clean`、`ink-minimal`、`kyoto-paper`、`liuli[:palette[:tier]]` 与 5 套琉璃色阶简称）
    pub fn from_cli_name(raw: &str) -> Option<Self> {
        let low = raw.trim().to_ascii_lowercase();
        match low.as_str() {
            "nordic-clean" | "nordic" | "clean" | "solid-light" => return Some(Self::NordicClean),
            "ink-minimal" | "ink-night" | "linear" | "minimal-dark" | "solid-dark" => {
                return Some(Self::InkMinimal);
            }
            "kyoto-paper" | "kyoto" | "kyoto-editorial" | "paper" | "washi" => {
                return Some(Self::KyotoPaper);
            }
            "liuli" => {
                return Some(Self::Liuli {
                    palette: LiuliPalette::TwilightInk,
                    tier: GlassTier::Balanced,
                });
            }
            _ => {}
        }
        if let Some(rest) = low.strip_prefix("liuli:") {
            let mut parts = rest.split(':');
            let pal = parts
                .next()
                .and_then(LiuliPalette::from_cli_name)
                .unwrap_or(LiuliPalette::TwilightInk);
            let tier = parts
                .next()
                .and_then(GlassTier::from_cli_name)
                .unwrap_or(GlassTier::Balanced);
            return Some(Self::Liuli { palette: pal, tier });
        }
        LiuliPalette::from_cli_name(&low).map(|palette| Self::Liuli {
            palette,
            tier: GlassTier::Balanced,
        })
    }

    /// 解析为完整的三层正交 `DesignTheme`
    pub fn resolve(&self, blur_override: Option<f32>) -> DesignTheme {
        match *self {
            Self::Liuli { palette, tier } => resolve_liuli_theme(palette, tier, blur_override),
            Self::NordicClean => resolve_nordic_clean(),
            Self::InkMinimal => resolve_ink_minimal(),
            Self::KyotoPaper => resolve_kyoto_paper(),
        }
    }
}

/// 北欧冷雾 · 纯色结构风（`backdrop: None`，仅 2 DrawCalls）
fn resolve_nordic_clean() -> DesignTheme {
    let accent = hex(2, 132, 199); // #0284C7 冰川蓝
    let mut kit = ThemePalette::nordic_frost();
    kit.bg_canvas = hex(241, 245, 249); // #F1F5F9
    kit.bg_card = hex(255, 255, 255);
    kit.accent_primary = accent;

    let syntax = SyntaxTokens {
        code_fg: hex(15, 23, 42),
        keyword: hex(2, 92, 146),
        function: hex(13, 122, 95),
        number: hex(180, 83, 9),
        string: hex(21, 128, 61),
        comment: hex(100, 116, 139),
    };

    DesignTheme {
        is_light: true,
        is_glass: false,
        metrics: MetricsTokens::SHADCN,
        surface: SurfaceTokens::solid(),
        semantic: SemanticTokens {
            root_bg: hex(241, 245, 249),
            topbar_bg: hex(248, 250, 252),
            sidebar_bg: hex(244, 247, 251),
            inspector_bg: hex(244, 247, 251),
            canvas_wash: hex(241, 245, 249),
            footer_bg: hex(248, 250, 252),
            surface: hex(255, 255, 255),
            surface_elevated: hex(255, 255, 255),
            popover_bg: hex(255, 255, 255),
            popover_border: rgba(15, 23, 42, 0.10),
            popover_shadow: rgba(15, 23, 42, 0.14),
            input_bg: hex(236, 241, 247),
            input_border: rgba(15, 23, 42, 0.08),
            composer_border: rgba(15, 23, 42, 0.10),
            hover_fill: rgba(15, 23, 42, 0.05),
            active_fill: rgba(2, 132, 199, 0.10),
            topbar_active_fill: rgba(15, 23, 42, 0.08),
            tab_track_bg: hex(230, 236, 244),
            tab_active_bg: hex(255, 255, 255),
            tab_active_shadow: rgba(15, 23, 42, 0.09),
            secondary_btn_bg: hex(255, 255, 255),
            secondary_btn_hover_bg: hex(248, 250, 252),
            secondary_btn_border: rgba(15, 23, 42, 0.10),
            secondary_btn_shadow: rgba(15, 23, 42, 0.05),
            user_bubble_bg: hex(224, 242, 254),
            user_bubble_fg: hex(12, 34, 54),
            user_bubble_border: rgba(2, 132, 199, 0.14),
            agent_bubble_bg: hex(255, 255, 255),
            agent_bubble_border: rgba(15, 23, 42, 0.07),
            code_bg: hex(248, 250, 252),
            code_header_bg: hex(241, 245, 249),
            code_border: rgba(15, 23, 42, 0.07),
            code_fg: syntax.code_fg,
            code_inline_fg: hex(3, 105, 161),
            accent,
            accent_hover: hex(3, 105, 161),
            accent_fg: hex(255, 255, 255),
            accent_soft: rgba(2, 132, 199, 0.12),
            accent_border: rgba(2, 132, 199, 0.45),
            accent_ring: rgba(2, 132, 199, 0.18),
            text_primary: hex(15, 23, 42),
            text_secondary: hex(51, 65, 85),
            text_muted: hex(100, 116, 139),
            tool_fg: hex(13, 122, 95),
            status_success: hex(16, 185, 129),
            status_danger: hex(220, 38, 38),
            hairline: rgba(15, 23, 42, 0.065),
            bubble_shadow: rgba(15, 23, 42, 0.06),
            scrollbar_thumb: rgba(15, 23, 42, 0.18),
            close_hover_bg: rgba(220, 38, 38, 0.14),
            close_hover_fg: hex(185, 28, 28),
        },
        syntax,
        kit_palette: kit,
    }
}

/// 墨夜极简 · Linear 暗色风（`backdrop: None`，仅 2 DrawCalls）
fn resolve_ink_minimal() -> DesignTheme {
    let accent = hex(122, 162, 247); // #7AA2F7 雾蓝
    let mut kit = ThemePalette::ink_night();
    kit.bg_canvas = hex(22, 24, 29); // #16181D
    kit.bg_card = hex(28, 31, 38);   // #1C1F26
    kit.accent_primary = accent;

    let syntax = SyntaxTokens {
        code_fg: hex(220, 226, 234),
        keyword: hex(122, 162, 247),
        function: hex(115, 218, 202),
        number: hex(224, 175, 104),
        string: hex(158, 206, 106),
        comment: hex(117, 128, 148),
    };

    DesignTheme {
        is_light: false,
        is_glass: false,
        metrics: MetricsTokens::SHADCN,
        surface: SurfaceTokens::solid(),
        semantic: SemanticTokens {
            root_bg: hex(22, 24, 29),
            topbar_bg: hex(25, 28, 34),
            sidebar_bg: hex(24, 27, 33),
            inspector_bg: hex(24, 27, 33),
            canvas_wash: hex(22, 24, 29),
            footer_bg: hex(25, 28, 34),
            surface: hex(28, 31, 38),
            surface_elevated: hex(33, 37, 46),
            popover_bg: hex(31, 35, 43),
            popover_border: rgba(255, 255, 255, 0.09),
            popover_shadow: rgba(0, 0, 0, 0.44),
            input_bg: hex(19, 21, 26),
            input_border: rgba(255, 255, 255, 0.06),
            composer_border: rgba(255, 255, 255, 0.08),
            hover_fill: rgba(255, 255, 255, 0.055),
            active_fill: rgba(122, 162, 247, 0.14),
            topbar_active_fill: rgba(255, 255, 255, 0.085),
            tab_track_bg: hex(18, 20, 25),
            tab_active_bg: hex(38, 43, 54),
            tab_active_shadow: rgba(0, 0, 0, 0.28),
            secondary_btn_bg: hex(34, 38, 48),
            secondary_btn_hover_bg: hex(42, 47, 59),
            secondary_btn_border: rgba(255, 255, 255, 0.08),
            secondary_btn_shadow: rgba(0, 0, 0, 0.22),
            user_bubble_bg: hex(34, 46, 72),
            user_bubble_fg: hex(232, 239, 250),
            user_bubble_border: rgba(122, 162, 247, 0.22),
            agent_bubble_bg: hex(28, 31, 38),
            agent_bubble_border: rgba(255, 255, 255, 0.06),
            code_bg: hex(19, 21, 26),
            code_header_bg: hex(25, 28, 35),
            code_border: rgba(255, 255, 255, 0.06),
            code_fg: syntax.code_fg,
            code_inline_fg: hex(169, 199, 255),
            accent,
            accent_hover: hex(142, 178, 252),
            accent_fg: hex(17, 19, 24),
            accent_soft: rgba(122, 162, 247, 0.16),
            accent_border: rgba(122, 162, 247, 0.48),
            accent_ring: rgba(122, 162, 247, 0.24),
            text_primary: hex(220, 226, 234),
            text_secondary: hex(166, 176, 192),
            text_muted: hex(117, 128, 148),
            tool_fg: hex(115, 218, 202),
            status_success: hex(115, 218, 202),
            status_danger: hex(247, 118, 142),
            hairline: rgba(255, 255, 255, 0.06),
            bubble_shadow: rgba(0, 0, 0, 0.30),
            scrollbar_thumb: rgba(220, 226, 234, 0.18),
            close_hover_bg: rgba(247, 118, 142, 0.22),
            close_hover_fg: hex(253, 164, 175),
        },
        syntax,
        kit_palette: kit,
    }
}

/// 京都和纸 · 温润人文风（`backdrop: None`，仅 2 DrawCalls）
fn resolve_kyoto_paper() -> DesignTheme {
    let accent = hex(184, 74, 57); // #B84A39 朱红印泥点缀
    let mut kit = ThemePalette::nordic_frost();
    kit.bg_canvas = hex(250, 247, 242); // #FAF7F2 和纸米白
    kit.bg_card = hex(255, 253, 249);
    kit.bg_elevated = hex(255, 253, 249);
    kit.bg_subtle = hex(242, 236, 225); // #F2ECE1
    kit.bg_hover = hex(235, 227, 214);
    kit.bg_pressed = hex(224, 214, 198);
    kit.accent_primary = accent;
    kit.accent_hover = hex(158, 60, 45);
    kit.accent_pressed = hex(132, 48, 36);
    kit.accent_subtle = hex(249, 234, 230);
    kit.accent_on_primary = hex(255, 251, 247);
    kit.text_primary = hex(43, 33, 26); // #2B211A 墨棕正文
    kit.text_secondary = hex(96, 79, 66);
    kit.text_muted = hex(138, 119, 104);
    kit.border_subtle = rgba(66, 48, 34, 0.08);
    kit.border_default = rgba(66, 48, 34, 0.14);
    kit.border_focus = accent;

    let syntax = SyntaxTokens {
        code_fg: hex(46, 35, 28),
        keyword: hex(166, 56, 42),
        function: hex(37, 94, 118), // 绀青细节点缀
        number: hex(168, 92, 24),
        string: hex(48, 116, 68),
        comment: hex(138, 119, 104),
    };

    DesignTheme {
        is_light: true,
        is_glass: false,
        metrics: MetricsTokens::SHADCN,
        surface: SurfaceTokens::solid(),
        semantic: SemanticTokens {
            root_bg: hex(250, 247, 242),
            topbar_bg: hex(245, 240, 231),
            sidebar_bg: hex(242, 236, 225),
            inspector_bg: hex(242, 236, 225),
            canvas_wash: hex(250, 247, 242),
            footer_bg: hex(245, 240, 231),
            surface: hex(255, 253, 249),
            surface_elevated: hex(255, 254, 251),
            popover_bg: hex(255, 253, 249),
            popover_border: rgba(66, 48, 34, 0.11),
            popover_shadow: rgba(66, 48, 34, 0.14),
            input_bg: hex(238, 231, 219),
            input_border: rgba(66, 48, 34, 0.08),
            composer_border: rgba(66, 48, 34, 0.11),
            hover_fill: rgba(66, 48, 34, 0.055),
            active_fill: rgba(184, 74, 57, 0.105),
            topbar_active_fill: rgba(66, 48, 34, 0.08),
            tab_track_bg: hex(233, 225, 212),
            tab_active_bg: hex(255, 253, 249),
            tab_active_shadow: rgba(66, 48, 34, 0.09),
            secondary_btn_bg: hex(255, 253, 249),
            secondary_btn_hover_bg: hex(247, 242, 234),
            secondary_btn_border: rgba(66, 48, 34, 0.10),
            secondary_btn_shadow: rgba(66, 48, 34, 0.055),
            user_bubble_bg: hex(246, 231, 224),
            user_bubble_fg: hex(48, 26, 20),
            user_bubble_border: rgba(184, 74, 57, 0.15),
            agent_bubble_bg: hex(255, 253, 249),
            agent_bubble_border: rgba(66, 48, 34, 0.075),
            code_bg: hex(245, 239, 229),
            code_header_bg: hex(238, 231, 218),
            code_border: rgba(66, 48, 34, 0.075),
            code_fg: syntax.code_fg,
            code_inline_fg: hex(146, 54, 40),
            accent,
            accent_hover: hex(158, 60, 45),
            accent_fg: hex(255, 251, 247),
            accent_soft: rgba(184, 74, 57, 0.12),
            accent_border: rgba(184, 74, 57, 0.44),
            accent_ring: rgba(184, 74, 57, 0.18),
            text_primary: hex(43, 33, 26),
            text_secondary: hex(96, 79, 66),
            text_muted: hex(138, 119, 104),
            tool_fg: hex(37, 94, 118),
            status_success: hex(45, 134, 89),
            status_danger: hex(184, 50, 46),
            hairline: rgba(66, 48, 34, 0.07),
            bubble_shadow: rgba(66, 48, 34, 0.065),
            scrollbar_thumb: rgba(66, 48, 34, 0.20),
            close_hover_bg: rgba(184, 74, 57, 0.16),
            close_hover_fg: hex(146, 42, 34),
        },
        syntax,
        kit_palette: kit,
    }
}
