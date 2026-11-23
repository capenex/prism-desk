//! 纯 GPU 按需动效与主题托管引擎（二阶临界阻尼弹簧 + 460ms HLSL 径向波纹 + `ThemeEngine`）

use crate::theme::{
    apply_visual_tuning, ContrastProfile, DesignTheme, GlassTier, LiuliPalette, StylePreset,
    VisualTuning, MAX_BLUR_RADIUS_PX, MIN_BLUR_RADIUS_PX,
};
use prism_core::{MaterialId, SceneBackdrop, ThemeId, ThemeTransitionSpec, UiContext};
use prism_math::{Color, PhysicalPx, Point};
use std::sync::Arc;

pub use crate::motion_states::{ClickPulseState, TabSlideState, CLICK_PULSE_DURATION_SECS};

/// HLSL 径向波纹切主题总时长（秒）
pub const RIPPLE_DURATION_SECS: f32 = 0.46;

/// 二阶临界阻尼弹簧（支持中途变目标平滑继承速度，收敛后精确停泵零开销）
#[derive(Debug, Clone, Copy)]
pub struct SpringValue {
    position: f32,
    velocity: f32,
    target: f32,
    stiffness: f32,
    damping: f32,
    rest_eps: f32,
    rest_vel: f32,
    settled: bool,
}

impl SpringValue {
    pub const fn new(
        initial: f32,
        stiffness: f32,
        damping: f32,
        rest_eps: f32,
        rest_vel: f32,
    ) -> Self {
        Self {
            position: initial,
            velocity: 0.0,
            target: initial,
            stiffness,
            damping,
            rest_eps,
            rest_vel,
            settled: true,
        }
    }

    /// 侧栏展开/收起常用阻尼参数（果断收尾零拖尾）
    pub const fn panel(initial: f32) -> Self {
        Self::new(initial, 380.0, 39.0, 0.45, 4.0)
    }

    /// 浮窗出现/隐退常用快响应阻尼参数（果断收尾零拖尾）
    pub const fn popover(initial: f32) -> Self {
        Self::new(initial, 480.0, 43.8, 0.008, 0.04)
    }

    /// 新消息气泡上浮入场常用阻尼参数（果断收尾零拖尾）
    pub const fn entrance(initial: f32) -> Self {
        Self::new(initial, 340.0, 36.9, 0.35, 3.0)
    }

    #[inline]
    pub const fn value(&self) -> f32 { self.position }
    #[inline]
    pub const fn target(&self) -> f32 { self.target }
    #[inline]
    pub const fn is_active(&self) -> bool { !self.settled }

    pub fn set_target(&mut self, next: f32) {
        if (self.target - next).abs() > 1e-5 || (self.position - next).abs() > self.rest_eps {
            self.target = next;
            self.settled = false;
        }
    }

    pub fn snap_to(&mut self, value: f32) {
        self.position = value;
        self.target = value;
        self.velocity = 0.0;
        self.settled = true;
    }

    /// 瞬移至 `start` 并以临界阻尼滑向 `target`
    pub fn pulse_from(&mut self, start: f32, target: f32) {
        self.position = start;
        self.target = target;
        self.velocity = 0.0;
        self.settled = (start - target).abs() <= self.rest_eps;
    }

