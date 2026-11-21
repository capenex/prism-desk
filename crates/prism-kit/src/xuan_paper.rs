//! 宣纸滴墨晕染（Xuan Paper & Ink Capillary）纯 GPU 组件与交互状态库
//!
//! 搭配 `FluidSimMode::InkCapillary` GPU 2D 毛细扩散场与宣纸纤维 Shader 使用，
//! 提供东方极简留白卡片、朱砂印章按钮、淡墨书卷按钮与落墨/挥毫/换纸状态器。

use crate::icons::{kit_icon, KitIcon};
use prism_core::{
    row, Align, Div, FluidFieldInput, FluidSimMode, Justify, SceneBackdrop, Text, UiContext,
    WidgetFxMode, WidgetId,
};
use prism_math::{Color, SpringConfig};

/// 墨色选择：徽墨浓黑 / 朱砂印泥红
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InkColor {
    #[default]
    HuizhouBlack,
    CinnabarRed,
}

impl InkColor {
    #[inline]
    pub const fn shader_tint(self) -> f32 {
        match self {
            Self::HuizhouBlack => 0.0,
            Self::CinnabarRed => 1.0,
        }
    }

    #[inline]
    pub const fn label_zh(self) -> &'static str {
        match self {
            Self::HuizhouBlack => "徽墨",
            Self::CinnabarRed => "朱砂",
        }
    }
}

/// 单次待滴落的墨点指令（支持单帧逐滴注入 GPU 物理场）
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InkDrop {
    pub uv: [f32; 2],
    pub color: InkColor,
    pub strength: f32,
    pub radius_uv: f32,
}

/// 宣纸落墨、拖动运笔挥毫与换新宣纸的状态器（自动在墨干后休眠省电）
#[derive(Debug, Clone)]
pub struct XuanBrushState {
    pub ink_color: InkColor,
    /// 宣纸润度（`0.45` 半熟宣适中，`1.15` 生宣强晕染）
    pub wetness: f32,
    /// 墨汁沉淀干燥速度（`0.25..=1.2`）
    pub dry_rate: f32,
    pub brush_down: bool,
    pub pointer_uv: Option<[f32; 2]>,
    prev_pointer_uv: Option<[f32; 2]>,
    pointer_speed: f32,
    pending_drops: Vec<InkDrop>,
    pending_clear: bool,
    active_sim_frames: u32,
    total_drops: u32,
}

impl Default for XuanBrushState {
    fn default() -> Self {
        Self::new()
    }
}

impl XuanBrushState {
    pub fn new() -> Self {
        Self {
            ink_color: InkColor::HuizhouBlack,
            wetness: 1.05,
            dry_rate: 0.36,
            brush_down: false,
            pointer_uv: None,
            prev_pointer_uv: None,
            pointer_speed: 0.0,
            pending_drops: Vec::new(),
            pending_clear: false,
            active_sim_frames: 0,
            total_drops: 0,
        }
    }

    /// 排入一滴墨汁（按帧逐滴落纸并自动唤醒毛细晕染步进）
    pub fn drop_ink(&mut self, uv: [f32; 2], color: InkColor, strength: f32, radius_uv: f32) {
        let clamped_uv = [uv[0].clamp(0.04, 0.96), uv[1].clamp(0.06, 0.94)];
        self.pending_drops.push(InkDrop {
            uv: clamped_uv,
            color,
            strength: strength.clamp(0.3, 2.5),
            radius_uv: radius_uv.clamp(0.014, 0.12),
        });
        self.total_drops = self.total_drops.saturating_add(1);
        self.active_sim_frames = self.active_sim_frames.max(220);
    }

    /// 换一张新宣纸（下一帧清空 GPU 墨场与水痕）
    pub fn clear_paper(&mut self) {
        self.pending_drops.clear();
        self.pending_clear = true;
        self.brush_down = false;
        self.total_drops = 0;
        self.active_sim_frames = 4;
    }

    /// 指针在宣纸画布按下开始运笔（同时落下一笔轻墨头）
    pub fn on_pointer_down(&mut self, uv: [f32; 2]) {
        let c = [uv[0].clamp(0.0, 1.0), uv[1].clamp(0.0, 1.0)];
        self.brush_down = true;
        self.pointer_uv = Some(c);
        self.prev_pointer_uv = Some(c);
        self.pointer_speed = 0.0;
        self.drop_ink(c, self.ink_color, 1.05, 0.026);
    }

