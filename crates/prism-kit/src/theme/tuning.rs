//! 全局对比度提纯与实时光学/视觉参数精调引擎（`VisualTuning` + `apply_visual_tuning`）

use crate::theme::presets::StylePreset;
use crate::theme::tokens::DesignTheme;
use prism_math::Color;

pub const CONTRAST_RANGE: (f32, f32) = (0.70, 1.60);
pub const SATURATION_RANGE: (f32, f32) = (0.70, 1.80);
pub const PANEL_OPACITY_RANGE: (f32, f32) = (0.40, 1.40);
pub const TEXT_CONTRAST_RANGE: (f32, f32) = (0.75, 1.50);
pub const EDGE_REFRACTION_RANGE: (f32, f32) = (0.00, 2.00);

/// 三档全局对比度快捷预设（柔和护眼 / 中对比度温润通透 / 高对比度高反差）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ContrastProfile {
    Soft,
    Medium,
    High,
}

impl ContrastProfile {
    pub const ALL: [Self; 3] = [Self::Soft, Self::Medium, Self::High];

    pub const fn tuning(self) -> VisualTuning {
        match self {
            Self::Soft => VisualTuning {
                contrast: 0.96,
                saturation: 1.05,
                panel_opacity: 0.94,
                text_contrast: 1.00,
                edge_refraction: 0.95,
            },
            Self::Medium => VisualTuning {
                contrast: 1.06,
                saturation: 1.16,
                panel_opacity: 0.98,
                text_contrast: 1.08,
                edge_refraction: 1.10,
            },
            Self::High => VisualTuning {
                contrast: 1.18,
                saturation: 1.28,
                panel_opacity: 1.00,
                text_contrast: 1.15,
                edge_refraction: 1.20,
            },
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Soft => "柔和",
            Self::Medium => "中对比",
            Self::High => "高对比",
        }
    }

    pub const fn slug(self) -> &'static str {
        match self {
            Self::Soft => "soft",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }

    pub fn from_cli_name(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "soft" | "low" | "柔和" => Some(Self::Soft),
            "medium" | "mid" | "balanced" | "中对比" | "中" => Some(Self::Medium),
            "high" | "vivid" | "高对比" | "高" => Some(Self::High),
            _ => None,
        }
    }
}

/// 实时视觉与光学精调参数（零额外 DrawCall，可实时预览并持久化至本地配置）
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VisualTuning {
    pub contrast: f32,
    pub saturation: f32,
    pub panel_opacity: f32,
    pub text_contrast: f32,
    pub edge_refraction: f32,
}

impl Default for VisualTuning {
    fn default() -> Self {
        ContrastProfile::Medium.tuning()
    }
}

impl VisualTuning {
    /// 原始无增幅中性基准（全部倍率 = `1.00`）
    pub const NEUTRAL: Self = Self {
        contrast: 1.00,
        saturation: 1.00,
        panel_opacity: 1.00,
        text_contrast: 1.00,
        edge_refraction: 1.00,
    };

    /// 由对比度快捷预设生成对应光学精调参数
    #[inline]
    pub const fn from_profile(profile: ContrastProfile) -> Self {
        profile.tuning()
    }

    /// 检查当前参数是否匹配三档快捷预设之一（容差 `1e-3`）
    pub fn matching_profile(&self) -> Option<ContrastProfile> {
        let t = self.clamped();
        ContrastProfile::ALL.into_iter().find(|p| {
            let r = p.tuning();
            (t.contrast - r.contrast).abs() < 1e-3
                && (t.saturation - r.saturation).abs() < 1e-3
                && (t.panel_opacity - r.panel_opacity).abs() < 1e-3
                && (t.text_contrast - r.text_contrast).abs() < 1e-3
                && (t.edge_refraction - r.edge_refraction).abs() < 1e-3
        })
    }

