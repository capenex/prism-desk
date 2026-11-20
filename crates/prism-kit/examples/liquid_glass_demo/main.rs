//! Liquid Glass 活体液态玻璃交互实验室（跨层实时文字折射 + 流体行波 + 毛细冲击波 + 果冻惯性拖拽）
//!
//! - 直接运行：启动 60fps 活体液态流体实机窗口（关闭「流体流动」立即回归 `0.0%` 空闲 CPU）
//! - `--headless-png <path> [--light]`：无窗口离屏导出 1440×900 (1.5x HiDPI) 高清验收静帧
//! - `--record-mp4 <path> [--ripple-png <path>]`：通过 `HeadlessAppDriver` 录制 60fps 动态演示视频

mod backdrop;
mod recording;

use backdrop::{generate_optical_wallpaper_bmp, WP_H, WP_W};
use prism_core::{
    col, overlay_at, row, run_app, spacer, Align, AppCommandSink, AppEvent, ClickPulseSpec,
    DispatchedAction, Div, DragPhase, Element, EngineFrameMetrics, Justify, PrismApplication,
    SceneBackdrop, SpanStyle, Text, TextSpan, ThemeTransitionSpec, UiContext, WidgetId,
    WindowConfig,
};
use prism_kit::{
    kit_icon, liquid_glass_button, liquid_glass_button_with_motion, liquid_glass_droplet,
    liquid_glass_icon_button, liquid_glass_pill_bar, ClickPulseState, GlassTier, KitIcon,
    LiquidGlassMotion, LiquidGlassPillItem, LiquidGlassSize, LiquidGlassVariant, LiuliPalette,
    StylePreset, ThemeEngine, LIQUID_JELLY_SPRING,
};
use prism_math::{Color, LogicalPx, PhysicalPx, Point, Spring, SpringConfig};
use std::path::PathBuf;
use std::sync::Arc;

const WIN_W: f32 = 960.0;
const WIN_H: f32 = 600.0;
const DROPLET_W: f32 = 228.0;
const DROPLET_H: f32 = 88.0;

pub const ID_DROPLET: u64 = 0x8800;
pub const ACT_THEME_TOGGLE: u32 = 100;
const ACT_FLOW_TOGGLE: u32 = 101;
pub const ACT_BTN_BASE: u32 = 200;
const ACT_ICON_BASE: u32 = 300;
const ACT_TAB_BASE: u32 = 400;
const ACT_REFRACT_DEC: u32 = 500;
const ACT_REFRACT_INC: u32 = 501;
const ACT_FLOW_DEC: u32 = 510;
const ACT_FLOW_INC: u32 = 511;
const ACT_DROPLET_CLICK: u32 = 520;
const DRAG_REFRACT_SLIDER: u32 = 600;
const DRAG_FLOW_SLIDER: u32 = 601;
const DRAG_DROPLET: u32 = 610;
const SLIDER_TRACK_W: f32 = 112.0;

const DROPLET_POS_SPRING: SpringConfig = SpringConfig {
    mass: 1.0,
    stiffness: 250.0,
    damping: 17.5,
    rest_displacement: 0.08,
    rest_velocity: 0.4,
};

pub struct LiquidGlassDemo {
    theme_engine: ThemeEngine,
    is_light: bool,
    active_tab: usize,
    click_count: u32,
    pub refraction_scale: f32,
    pub fluid_intensity: f32,
    pub fluid_time: f32,
    flow_enabled: bool,
    droplet_x: Spring,
    droplet_y: Spring,
    droplet_scale: Spring,
    droplet_dragging: bool,
    droplet_grab_offset: (f32, f32),
    viewport_logical: (f32, f32),
    click_pulse: ClickPulseState,
    pub headless_pulse: Option<ClickPulseSpec>,
    dark_wp_bmp: Arc<[u8]>,
    light_wp_bmp: Arc<[u8]>,
}

