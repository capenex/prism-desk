//! Prism 视觉风格展台：一键在「便当盒通用库」与「极光流彩特效库」之间 460ms 径向波纹切换
//!
//! 交互功能：
//! - 右上角分段胶囊一键切换「便当盒通用库」与「极光流彩特效库」（460ms 径向波纹动画）；
//! - 便当盒页支持浅色 / 深色双皮肤实时切换；
//! - 极光流彩页支持午夜极光 / 深海潮汐 / 琥珀日落三套实时 GPU 极光色盘、拖拽波形调进度、专注倒计时与停泵省电。
//!
//! CLI 离屏渲染与录屏：
//! - `--headless-png <path> --mode bento|aurora [--mood 0|1|2] [--scale 1.5]`
//! - `--record-mp4 <path> [--scale 1.5]`

mod aurora_view;
mod bento_view;
mod recording;

use prism_core::{
    col, row, run_app, Align, AppCommandSink, AppEvent, DispatchedAction, Div, DragPhase, Element,
    EngineFrameMetrics, Justify, PrismApplication, SceneBackdrop, Text, ThemeTransitionSpec,
    UiContext, WidgetId, WindowConfig,
};
use prism_kit::{
    kit_icon, AuroraMood, GlassTier, KitIcon, LiuliPalette, StylePreset, ThemeEngine,
};
use prism_math::{Color, PhysicalPx, Point};
use std::path::PathBuf;

pub const WIN_W: f32 = 1200.0;
pub const WIN_H: f32 = 700.0;

pub const ID_MODE_BENTO: WidgetId = WidgetId(0x9001);
pub const ID_MODE_AURORA: WidgetId = WidgetId(0x9002);
pub const ID_BENTO_THEME_TOGGLE: WidgetId = WidgetId(0x9003);
pub const ID_PLAY_TOGGLE: WidgetId = WidgetId(0x9010);
pub const ID_PREV_TRACK: WidgetId = WidgetId(0x9011);
pub const ID_NEXT_TRACK: WidgetId = WidgetId(0x9012);
pub const ID_LIKE_TOGGLE: WidgetId = WidgetId(0x9013);
pub const ID_WAVE_PROGRESS: WidgetId = WidgetId(0x9014);
pub const ID_FOCUS_TOGGLE: WidgetId = WidgetId(0x9020);
pub const ID_FOCUS_RESET: WidgetId = WidgetId(0x9021);
pub const ID_FLOW_TOGGLE: WidgetId = WidgetId(0x9022);
pub const ID_MOOD_BASE: u64 = 0x9030;

pub const ACT_MODE_BENTO: u32 = 100;
pub const ACT_MODE_AURORA: u32 = 101;
pub const ACT_BENTO_THEME_TOGGLE: u32 = 102;
pub const ACT_PLAY_TOGGLE: u32 = 110;
pub const ACT_PREV_TRACK: u32 = 111;
pub const ACT_NEXT_TRACK: u32 = 112;
pub const ACT_LIKE_TOGGLE: u32 = 113;
pub const ACT_FOCUS_TOGGLE: u32 = 120;
pub const ACT_FOCUS_RESET: u32 = 121;
pub const ACT_FLOW_TOGGLE: u32 = 122;
pub const ACT_MOOD_BASE: u32 = 130;
pub const DRAG_WAVE_PROGRESS: u32 = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShowcaseMode {
    Bento,
    Aurora,
}

pub struct StyleShowcaseApp {
    pub mode: ShowcaseMode,
    pub bento_is_light: bool,
    pub aurora_mood: AuroraMood,
    pub flow_enabled: bool,
    pub fluid_time: f32,
    pub is_playing: bool,
    pub track_index: usize,
    pub wave_progress: f32,
    pub liked: bool,
    pub focus_running: bool,
    pub focus_remaining_secs: f32,
    pub theme_engine: ThemeEngine,
    viewport_logical: (f32, f32),
}

impl StyleShowcaseApp {
    pub fn new(mode: ShowcaseMode, mood: AuroraMood) -> Self {
        let preset = Self::preset_for(mode, true);
        Self {
            mode,
            bento_is_light: true,
            aurora_mood: mood,
            flow_enabled: true,
            fluid_time: 1.2,
            is_playing: true,
            track_index: mood.id() as usize,
            wave_progress: 0.46,
            liked: true,
            focus_running: true,
            focus_remaining_secs: 24.0 * 60.0 + 50.0,
            theme_engine: ThemeEngine::new(preset),
            viewport_logical: (WIN_W, WIN_H),
        }
    }