    /// 指针拖动运笔挥毫
    pub fn on_pointer_move(&mut self, uv: [f32; 2], dt_secs: f32) {
        let c = [uv[0].clamp(0.0, 1.0), uv[1].clamp(0.0, 1.0)];
        if let Some(prev) = self.prev_pointer_uv {
            let dx = c[0] - prev[0];
            let dy = c[1] - prev[1];
            let dist = (dx * dx + dy * dy).sqrt();
            let raw_speed = (dist / dt_secs.max(0.004)) * 0.65;
            self.pointer_speed = self.pointer_speed * 0.55 + raw_speed.clamp(0.0, 2.0) * 0.45;
        }
        self.prev_pointer_uv = Some(c);
        self.pointer_uv = Some(c);
        if self.brush_down {
            self.active_sim_frames = self.active_sim_frames.max(200);
        }
    }

    /// 提笔收锋
    pub fn on_pointer_up(&mut self) {
        self.brush_down = false;
        self.pointer_speed = 0.0;
    }

    #[inline]
    pub fn drop_count(&self) -> u32 {
        self.total_drops
    }

    #[inline]
    pub fn needs_animation_frame(&self) -> bool {
        self.brush_down
            || self.pending_clear
            || !self.pending_drops.is_empty()
            || self.active_sim_frames > 0
    }

    /// 每帧构建发送给 GPU 的 `FluidFieldInput` 并消费 1 帧队列状态
    pub fn step_fluid_input(&mut self, dt_secs: f32) -> FluidFieldInput {
        let clear = self.pending_clear;
        self.pending_clear = false;

        let drop = if clear {
            None
        } else if !self.pending_drops.is_empty() {
            Some(self.pending_drops.remove(0))
        } else {
            None
        };

        if self.active_sim_frames > 0 && !self.brush_down {
            self.active_sim_frames -= 1;
        }
        if !self.brush_down {
            self.pointer_speed *= 0.82;
        }

        let tint = drop
            .map(|d| d.color.shader_tint())
            .unwrap_or_else(|| self.ink_color.shader_tint());

        FluidFieldInput {
            enabled: true,
            dt_secs: dt_secs.clamp(0.0005, 0.022),
            pointer_uv: if self.brush_down { self.pointer_uv } else { None },
            pointer_speed: self.pointer_speed,
            impulse_uv: drop.map(|d| d.uv),
            impulse_strength: drop.map(|d| d.strength).unwrap_or(0.0),
            impulse_radius_uv: drop.map(|d| d.radius_uv).unwrap_or(0.032),
            fog_strength: if self.brush_down { 1.18 } else { 0.0 },
            clear,
            sim_mode: FluidSimMode::InkCapillary,
            ink_wetness: self.wetness,
            ink_dry_rate: self.dry_rate,
            ink_tint: tint,
        }
    }
}

/// 宣纸场景底图参数（触发 `ps_backdrop_blit` 合成手工暖米白宣纸纤维 + GPU 墨场）
pub fn xuan_backdrop() -> SceneBackdrop {
    SceneBackdrop {
        base_top: Color::from_rgba8(246, 242, 232, 255),
        base_bottom: Color::from_rgba8(239, 232, 216, 255),
        orb_a: Color::TRANSPARENT,
        orb_b: Color::TRANSPARENT,
        orb_c: Color::TRANSPARENT,
        blur_radius_px: 14.0,
        grain_strength: 0.0,
        window_opacity: 1.0,
        saturation_boost: 1.0,
        refraction_scale: 1.0,
        contrast_boost: 1.0,
        curved_glass: 0.0,
        aurora_mesh: 0.0,
        aurora_mood: 0,
        aurora_speed: 0.0,
        wallpaper_key: 0,
        wallpaper_bytes: None,
    }
}

/// 宣纸微透明淡墨发丝边框卡片（留白通透，叠加轻度宣纸纤维毛边质感）
pub fn xuan_card() -> Div {
    Div::col()
        .padding_all(18.0)
        .gap(12.0)
        .radius(12.0)
        .bg(Color::from_rgba8(251, 248, 241, 214))
        .border(1.0, Color::from_rgba8(44, 41, 36, 42))
        .shadow(16.0, 5.0, Color::from_rgba8(58, 48, 34, 22))
        .widget_fx(WidgetFxMode::XuanInk(0.42))
}

