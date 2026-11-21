//! Spectral Liquid Glass 光学流体实验室（纯 D3D11 五连击物理特效 + 极简摄影棚底板）
//!
//! - 7 波段确定性光谱柯西色散（420..665nm）+ 4 弹射内腔全内反射（TIR）+ 光学青绿玻璃边
//! - Airy 纳米薄膜干涉镀膜（260..540nm 光学镀膜/珍珠母贝微幻彩）
//! - GPU 128×128 真·二维阻尼波动方程（边界反射干涉）+ 鼠标冷凝水雾热蒸发场（~3.5s）
//! - Smooth-Min 双水滴实时液桥融合、拉丝与 Rayleigh-Plateau 断裂微珠

mod backdrop;
mod choreography;
mod metaball;
mod recording;
mod ui;

use backdrop::generate_studio_backdrop_bmp;
use metaball::DualDropletPhysics;
use prism_core::{
    run_app, AppCommandSink, AppEvent, ClickPulseSpec, DispatchedAction, DragPhase, Element,
    EngineFrameMetrics, FluidFieldInput, MetaballFieldSpec, PrismApplication, SceneBackdrop,
    ThemeTransitionSpec, UiContext, WindowConfig,
};
use prism_kit::{
    ClickPulseState, GlassTier, LiuliPalette, StylePreset, ThemeEngine,
};
use prism_math::{Color, PhysicalPx, Point};
use std::path::PathBuf;
use std::sync::Arc;

pub const WIN_W: f32 = 960.0;
pub const WIN_H: f32 = 600.0;

pub const ID_DROPLET_A: u64 = 0x8801;
pub const ID_DROPLET_B: u64 = 0x8802;
pub const ID_REFRACT_TRACK: u64 = 0x7100;
pub const ACT_THEME_TOGGLE: u32 = 100;
pub const ACT_FLOW_TOGGLE: u32 = 101;
pub const ACT_CHOREO_TRIGGER: u32 = 102;
pub const ACT_BTN_BASE: u32 = 200;
pub const ACT_REFRACT_DEC: u32 = 500;
pub const ACT_REFRACT_INC: u32 = 501;
pub const ACT_FLOW_DEC: u32 = 510;
pub const ACT_FLOW_INC: u32 = 511;
pub const ACT_DROPLET_A_CLICK: u32 = 520;
pub const ACT_DROPLET_B_CLICK: u32 = 521;
pub const DRAG_REFRACT_SLIDER: u32 = 600;
pub const DRAG_FLOW_SLIDER: u32 = 601;
pub const DRAG_DROPLET_A: u32 = 610;
pub const DRAG_DROPLET_B: u32 = 611;
pub const SLIDER_TRACK_W: f32 = 110.0;

pub struct LiquidGlassDemo {
    pub theme_engine: ThemeEngine,
    pub is_light: bool,
    pub refraction_scale: f32,
    pub fluid_intensity: f32,
    pub fluid_time: f32,
    pub flow_enabled: bool,
    pub metaball: DualDropletPhysics,
    pub viewport_logical: (f32, f32),
    pub click_pulse: ClickPulseState,
    pub fog_strength: f32,

    last_dt_secs: f32,
    last_pointer_uv: Option<[f32; 2]>,
    pointer_uv: Option<[f32; 2]>,
    pointer_speed: f32,
    queued_impulse: Option<([f32; 2], f32)>,
    frame_impulse: Option<([f32; 2], f32)>,

    dark_wp_bmp: Arc<[u8]>,
    light_wp_bmp: Arc<[u8]>,
    backdrop_scale: f32,
}

impl LiquidGlassDemo {
    pub fn new(is_light: bool) -> Self {
        Self::new_with_scale(is_light, 1.5)
    }