impl LiquidGlassDemo {
    pub fn new(is_light: bool) -> Self {
        Self {
            theme_engine: ThemeEngine::new(Self::preset_for(is_light)),
            is_light,
            active_tab: 0,
            click_count: 0,
            refraction_scale: 1.50,
            fluid_intensity: 1.30,
            fluid_time: 0.85,
            flow_enabled: true,
            // 默认精准停靠在「中英混排大字 + 代码行 + 极光彩带」交界处，首帧一眼可见弯曲放大文字！
            droplet_x: Spring::with_config(336.0, DROPLET_POS_SPRING),
            droplet_y: Spring::with_config(130.0, DROPLET_POS_SPRING),
            droplet_scale: Spring::with_config(1.0, LIQUID_JELLY_SPRING),
            droplet_dragging: false,
            droplet_grab_offset: (DROPLET_W * 0.5, DROPLET_H * 0.5),
            viewport_logical: (WIN_W, WIN_H),
            click_pulse: ClickPulseState::default(),
            headless_pulse: None,
            dark_wp_bmp: generate_optical_wallpaper_bmp(WP_W, WP_H, false),
            light_wp_bmp: generate_optical_wallpaper_bmp(WP_W, WP_H, true),
        }
    }

    const fn preset_for(is_light: bool) -> StylePreset {
        StylePreset::Liuli {
            palette: if is_light { LiuliPalette::IceSky } else { LiuliPalette::TwilightInk },
            tier: GlassTier::Balanced,
        }
    }

    fn toggle_theme(&mut self, ctx: &mut UiContext) {
        let origin = ctx.pointer_pos_physical().unwrap_or_else(|| {
            Point::new(
                PhysicalPx((self.viewport_logical.0 - 172.0).max(40.0) * ctx.scale_factor.0),
                PhysicalPx(38.0 * ctx.scale_factor.0),
            )
        });
        self.is_light = !self.is_light;
        self.theme_engine
            .switch_preset(Self::preset_for(self.is_light), Some(origin));
        self.theme_engine.sync_ui_context(ctx);
    }

    fn trigger_pulse_at(&mut self, pos: Point<PhysicalPx>, strength: f32) {
        let color = if self.is_light {
            Color::from_rgba8(44, 162, 255, 232)
        } else {
            Color::from_rgba8(158, 232, 255, 245)
        };
        self.click_pulse.trigger(pos, color, strength);
    }

    fn build_backdrop(&self) -> SceneBackdrop {
        let (key, bytes) = if self.is_light {
            (0x4C47_0012, self.light_wp_bmp.clone())
        } else {
            (0x4C47_0011, self.dark_wp_bmp.clone())
        };
        SceneBackdrop {
            base_top: if self.is_light { Color::from_rgba8(236, 244, 255, 255) } else { Color::from_rgba8(8, 12, 26, 255) },
            base_bottom: if self.is_light { Color::from_rgba8(226, 238, 252, 255) } else { Color::from_rgba8(12, 18, 38, 255) },
            blur_radius_px: 14.0,
            grain_strength: 0.0,
            window_opacity: 1.0,
            saturation_boost: 1.14,
            refraction_scale: self.refraction_scale,
            contrast_boost: 1.05,
            curved_glass: 1.0,
            ..Default::default()
        }
        .with_wallpaper(key, Some(bytes))
    }

    fn section_label(&self, title: &str, sub: &str) -> Div {
        let (t_col, s_col) = if self.is_light {
            (Color::from_rgba8(14, 28, 52, 232), Color::from_rgba8(38, 60, 92, 188))
        } else {
            (Color::from_rgba8(242, 248, 255, 238), Color::from_rgba8(186, 208, 238, 190))
        };
        row()
            .align(Align::Center)
            .gap(10.0)
            .child(Text::new(title).size(12.5).semibold().color(t_col))
            .child(Text::new(sub).size(11.5).color(s_col))
    }