/// 朱砂印章按钮（落印般温润有力，适合「滴浓墨」「落朱砂」主操作）
pub fn xuan_seal_button(
    ctx: &mut UiContext,
    id: WidgetId,
    action_tag: u32,
    label: impl Into<String>,
    icon: Option<KitIcon>,
    filled: bool,
) -> Div {
    let hovered = ctx.hovered_widget == Some(id);
    let pressed = ctx.captured_widget == Some(id) && hovered;
    let t = ctx
        .spring_value(
            WidgetId::raw(id.0 ^ 0x5E41_0001),
            if pressed {
                1.25
            } else if hovered {
                1.0
            } else {
                0.0
            },
            SpringConfig::MICRO_HOVER,
        )
        .clamp(0.0, 1.0);

    let seal_red = Color::from_rgba8(180, 46, 36, 255);
    let seal_deep = Color::from_rgba8(152, 34, 26, 255);
    let ivory = Color::from_rgba8(252, 248, 240, 255);

    let (bg, border, fg) = if filled {
        (
            seal_red.lerp_linear(seal_deep, t),
            seal_deep.with_alpha(0.95),
            ivory,
        )
    } else {
        (
            Color::from_rgba8(252, 248, 240, 200)
                .lerp_linear(Color::from_rgba8(180, 46, 36, 26), t),
            seal_red.with_alpha(0.72),
            seal_deep,
        )
    };

    let mut btn = row()
        .align(Align::Center)
        .justify(Justify::Center)
        .gap(6.0)
        .height(36.0)
        .padding_xy(14.0, 0.0)
        .radius(8.0)
        .bg(bg)
        .border(1.0, border)
        .shadow(
            if filled { 10.0 } else { 0.0 },
            if filled { 3.0 } else { 0.0 },
            if filled {
                seal_deep.with_alpha(0.24)
            } else {
                Color::TRANSPARENT
            },
        )
        .widget_fx(WidgetFxMode::XuanSeal(if filled { 0.90 } else { 0.78 }))
        .on_click(id, action_tag);

    if let Some(ic) = icon {
        btn = btn.child(kit_icon(ic, 14.0, fg));
    }
    btn.child(Text::new(label).size(13.0).semibold().color(fg))
}

/// 淡墨描边书卷按钮（激活态切换为深徽墨实底）
pub fn xuan_ink_button(
    ctx: &mut UiContext,
    id: WidgetId,
    action_tag: u32,
    label: impl Into<String>,
    icon: Option<KitIcon>,
    active: bool,
) -> Div {
    let hovered = ctx.hovered_widget == Some(id);
    let t = ctx
        .spring_value(
            WidgetId::raw(id.0 ^ 0x1A4C_0002),
            if hovered { 1.0 } else { 0.0 },
            SpringConfig::MICRO_HOVER,
        )
        .clamp(0.0, 1.0);

    let ink_dark = Color::from_rgba8(32, 31, 29, 255);
    let ink_soft = Color::from_rgba8(48, 46, 42, 255);
    let ivory = Color::from_rgba8(250, 246, 238, 255);

    let (bg, border, fg) = if active {
        (
            ink_dark.lerp_linear(ink_soft, t),
            ink_dark,
            ivory,
        )
    } else {
        (
            Color::from_rgba8(250, 246, 238, 185)
                .lerp_linear(Color::from_rgba8(32, 31, 29, 20), t),
            Color::from_rgba8(44, 41, 36, 72),
            ink_dark,
        )
    };

    let mut btn = row()
        .align(Align::Center)
        .justify(Justify::Center)
        .gap(6.0)
        .height(34.0)
        .padding_xy(12.0, 0.0)
        .radius(8.0)
        .bg(bg)
        .border(1.0, border)
        .widget_fx(WidgetFxMode::XuanInk(if active { 0.90 } else { 0.82 }))
        .on_click(id, action_tag);

    if let Some(ic) = icon {
        btn = btn.child(kit_icon(ic, 14.0, fg));
    }
    btn.child(Text::new(label).size(12.5).semibold().color(fg))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xuan_brush_state_drops_clears_and_auto_sleeps() {
        let mut st = XuanBrushState::new();
        assert!(!st.needs_animation_frame());

        st.drop_ink([0.4, 0.5], InkColor::HuizhouBlack, 1.4, 0.04);
        st.drop_ink([0.7, 0.4], InkColor::CinnabarRed, 1.2, 0.03);
        assert!(st.needs_animation_frame());
        assert_eq!(st.drop_count(), 2);

        let f1 = st.step_fluid_input(1.0 / 60.0);
        assert_eq!(f1.sim_mode, FluidSimMode::InkCapillary);
        assert_eq!(f1.impulse_uv, Some([0.4, 0.5]));
        assert!(f1.ink_tint < 0.01);

        let f2 = st.step_fluid_input(1.0 / 60.0);
        assert_eq!(f2.impulse_uv, Some([0.7, 0.4]));
        assert!((f2.ink_tint - 1.0).abs() < 0.01);

        st.clear_paper();
        let f_clr = st.step_fluid_input(1.0 / 60.0);
        assert!(f_clr.clear);
        assert_eq!(st.drop_count(), 0);
        for _ in 0..8 {
            let _ = st.step_fluid_input(1.0 / 60.0);
        }
        assert!(!st.needs_animation_frame());
    }
}