    pub fn new_with_scale(is_light: bool, scale: f32) -> Self {
        let s = scale.clamp(1.0, 4.0);
        let wp_w = (((WIN_W * s).round() as u32) & !1).max(2);
        let wp_h = (((WIN_H * s).round() as u32) & !1).max(2);
        Self {
            theme_engine: ThemeEngine::new(Self::preset_for(is_light)),
            is_light,
            refraction_scale: 1.55,
            fluid_intensity: 1.15,
            fluid_time: 0.65,
            flow_enabled: true,
            metaball: DualDropletPhysics::new(),
            viewport_logical: (WIN_W, WIN_H),
            click_pulse: ClickPulseState::default(),
            fog_strength: 1.10,
            last_dt_secs: 1.0 / 60.0,
            last_pointer_uv: None,
            pointer_uv: None,
            pointer_speed: 0.0,
            queued_impulse: None,
            frame_impulse: None,
            dark_wp_bmp: generate_studio_backdrop_bmp(wp_w, wp_h, false),
            light_wp_bmp: generate_studio_backdrop_bmp(wp_w, wp_h, true),
            backdrop_scale: s,
        }
    }

    const fn preset_for(is_light: bool) -> StylePreset {
        StylePreset::Liuli {
            palette: if is_light {
                LiuliPalette::IceSky
            } else {
                LiuliPalette::TwilightInk
            },
            tier: GlassTier::Balanced,
        }
    }

    pub fn toggle_theme(&mut self, ctx: &mut UiContext) {
        let origin = ctx.pointer_pos_physical().unwrap_or_else(|| {
            Point::new(
                PhysicalPx((self.viewport_logical.0 - 90.0).max(40.0) * ctx.scale_factor.0),
                PhysicalPx(36.0 * ctx.scale_factor.0),
            )
        });
        self.is_light = !self.is_light;
        self.theme_engine
            .switch_preset(Self::preset_for(self.is_light), Some(origin));
        self.theme_engine.sync_ui_context(ctx);
    }

    pub fn inject_wave_impulse_logical(&mut self, lx: f32, ly: f32, strength: f32) {
        let uv = [
            (lx / self.viewport_logical.0.max(1.0)).clamp(0.02, 0.98),
            (ly / self.viewport_logical.1.max(1.0)).clamp(0.02, 0.98),
        ];
        self.queued_impulse = Some((uv, strength));
    }

    fn trigger_pulse_at(&mut self, pos: Point<PhysicalPx>, strength: f32) {
        let color = if self.is_light {
            Color::from_rgba8(32, 152, 232, 232)
        } else {
            Color::from_rgba8(148, 228, 245, 242)
        };
        self.click_pulse.trigger(pos, color, strength);
    }

    fn build_backdrop(&self) -> SceneBackdrop {
        let (key, bytes) = if self.is_light {
            (0x4C47_0102, self.light_wp_bmp.clone())
        } else {
            (0x4C47_0101, self.dark_wp_bmp.clone())
        };
        SceneBackdrop {
            base_top: if self.is_light {
                Color::from_rgba8(244, 246, 250, 255)
            } else {
                Color::from_rgba8(11, 15, 23, 255)
            },
            base_bottom: if self.is_light {
                Color::from_rgba8(233, 238, 246, 255)
            } else {
                Color::from_rgba8(18, 24, 36, 255)
            },
            blur_radius_px: 14.0 * (self.backdrop_scale / 1.5).max(1.0),
            grain_strength: 0.0,
            window_opacity: 1.0,
            saturation_boost: 1.12,
            refraction_scale: self.refraction_scale,
            contrast_boost: 1.04,
            curved_glass: 0.38,
            ..Default::default()
        }
        .with_wallpaper(key, Some(bytes))
    }
}

