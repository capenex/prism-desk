//! Apple iOS 26 / macOS Tahoe 级液态玻璃按钮与胶囊组件配方（100% 由六大冻结原语组合）
//!
//! 依托 `sdf_primitive.hlsl` 零额外 DrawCall 液态透镜光学管线：
//! - 边缘凸透镜弯曲折射 + RGB 微色散分离 + 清澈主体通透采样；
//! - 左上主入射 + 右下二次反射双极菲涅尔镜面高光环；
//! - 鼠标实时追光镜面扫光（`hover_sheen`）+ 二阶弹簧浮起/按压缩放（`visual_scale`）。

use crate::icons::{kit_icon, KitIcon};
use crate::theme::DesignTheme;
use prism_core::{row, Align, Div, Justify, Text, UiContext, WidgetId};
use prism_math::{Color, SpringConfig};

/// 液态玻璃按钮语义变体
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LiquidGlassVariant {
    /// 纯粹清透液态水滴玻璃（低遮罩高折射，背景光带直接穿透弯曲）
    Clear,
    /// 淡蓝琉璃光学玻璃（清澈冰蓝光学滤镜）
    Tinted,
    /// 强调主操作玻璃（通透钴蓝光感 + 纯白高对比文字）
    Accent,
    /// 警示操作玻璃（通透琥珀绯红光感 + 高对比文字）
    Danger,
}

/// 液态玻璃按钮尺寸档位
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LiquidGlassSize {
    Sm,
    Md,
    Lg,
}

/// 液态玻璃组件预览态覆盖（默认 `Auto` 跟随 `UiContext` 实时交互；亦可供展示页静态呈现 Hover / Pressed 对比）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum LiquidGlassPreviewState {
    #[default]
    Auto,
    Hovered,
    Pressed,
}

/// 带果冻弹性过冲的液态玻璃二阶弹簧配置（松手微颤回弹、收敛后精确停泵 0% CPU）
pub const LIQUID_JELLY_SPRING: SpringConfig = SpringConfig {
    mass: 1.0,
    stiffness: 360.0,
    damping: 18.0,
    rest_displacement: 0.002,
    rest_velocity: 0.01,
};

/// 液态玻璃按压/拖拽形变与弹性过冲参数（100% 零重排合成，不影响 Taffy 布局）
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LiquidGlassMotion {
    pub preview_state: LiquidGlassPreviewState,
    pub visual_offset: (f32, f32),
    pub visual_scale: f32,
    pub spring: SpringConfig,
    pub liquid_lens_override: Option<f32>,
}

impl Default for LiquidGlassMotion {
    fn default() -> Self {
        Self {
            preview_state: LiquidGlassPreviewState::Auto,
            visual_offset: (0.0, 0.0),
            visual_scale: 1.0,
            spring: SpringConfig::MICRO_HOVER,
            liquid_lens_override: None,
        }
    }
}

impl LiquidGlassMotion {
    pub const fn jelly() -> Self {
        Self {
            preview_state: LiquidGlassPreviewState::Auto,
            visual_offset: (0.0, 0.0),
            visual_scale: 1.0,
            spring: LIQUID_JELLY_SPRING,
            liquid_lens_override: None,
        }
    }

    pub const fn offset(mut self, dx: f32, dy: f32) -> Self {
        self.visual_offset = (dx, dy);
        self
    }

    pub const fn scale(mut self, scale: f32) -> Self {
        self.visual_scale = scale;
        self
    }

    pub const fn spring(mut self, spring: SpringConfig) -> Self {
        self.spring = spring;
        self
    }

    pub const fn preview(mut self, state: LiquidGlassPreviewState) -> Self {
        self.preview_state = state;
        self
    }

    pub const fn liquid_lens(mut self, lens: f32) -> Self {
        self.liquid_lens_override = Some(lens);
        self
    }
}

/// `liquid_glass_pill_bar` 单枚分段项描述
#[derive(Debug, Clone, Copy)]
pub struct LiquidGlassPillItem<'a> {
    pub id: WidgetId,
    pub action_tag: u32,
    pub label: &'a str,
    pub icon: Option<KitIcon>,
    pub active: bool,
}

#[derive(Debug, Clone, Copy)]
struct SizeMetrics {
    height: f32,
    pad_x: f32,
    font_size: f32,
    icon_size: f32,
    gap: f32,
    pill_item_pad_x: f32,
    pill_tray_pad: f32,
}

