//! 5 大开箱即用风格预设家族（4 套液态光追 + 1 套琉璃磨砂 5×3 + 3 套纯色极简 2 DrawCalls 风格）

use crate::theme::liquid::{resolve_liquid_theme, LiquidPalette, LIQUID_DEFAULT_BLUR_PX};
use crate::theme::liuli::{resolve_liuli_theme, GlassTier, LiuliPalette};
use crate::theme::tokens::{
    hex, rgba, DesignTheme, MetricsTokens, SemanticTokens, SurfaceTokens, SyntaxTokens,
};
use prism_core::ThemePalette;
use prism_math::Color;

/// Prism-Desk 开箱设计系统风格预设（5 大家族）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StylePreset {
    /// 液态光追家族（4 套光学极光/晨曦/曜石石板/画廊白璃：2.5D 曲面微反光玻璃背景 + 3D 解析光追交互按钮）
    LiquidCrystal {
        palette: LiquidPalette,
    },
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
    /// 4 套液态光追一等公民预设（极光光追 / 晨曦光追 / 曜石石板 / 画廊白璃）
    pub const fn all_liquid_presets() -> [Self; 4] {
        [
            Self::LiquidCrystal { palette: LiquidPalette::Aurora },
            Self::LiquidCrystal { palette: LiquidPalette::Daylight },
            Self::LiquidCrystal { palette: LiquidPalette::ObsidianSlate },
            Self::LiquidCrystal { palette: LiquidPalette::GalleryWhite },
        ]
    }

    /// 3 套纯色极简预设列表（`backdrop: None`，仅 2 DrawCalls）
    pub const fn all_solid_presets() -> [Self; 3] {
        [Self::NordicClean, Self::InkMinimal, Self::KyotoPaper]
    }

    /// 是否启用纯 GPU 玻璃底图管线（琉璃磨砂或液态光追）
    #[inline]
    pub const fn is_glass(&self) -> bool {
        matches!(self, Self::Liuli { .. } | Self::LiquidCrystal { .. })
    }

    /// 是否为液态光追（3D 解析折射 + 2.5D 曲面微反光玻璃）预设
    #[inline]
    pub const fn is_liquid_crystal(&self) -> bool {
        matches!(self, Self::LiquidCrystal { .. })
    }

    /// 是否为明亮主题
    #[inline]
    pub const fn is_light(&self) -> bool {
        match self {
            Self::LiquidCrystal { palette } => palette.is_light(),
            Self::Liuli { palette, .. } => palette.is_light(),
            Self::NordicClean | Self::KyotoPaper => true,
            Self::InkMinimal => false,
        }
    }

    /// 是否为暗色主题
    #[inline]
    pub const fn is_dark(&self) -> bool {
        !self.is_light()
    }

    /// 中文主展示名称
    pub const fn label(&self) -> &'static str {
        match self {
            Self::LiquidCrystal { palette } => palette.label(),
            Self::Liuli { palette, .. } => palette.label(),
            Self::NordicClean => "北欧冷雾",
            Self::InkMinimal => "墨夜极简",
            Self::KyotoPaper => "京都和纸",
        }
    }

    /// 中文展示名称别名（与 `label()` 等价）
    #[inline]
    pub const fn display_name(&self) -> &'static str {
        self.label()
    }

    /// 紧凑短标识（适用于顶栏/底栏状态角标）
    pub const fn short_tag(&self) -> &'static str {
        match self {
            Self::LiquidCrystal { palette } => palette.short_tag(),
            Self::Liuli { tier, .. } => tier.label(),
            Self::NordicClean => "纯色·冷雾",
            Self::InkMinimal => "纯色·暗夜",
            Self::KyotoPaper => "纯色·和纸",
        }
    }

    /// 唯一 CLI / 序列化短 slug
    pub const fn slug(&self) -> &'static str {
        match self {
            Self::LiquidCrystal { palette } => palette.slug(),
            Self::Liuli { palette, .. } => palette.slug(),
            Self::NordicClean => "nordic-clean",
            Self::InkMinimal => "ink-minimal",
            Self::KyotoPaper => "kyoto-paper",
        }
    }

    /// 外观选择器使用的圆点渐变色标 `(top, bottom, border)`
    pub const fn swatch_gradient(&self) -> (Color, Color, Color) {
        match self {
            Self::LiquidCrystal { palette } => palette.swatch_gradient(),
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
            Self::LiquidCrystal { .. } => LIQUID_DEFAULT_BLUR_PX,
            Self::Liuli { tier, .. } => tier.blur_radius_px(),
            Self::NordicClean | Self::InkMinimal | Self::KyotoPaper => 0.0,
        }
    }

    /// 从持久化 slug 恢复预设（`from_cli_name` 的语义别名）
    #[inline]
    pub fn from_slug(raw: &str) -> Option<Self> {
        Self::from_cli_name(raw)
    }

    /// 解析 CLI / 配置文件预设名称（支持 `liquid-aurora` / `liquid-daylight`、`nordic-clean`、`ink-minimal`、`kyoto-paper`、`liuli[:palette[:tier]]` 与 5 套琉璃色阶简称）
    pub fn from_cli_name(raw: &str) -> Option<Self> {
        let low = raw.trim().to_ascii_lowercase();
        if let Some(pal) = LiquidPalette::from_cli_name(&low) {
            return Some(Self::LiquidCrystal { palette: pal });
        }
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
            Self::LiquidCrystal { palette } => resolve_liquid_theme(palette, blur_override),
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
            root_bg: hex(234, 240, 247),
            topbar_bg: hex(246, 249, 253),
            sidebar_bg: hex(240, 245, 250),
            inspector_bg: hex(240, 245, 250),
            canvas_wash: hex(234, 240, 247),
            footer_bg: hex(246, 249, 253),
            surface: hex(255, 255, 255),
            surface_elevated: hex(255, 255, 255),
            popover_bg: hex(255, 255, 255),
            popover_border: rgba(12, 22, 38, 0.14),
            popover_shadow: rgba(12, 22, 38, 0.18),
            input_bg: hex(230, 237, 245),
            input_border: rgba(12, 22, 38, 0.11),
            composer_border: rgba(12, 22, 38, 0.14),
            hover_fill: rgba(12, 22, 38, 0.06),
            active_fill: rgba(2, 120, 190, 0.12),
            topbar_active_fill: rgba(12, 22, 38, 0.095),
            tab_track_bg: hex(222, 230, 240),
            tab_active_bg: hex(255, 255, 255),
            tab_active_shadow: rgba(12, 22, 38, 0.12),
            secondary_btn_bg: hex(255, 255, 255),
            secondary_btn_hover_bg: hex(246, 249, 253),
            secondary_btn_border: rgba(12, 22, 38, 0.14),
            secondary_btn_shadow: rgba(12, 22, 38, 0.075),
            user_bubble_bg: hex(212, 237, 254),
            user_bubble_fg: hex(6, 24, 42),
            user_bubble_border: rgba(2, 120, 190, 0.18),
            agent_bubble_bg: hex(255, 255, 255),
            agent_bubble_border: rgba(12, 22, 38, 0.095),
            code_bg: hex(244, 248, 252),
            code_header_bg: hex(234, 241, 248),
            code_border: rgba(12, 22, 38, 0.10),
            code_fg: syntax.code_fg,
            code_inline_fg: hex(42, 62, 86),
            accent,
            accent_hover: hex(3, 105, 161),
            accent_fg: hex(255, 255, 255),
            accent_soft: rgba(2, 120, 190, 0.14),
            accent_border: rgba(2, 120, 190, 0.50),
            accent_ring: rgba(2, 120, 190, 0.22),
            text_primary: hex(9, 17, 30),
            text_secondary: hex(40, 54, 74),
            text_muted: hex(82, 98, 122),
            tool_fg: hex(8, 108, 82),
            status_success: hex(15, 138, 95),
            status_danger: hex(214, 30, 30),
            hairline: rgba(12, 22, 38, 0.09),
            bubble_shadow: rgba(12, 22, 38, 0.075),
            scrollbar_thumb: rgba(12, 22, 38, 0.22),
            close_hover_bg: rgba(220, 38, 38, 0.16),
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
            root_bg: hex(15, 18, 24),
            topbar_bg: hex(19, 22, 29),
            sidebar_bg: hex(18, 21, 28),
            inspector_bg: hex(18, 21, 28),
            canvas_wash: hex(15, 18, 24),
            footer_bg: hex(19, 22, 29),
            surface: hex(25, 29, 38),
            surface_elevated: hex(31, 36, 47),
            popover_bg: hex(26, 30, 40),
            popover_border: rgba(255, 255, 255, 0.13),
            popover_shadow: rgba(0, 0, 0, 0.56),
            input_bg: hex(13, 15, 20),
            input_border: rgba(255, 255, 255, 0.09),
            composer_border: rgba(255, 255, 255, 0.12),
            hover_fill: rgba(255, 255, 255, 0.07),
            active_fill: rgba(122, 162, 247, 0.18),
            topbar_active_fill: rgba(255, 255, 255, 0.10),
            tab_track_bg: hex(12, 14, 19),
            tab_active_bg: hex(37, 43, 56),
            tab_active_shadow: rgba(0, 0, 0, 0.36),
            secondary_btn_bg: hex(32, 37, 48),
            secondary_btn_hover_bg: hex(41, 47, 61),
            secondary_btn_border: rgba(255, 255, 255, 0.11),
            secondary_btn_shadow: rgba(0, 0, 0, 0.30),
            user_bubble_bg: hex(32, 48, 82),
            user_bubble_fg: hex(242, 247, 255),
            user_bubble_border: rgba(122, 162, 247, 0.30),
            agent_bubble_bg: hex(25, 29, 38),
            agent_bubble_border: rgba(255, 255, 255, 0.09),
            code_bg: hex(13, 15, 21),
            code_header_bg: hex(21, 25, 34),
            code_border: rgba(255, 255, 255, 0.09),
            code_fg: syntax.code_fg,
            code_inline_fg: hex(184, 206, 232),
            accent,
            accent_hover: hex(146, 182, 255),
            accent_fg: hex(12, 15, 20),
            accent_soft: rgba(122, 162, 247, 0.19),
            accent_border: rgba(122, 162, 247, 0.56),
            accent_ring: rgba(122, 162, 247, 0.28),
            text_primary: hex(238, 243, 250),
            text_secondary: hex(182, 193, 210),
            text_muted: hex(130, 143, 165),
            tool_fg: hex(115, 224, 204),
            status_success: hex(115, 224, 204),
            status_danger: hex(250, 118, 144),
            hairline: rgba(255, 255, 255, 0.085),
            bubble_shadow: rgba(0, 0, 0, 0.42),
            scrollbar_thumb: rgba(232, 238, 248, 0.22),
            close_hover_bg: rgba(247, 118, 142, 0.25),
            close_hover_fg: hex(255, 174, 185),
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
            root_bg: hex(244, 239, 229),
            topbar_bg: hex(242, 236, 225),
            sidebar_bg: hex(238, 231, 218),
            inspector_bg: hex(238, 231, 218),
            canvas_wash: hex(244, 239, 229),
            footer_bg: hex(242, 236, 225),
            surface: hex(255, 254, 251),
            surface_elevated: hex(255, 255, 253),
            popover_bg: hex(255, 254, 251),
            popover_border: rgba(56, 38, 24, 0.15),
            popover_shadow: rgba(56, 38, 24, 0.18),
            input_bg: hex(233, 225, 211),
            input_border: rgba(56, 38, 24, 0.11),
            composer_border: rgba(56, 38, 24, 0.15),
            hover_fill: rgba(56, 38, 24, 0.065),
            active_fill: rgba(184, 74, 57, 0.13),
            topbar_active_fill: rgba(56, 38, 24, 0.095),
            tab_track_bg: hex(226, 217, 202),
            tab_active_bg: hex(255, 254, 251),
            tab_active_shadow: rgba(56, 38, 24, 0.12),
            secondary_btn_bg: hex(255, 254, 251),
            secondary_btn_hover_bg: hex(246, 240, 230),
            secondary_btn_border: rgba(56, 38, 24, 0.14),
            secondary_btn_shadow: rgba(56, 38, 24, 0.08),
            user_bubble_bg: hex(245, 224, 214),
            user_bubble_fg: hex(36, 18, 12),
            user_bubble_border: rgba(184, 74, 57, 0.20),
            agent_bubble_bg: hex(255, 254, 251),
            agent_bubble_border: rgba(56, 38, 24, 0.10),
            code_bg: hex(242, 236, 225),
            code_header_bg: hex(233, 225, 211),
            code_border: rgba(56, 38, 24, 0.105),
            code_fg: syntax.code_fg,
            code_inline_fg: hex(82, 58, 44),
            accent,
            accent_hover: hex(158, 60, 45),
            accent_fg: hex(255, 251, 247),
            accent_soft: rgba(184, 74, 57, 0.14),
            accent_border: rgba(184, 74, 57, 0.50),
            accent_ring: rgba(184, 74, 57, 0.22),
            text_primary: hex(32, 23, 17),
            text_secondary: hex(78, 62, 50),
            text_muted: hex(118, 100, 86),
            tool_fg: hex(28, 86, 110),
            status_success: hex(36, 124, 78),
            status_danger: hex(178, 42, 38),
            hairline: rgba(56, 38, 24, 0.095),
            bubble_shadow: rgba(56, 38, 24, 0.08),
            scrollbar_thumb: rgba(56, 38, 24, 0.24),
            close_hover_bg: rgba(184, 74, 57, 0.18),
            close_hover_fg: hex(146, 42, 34),
        },
        syntax,
        kit_palette: kit,
    }
}