    /// 安全钳制所有字段到合法区间（过滤 `NaN`/无穷大）
    #[inline]
    pub fn clamped(self) -> Self {
        let d = Self::default();
        Self {
            contrast: clamp_finite(self.contrast, d.contrast, CONTRAST_RANGE),
            saturation: clamp_finite(self.saturation, d.saturation, SATURATION_RANGE),
            panel_opacity: clamp_finite(self.panel_opacity, d.panel_opacity, PANEL_OPACITY_RANGE),
            text_contrast: clamp_finite(self.text_contrast, d.text_contrast, TEXT_CONTRAST_RANGE),
            edge_refraction: clamp_finite(self.edge_refraction, d.edge_refraction, EDGE_REFRACTION_RANGE),
        }
    }

    /// 格式化为单行开发者调参摘要（供「复制参数」按钮一键写入剪贴板）
    pub fn format_summary_string(&self, preset: StylePreset, blur_px: f32) -> String {
        let t = self.clamped();
        let blur = if preset.is_glass() { format!("{:.0}px", blur_px) } else { "off".into() };
        let profile = t.matching_profile().map(ContrastProfile::slug).unwrap_or("custom");
        format!(
            "Prism-Desk VisualTuning | preset={} ({}·{}) | profile={} | blur={} | contrast={:.2} | saturation={:.2} | panel_opacity={:.2} | text_contrast={:.2} | edge_refraction={:.2}",
            preset.slug(), preset.label(), preset.short_tag(), profile, blur,
            t.contrast, t.saturation, t.panel_opacity, t.text_contrast, t.edge_refraction,
        )
    }
}

