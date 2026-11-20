//! 三层正交设计系统 Token（几何度量 / 材质表面 / 语义色彩 / 5 色语法高亮）

use crate::inline_md::InlineMdStyle;
use prism_core::{SceneBackdrop, ThemePalette};
use prism_math::Color;

/// 琉璃高斯模糊最小半径（逻辑像素）
pub const MIN_BLUR_RADIUS_PX: f32 = 6.0;
/// 琉璃高斯模糊最大半径（逻辑像素）
pub const MAX_BLUR_RADIUS_PX: f32 = 36.0;
/// 外观面板快捷模糊半径档位
pub const BLUR_PRESETS_PX: [u32; 5] = [12, 18, 22, 28, 32];

#[inline]
pub(crate) const fn rgba(r: u8, g: u8, b: u8, a: f32) -> Color {
    Color::from_rgba8(r, g, b, (a * 255.0 + 0.5) as u8)
}

#[inline]
pub(crate) const fn hex(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgba8(r, g, b, 255)
}

/// shadcn 风格几何与同心圆角护栏 Token
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MetricsTokens {
    pub radius_sm: f32,
    pub radius_md: f32,
    pub radius_lg: f32,
    pub radius_xl: f32,
    pub control_sm: f32,
    pub control_md: f32,
    pub tab_track_radius: f32,
    pub tab_track_pad: f32,
    pub composer_radius: f32,
    pub composer_pad: f32,
}

impl MetricsTokens {
    /// v0.7.5 实机验证锁定的默认 shadcn 几何标尺
    pub const SHADCN: Self = Self {
        radius_sm: 6.0,
        radius_md: 8.0,
        radius_lg: 12.0,
        radius_xl: 14.0,
        control_sm: 28.0,
        control_md: 32.0,
        tab_track_radius: 10.0,
        tab_track_pad: 3.0,
        composer_radius: 14.0,
        composer_pad: 6.0,
    };

    /// 严格同心圆角公式：`inner_radius = max(outer - pad, 0.0)`
    #[inline]
    pub const fn concentric(outer: f32, pad: f32) -> f32 {
        let r = outer - pad;
        if r > 0.0 {
            r
        } else {
            0.0
        }
    }

    /// 防止 DirectWrite 下伸部（g/y/p/q）被裁剪的安全最小文本行高
    #[inline]
    pub fn min_text_row_height(font_size: f32) -> f32 {
        let safe = (font_size * 1.45 + 6.0).ceil();
        if safe < 22.0 {
            22.0
        } else {
            safe
        }
    }

    /// 分段标签滑块的同心圆角（`10 - 3 = 7px`）
    #[inline]
    pub const fn tab_thumb_radius(&self) -> f32 {
        Self::concentric(self.tab_track_radius, self.tab_track_pad)
    }

    /// 输入胶囊内部发送按钮的同心圆角（`14 - 6 = 8px`）
    #[inline]
    pub const fn composer_btn_radius(&self) -> f32 {
        Self::concentric(self.composer_radius, self.composer_pad)
    }
}

impl Default for MetricsTokens {
    fn default() -> Self {
        Self::SHADCN
    }
}

/// 5 色轻量语法高亮 Token + 代码基准前景色
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SyntaxTokens {
    pub code_fg: Color,
    pub keyword: Color,
    pub function: Color,
    pub number: Color,
    pub string: Color,
    pub comment: Color,
}

/// GPU 表面材质与光影参数 Token（模式 A 恒锁 `window_opacity = 1.0`）
#[derive(Debug, Clone, PartialEq)]
pub struct SurfaceTokens {
    /// `Some` 启用纯 GPU 毛玻璃底图（3 DrawCalls）；`None` 纯色直出（2 DrawCalls）
    pub backdrop: Option<SceneBackdrop>,
    pub glass_strength: f32,
    pub bubble_glass: f32,
    pub popover_glass: f32,
    pub hover_sheen: f32,
    pub specular_rim: f32,
    pub composer_rim: f32,
    pub popover_rim: f32,
    pub user_rim: f32,
    pub blur_radius_px: f32,
    /// 始终锁定 `1.0`（模式 A：零桌面透穿、零 DWM 残影）
    pub window_opacity: f32,
    /// 2.5D 曲面微反光玻璃背景曲率强度（`0.0` 平面；既有 8 套预设恒为 `0.0`）
    pub curved_glass: f32,
    /// 3D 解析光追液态玻璃透镜强度（`0.0` 关闭；既有 8 套预设恒为 `0.0`，光追预设用于交互按钮/激活胶囊）
    pub liquid_lens: f32,
}