    /// 供顶层悬浮活体水滴透镜划过折射的真实排版舞台（高对比中英大字 + 语法高亮代码 + 极光彩带）
    fn build_refraction_stage(&self) -> Div {
        let (bg_t, bg_b, bdr, title_c, body_c, kw_c, fn_c, op_c, str_c) = if self.is_light {
            (
                Color::from_rgba8(255, 255, 255, 168), Color::from_rgba8(240, 248, 255, 132),
                Color::from_rgba8(255, 255, 255, 184), Color::from_rgba8(10, 22, 44, 250),
                Color::from_rgba8(24, 46, 78, 232), Color::from_rgba8(147, 51, 234, 248),
                Color::from_rgba8(2, 108, 220, 248), Color::from_rgba8(52, 72, 102, 236),
                Color::from_rgba8(15, 138, 108, 248),
            )
        } else {
            (
                Color::from_rgba8(14, 24, 48, 138), Color::from_rgba8(10, 18, 38, 114),
                Color::from_rgba8(168, 214, 255, 48), Color::from_rgba8(250, 253, 255, 252),
                Color::from_rgba8(206, 226, 252, 230), Color::from_rgba8(196, 148, 255, 252),
                Color::from_rgba8(86, 212, 255, 252), Color::from_rgba8(226, 236, 252, 236),
                Color::from_rgba8(74, 240, 196, 252),
            )
        };

        let color_strip = row()
            .width_full()
            .height(6.0)
            .gap(4.0)
            .child(Div::new().flex_grow(1.0).height(6.0).radius(999.0).bg_gradient(Color::from_rgba8(56, 189, 248, 245), Color::from_rgba8(37, 99, 235, 245)))
            .child(Div::new().flex_grow(1.0).height(6.0).radius(999.0).bg_gradient(Color::from_rgba8(168, 85, 247, 245), Color::from_rgba8(236, 72, 153, 245)))
            .child(Div::new().flex_grow(1.0).height(6.0).radius(999.0).bg_gradient(Color::from_rgba8(251, 146, 60, 245), Color::from_rgba8(244, 63, 94, 245)))
            .child(Div::new().flex_grow(1.0).height(6.0).radius(999.0).bg_gradient(Color::from_rgba8(45, 212, 191, 245), Color::from_rgba8(16, 185, 129, 245)));

        let code_line_1 = Text::spans(vec![
            TextSpan::styled("let ", SpanStyle::new().color(kw_c)),
            TextSpan::styled("refract_uv ", SpanStyle::new().color(op_c)),
            TextSpan::styled("= ", SpanStyle::new().color(kw_c)),
            TextSpan::styled("screen_uv - ", SpanStyle::new().color(op_c)),
            TextSpan::styled("fluid_normal(p, t)", SpanStyle::new().color(fn_c)),
            TextSpan::styled(" * lens_power + ", SpanStyle::new().color(op_c)),
            TextSpan::styled("capillary_shockwave(click)", SpanStyle::new().color(str_c)),
            TextSpan::styled(";", SpanStyle::new().color(op_c)),
        ])
        .size(13.0)
        .mono()
        .color(op_c);

        let code_line_2 = Text::spans(vec![
            TextSpan::styled("let ", SpanStyle::new().color(kw_c)),
            TextSpan::styled("prism_rgb  ", SpanStyle::new().color(op_c)),
            TextSpan::styled("= ", SpanStyle::new().color(kw_c)),
            TextSpan::styled("sample_live_scene_rgb", SpanStyle::new().color(fn_c)),
            TextSpan::styled("(refract_uv, ", SpanStyle::new().color(op_c)),
            TextSpan::styled("disp_vec", SpanStyle::new().color(str_c)),
            TextSpan::styled(") + ", SpanStyle::new().color(op_c)),
            TextSpan::styled("iridescent_caustic_rim", SpanStyle::new().color(fn_c)),
            TextSpan::styled("();", SpanStyle::new().color(op_c)),
        ])
        .size(13.0)
        .mono()
        .color(op_c);

        col()
            .width_full()
            .padding_xy(22.0, 16.0)
            .gap(8.0)
            .radius(18.0)
            .bg_gradient(bg_t, bg_b)
            .border(1.0, bdr)
            .backdrop_glass(0.86)
            .specular_rim(0.42)
            .child(
                Text::new("液态折射透镜 · Live Optical Fluid Refraction")
                    .size(22.0)
                    .semibold()
                    .color(title_c),
            )
            .child(
                Text::new("抓住上方悬浮水滴在文字与代码上自由滑动，观察真实字符沿曲面边缘弯曲放大、RGB 棱镜色散与果冻回弹。")
                    .size(13.5)
                    .medium()
                    .color(body_c),
            )
            .child(color_strip)
            .child(col().gap(3.0).child(code_line_1).child(code_line_2))
    }