/// 将 `VisualTuning` 实时作用于已解析的 `DesignTheme`（零重排、零额外 DrawCall）
pub fn apply_visual_tuning(theme: &mut DesignTheme, tuning: VisualTuning) {
    let t = tuning.clamped();
    let is_light = theme.is_light;
    let is_glass = theme.is_glass;

    // 1. 全局表面对比度：拉开底图、卡片、次级面、边框与阴影深度
    let c_delta = t.contrast - 1.0;
    if c_delta.abs() > 1e-4 {
        let anchor = if is_light { 0.95 } else { 0.16 };
        let gain = (1.0 + c_delta * 1.12).clamp(0.55, 1.90);
        let s = &mut theme.semantic;
        for col in [
            &mut s.topbar_bg, &mut s.sidebar_bg, &mut s.inspector_bg, &mut s.canvas_wash,
            &mut s.footer_bg, &mut s.surface, &mut s.surface_elevated, &mut s.popover_bg,
            &mut s.input_bg, &mut s.tab_track_bg, &mut s.tab_active_bg, &mut s.secondary_btn_bg,
            &mut s.secondary_btn_hover_bg, &mut s.agent_bubble_bg, &mut s.code_bg,
            &mut s.code_header_bg,
        ] {
            *col = adjust_contrast_around(*col, anchor, gain);
        }
        if !is_glass {
            s.root_bg = adjust_contrast_around(s.root_bg, anchor, gain);
        }
        s.user_bubble_bg = adjust_contrast_around(s.user_bubble_bg, 0.50, 1.0 + c_delta * 0.45);

        let edge_s = (1.0 + c_delta * 0.90).clamp(0.45, 1.95);
        let shad_s = (1.0 + c_delta * 1.10).clamp(0.40, 2.10);
        s.hairline = scale_alpha(s.hairline, edge_s, 0.015, if is_light { 0.20 } else { 0.18 });
        s.input_border = scale_alpha(s.input_border, edge_s, 0.02, 0.28);
        s.composer_border = scale_alpha(s.composer_border, edge_s, 0.03, 0.32);
        s.popover_border = scale_alpha(s.popover_border, edge_s, 0.03, 0.34);
        s.secondary_btn_border = scale_alpha(s.secondary_btn_border, edge_s, 0.03, 0.30);
        s.agent_bubble_border = scale_alpha(s.agent_bubble_border, edge_s, 0.02, 0.24);
        s.user_bubble_border = scale_alpha(s.user_bubble_border, edge_s, 0.04, 0.34);
        s.code_border = scale_alpha(s.code_border, edge_s, 0.02, 0.24);
        s.bubble_shadow = scale_alpha(s.bubble_shadow, shad_s, 0.02, 0.62);
        s.popover_shadow = scale_alpha(s.popover_shadow, shad_s, 0.05, 0.72);
        s.tab_active_shadow = scale_alpha(s.tab_active_shadow, shad_s, 0.03, 0.48);
        s.secondary_btn_shadow = scale_alpha(s.secondary_btn_shadow, shad_s, 0.02, 0.42);
    }

    // 2. 文字对比锐度：浅色向纯墨色拉深，深色向纯亮白拉亮
    if (t.text_contrast - 1.0).abs() > 1e-4 {
        let s = &mut theme.semantic;
        s.text_primary = adjust_text_contrast(s.text_primary, is_light, t.text_contrast, 0.88);
        s.text_secondary = adjust_text_contrast(s.text_secondary, is_light, t.text_contrast, 0.68);
        s.text_muted = adjust_text_contrast(s.text_muted, is_light, t.text_contrast, 0.56);
        s.code_fg = adjust_text_contrast(s.code_fg, is_light, t.text_contrast, 0.65);
        s.code_inline_fg = adjust_text_contrast(s.code_inline_fg, is_light, t.text_contrast, 0.50);
        s.tool_fg = adjust_text_contrast(s.tool_fg, is_light, t.text_contrast, 0.40);
        let user_bg_light = srgb_luma(s.user_bubble_bg) > 0.45;
        s.user_bubble_fg = adjust_text_contrast(s.user_bubble_fg, user_bg_light, t.text_contrast, 0.82);

        let syn = &mut theme.syntax;
        syn.code_fg = s.code_fg;
        syn.keyword = adjust_text_contrast(syn.keyword, is_light, t.text_contrast, 0.36);
        syn.function = adjust_text_contrast(syn.function, is_light, t.text_contrast, 0.36);
        syn.number = adjust_text_contrast(syn.number, is_light, t.text_contrast, 0.32);
        syn.string = adjust_text_contrast(syn.string, is_light, t.text_contrast, 0.34);
        syn.comment = adjust_text_contrast(syn.comment, is_light, t.text_contrast, 0.48);
    }

    // 3. 磨砂面板与气泡遮罩浓度（安全钳制 0.18..=0.98 防完全隐形）
    if is_glass && (t.panel_opacity - 1.0).abs() > 1e-4 {
        let s = &mut theme.semantic;
        for panel in [
            &mut s.topbar_bg, &mut s.sidebar_bg, &mut s.inspector_bg, &mut s.footer_bg,
            &mut s.surface, &mut s.surface_elevated, &mut s.agent_bubble_bg,
            &mut s.user_bubble_bg, &mut s.popover_bg, &mut s.code_bg,
        ] {
            *panel = scale_alpha(*panel, t.panel_opacity, 0.18, 0.98);
        }
        s.canvas_wash = scale_alpha(s.canvas_wash, t.panel_opacity, 0.06, 0.85);
    }

    // 4. 色彩饱和提纯与边缘折射/高光缩放，同步写入 SceneBackdrop 与 SurfaceTokens
    if (t.saturation - 1.0).abs() > 1e-4 {
        let sat_ui = (1.0 + (t.saturation - 1.0) * 0.45).clamp(0.65, 1.55);
        let s = &mut theme.semantic;
        for col in [
            &mut s.accent, &mut s.accent_hover, &mut s.user_bubble_bg,
            &mut s.tool_fg, &mut s.status_success, &mut s.status_danger,
        ] {
            *col = adjust_saturation(*col, sat_ui);
        }
        let syn = &mut theme.syntax;
        syn.keyword = adjust_saturation(syn.keyword, sat_ui);
        syn.function = adjust_saturation(syn.function, sat_ui);
        syn.number = adjust_saturation(syn.number, sat_ui);
        syn.string = adjust_saturation(syn.string, sat_ui);
    }

    if let Some(ref mut bd) = theme.surface.backdrop {
        bd.saturation_boost = t.saturation;
        bd.refraction_scale = t.edge_refraction;
        bd.contrast_boost = t.contrast;
    }
    if is_glass {
        let surf = &mut theme.surface;
        surf.hover_sheen = (surf.hover_sheen * t.edge_refraction).clamp(0.0, 1.0);
        surf.specular_rim = (surf.specular_rim * t.edge_refraction).clamp(0.0, 0.85);
        surf.composer_rim = (surf.composer_rim * t.edge_refraction).clamp(0.0, 0.85);
        surf.popover_rim = (surf.popover_rim * t.edge_refraction).clamp(0.0, 0.90);
        surf.user_rim = (surf.user_rim * t.edge_refraction).clamp(0.0, 0.45);
    }

    // 5. 同步传统 Kit 调色板（Modal / Toast / Tooltip）
    theme.kit_palette.accent_primary = theme.semantic.accent;
    theme.kit_palette.text_primary = theme.semantic.text_primary;
    theme.kit_palette.text_secondary = theme.semantic.text_secondary;
    theme.kit_palette.text_muted = theme.semantic.text_muted;
    theme.kit_palette.border_subtle = theme.semantic.hairline;
    theme.kit_palette.border_default = theme.semantic.popover_border;
    theme.kit_palette.border_focus = theme.semantic.accent;
}