    /// 固定最大 2ms 子步半隐式欧拉积分，返回是否仍在运动
    pub fn advance(&mut self, dt_secs: f32) -> bool {
        if self.settled {
            return false;
        }
        let mut rem = dt_secs.clamp(0.0, 0.05);
        while rem > 1e-6 {
            let step = rem.min(0.002);
            let accel =
                -self.stiffness * (self.position - self.target) - self.damping * self.velocity;
            self.velocity += accel * step;
            self.position += self.velocity * step;
            rem -= step;
        }
        if (self.position - self.target).abs() <= self.rest_eps
            && self.velocity.abs() <= self.rest_vel
        {
            self.position = self.target;
            self.velocity = 0.0;
            self.settled = true;
            return false;
        }
        true
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RipplePhase {
    Idle,
    JustTriggered,
    CaptureFrame,
    Running,
}

/// 纯 GPU HLSL 切主题转场状态机（460ms 丝滑扩散，支持可插拔转场材质卡带，结束自动返回 `None` 零开销）
#[derive(Debug, Clone, Copy)]
pub struct ThemeRippleState {
    phase: RipplePhase,
    origin: Point<PhysicalPx>,
    ring_color: Color,
    material_id: Option<MaterialId>,
    custom_params: [f32; 4],
    elapsed: f32,
}

impl Default for ThemeRippleState {
    fn default() -> Self {
        Self {
            phase: RipplePhase::Idle,
            origin: Point::new(PhysicalPx(1060.0), PhysicalPx(28.0)),
            ring_color: Color::WHITE,
            material_id: Some(MaterialId::TRANSITION_PRISM_BLADE),
            custom_params: [0.0; 4],
            elapsed: 0.0,
        }
    }
}

impl ThemeRippleState {
    pub fn trigger(&mut self, origin: Point<PhysicalPx>, ring_color: Color) {
        self.trigger_with_material(
            origin,
            ring_color,
            Some(MaterialId::TRANSITION_PRISM_BLADE),
            [0.0; 4],
        );
    }

    pub fn trigger_with_material(
        &mut self,
        origin: Point<PhysicalPx>,
        ring_color: Color,
        material_id: Option<MaterialId>,
        custom_params: [f32; 4],
    ) {
        self.phase = RipplePhase::JustTriggered;
        self.origin = origin;
        self.ring_color = ring_color;
        self.material_id = material_id;
        self.custom_params = custom_params;
        self.elapsed = 0.0;
    }

    #[inline]
    pub const fn is_active(&self) -> bool {
        !matches!(self.phase, RipplePhase::Idle)
    }

    pub fn advance(&mut self, dt_secs: f32) -> bool {
        let dt = dt_secs.clamp(0.0, 0.05);
        match self.phase {
            RipplePhase::Idle => false,
            RipplePhase::JustTriggered => {
                self.phase = RipplePhase::CaptureFrame;
                true
            }
            RipplePhase::CaptureFrame => {
                self.phase = RipplePhase::Running;
                self.elapsed = dt;
                if self.elapsed >= RIPPLE_DURATION_SECS {
                    self.phase = RipplePhase::Idle;
                    false
                } else {
                    true
                }
            }
            RipplePhase::Running => {
                self.elapsed += dt;
                if self.elapsed >= RIPPLE_DURATION_SECS {
                    self.phase = RipplePhase::Idle;
                    self.elapsed = RIPPLE_DURATION_SECS;
                    false
                } else {
                    true
                }
            }
        }
    }

    pub fn current_spec(&self) -> Option<ThemeTransitionSpec> {
        match self.phase {
            RipplePhase::Idle => None,
            RipplePhase::JustTriggered | RipplePhase::CaptureFrame => Some(ThemeTransitionSpec {
                origin: self.origin,
                progress: 0.0,
                ring_color: self.ring_color,
                capture_prev: true,
                material_id: self.material_id,
                custom_params: self.custom_params,
            }),
            RipplePhase::Running => {
                let progress = (self.elapsed / RIPPLE_DURATION_SECS).clamp(0.0, 1.0);
                (progress < 1.0).then_some(ThemeTransitionSpec {
                    origin: self.origin,
                    progress,
                    ring_color: self.ring_color,
                    capture_prev: false,
                    material_id: self.material_id,
                    custom_params: self.custom_params,
                })
            }
        }
    }
}

/// 开箱主题托管引擎（整合当前 `StylePreset`、可选模糊覆盖、自定义壁纸槽位、解析缓存与径向切主题波纹）
#[derive(Debug, Clone)]
pub struct ThemeEngine {
    preset: StylePreset,
    blur_override: Option<f32>,
    tuning: VisualTuning,
    last_liuli_palette: LiuliPalette,
    last_liuli_tier: GlassTier,
    cached_theme: DesignTheme,
    ripple: ThemeRippleState,
    custom_wallpaper_key: u64,
    custom_wallpaper_bytes: Option<Arc<[u8]>>,
}

impl Default for ThemeEngine {
    fn default() -> Self {
        Self::new(StylePreset::default())
    }
}

impl ThemeEngine {
    pub fn new(preset: StylePreset) -> Self {
        let (last_liuli_palette, last_liuli_tier) = match preset {
            StylePreset::Liuli { palette, tier } => (palette, tier),
            _ => (LiuliPalette::TwilightInk, GlassTier::Balanced),
        };
        let tuning = VisualTuning::default();
        let mut cached_theme = preset.resolve(None);
        apply_visual_tuning(&mut cached_theme, tuning);
        Self {
            preset,
            blur_override: None,
            tuning,
            last_liuli_palette,
            last_liuli_tier,
            cached_theme,
            ripple: ThemeRippleState::default(),
            custom_wallpaper_key: 0,
            custom_wallpaper_bytes: None,
        }
    }

    fn rebuild_theme(&mut self) {
        let mut theme = self.preset.resolve(self.blur_override);
        apply_visual_tuning(&mut theme, self.tuning);
        self.cached_theme = theme;
    }

    #[inline]
    pub const fn preset(&self) -> StylePreset { self.preset }

    #[inline]
    pub const fn blur_override(&self) -> Option<f32> { self.blur_override }

    #[inline]
    pub const fn tuning(&self) -> VisualTuning { self.tuning }

    pub fn set_tuning(&mut self, tuning: VisualTuning) {
        self.tuning = tuning.clamped();
        self.rebuild_theme();
    }

    pub fn step_contrast(&mut self, delta: f32) {
        self.set_tuning(VisualTuning { contrast: self.tuning.contrast + delta, ..self.tuning });
    }

    pub fn step_saturation(&mut self, delta: f32) {
        self.set_tuning(VisualTuning { saturation: self.tuning.saturation + delta, ..self.tuning });
    }

    pub fn step_panel_opacity(&mut self, delta: f32) {
        self.set_tuning(VisualTuning { panel_opacity: self.tuning.panel_opacity + delta, ..self.tuning });
    }

    pub fn step_text_contrast(&mut self, delta: f32) {
        self.set_tuning(VisualTuning { text_contrast: self.tuning.text_contrast + delta, ..self.tuning });
    }

    pub fn step_edge_refraction(&mut self, delta: f32) {
        self.set_tuning(VisualTuning { edge_refraction: self.tuning.edge_refraction + delta, ..self.tuning });
    }

    #[inline]
    pub fn set_contrast_profile(&mut self, profile: ContrastProfile) {
        self.set_tuning(VisualTuning::from_profile(profile));
    }

    #[inline]
    pub fn contrast_profile(&self) -> Option<ContrastProfile> {
        self.tuning.matching_profile()
    }

    pub fn reset_tuning(&mut self) {
        self.set_tuning(VisualTuning::default());
    }

    pub fn tuning_copy_text(&self) -> String {
        self.tuning.format_summary_string(self.preset, self.effective_blur_px())
    }

    /// 绑定自定义本地壁纸槽位（传 `None` 时自动清空）
    pub fn set_custom_wallpaper(&mut self, key: u64, bytes: Option<Arc<[u8]>>) {
        if bytes.is_some() {
            self.custom_wallpaper_key = key;
            self.custom_wallpaper_bytes = bytes;
        } else {
            self.clear_custom_wallpaper();
        }
    }

    /// 清空自定义壁纸，回退至默认三层山脊渐变底图
    pub fn clear_custom_wallpaper(&mut self) {
        self.custom_wallpaper_key = 0;
        self.custom_wallpaper_bytes = None;
    }

    #[inline]
    pub fn has_custom_wallpaper(&self) -> bool { self.custom_wallpaper_bytes.is_some() }
    #[inline]
    pub const fn custom_wallpaper_key(&self) -> u64 { self.custom_wallpaper_key }
    #[inline]
    pub fn custom_wallpaper_bytes(&self) -> Option<Arc<[u8]>> { self.custom_wallpaper_bytes.clone() }

    /// 返回当前生效的模糊半径（纯色预设下返回 `0.0`，供外观面板显示）
    pub fn effective_blur_px(&self) -> f32 {
        match self.preset {
            StylePreset::Liuli { tier, .. } => self
                .blur_override
                .unwrap_or_else(|| tier.blur_radius_px())
                .clamp(MIN_BLUR_RADIUS_PX, MAX_BLUR_RADIUS_PX),
            StylePreset::LiquidCrystal { .. } => self
                .blur_override
                .unwrap_or_else(|| self.preset.default_blur_px())
                .clamp(MIN_BLUR_RADIUS_PX, MAX_BLUR_RADIUS_PX),
            _ => 0.0,
        }
    }

    /// 返回当前已缓存的完整 `DesignTheme`
    #[inline]
    pub const fn theme(&self) -> &DesignTheme {
        &self.cached_theme
    }

    /// 直接透传给 `PrismApplication::backdrop`（存在用户自定义壁纸时覆盖默认底图；光追预设无自定义壁纸时自动保持 2.5D 曲面光学流光底图）
    #[inline]
    pub fn backdrop(&self) -> Option<SceneBackdrop> {
        self.cached_theme.surface.backdrop.clone().map(|bd| {
            if self.custom_wallpaper_bytes.is_some() {
                bd.with_wallpaper(self.custom_wallpaper_key, self.custom_wallpaper_bytes.clone())
            } else {
                bd
            }
        })
    }

    /// `backdrop()` 的语义别名，便于与 `SceneBackdrop` 命名对齐
    #[inline]
    pub fn scene_backdrop(&self) -> Option<SceneBackdrop> {
        self.backdrop()
    }

    /// 切换风格预设；若提供 `origin` 且预设发生变化，自动触发 460ms 零偏移光刃转场
    pub fn switch_preset(&mut self, next: StylePreset, origin: Option<Point<PhysicalPx>>) {
        self.switch_preset_with_material(
            next,
            origin,
            Some(MaterialId::TRANSITION_PRISM_BLADE),
            [0.0; 4],
        );
    }

    /// 切换风格预设并指定可插拔转场材质卡带（如 `TRANSITION_INK_BLOOM` / `TRANSITION_AURORA_CURTAIN`）
    pub fn switch_preset_with_material(
        &mut self,
        next: StylePreset,
        origin: Option<Point<PhysicalPx>>,
        material_id: Option<MaterialId>,
        custom_params: [f32; 4],
    ) {
        let changed = self.preset != next;
        if let StylePreset::Liuli { palette, tier } = next {
            self.last_liuli_palette = palette;
            self.last_liuli_tier = tier;
        }
        self.preset = next;
        self.rebuild_theme();
        if changed {
            if let Some(pt) = origin {
                self.ripple.trigger_with_material(
                    pt,
                    self.cached_theme.semantic.accent,
                    material_id,
                    custom_params,
                );
            }
        }
    }

    /// 保留当前（或上次）琉璃通透档位，快速切换琉璃色阶
    pub fn set_liuli_palette(&mut self, palette: LiuliPalette, origin: Option<Point<PhysicalPx>>) {
        let tier = match self.preset {
            StylePreset::Liuli { tier, .. } => tier,
            _ => self.last_liuli_tier,
        };
        self.switch_preset(StylePreset::Liuli { palette, tier }, origin);
    }

    /// 切换琉璃通透档位并同步重置独立模糊覆盖（若当前为纯色预设，则自动切回上次琉璃色阶）
    pub fn set_tier(&mut self, tier: GlassTier) {
        let palette = match self.preset {
            StylePreset::Liuli { palette, .. } => palette,
            _ => self.last_liuli_palette,
        };
        self.last_liuli_palette = palette;
        self.last_liuli_tier = tier;
        self.blur_override = None;
        self.preset = StylePreset::Liuli { palette, tier };
        self.rebuild_theme();
    }

    /// 独立微调琉璃高斯模糊半径（钳制在 `6..=36px`；若当前为纯色则自动切回琉璃模式）
    pub fn set_blur(&mut self, px: f32) {
        let clamped = px.clamp(MIN_BLUR_RADIUS_PX, MAX_BLUR_RADIUS_PX);
        self.blur_override = Some(clamped);
        if !self.preset.is_glass() {
            self.preset = StylePreset::Liuli {
                palette: self.last_liuli_palette,
                tier: self.last_liuli_tier,
            };
        }
        self.rebuild_theme();
    }

    /// 按增量步进调节模糊半径（适合外观面板 `−` / `+` 按钮）
    pub fn step_blur(&mut self, delta_px: f32) {
        let base = if self.preset.is_glass() {
            self.effective_blur_px()
        } else {
            self.last_liuli_tier.blur_radius_px()
        };
        self.set_blur(base + delta_px);
    }

    /// 直接透传给 `PrismApplication::theme_transition`
    #[inline]
    pub fn theme_transition(&self) -> Option<ThemeTransitionSpec> { self.ripple.current_spec() }

    /// 直接透传给 `PrismApplication::needs_animation_frame`
    #[inline]
    pub const fn needs_animation_frame(&self) -> bool { self.ripple.is_active() }

    /// 在 `PrismApplication::on_tick` 中调用推进波纹状态机
    #[inline]
    pub fn tick(&mut self, dt_secs: f32) -> bool { self.ripple.advance(dt_secs) }

    /// 可选同步 `UiContext` 的传统亮暗 `ThemeId`（兼容既有 `modal`/`toast`/`tooltip`）
    pub fn sync_ui_context(&self, ctx: &mut UiContext) {
        let target = if self.cached_theme.is_light {
            ThemeId::NordicFrost
        } else {
            ThemeId::InkNight
        };
        if ctx.active_theme_id != target {
            ctx.set_theme(target);
        }
    }
}