    const fn preset_for(mode: ShowcaseMode, bento_is_light: bool) -> StylePreset {
        match mode {
            ShowcaseMode::Bento => {
                if bento_is_light {
                    StylePreset::NordicClean
                } else {
                    StylePreset::InkMinimal
                }
            }
            ShowcaseMode::Aurora => StylePreset::Liuli {
                palette: LiuliPalette::TwilightInk,
                tier: GlassTier::Balanced,
            },
        }
    }

    fn ripple_origin(&self, ctx: &UiContext) -> Point<PhysicalPx> {
        ctx.pointer_pos_physical().unwrap_or_else(|| {
            Point::new(
                PhysicalPx((self.viewport_logical.0 - 150.0).max(60.0) * ctx.scale_factor.0),
                PhysicalPx(40.0 * ctx.scale_factor.0),
            )
        })
    }

    fn switch_mode(&mut self, target: ShowcaseMode, ctx: &mut UiContext) {
        if self.mode == target {
            return;
        }
        let origin = self.ripple_origin(ctx);
        self.mode = target;
        self.theme_engine
            .switch_preset(Self::preset_for(self.mode, self.bento_is_light), Some(origin));
        self.theme_engine.sync_ui_context(ctx);
    }

    fn toggle_bento_theme(&mut self, ctx: &mut UiContext) {
        let origin = self.ripple_origin(ctx);
        self.bento_is_light = !self.bento_is_light;
        self.theme_engine
            .switch_preset(Self::preset_for(self.mode, self.bento_is_light), Some(origin));
        self.theme_engine.sync_ui_context(ctx);
    }

    fn build_header(&self) -> Div {
        let is_aurora = self.mode == ShowcaseMode::Aurora;
        let is_light = !is_aurora && self.bento_is_light;

        let title_col = if is_light {
            Color::from_rgba8(15, 23, 42, 255)
        } else {
            Color::WHITE
        };
        let sub_col = if is_light {
            Color::from_rgba8(100, 116, 139, 255)
        } else {
            Color::from_rgba8(206, 218, 242, 215)
        };
        let logo_bg_top = if is_aurora {
            self.aurora_mood.swatches()[0]
        } else {
            Color::from_rgba8(37, 99, 235, 255)
        };
        let logo_bg_bot = if is_aurora {
            self.aurora_mood.swatches()[1]
        } else {
            Color::from_rgba8(29, 78, 216, 255)
        };

        let left = row()
            .align(Align::Center)
            .gap(12.0)
            .child(
                row()
                    .width(36.0)
                    .height(36.0)
                    .align(Align::Center)
                    .justify(Justify::Center)
                    .radius(12.0)
                    .bg_gradient(logo_bg_top, logo_bg_bot)
                    .shadow(14.0, 4.0, logo_bg_top.with_alpha(0.35))
                    .child(kit_icon(KitIcon::Layers, 18.0, Color::WHITE)),
            )
            .child(
                col()
                    .gap(2.0)
                    .child(Text::new("Prism 界面风格展台").size(16.0).semibold().color(title_col))
                    .child(
                        Text::new(if is_aurora {
                            "极光流彩特效库 · 实时弥散光斑与通透磨砂浮卡"
                        } else {
                            "便当盒通用库 · 苹果式黑白强反差与清晰数据分区"
                        })
                        .size(12.0)
                        .color(sub_col),
                    ),
            );

        // 右上角风格切换胶囊条
        let track_bg = if is_light {
            Color::from_rgba8(226, 232, 240, 220)
        } else {
            Color::from_rgba8(255, 255, 255, 24)
        };
        let track_border = if is_light {
            Color::from_rgba8(15, 23, 42, 18)
        } else {
            Color::from_rgba8(255, 255, 255, 48)
        };

        let tab_bento = mode_tab_btn(
            ID_MODE_BENTO,
            ACT_MODE_BENTO,
            "便当盒通用库",
            KitIcon::Layout,
            !is_aurora,
            is_light,
            self.aurora_mood,
        );
        let tab_aurora = mode_tab_btn(
            ID_MODE_AURORA,
            ACT_MODE_AURORA,
            "极光流彩特效库",
            KitIcon::Sparkles,
            is_aurora,
            is_light,
            self.aurora_mood,
        );

        let switcher = row()
            .align(Align::Center)
            .gap(4.0)
            .padding_xy(4.0, 4.0)
            .radius(999.0)
            .bg(track_bg)
            .border(1.0, track_border)
            .backdrop_glass(if is_aurora { 0.72 } else { 0.0 })
            .child(tab_bento)
            .child(tab_aurora);

        row()
            .align(Align::Center)
            .justify(Justify::SpaceBetween)
            .height(46.0)
            .child(left)
            .child(switcher)
    }
}