impl PrismApplication for LiquidGlassDemo {
    fn on_event(&mut self, event: &AppEvent, ctx: &mut UiContext, _sink: &mut AppCommandSink) {
        if let AppEvent::Drag(drag) = event {
            match drag.drag_tag {
                DRAG_REFRACT_SLIDER if matches!(drag.phase, DragPhase::Start | DragPhase::Move) => {
                    let lx = (drag.position.x.0 - drag.target_rect.x.0).clamp(0.0, SLIDER_TRACK_W);
                    self.refraction_scale = ((lx / SLIDER_TRACK_W) * 2.0).clamp(0.0, 2.0);
                }
                DRAG_FLOW_SLIDER if matches!(drag.phase, DragPhase::Start | DragPhase::Move) => {
                    let lx = (drag.position.x.0 - drag.target_rect.x.0).clamp(0.0, SLIDER_TRACK_W);
                    self.fluid_intensity = ((lx / SLIDER_TRACK_W) * 2.0).clamp(0.0, 2.0);
                    if self.fluid_intensity > 0.01 {
                        self.flow_enabled = true;
                    }
                }
                DRAG_DROPLET_A => match drag.phase {
                    DragPhase::Start => {
                        self.metaball.start_drag_a(drag.position.x.0, drag.position.y.0);
                        self.inject_wave_impulse_logical(drag.position.x.0, drag.position.y.0, 1.15);
                    }
                    DragPhase::Move => {
                        self.metaball.move_drag_a(
                            drag.position.x.0,
                            drag.position.y.0,
                            self.viewport_logical.0,
                            self.viewport_logical.1,
                        );
                    }
                    DragPhase::End => {
                        self.metaball.end_drag_a();
                        self.inject_wave_impulse_logical(drag.position.x.0, drag.position.y.0, 1.25);
                        self.trigger_pulse_at(drag.position.to_physical(ctx.scale_factor), 0.72);
                    }
                },
                DRAG_DROPLET_B => match drag.phase {
                    DragPhase::Start => {
                        self.metaball.start_drag_b(drag.position.x.0, drag.position.y.0);
                        self.inject_wave_impulse_logical(drag.position.x.0, drag.position.y.0, 1.15);
                    }
                    DragPhase::Move => {
                        self.metaball.move_drag_b(
                            drag.position.x.0,
                            drag.position.y.0,
                            self.viewport_logical.0,
                            self.viewport_logical.1,
                        );
                    }
                    DragPhase::End => {
                        self.metaball.end_drag_b();
                        self.inject_wave_impulse_logical(drag.position.x.0, drag.position.y.0, 1.25);
                        self.trigger_pulse_at(drag.position.to_physical(ctx.scale_factor), 0.72);
                    }
                },
                _ => {}
            }
        }
    }

    fn on_actions(&mut self, actions: &[DispatchedAction], ctx: &mut UiContext, _sink: &mut AppCommandSink) {
        for act in actions {
            if let Some(pos) = ctx.pointer_pos_physical() {
                self.trigger_pulse_at(pos, 0.85);
            }
            if let Some(lpos) = ctx.pointer_pos {
                self.inject_wave_impulse_logical(lpos.x.0, lpos.y.0, 1.75);
            }
            match act.action_tag {
                ACT_THEME_TOGGLE => self.toggle_theme(ctx),
                ACT_FLOW_TOGGLE => self.flow_enabled = !self.flow_enabled,
                ACT_CHOREO_TRIGGER => {
                    self.flow_enabled = true;
                    self.metaball.trigger_choreography();
                }
                ACT_REFRACT_DEC => self.refraction_scale = (self.refraction_scale - 0.15).clamp(0.0, 2.0),
                ACT_REFRACT_INC => self.refraction_scale = (self.refraction_scale + 0.15).clamp(0.0, 2.0),
                ACT_FLOW_DEC => self.fluid_intensity = (self.fluid_intensity - 0.15).clamp(0.0, 2.0),
                ACT_FLOW_INC => {
                    self.fluid_intensity = (self.fluid_intensity + 0.15).clamp(0.0, 2.0);
                    self.flow_enabled = true;
                }
                ACT_DROPLET_A_CLICK => self.metaball.a_scale.add_impulse(-1.25),
                ACT_DROPLET_B_CLICK => self.metaball.b_scale.add_impulse(-1.35),
                _ => {}
            }
        }
    }