impl SurfaceTokens {
    /// 纯色结构风表面参数（0 模糊开销，仅 2 DrawCalls）
    pub const fn solid() -> Self {
        Self {
            backdrop: None,
            glass_strength: 0.0,
            bubble_glass: 0.0,
            popover_glass: 0.0,
            hover_sheen: 0.0,
            specular_rim: 0.0,
            composer_rim: 0.0,
            popover_rim: 0.0,
            user_rim: 0.0,
            blur_radius_px: 0.0,
            window_opacity: 1.0,
            curved_glass: 0.0,
            liquid_lens: 0.0,
        }
    }
}

/// 完整界面语义配色 Token（覆盖壳层、控件、对话气泡、代码块与强调色）
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SemanticTokens {
    pub root_bg: Color,
    pub topbar_bg: Color,
    pub sidebar_bg: Color,
    pub inspector_bg: Color,
    pub canvas_wash: Color,
    pub footer_bg: Color,
    pub surface: Color,
    pub surface_elevated: Color,
    pub popover_bg: Color,
    pub popover_border: Color,
    pub popover_shadow: Color,
    pub input_bg: Color,
    pub input_border: Color,
    pub composer_border: Color,
    pub hover_fill: Color,
    pub active_fill: Color,
    pub topbar_active_fill: Color,
    pub tab_track_bg: Color,
    pub tab_active_bg: Color,
    pub tab_active_shadow: Color,
    pub secondary_btn_bg: Color,
    pub secondary_btn_hover_bg: Color,
    pub secondary_btn_border: Color,
    pub secondary_btn_shadow: Color,
    pub user_bubble_bg: Color,
    pub user_bubble_fg: Color,
    pub user_bubble_border: Color,
    pub agent_bubble_bg: Color,
    pub agent_bubble_border: Color,
    pub code_bg: Color,
    pub code_header_bg: Color,
    pub code_border: Color,
    pub code_fg: Color,
    pub code_inline_fg: Color,
    pub accent: Color,
    pub accent_hover: Color,
    pub accent_fg: Color,
    pub accent_soft: Color,
    pub accent_border: Color,
    pub accent_ring: Color,
    pub text_primary: Color,
    pub text_secondary: Color,
    pub text_muted: Color,
    pub tool_fg: Color,
    pub status_success: Color,
    pub status_danger: Color,
    pub hairline: Color,
    pub bubble_shadow: Color,
    pub scrollbar_thumb: Color,
    pub close_hover_bg: Color,
    pub close_hover_fg: Color,
}

/// 开箱即用的完整设计系统解析结果（聚合几何 / 表面 / 语义 / 语法 / 传统 Kit 调色板）
#[derive(Debug, Clone)]
pub struct DesignTheme {
    pub is_light: bool,
    pub is_glass: bool,
    pub metrics: MetricsTokens,
    pub surface: SurfaceTokens,
    pub semantic: SemanticTokens,
    pub syntax: SyntaxTokens,
    pub kit_palette: ThemePalette,
}

impl DesignTheme {
    /// 生成与当前主题高对比对齐的通用内联 Markdown 样式
    pub fn inline_md_style(&self) -> InlineMdStyle {
        InlineMdStyle {
            base_color: self.semantic.text_primary,
            bold_color: Some(self.semantic.text_primary),
            italic_color: Some(self.semantic.text_secondary),
            code_color: self.semantic.code_inline_fg,
        }
    }

    /// 生成用户气泡内部专用的高对比内联 Markdown 样式
    pub fn user_inline_md_style(&self) -> InlineMdStyle {
        InlineMdStyle {
            base_color: self.semantic.user_bubble_fg,
            bold_color: Some(self.semantic.user_bubble_fg),
            italic_color: Some(self.semantic.user_bubble_fg),
            code_color: self.semantic.user_bubble_fg,
        }
    }

    /// 快捷返回底图配置（纯色预设恒为 `None`）
    #[inline]
    pub fn backdrop(&self) -> Option<SceneBackdrop> {
        self.surface.backdrop.clone()
    }
}