    #[allow(clippy::too_many_arguments)]
    fn build_slider_pill(
        &self,
        ctx: &mut UiContext,
        label: &str,
        value: f32,
        track_id: u64,
        drag_tag: u32,
        dec_id: u64,
        dec_act: u32,
        inc_id: u64,
        inc_act: u32,
        fill_top: Color,
        fill_bot: Color,
    ) -> Div {
        let theme = self.theme_engine.theme();
        let fill_w = (SLIDER_TRACK_W * (value / 2.0).clamp(0.0, 1.0)).max(10.0);
        let (t_bg, l_col, v_col, c_top, c_bot, c_bdr) = if self.is_light {
            (
                Color::from_rgba8(255, 255, 255, 118), Color::from_rgba8(16, 32, 58, 232),
                Color::from_rgba8(12, 84, 204, 245), Color::from_rgba8(255, 255, 255, 76),
                Color::from_rgba8(236, 244, 255, 36), Color::from_rgba8(255, 255, 255, 138),
            )
        } else {
            (
                Color::from_rgba8(255, 255, 255, 38), Color::from_rgba8(232, 242, 255, 226),
                Color::from_rgba8(125, 211, 252, 248), Color::from_rgba8(255, 255, 255, 24),
                Color::from_rgba8(210, 230, 255, 10), Color::from_rgba8(255, 255, 255, 44),
            )
        };

        let track = row()
            .width(SLIDER_TRACK_W)
            .height(24.0)
            .align(Align::Center)
            .on_drag(WidgetId::raw(track_id), drag_tag)
            .child(
                row()
                    .width(SLIDER_TRACK_W)
                    .height(7.0)
                    .radius(999.0)
                    .bg(t_bg)
                    .border(1.0, Color::from_rgba8(255, 255, 255, 112))
                    .clip()
                    .child(Div::new().width(fill_w).height(7.0).radius(999.0).bg_gradient(fill_top, fill_bot)),
            );

        row()
            .align(Align::Center)
            .gap(7.0)
            .height(42.0)
            .padding_xy(12.0, 0.0)
            .flex_shrink(0.0)
            .radius(999.0)
            .bg_gradient(c_top, c_bot)
            .border(1.0, c_bdr)
            .backdrop_glass(0.96)
            .liquid_lens(0.90)
            .specular_rim(0.90)
            .hover_sheen(0.80)
            .child(kit_icon(KitIcon::Sliders, 14.0, l_col))
            .child(Text::new(label).size(12.5).medium().color(l_col))
            .child(liquid_glass_icon_button(ctx, theme, WidgetId::raw(dec_id), dec_act, KitIcon::Minus, LiquidGlassVariant::Clear, LiquidGlassSize::Sm))
            .child(track)
            .child(liquid_glass_icon_button(ctx, theme, WidgetId::raw(inc_id), inc_act, KitIcon::Plus, LiquidGlassVariant::Clear, LiquidGlassSize::Sm))
            .child(Text::new(format!("{value:.2}x")).size(12.5).mono().color(v_col))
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
                DRAG_DROPLET => match drag.phase {
                    DragPhase::Start => {
                        self.droplet_dragging = true;
                        self.droplet_grab_offset = (
                            (drag.position.x.0 - self.droplet_x.position).clamp(18.0, DROPLET_W - 18.0),
                            (drag.position.y.0 - self.droplet_y.position).clamp(14.0, DROPLET_H - 14.0),
                        );
                        self.droplet_scale.set_target(1.055);
                        self.droplet_scale.add_impulse(-0.65);
                        self.trigger_pulse_at(drag.position.to_physical(ctx.scale_factor), 0.78);
                    }
                    DragPhase::Move => {
                        let max_x = (self.viewport_logical.0 - DROPLET_W - 12.0).max(12.0);
                        let max_y = (self.viewport_logical.1 - DROPLET_H - 12.0).max(12.0);
                        let tx = (drag.position.x.0 - self.droplet_grab_offset.0).clamp(12.0, max_x);
                        let ty = (drag.position.y.0 - self.droplet_grab_offset.1).clamp(12.0, max_y);
                        self.droplet_x.set_target(tx);
                        self.droplet_y.set_target(ty);
                    }
                    DragPhase::End => {
                        self.droplet_dragging = false;
                        self.droplet_scale.set_target(1.0);
                        self.droplet_scale.add_impulse(1.35);
                        self.trigger_pulse_at(drag.position.to_physical(ctx.scale_factor), 0.86);
                    }
                },
                _ => {}
            }
        }
    }

    fn on_actions(&mut self, actions: &[DispatchedAction], ctx: &mut UiContext, _sink: &mut AppCommandSink) {
        for act in actions {
            if let Some(pos) = ctx.pointer_pos_physical() {
                self.trigger_pulse_at(pos, 0.88);
            }
            match act.action_tag {
                ACT_THEME_TOGGLE => self.toggle_theme(ctx),
                ACT_FLOW_TOGGLE => self.flow_enabled = !self.flow_enabled,
                ACT_REFRACT_DEC => self.refraction_scale = (self.refraction_scale - 0.15).clamp(0.0, 2.0),
                ACT_REFRACT_INC => self.refraction_scale = (self.refraction_scale + 0.15).clamp(0.0, 2.0),
                ACT_FLOW_DEC => self.fluid_intensity = (self.fluid_intensity - 0.15).clamp(0.0, 2.0),
                ACT_FLOW_INC => {
                    self.fluid_intensity = (self.fluid_intensity + 0.15).clamp(0.0, 2.0);
                    self.flow_enabled = true;
                }
                ACT_DROPLET_CLICK => {
                    self.droplet_scale.add_impulse(-1.2);
                    self.click_count = self.click_count.saturating_add(1);
                }
                tag if (ACT_TAB_BASE..ACT_TAB_BASE + 8).contains(&tag) => {
                    self.active_tab = (tag - ACT_TAB_BASE) as usize;
                    self.click_count = self.click_count.saturating_add(1);
                }
                _ => self.click_count = self.click_count.saturating_add(1),
            }
        }
    }

    fn on_tick(&mut self, dt_secs: f32, _ctx: &mut UiContext, _sink: &mut AppCommandSink) {
        let _ = self.theme_engine.tick(dt_secs);
        let _ = self.click_pulse.advance(dt_secs);
        if self.flow_enabled && self.fluid_intensity > 0.001 {
            self.fluid_time += dt_secs;
            if self.fluid_time > 600.0 {
                self.fluid_time -= 600.0;
            }
        }
        let _ = self.droplet_x.advance(dt_secs);
        let _ = self.droplet_y.advance(dt_secs);
        if self.droplet_dragging {
            let speed = (self.droplet_x.velocity.hypot(self.droplet_y.velocity) / 900.0).min(1.0);
            self.droplet_scale.set_target(1.035 + speed * 0.055);
        }
        let _ = self.droplet_scale.advance(dt_secs);
    }

    fn backdrop(&self, _ctx: &UiContext) -> Option<SceneBackdrop> {
        Some(self.build_backdrop())
    }

    fn theme_transition(&self, _ctx: &UiContext) -> Option<ThemeTransitionSpec> {
        self.theme_engine.theme_transition()
    }

    fn click_pulse(&self, _ctx: &UiContext) -> Option<ClickPulseSpec> {
        self.click_pulse.current_spec().or(self.headless_pulse)
    }

    fn fluid_params(&self, _ctx: &UiContext) -> (f32, f32) {
        if self.flow_enabled {
            (self.fluid_time, self.fluid_intensity)
        } else {
            (self.fluid_time, 0.0)
        }
    }

    fn needs_animation_frame(&self) -> bool {
        (self.flow_enabled && self.fluid_intensity > 0.001)
            || self.theme_engine.needs_animation_frame()
            || self.click_pulse.is_active()
            || !self.droplet_x.is_settled()
            || !self.droplet_y.is_settled()
            || !self.droplet_scale.is_settled()
    }

    fn overlays(&mut self, ctx: &mut UiContext, _metrics: &EngineFrameMetrics) -> Vec<Element> {
        let theme = self.theme_engine.theme().clone();
        let jelly_motion = LiquidGlassMotion::jelly().scale(self.droplet_scale.position);
        let droplet = liquid_glass_droplet(
            ctx,
            &theme,
            WidgetId::raw(ID_DROPLET),
            DRAG_DROPLET,
            Some(ACT_DROPLET_CLICK),
            DROPLET_W,
            DROPLET_H,
            "",
            None,
            jelly_motion,
        )
        .align(Align::End)
        .padding_ltrb(16.0, 0.0, 16.0, 8.0)
        .child(
            row()
                .align(Align::Center)
                .gap(5.0)
                .padding_xy(9.0, 3.0)
                .radius(999.0)
                .bg(if self.is_light {
                    Color::from_rgba8(255, 255, 255, 132)
                } else {
                    Color::from_rgba8(8, 16, 36, 128)
                })
                .child(kit_icon(
                    KitIcon::Sparkles,
                    11.0,
                    if self.is_light { Color::from_rgba8(14, 72, 186, 236) } else { Color::from_rgba8(136, 224, 255, 242) },
                ))
                .child(
                    Text::new("3D 解析光追水滴 · 拖拽划过文字")
                        .size(10.5)
                        .semibold()
                        .color(if self.is_light { Color::from_rgba8(12, 32, 64, 236) } else { Color::from_rgba8(236, 248, 255, 240) }),
                ),
        );
        vec![overlay_at(
            Point::new(LogicalPx(self.droplet_x.position), LogicalPx(self.droplet_y.position)),
            droplet,
        )
        .into()]
    }

    fn view(&mut self, ctx: &mut UiContext, metrics: &EngineFrameMetrics) -> Element {
        self.viewport_logical = (metrics.viewport_logical.width.0, metrics.viewport_logical.height.0);
        let theme = self.theme_engine.theme().clone();
        let (heading_col, muted_col) = if self.is_light {
            (Color::from_rgba8(12, 24, 46, 246), Color::from_rgba8(38, 58, 90, 204))
        } else {
            (Color::from_rgba8(250, 253, 255, 248), Color::from_rgba8(198, 216, 242, 198))
        };

        let header = row()
            .align(Align::Center)
            .gap(10.0)
            .child(
                col().gap(2.0)
                    .child(Text::new("Liquid Glass · 3D 解析光追液态玻璃引擎").size(18.5).semibold().color(heading_col))
                    .child(Text::new("3D 解析光追 · Snell 双面折射 · TIR 全内反射 · Beer-Lambert 吸光 · 焦散阴影").size(11.5).color(muted_col)),
            )
            .child(spacer())
            .child(liquid_glass_button_with_motion(
                ctx, &theme, WidgetId::raw(0x1003), ACT_FLOW_TOGGLE,
                if self.flow_enabled { "流体流动 ON" } else { "流体流动 OFF" },
                Some(KitIcon::Activity),
                if self.flow_enabled { LiquidGlassVariant::Tinted } else { LiquidGlassVariant::Clear },
                LiquidGlassSize::Sm, LiquidGlassMotion::jelly(),
            ))
            .child(liquid_glass_button_with_motion(
                ctx, &theme, WidgetId::raw(0x1001), ACT_THEME_TOGGLE,
                if self.is_light { "深色极光" } else { "浅色晨曦" },
                Some(if self.is_light { KitIcon::Moon } else { KitIcon::Sun }),
                LiquidGlassVariant::Clear, LiquidGlassSize::Sm, LiquidGlassMotion::jelly(),
            ))
            .child(liquid_glass_button(
                ctx, &theme, WidgetId::raw(0x1002), ACT_BTN_BASE,
                format!("交互 {} 次", self.click_count), Some(KitIcon::Sparkles),
                LiquidGlassVariant::Clear, LiquidGlassSize::Sm,
            ));

        let variants_row = row().align(Align::Center).gap(14.0)
            .child(liquid_glass_button_with_motion(ctx, &theme, WidgetId::raw(0x2001), ACT_BTN_BASE + 1, "透明液态 Clear", Some(KitIcon::Sparkles), LiquidGlassVariant::Clear, LiquidGlassSize::Md, LiquidGlassMotion::jelly()))
            .child(liquid_glass_button_with_motion(ctx, &theme, WidgetId::raw(0x2002), ACT_BTN_BASE + 2, "蓝琉璃 Tinted", Some(KitIcon::Layers), LiquidGlassVariant::Tinted, LiquidGlassSize::Md, LiquidGlassMotion::jelly()))
            .child(liquid_glass_button_with_motion(ctx, &theme, WidgetId::raw(0x2003), ACT_BTN_BASE + 3, "光学主按钮 Accent", Some(KitIcon::Play), LiquidGlassVariant::Accent, LiquidGlassSize::Md, LiquidGlassMotion::jelly()))
            .child(liquid_glass_button_with_motion(ctx, &theme, WidgetId::raw(0x2004), ACT_BTN_BASE + 4, "琥珀绯红 Danger", Some(KitIcon::Trash2), LiquidGlassVariant::Danger, LiquidGlassSize::Md, LiquidGlassMotion::jelly()));

        let icon_specs = [
            (KitIcon::Play, LiquidGlassVariant::Clear), (KitIcon::Heart, LiquidGlassVariant::Danger),
            (KitIcon::Star, LiquidGlassVariant::Clear), (KitIcon::Bell, LiquidGlassVariant::Tinted),
            (KitIcon::Settings, LiquidGlassVariant::Clear), (KitIcon::Download, LiquidGlassVariant::Accent),
        ];
        let mut icons_row = row().align(Align::Center).gap(11.0);
        for (i, (ic, var)) in icon_specs.iter().enumerate() {
            icons_row = icons_row.child(liquid_glass_icon_button(
                ctx, &theme, WidgetId::raw(0x3000 + i as u64), ACT_ICON_BASE + i as u32, *ic, *var, LiquidGlassSize::Md,
            ));
        }

        let tab_items = [
            LiquidGlassPillItem { id: WidgetId::raw(0x4000), action_tag: ACT_TAB_BASE, label: "全部", icon: Some(KitIcon::Layers), active: self.active_tab == 0 },
            LiquidGlassPillItem { id: WidgetId::raw(0x4001), action_tag: ACT_TAB_BASE + 1, label: "活体", icon: Some(KitIcon::Activity), active: self.active_tab == 1 },
            LiquidGlassPillItem { id: WidgetId::raw(0x4002), action_tag: ACT_TAB_BASE + 2, label: "透镜", icon: Some(KitIcon::Sparkles), active: self.active_tab == 2 },
            LiquidGlassPillItem { id: WidgetId::raw(0x4003), action_tag: ACT_TAB_BASE + 3, label: "高光", icon: Some(KitIcon::Star), active: self.active_tab == 3 },
        ];
        let icons_and_pills = row().align(Align::Center).gap(16.0)
            .child(icons_row)
            .child(spacer())
            .child(liquid_glass_pill_bar(ctx, &theme, &tab_items, LiquidGlassSize::Md));

        let sliders_row = row().align(Align::Center).gap(16.0)
            .child(self.build_slider_pill(
                ctx, "折射率", self.refraction_scale, 0x7100, DRAG_REFRACT_SLIDER,
                0x7101, ACT_REFRACT_DEC, 0x7102, ACT_REFRACT_INC,
                Color::from_rgba8(56, 189, 248, 235), Color::from_rgba8(129, 140, 248, 235),
            ))
            .child(spacer())
            .child(self.build_slider_pill(
                ctx, "流体波动", self.fluid_intensity, 0x7200, DRAG_FLOW_SLIDER,
                0x7201, ACT_FLOW_DEC, 0x7202, ACT_FLOW_INC,
                Color::from_rgba8(45, 212, 191, 235), Color::from_rgba8(168, 85, 247, 235),
            ));

        let footer = row().align(Align::Center).justify(Justify::SpaceBetween)
            .child(Text::new("操作：拖拽上方水滴划过文字看实时折射 · 点击任意按钮激起毛细冲击波 · 关闭流体流动回归 0.0% CPU").size(11.0).color(muted_col))
            .child(Text::new(format!("Prism-Desk · D3D11 Pure-GPU · {} DC", metrics.draw_calls.max(5))).size(11.0).mono().color(muted_col));

        col().width_full().height_full().padding_xy(30.0, 20.0).gap(14.0)
            .child(header)
            .child(col().gap(8.0).child(self.section_label("01 · 3D 解析光追实时文字折射舞台", "Overlay 水滴纯 GPU CopyResource 捕获底层文字 · Snell 双面折射与 Cauchy RGB 色散")).child(self.build_refraction_stage()))
            .child(col().gap(10.0).child(self.section_label("02 · 3D 光追液态按钮与焦散阴影矩阵", "TIR 临界角全内反射 · Beer-Lambert 宝石吸光 · 投影光学焦散光斑")).child(variants_row).child(icons_and_pills))
            .child(col().gap(8.0).child(self.section_label("03 · 实时光学双参数调校", "自由拖拽调节斯涅尔折射率与 3D 表面流体波动强度")).child(sliders_row))
            .child(spacer())
            .child(footer)
            .into()
    }
}