    fn on_tick(&mut self, dt_secs: f32, ctx: &mut UiContext, _sink: &mut AppCommandSink) {
        let dt = dt_secs.clamp(0.0005, 0.04);
        self.last_dt_secs = dt;
        let _ = self.theme_engine.tick(dt);
        let _ = self.click_pulse.advance(dt);

        if self.flow_enabled && self.fluid_intensity > 0.001 {
            self.fluid_time += dt;
            if self.fluid_time > 600.0 {
                self.fluid_time -= 600.0;
            }
        }

        // 推进双水滴 Smooth-Min 液桥与 Rayleigh-Plateau 断裂微珠动力学
        self.metaball.tick(dt);
        if let Some((ix, iy, amp)) = self.metaball.pending_wave_impulse.take() {
            self.inject_wave_impulse_logical(ix, iy, amp);
        }

        // 计算鼠标 UV 与归一化移动速度，用于注入冷凝水雾轨迹与毛细尾波
        let cur_uv = ctx.pointer_pos.map(|p| {
            [
                (p.x.0 / self.viewport_logical.0.max(1.0)).clamp(0.0, 1.0),
                (p.y.0 / self.viewport_logical.1.max(1.0)).clamp(0.0, 1.0),
            ]
        });
        if let (Some(prev), Some(curr)) = (self.last_pointer_uv, cur_uv) {
            let dist = (curr[0] - prev[0]).hypot(curr[1] - prev[1]);
            let inst_speed = (dist / dt.max(0.004) * 1.4).clamp(0.0, 2.0);
            self.pointer_speed = self.pointer_speed * 0.55 + inst_speed * 0.45;
        } else {
            self.pointer_speed *= 0.80;
        }
        self.last_pointer_uv = cur_uv;
        self.pointer_uv = cur_uv;

        self.frame_impulse = self.queued_impulse.take();
    }

    fn backdrop(&self, _ctx: &UiContext) -> Option<SceneBackdrop> {
        Some(self.build_backdrop())
    }

    fn theme_transition(&self, _ctx: &UiContext) -> Option<ThemeTransitionSpec> {
        self.theme_engine.theme_transition()
    }

    fn click_pulse(&self, _ctx: &UiContext) -> Option<ClickPulseSpec> {
        self.click_pulse.current_spec()
    }

    fn fluid_params(&self, _ctx: &UiContext) -> (f32, f32) {
        if self.flow_enabled {
            (self.fluid_time, self.fluid_intensity)
        } else {
            (self.fluid_time, 0.0)
        }
    }

    fn fluid_field_input(&self, _ctx: &UiContext) -> Option<FluidFieldInput> {
        if !self.flow_enabled {
            return None;
        }
        let (impulse_uv, impulse_strength) = match self.frame_impulse {
            Some((uv, amp)) => (Some(uv), amp * self.fluid_intensity.clamp(0.5, 1.8)),
            None => (None, 0.0),
        };
        // 仅当指针有效时注入冷凝水雾（划过或悬停于玻璃上均可沉积柔雾，离开后 ~3.5s 边缘优先蒸发）
        let eff_fog = if self.pointer_uv.is_some() {
            self.fog_strength
        } else {
            0.0
        };
        Some(FluidFieldInput {
            enabled: true,
            dt_secs: self.last_dt_secs,
            pointer_uv: self.pointer_uv,
            pointer_speed: self.pointer_speed,
            impulse_uv,
            impulse_strength,
            impulse_radius_uv: 0.036,
            fog_strength: eff_fog,
            clear: false,
            ..Default::default()
        })
    }

    fn metaball_field(&self, ctx: &UiContext) -> Option<MetaballFieldSpec> {
        Some(self.metaball.build_metaball_spec(ctx.scale_factor))
    }

    fn needs_animation_frame(&self) -> bool {
        self.flow_enabled
            || self.theme_engine.needs_animation_frame()
            || self.click_pulse.is_active()
            || self.metaball.is_animating()
    }