#[inline]
fn clamp_finite(val: f32, fallback: f32, range: (f32, f32)) -> f32 {
    if val.is_finite() { val.clamp(range.0, range.1) } else { fallback.clamp(range.0, range.1) }
}

#[inline]
fn srgb_luma(c: Color) -> f32 {
    0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b
}

#[inline]
fn scale_alpha(c: Color, factor: f32, min_a: f32, max_a: f32) -> Color {
    if c.a <= 0.001 { c } else { c.with_alpha((c.a * factor).clamp(min_a, max_a)) }
}

#[inline]
fn adjust_contrast_around(c: Color, anchor: f32, factor: f32) -> Color {
    Color::rgba(
        ((c.r - anchor) * factor + anchor).clamp(0.0, 1.0),
        ((c.g - anchor) * factor + anchor).clamp(0.0, 1.0),
        ((c.b - anchor) * factor + anchor).clamp(0.0, 1.0),
        c.a,
    )
}

#[inline]
fn adjust_saturation(c: Color, factor: f32) -> Color {
    let lum = srgb_luma(c);
    Color::rgba(
        (lum + (c.r - lum) * factor).clamp(0.0, 1.0),
        (lum + (c.g - lum) * factor).clamp(0.0, 1.0),
        (lum + (c.b - lum) * factor).clamp(0.0, 1.0),
        c.a,
    )
}

#[inline]
fn adjust_text_contrast(c: Color, dark_ink_target: bool, text_contrast: f32, weight: f32) -> Color {
    let (target, t) = if text_contrast >= 1.0 {
        let tgt = if dark_ink_target { Color::from_rgba8(5, 11, 18, 255) } else { Color::WHITE };
        (tgt, ((text_contrast - 1.0) * weight).clamp(0.0, 0.85))
    } else {
        let soft = if dark_ink_target {
            Color::from_rgba8(136, 150, 168, 255)
        } else {
            Color::from_rgba8(102, 116, 134, 255)
        };
        (soft, ((1.0 - text_contrast) * weight * 0.90).clamp(0.0, 0.70))
    };
    Color::rgba(
        c.r + (target.r - c.r) * t,
        c.g + (target.g - c.g) * t,
        c.b + (target.b - c.b) * t,
        c.a,
    )
}