struct CliOpts {
    headless_png: Option<PathBuf>,
    record_mp4: Option<PathBuf>,
    ripple_png: Option<PathBuf>,
    is_light: bool,
}

fn parse_cli() -> CliOpts {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut opts = CliOpts {
        headless_png: None,
        record_mp4: None,
        ripple_png: None,
        is_light: false,
    };
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--headless-png" if i + 1 < args.len() => {
                opts.headless_png = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--record-mp4" if i + 1 < args.len() => {
                opts.record_mp4 = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--ripple-png" if i + 1 < args.len() => {
                opts.ripple_png = Some(PathBuf::from(&args[i + 1]));
                i += 2;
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
    if let Some(mp4_path) = opts.record_mp4 {
        if let Err(err) = recording::record_demo_mp4(&mp4_path, opts.ripple_png.as_deref()) {
            eprintln!("liquid_glass_demo MP4 recording failed: {err}");
            std::process::exit(1);
        }
        return;
    }
    if let Some(out_path) = opts.headless_png {
        if let Err(err) = recording::export_headless_still(&out_path, opts.is_light) {
            eprintln!("liquid_glass_demo headless render failed: {err}");
            std::process::exit(1);
        }
        return;
    }

    let cfg = WindowConfig {
        title: "Prism-Desk · Liquid Glass Fluid Engine".to_string(),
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