    fn overlays(&mut self, _ctx: &mut UiContext, metrics: &EngineFrameMetrics) -> Vec<Element> {
        ui::build_metaball_overlays(self, metrics)
    }

    fn view(&mut self, ctx: &mut UiContext, metrics: &EngineFrameMetrics) -> Element {
        self.viewport_logical = (
            metrics.viewport_logical.width.0,
            metrics.viewport_logical.height.0,
        );
        ui::build_main_view(self, ctx, metrics)
    }
}

struct CliOpts {
    bridge_dark_png: Option<PathBuf>,
    snap_dark_png: Option<PathBuf>,
    gallery_light_png: Option<PathBuf>,
    record_mp4: Option<PathBuf>,
    is_light: bool,
    scale: f32,
    cinema: bool,
    crf: u32,
}

fn parse_cli() -> CliOpts {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut opts = CliOpts {
        bridge_dark_png: None,
        snap_dark_png: None,
        gallery_light_png: None,
        record_mp4: None,
        is_light: false,
        scale: 1.5,
        cinema: false,
        crf: 17,
    };
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--bridge-dark-png" | "--headless-png" if i + 1 < args.len() => {
                opts.bridge_dark_png = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--snap-dark-png" if i + 1 < args.len() => {
                opts.snap_dark_png = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--gallery-light-png" if i + 1 < args.len() => {
                opts.gallery_light_png = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--record-mp4" if i + 1 < args.len() => {
                opts.record_mp4 = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--scale" if i + 1 < args.len() => {
                if let Ok(v) = args[i + 1].parse::<f32>() {
                    if v.is_finite() {
                        opts.scale = v.clamp(1.0, 4.0);
                    }
                }
                i += 2;
            }
            "--crf" if i + 1 < args.len() => {
                if let Ok(v) = args[i + 1].parse::<u32>() {
                    opts.crf = v.clamp(12, 28);
                }
                i += 2;
            }
            "--cinema" => {
                opts.cinema = true;
                i += 1;
            }
            "--light" => {
                opts.is_light = true;
                i += 1;
            }
            _ => i += 1,
        }
    }
    opts
}

fn main() {
    let opts = parse_cli();
    let ran_batch = opts.bridge_dark_png.is_some()
        || opts.snap_dark_png.is_some()
        || opts.gallery_light_png.is_some()
        || opts.record_mp4.is_some();

    if let Some(path) = opts.bridge_dark_png {
        if let Err(err) = recording::export_bridge_still(&path, opts.is_light, opts.scale) {
            eprintln!("bridge still render failed: {err}");
            std::process::exit(1);
        }
    }
    if let Some(path) = opts.snap_dark_png {
        if let Err(err) = recording::export_snap_beads_still(&path, opts.scale) {
            eprintln!("snap beads still render failed: {err}");
            std::process::exit(1);
        }
    }
    if let Some(path) = opts.gallery_light_png {
        if let Err(err) = recording::export_bridge_still(&path, true, opts.scale) {
            eprintln!("gallery light still render failed: {err}");
            std::process::exit(1);
        }
    }
    if let Some(path) = opts.record_mp4 {
        if let Err(err) = recording::record_demo_mp4(&path, opts.scale, opts.cinema, opts.crf) {
            eprintln!("MP4 recording failed: {err}");
            std::process::exit(1);
        }
    }
    if ran_batch {
        return;
    }

    let cfg = WindowConfig {
        title: "Prism-Desk · Spectral Liquid Glass Lab".to_string(),
        logical_width: WIN_W,
        logical_height: WIN_H,
        min_logical_width: 820.0,
        min_logical_height: 540.0,
        dark_mode: !opts.is_light,
    };
    if let Err(err) = run_app(cfg, LiquidGlassDemo::new(opts.is_light)) {
        eprintln!("liquid_glass_demo failed: {err}");
        std::process::exit(1);
    }
}