fn mode_tab_btn(
    id: WidgetId,
    action_tag: u32,
    label: &str,
    icon: KitIcon,
    active: bool,
    is_light: bool,
    mood: AuroraMood,
) -> Div {
    let [c0, c1, _] = mood.swatches();
    let (bg_top, bg_bot, fg) = if active {
        if is_light {
            (Color::WHITE, Color::from_rgba8(248, 250, 252, 255), Color::from_rgba8(15, 23, 42, 255))
        } else {
            (c0.with_alpha(0.92), c1.with_alpha(0.90), Color::WHITE)
        }
    } else if is_light {
        (Color::TRANSPARENT, Color::TRANSPARENT, Color::from_rgba8(71, 85, 105, 255))
    } else {
        (Color::TRANSPARENT, Color::TRANSPARENT, Color::from_rgba8(216, 226, 246, 225))
    };

    row()
        .align(Align::Center)
        .gap(6.0)
        .padding_xy(14.0, 7.0)
        .radius(999.0)
        .bg_gradient(bg_top, bg_bot)
        .shadow(
            if active { 12.0 } else { 0.0 },
            if active { 3.0 } else { 0.0 },
            if active {
                Color::from_rgba8(15, 23, 42, if is_light { 26 } else { 64 })
            } else {
                Color::TRANSPARENT
            },
        )
        .on_click(id, action_tag)
        .child(kit_icon(icon, 14.0, fg))
        .child(Text::new(label).size(13.0).semibold().color(fg))
}

impl PrismApplication for StyleShowcaseApp {
    fn on_event(&mut self, event: &AppEvent, _ctx: &mut UiContext, _sink: &mut AppCommandSink) {
        if let AppEvent::Drag(d) = event {
            if d.drag_tag == DRAG_WAVE_PROGRESS
                && matches!(d.phase, DragPhase::Start | DragPhase::Move)
            {
                let track_w = (d.target_rect.width.0 - 20.0).max(12.0);
                let rel_x = (d.position.x.0 - (d.target_rect.x.0 + 10.0)).clamp(0.0, track_w);
                self.wave_progress = (rel_x / track_w).clamp(0.0, 1.0);
            }
        }
    }

    fn on_actions(
        &mut self,
        actions: &[DispatchedAction],
        ctx: &mut UiContext,
        _sink: &mut AppCommandSink,
    ) {
        for act in actions {
            match act.action_tag {
                ACT_MODE_BENTO => self.switch_mode(ShowcaseMode::Bento, ctx),
                ACT_MODE_AURORA => self.switch_mode(ShowcaseMode::Aurora, ctx),
                ACT_BENTO_THEME_TOGGLE => self.toggle_bento_theme(ctx),
                ACT_PLAY_TOGGLE => self.is_playing = !self.is_playing,
                ACT_PREV_TRACK => {
                    self.track_index = (self.track_index + 2) % 3;
                    self.wave_progress = 0.18;
                }
                ACT_NEXT_TRACK => {
                    self.track_index = (self.track_index + 1) % 3;
                    self.wave_progress = 0.18;
                }
                ACT_LIKE_TOGGLE => self.liked = !self.liked,
                ACT_FOCUS_TOGGLE => self.focus_running = !self.focus_running,
                ACT_FOCUS_RESET => {
                    self.focus_remaining_secs = 25.0 * 60.0;
                    self.focus_running = true;
                }
                ACT_FLOW_TOGGLE => self.flow_enabled = !self.flow_enabled,
                t if (ACT_MOOD_BASE..ACT_MOOD_BASE + 3).contains(&t) => {
                    let mood = AuroraMood::from_id((t - ACT_MOOD_BASE) as u8);
                    self.aurora_mood = mood;
                    self.track_index = mood.id() as usize;
                }
                _ => {}
            }
        }
    }