impl LiquidGlassSize {
    #[inline]
    pub const fn height_px(self) -> f32 {
        self.metrics().height
    }

    const fn metrics(self) -> SizeMetrics {
        match self {
            Self::Sm => SizeMetrics {
                height: 32.0, pad_x: 14.0, font_size: 12.5, icon_size: 14.0,
                gap: 6.0, pill_item_pad_x: 12.0, pill_tray_pad: 3.5,
            },
            Self::Md => SizeMetrics {
                height: 42.0, pad_x: 19.0, font_size: 14.0, icon_size: 16.0,
                gap: 7.5, pill_item_pad_x: 15.0, pill_tray_pad: 4.5,
            },
            Self::Lg => SizeMetrics {
                height: 50.0, pad_x: 24.0, font_size: 15.5, icon_size: 18.0,
                gap: 9.0, pill_item_pad_x: 19.0, pill_tray_pad: 5.0,
            },
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct GlassStyleSpec {
    fill_top: Color,
    fill_bottom: Color,
    hover_top: Color,
    hover_bottom: Color,
    press_top: Color,
    press_bottom: Color,
    border: Color,
    hover_border: Color,
    text: Color,
    shadow: Color,
    glass_strength: f32,
    liquid_lens: f32,
    specular_rim: f32,
    hover_sheen: f32,
}

#[inline]
const fn c(r: u8, g: u8, b: u8, a: u8) -> Color {
    Color::from_rgba8(r, g, b, a)
}

#[inline]
const fn spring_subkey(id: WidgetId, channel: u64) -> WidgetId {
    // 使用高位正交命名空间与黄金比例混洗，杜绝相邻顺序 WidgetId 的 XOR 碰撞
    let mixed = id.0.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    WidgetId::raw(mixed ^ (channel << 48))
}

fn resolve_style(variant: LiquidGlassVariant, is_light: bool) -> GlassStyleSpec {
    if is_light {
        match variant {
            LiquidGlassVariant::Clear => GlassStyleSpec {
                fill_top: c(255, 255, 255, 68), fill_bottom: c(240, 248, 255, 28),
                hover_top: c(255, 255, 255, 108), hover_bottom: c(242, 249, 255, 58),
                press_top: c(228, 240, 255, 122), press_bottom: c(212, 228, 246, 78),
                border: c(255, 255, 255, 118), hover_border: c(255, 255, 255, 192),
                text: c(12, 24, 44, 244), shadow: c(16, 42, 84, 46),
                glass_strength: 0.98, liquid_lens: 1.0, specular_rim: 0.96, hover_sheen: 0.94,
            },
            LiquidGlassVariant::Tinted => GlassStyleSpec {
                fill_top: c(56, 166, 255, 58), fill_bottom: c(28, 120, 242, 32),
                hover_top: c(68, 178, 255, 88), hover_bottom: c(38, 134, 248, 52),
                press_top: c(30, 128, 236, 104), press_bottom: c(20, 102, 216, 72),
                border: c(255, 255, 255, 136), hover_border: c(255, 255, 255, 208),
                text: c(8, 42, 94, 248), shadow: c(20, 96, 200, 52),
                glass_strength: 0.96, liquid_lens: 0.96, specular_rim: 0.95, hover_sheen: 0.95,
            },
            LiquidGlassVariant::Accent => GlassStyleSpec {
                fill_top: c(28, 132, 255, 184), fill_bottom: c(10, 92, 224, 160),
                hover_top: c(48, 148, 255, 206), hover_bottom: c(20, 106, 238, 182),
                press_top: c(14, 96, 220, 222), press_bottom: c(8, 76, 198, 204),
                border: c(224, 244, 255, 132), hover_border: c(246, 252, 255, 196),
                text: Color::WHITE, shadow: c(14, 92, 224, 82),
                glass_strength: 0.92, liquid_lens: 0.86, specular_rim: 0.95, hover_sheen: 0.96,
            },
            LiquidGlassVariant::Danger => GlassStyleSpec {
                fill_top: c(239, 54, 88, 172), fill_bottom: c(198, 24, 62, 148),
                hover_top: c(248, 72, 104, 194), hover_bottom: c(214, 34, 74, 172),
                press_top: c(198, 28, 64, 214), press_bottom: c(168, 18, 52, 196),
                border: c(255, 224, 230, 128), hover_border: c(255, 242, 246, 192),
                text: Color::WHITE, shadow: c(198, 24, 62, 74),
                glass_strength: 0.92, liquid_lens: 0.86, specular_rim: 0.92, hover_sheen: 0.94,
            },
        }
    } else {
        match variant {
            LiquidGlassVariant::Clear => GlassStyleSpec {
                fill_top: c(255, 255, 255, 26), fill_bottom: c(220, 236, 255, 10),
                hover_top: c(255, 255, 255, 48), hover_bottom: c(228, 242, 255, 22),
                press_top: c(200, 224, 255, 58), press_bottom: c(176, 208, 255, 32),
                border: c(255, 255, 255, 40), hover_border: c(255, 255, 255, 92),
                text: c(250, 253, 255, 248), shadow: c(0, 6, 18, 114),
                glass_strength: 0.98, liquid_lens: 1.0, specular_rim: 0.94, hover_sheen: 0.94,
            },
            LiquidGlassVariant::Tinted => GlassStyleSpec {
                fill_top: c(66, 178, 255, 60), fill_bottom: c(28, 112, 234, 34),
                hover_top: c(90, 196, 255, 86), hover_bottom: c(42, 134, 246, 54),
                press_top: c(40, 136, 240, 102), press_bottom: c(20, 94, 210, 72),
                border: c(170, 228, 255, 68), hover_border: c(214, 244, 255, 132),
                text: c(242, 250, 255, 252), shadow: c(4, 28, 68, 118),
                glass_strength: 0.96, liquid_lens: 0.96, specular_rim: 0.94, hover_sheen: 0.96,
            },
            LiquidGlassVariant::Accent => GlassStyleSpec {
                fill_top: c(48, 148, 255, 168), fill_bottom: c(18, 96, 232, 144),
                hover_top: c(74, 168, 255, 194), hover_bottom: c(30, 114, 246, 170),
                press_top: c(26, 110, 236, 212), press_bottom: c(14, 80, 204, 192),
                border: c(192, 234, 255, 96), hover_border: c(232, 248, 255, 164),
                text: Color::WHITE, shadow: c(8, 54, 148, 138),
                glass_strength: 0.92, liquid_lens: 0.86, specular_rim: 0.96, hover_sheen: 0.98,
            },
            LiquidGlassVariant::Danger => GlassStyleSpec {
                fill_top: c(244, 68, 96, 144), fill_bottom: c(196, 26, 66, 116),
                hover_top: c(255, 88, 114, 172), hover_bottom: c(216, 38, 78, 144),
                press_top: c(204, 32, 68, 194), press_bottom: c(168, 18, 54, 174),
                border: c(255, 188, 202, 86), hover_border: c(255, 224, 232, 152),
                text: Color::WHITE, shadow: c(92, 8, 28, 130),
                glass_strength: 0.92, liquid_lens: 0.86, specular_rim: 0.92, hover_sheen: 0.94,
            },
        }
    }
}

fn evaluate_motion(
    ctx: &mut UiContext,
    id: WidgetId,
    preview_state: LiquidGlassPreviewState,
    spring: SpringConfig,
) -> (f32, f32, bool) {
    match preview_state {
        LiquidGlassPreviewState::Hovered => (1.0, 1.035, false),
        LiquidGlassPreviewState::Pressed => (1.25, 0.96, true),
        LiquidGlassPreviewState::Auto => {
            let is_hovered = ctx.is_hovered(id);
            let is_pressed = ctx.is_captured(id) && is_hovered;
            let energy_target = if is_pressed { 1.25 } else if is_hovered { 1.0 } else { 0.0 };
            let scale_target = if is_pressed { 0.96 } else if is_hovered { 1.035 } else { 1.0 };
            let energy = ctx.spring_value(spring_subkey(id, 0x4C41), energy_target, spring);
            let scale = ctx.spring_value(spring_subkey(id, 0x4C42), scale_target, spring);
            (energy, scale, is_pressed)
        }
    }
}

fn apply_glass_surface(div: Div, spec: GlassStyleSpec, energy: f32, scale: f32, pressed: bool) -> Div {
    let hov_t = energy.clamp(0.0, 1.0);
    let press_t = if pressed { ((energy - 1.0) * 4.0).clamp(0.0, 1.0) } else { 0.0 };
    let top = if press_t > 0.001 {
        spec.hover_top.lerp_linear(spec.press_top, press_t)
    } else {
        spec.fill_top.lerp_linear(spec.hover_top, hov_t)
    };
    let bottom = if press_t > 0.001 {
        spec.hover_bottom.lerp_linear(spec.press_bottom, press_t)
    } else {
        spec.fill_bottom.lerp_linear(spec.hover_bottom, hov_t)
    };
    let border = spec.border.lerp_linear(spec.hover_border, hov_t);
    let rim = (spec.specular_rim + hov_t * 0.06 - press_t * 0.05).clamp(0.0, 1.0);
    let sheen = (spec.hover_sheen * (0.76 + hov_t * 0.24)).clamp(0.0, 1.0);
    let shadow_blur = if pressed { 10.0 } else { 18.0 + hov_t * 6.0 };
    let shadow_y = if pressed { 2.5 } else { 6.0 + hov_t * 2.5 };

    div.bg_gradient(top, bottom)
        .border(1.0, border)
        .shadow(shadow_blur, shadow_y, spec.shadow)
        .backdrop_glass(spec.glass_strength)
        .liquid_lens(spec.liquid_lens)
        .specular_rim(rim)
        .hover_sheen(sheen)
        .visual_scale(scale)
}

/// Apple iOS 26 / macOS Tahoe 级液态玻璃胶囊按钮（支持 `KitIcon` + `UiMedium` 文字 + 二阶弹簧缩放）
#[allow(clippy::too_many_arguments)]
pub fn liquid_glass_button(
    ctx: &mut UiContext,
    theme: &DesignTheme,
    id: WidgetId,
    action_tag: u32,
    label: impl Into<String>,
    icon: Option<KitIcon>,
    variant: LiquidGlassVariant,
    size: LiquidGlassSize,
) -> Div {
    liquid_glass_button_with_state(
        ctx, theme, id, action_tag, label, icon, variant, size, LiquidGlassPreviewState::Auto,
    )
}

/// 支持预览态覆盖的液态玻璃胶囊按钮（展示页可同屏对比静息 / 悬停 / 按压三态）
#[allow(clippy::too_many_arguments)]
pub fn liquid_glass_button_with_state(
    ctx: &mut UiContext,
    theme: &DesignTheme,
    id: WidgetId,
    action_tag: u32,
    label: impl Into<String>,
    icon: Option<KitIcon>,
    variant: LiquidGlassVariant,
    size: LiquidGlassSize,
    preview_state: LiquidGlassPreviewState,
) -> Div {
    liquid_glass_button_with_motion(
        ctx, theme, id, action_tag, label, icon, variant, size,
        LiquidGlassMotion::default().preview(preview_state),
    )
}

/// 支持自定义按压/拖拽形变与弹性果冻弹簧的液态玻璃胶囊按钮
#[allow(clippy::too_many_arguments)]
pub fn liquid_glass_button_with_motion(
    ctx: &mut UiContext,
    theme: &DesignTheme,
    id: WidgetId,
    action_tag: u32,
    label: impl Into<String>,
    icon: Option<KitIcon>,
    variant: LiquidGlassVariant,
    size: LiquidGlassSize,
    motion: LiquidGlassMotion,
) -> Div {
    let m = size.metrics();
    let mut spec = resolve_style(variant, theme.is_light);
    if let Some(lens) = motion.liquid_lens_override {
        spec.liquid_lens = lens.clamp(0.0, 1.0);
    }
    let (energy, base_scale, pressed) = evaluate_motion(ctx, id, motion.preview_state, motion.spring);
    let eff_scale = (base_scale * motion.visual_scale).clamp(0.01, 4.0);

    let base = row()
        .height(m.height)
        .padding_xy(m.pad_x, 0.0)
        .gap(m.gap)
        .flex_shrink(0.0)
        .align(Align::Center)
        .justify(Justify::Center)
        .radius(999.0)
        .visual_offset(motion.visual_offset.0, motion.visual_offset.1)
        .on_click(id, action_tag);

    let mut btn = apply_glass_surface(base, spec, energy, eff_scale, pressed);
    if let Some(ic) = icon {
        btn = btn.child(kit_icon(ic, m.icon_size, spec.text));
    }
    btn.child(Text::new(label).size(m.font_size).medium().color(spec.text))
}

/// 可自由拖拽的「活体水滴透镜」按钮（超低遮罩清透折射，专供 `PaintLayer::Overlay` 划过文字实时弯曲放大）
#[allow(clippy::too_many_arguments)]
pub fn liquid_glass_droplet(
    ctx: &mut UiContext,
    theme: &DesignTheme,
    id: WidgetId,
    drag_tag: u32,
    click_tag: Option<u32>,
    width_px: f32,
    height_px: f32,
    label: impl Into<String>,
    icon: Option<KitIcon>,
    motion: LiquidGlassMotion,
) -> Div {
    let mut spec = if theme.is_light {
        GlassStyleSpec {
            fill_top: c(255, 255, 255, 22), fill_bottom: c(232, 246, 255, 8),
            hover_top: c(255, 255, 255, 38), hover_bottom: c(236, 248, 255, 16),
            press_top: c(220, 240, 255, 52), press_bottom: c(200, 228, 252, 26),
            border: c(255, 255, 255, 146), hover_border: c(255, 255, 255, 218),
            text: c(10, 28, 56, 236), shadow: c(12, 38, 82, 54),
            glass_strength: 0.99, liquid_lens: 1.0, specular_rim: 1.0, hover_sheen: 1.0,
        }
    } else {
        GlassStyleSpec {
            fill_top: c(255, 255, 255, 11), fill_bottom: c(210, 234, 255, 4),
            hover_top: c(255, 255, 255, 20), hover_bottom: c(220, 240, 255, 9),
            press_top: c(192, 224, 255, 30), press_bottom: c(168, 206, 255, 15),
            border: c(255, 255, 255, 62), hover_border: c(255, 255, 255, 132),
            text: c(246, 252, 255, 238), shadow: c(0, 6, 22, 132),
            glass_strength: 0.99, liquid_lens: 1.0, specular_rim: 1.0, hover_sheen: 1.0,
        }
    };
    if let Some(lens) = motion.liquid_lens_override {
        spec.liquid_lens = lens.clamp(0.0, 1.0);
    }
    let (energy, base_scale, pressed) = evaluate_motion(ctx, id, motion.preview_state, motion.spring);
    let eff_scale = (base_scale * motion.visual_scale).clamp(0.01, 4.0);

    let mut base = row()
        .width(width_px.max(48.0))
        .height(height_px.max(40.0))
        .padding_xy(16.0, 0.0)
        .gap(7.0)
        .flex_shrink(0.0)
        .align(Align::Center)
        .justify(Justify::Center)
        .radius(999.0)
        .visual_offset(motion.visual_offset.0, motion.visual_offset.1)
        .on_drag(id, drag_tag);
    if let Some(act) = click_tag {
        base = base.on_click(id, act);
    }
    let mut btn = apply_glass_surface(base, spec, energy, eff_scale, pressed);
    let label_str = label.into();
    if let Some(ic) = icon {
        btn = btn.child(kit_icon(ic, 15.0, spec.text));
    }
    if !label_str.is_empty() {
        btn = btn.child(Text::new(label_str).size(12.5).semibold().color(spec.text));
    }
    btn
}

/// 正圆液态玻璃图标按钮（等宽高全圆胶囊 + 凸透镜折射 + 悬停弹簧浮起）
pub fn liquid_glass_icon_button(
    ctx: &mut UiContext,
    theme: &DesignTheme,
    id: WidgetId,
    action_tag: u32,
    icon: KitIcon,
    variant: LiquidGlassVariant,
    size: LiquidGlassSize,
) -> Div {
    let m = size.metrics();
    let spec = resolve_style(variant, theme.is_light);
    let (energy, scale, pressed) = evaluate_motion(
        ctx, id, LiquidGlassPreviewState::Auto, SpringConfig::MICRO_HOVER,
    );

    let base = row()
        .width(m.height)
        .height(m.height)
        .flex_shrink(0.0)
        .align(Align::Center)
        .justify(Justify::Center)
        .radius(999.0)
        .on_click(id, action_tag);

    apply_glass_surface(base, spec, energy, scale, pressed)
        .child(kit_icon(icon, m.icon_size + 1.0, spec.text))
}

/// 液态玻璃分段胶囊栏（外层清澈折射托盘 + 激活项凸透镜悬浮内胶囊）
pub fn liquid_glass_pill_bar(
    ctx: &mut UiContext,
    theme: &DesignTheme,
    items: &[LiquidGlassPillItem<'_>],
    size: LiquidGlassSize,
) -> Div {
    let m = size.metrics();
    let pad = m.pill_tray_pad;
    let item_h = (m.height - pad * 2.0).max(24.0);

    let (t_top, t_bot, t_bdr, t_shd, a_top, a_bot, a_bdr, a_fg, i_fg, h_fill) = if theme.is_light {
        (
            c(255, 255, 255, 64), c(236, 244, 255, 30), c(255, 255, 255, 118), c(16, 42, 84, 40),
            c(255, 255, 255, 164), c(242, 248, 255, 118), c(255, 255, 255, 188),
            c(10, 24, 48, 246), c(24, 42, 68, 198), c(255, 255, 255, 68),
        )
    } else {
        (
            c(255, 255, 255, 22), c(206, 226, 255, 8), c(255, 255, 255, 42), c(0, 6, 20, 110),
            c(255, 255, 255, 68), c(216, 236, 255, 32), c(255, 255, 255, 118),
            c(255, 255, 255, 252), c(226, 238, 255, 198), c(255, 255, 255, 30),
        )
    };

    let mut tray = row()
        .height(m.height)
        .padding_all(pad)
        .gap(pad)
        .flex_shrink(0.0)
        .align(Align::Center)
        .radius(999.0)
        .bg_gradient(t_top, t_bot)
        .border(1.0, t_bdr)
        .shadow(18.0, 6.0, t_shd)
        .backdrop_glass(0.98)
        .liquid_lens(0.92)
        .specular_rim(0.90)
        .hover_sheen(0.75);

    for item in items {
        let hovered = ctx.is_hovered(item.id);
        let pressed = ctx.is_captured(item.id) && hovered;
        let hov_t = ctx
            .spring_value(
                spring_subkey(item.id, 0x4C43),
                if hovered { 1.0 } else { 0.0 },
                SpringConfig::MICRO_HOVER,
            )
            .clamp(0.0, 1.0);
        let scale = ctx.spring_value(
            spring_subkey(item.id, 0x4C44),
            if pressed { 0.96 } else if hovered && !item.active { 1.025 } else { 1.0 },
            SpringConfig::MICRO_HOVER,
        );
        let fg = if item.active { a_fg } else { i_fg.lerp_linear(a_fg, hov_t) };

        let mut pill = row()
            .height(item_h)
            .padding_xy(m.pill_item_pad_x, 0.0)
            .gap(m.gap * 0.75)
            .flex_shrink(0.0)
            .align(Align::Center)
            .justify(Justify::Center)
            .radius(999.0)
            .visual_scale(scale)
            .on_click(item.id, item.action_tag);

        if item.active {
            pill = pill
                .bg_gradient(a_top, a_bot)
                .border(1.0, a_bdr)
                .shadow(10.0, 3.0, t_shd)
                .backdrop_glass(0.92)
                .liquid_lens(0.85)
                .specular_rim(0.94)
                .hover_sheen(0.88);
        } else if hov_t > 0.01 {
            pill = pill.bg(h_fill.with_alpha(h_fill.a * hov_t));
        }
        if let Some(ic) = item.icon {
            pill = pill.child(kit_icon(ic, m.icon_size - 1.0, fg));
        }
        tray = tray.child(pill.child(Text::new(item.label).size(m.font_size - 0.5).medium().color(fg)));
    }
    tray
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{GlassTier, LiuliPalette, StylePreset};
    use prism_core::{Element, FontRole, ThemeId};

    #[test]
    fn sequential_widget_ids_never_collide_springs_and_all_variants_sizes_render() {
        let dark = StylePreset::Liuli { palette: LiuliPalette::TwilightInk, tier: GlassTier::Balanced }.resolve(None);
        let light = StylePreset::Liuli { palette: LiuliPalette::IceSky, tier: GlassTier::Balanced }.resolve(None);
        let variants = [
            LiquidGlassVariant::Clear, LiquidGlassVariant::Tinted,
            LiquidGlassVariant::Accent, LiquidGlassVariant::Danger,
        ];
        let sizes = [LiquidGlassSize::Sm, LiquidGlassSize::Md, LiquidGlassSize::Lg];

        let mut ctx = UiContext::new(ThemeId::InkNight);
        let mut seq_id = 0x2001u64;
        for theme in [&dark, &light] {
            for &variant in &variants {
                for &size in &sizes {
                    let btn = liquid_glass_button(
                        &mut ctx, theme, WidgetId::raw(seq_id), 42, "液态玻璃",
                        Some(KitIcon::Sparkles), variant, size,
                    );
                    seq_id += 1;
                    assert_eq!(btn.layout.height.map(|h| h.0), Some(size.height_px()));
                    assert!((btn.visual_scale - 1.0).abs() < 1e-4, "Sequential IDs must keep scale=1.0");
                    assert!(btn.glass_strength >= 0.90 && btn.liquid_lens >= 0.80);
                    assert!(btn.specular_rim >= 0.90 && btn.hover_sheen >= 0.60);
                    assert!(matches!(&btn.children[1], Element::Text(t) if t.font_role == FontRole::UiMedium));

                    let icon_btn = liquid_glass_icon_button(
                        &mut ctx, theme, WidgetId::raw(seq_id), 43, KitIcon::Play, variant, size,
                    );
                    seq_id += 1;
                    assert_eq!(icon_btn.layout.width.map(|w| w.0), Some(size.height_px()));
                    assert!((icon_btn.visual_scale - 1.0).abs() < 1e-4);
                }
            }
        }
    }

    #[test]
    fn preview_states_and_pill_bar_behave_accurately() {
        let dark = StylePreset::Liuli { palette: LiuliPalette::TwilightInk, tier: GlassTier::Balanced }.resolve(None);
        let mut ctx = UiContext::new(ThemeId::InkNight);

        let rest = liquid_glass_button_with_state(
            &mut ctx, &dark, WidgetId::raw(1), 1, "Rest", None,
            LiquidGlassVariant::Clear, LiquidGlassSize::Md, LiquidGlassPreviewState::Auto,
        );
        let hovered = liquid_glass_button_with_state(
            &mut ctx, &dark, WidgetId::raw(2), 2, "Hover", None,
            LiquidGlassVariant::Clear, LiquidGlassSize::Md, LiquidGlassPreviewState::Hovered,
        );
        let pressed = liquid_glass_button_with_state(
            &mut ctx, &dark, WidgetId::raw(3), 3, "Press", None,
            LiquidGlassVariant::Clear, LiquidGlassSize::Md, LiquidGlassPreviewState::Pressed,
        );
        assert!((rest.visual_scale - 1.0).abs() < 1e-4);
        assert!((hovered.visual_scale - 1.035).abs() < 1e-4);
        assert!((pressed.visual_scale - 0.96).abs() < 1e-4);

        assert!(liquid_glass_pill_bar(&mut ctx, &dark, &[], LiquidGlassSize::Md).children.is_empty());
        let items = [
            LiquidGlassPillItem { id: WidgetId::raw(10), action_tag: 10, label: "全部", icon: Some(KitIcon::Layers), active: true },
            LiquidGlassPillItem { id: WidgetId::raw(11), action_tag: 11, label: "透明", icon: None, active: false },
            LiquidGlassPillItem { id: WidgetId::raw(12), action_tag: 12, label: "琉璃", icon: Some(KitIcon::Sun), active: false },
        ];
        let bar = liquid_glass_pill_bar(&mut ctx, &dark, &items, LiquidGlassSize::Md);
        assert_eq!(bar.children.len(), 3);
        for child in &bar.children {
            if let Element::Div(d) = child {
                assert!((d.visual_scale - 1.0).abs() < 1e-4);
            }
        }

        let droplet = liquid_glass_droplet(
            &mut ctx, &dark, WidgetId::raw(99), 700, Some(701), 184.0, 68.0, "活体水滴",
            Some(KitIcon::Sparkles), LiquidGlassMotion::jelly().offset(12.0, -6.0).scale(1.06),
        );
        assert_eq!(droplet.drag_tag, Some(700));
        assert_eq!(droplet.action_tag, Some(701));
        assert_eq!(droplet.visual_offset, (12.0, -6.0));
        assert!((droplet.visual_scale - 1.06).abs() < 1e-4);
        assert!((droplet.liquid_lens - 1.0).abs() < 1e-4);
    }
}