    fn on_tick(&mut self, dt_secs: f32, _ctx: &mut UiContext, _sink: &mut AppCommandSink) {
        let dt = dt_secs.clamp(0.0005, 0.04);
        let _ = self.theme_engine.tick(dt);

        if self.mode == ShowcaseMode::Aurora && self.flow_enabled {
            self.fluid_time += dt;
            if self.fluid_time > 600.0 {
                self.fluid_time -= 600.0;
            }
            if self.is_playing {
                self.wave_progress = (self.wave_progress + dt * 0.008) % 1.0;
            }
            if self.focus_running && self.focus_remaining_secs > 0.0 {
                self.focus_remaining_secs = (self.focus_remaining_secs - dt).max(0.0);
            }
        }
    }

    fn backdrop(&self, _ctx: &UiContext) -> Option<SceneBackdrop> {
        match self.mode {
            ShowcaseMode::Bento => None,
            ShowcaseMode::Aurora => {
                let speed = if self.flow_enabled { 1.0 } else { 0.0 };
                Some(self.aurora_mood.scene_backdrop(speed))
            }
        }
    }

    fn theme_transition(&self, _ctx: &UiContext) -> Option<ThemeTransitionSpec> {
        self.theme_engine.theme_transition()
    }

    fn fluid_params(&self, _ctx: &UiContext) -> (f32, f32) {
        if self.mode == ShowcaseMode::Aurora && self.flow_enabled {
            (self.fluid_time, 1.0)
        } else {
            (self.fluid_time, 0.0)
        }
    }

    fn needs_animation_frame(&self) -> bool {
        self.theme_engine.needs_animation_frame()
            || (self.mode == ShowcaseMode::Aurora && self.flow_enabled)
    }

    fn view(&mut self, ctx: &mut UiContext, metrics: &EngineFrameMetrics) -> Element {
        self.viewport_logical = (
            metrics.viewport_logical.width.0,
            metrics.viewport_logical.height.0,
        );
        let theme = self.theme_engine.theme().clone();
        let body = match self.mode {
            ShowcaseMode::Bento => bento_view::build_bento_view(self, ctx, &theme),
            ShowcaseMode::Aurora => aurora_view::build_aurora_view(self, ctx),
        };

        let mut root = col()
            .width_full()
            .height_full()
            .padding_xy(24.0, 20.0)
            .gap(16.0);

        if self.mode == ShowcaseMode::Bento {
            let canvas_bg = if self.bento_is_light {
                Color::from_rgba8(238, 241, 246, 255)
            } else {
                Color::from_rgba8(10, 14, 23, 255)
            };
            root = root.bg(canvas_bg);
        }

        root.child(self.build_header()).child(body).into()
    }
}

struct CliOpts {
    headless_png: Option<PathBuf>,
    record_mp4: Option<PathBuf>,
    mode: ShowcaseMode,
    mood: AuroraMood,
    scale: f32,
}

fn parse_cli() -> CliOpts {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut opts = CliOpts {
        headless_png: None,
        record_mp4: None,
        mode: ShowcaseMode::Aurora,
        mood: AuroraMood::MidnightAurora,
        scale: 1.5,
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
            "--mode" if i + 1 < args.len() => {
                opts.mode = match args[i + 1].to_ascii_lowercase().as_str() {
                    "bento" => ShowcaseMode::Bento,
                    _ => ShowcaseMode::Aurora,
                };
                i += 2;
            }
            "--mood" if i + 1 < args.len() => {
                if let Ok(v) = args[i + 1].parse::<u8>() {
                    opts.mood = AuroraMood::from_id(v);
                }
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
            _ => i += 1,
        }
    }
    opts
}

fn main() {
    let opts = parse_cli();
    let ran_batch = opts.headless_png.is_some() || opts.record_mp4.is_some();

    if let Some(path) = opts.headless_png {
        if let Err(err) = recording::export_headless_png(&path, opts.mode, opts.mood, opts.scale) {
            eprintln!("headless PNG failed: {err}");
            std::process::exit(1);
        }
    }
    if let Some(path) = opts.record_mp4 {
        if let Err(err) = recording::record_aurora_mp4(&path, opts.scale) {
            eprintln!("MP4 recording failed: {err}");
            std::process::exit(1);
        }
    }
    if ran_batch {
        return;
    }

    let cfg = WindowConfig {
        title: "Prism-Desk · 便当盒 & 极光流彩风格展台".to_string(),
        logical_width: WIN_W,
        logical_height: WIN_H,
        min_logical_width: 960.0,
        min_logical_height: 600.0,
        dark_mode: opts.mode == ShowcaseMode::Aurora,
    };
    if let Err(err) = run_app(cfg, StyleShowcaseApp::new(opts.mode, opts.mood)) {
        eprintln!("style_showcase failed: {err}");
        std::process::exit(1);
    }
}
