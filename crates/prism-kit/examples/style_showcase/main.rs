//! Prism 视觉风格四合一展台：便当盒 | 极光流彩 | 宣纸水墨 | 液态磁流体
//!
//! CLI 离屏渲染与录屏：
//! - `--headless-png <path> --mode bento|aurora|xuan|ferro [--mood 0|1|2] [--kp 3..9] [--scale 1.5]`
//! - `--record-aurora-phase2 <path> [--scale 1.5]`（30 秒 3 极光主题 × 10 秒 60fps 演示）
//! - `--record-mp4 | --record-xuan-ferro-mp4 | --record-widgets-mp4 <path> [--scale 1.5]`

mod aurora_cover;
mod aurora_view;
mod bento_view;
mod cli;
mod ferro_view;
mod recording;
mod showcase_ids;
mod xuan_view;

pub use showcase_ids::*;

use prism_core::{
    col, row, run_app, Align, AppCommandSink, AppEvent, AudioSpectrumSnapshot, ClickPulseSpec,
    DispatchedAction, Div, DragPhase, Element, EngineFrameMetrics, FluidFieldInput, Justify,
    MaterialId, MetaballFieldSpec, PrismApplication, SceneBackdrop, Text, ThemeTransitionSpec,
    UiContext, WasapiLoopbackCapture, WidgetFxMode, WidgetId, WindowConfig,
};
use prism_kit::{
    ferro_backdrop, kit_icon, xuan_backdrop, AuroraMood, FerrofluidState, GlassTier, InkColor,
    KitIcon, LiuliPalette, MhdWaveState, StylePreset, ThemeEngine, ThemeRippleState,
    XuanBrushState,
};
use prism_math::{Color, LogicalPx, PhysicalPx, Point, Rect};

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
    pub spatial_audio: bool,
    pub spatial_reconn_t: f32,
    pub solar_wind_enabled: bool,
    pub solar_wind_reconn_t: f32,
    pub audio_listen_enabled: bool,
    pub audio_reconn_t: f32,
    pub aurora_kp: f32,
    pub audio_capture: WasapiLoopbackCapture,
    pub mhd_wave: MhdWaveState,
    pub last_audio_snap: AudioSpectrumSnapshot,
    pub xuan_brush: XuanBrushState,
    xuan_frame_input: Option<FluidFieldInput>,
    xuan_drop_seq: usize,
    pub ferro: FerrofluidState,
    pub ferro_magnet_follow: bool,
    pub ferro_auto_pulse: bool,
    pub theme_engine: ThemeEngine,
    mood_ripple: ThemeRippleState,
    viewport_logical: (f32, f32),
}

impl StyleShowcaseApp {
    pub fn new(mode: ShowcaseMode, mood: AuroraMood) -> Self {
        let mut xuan_brush = XuanBrushState::new();
        if mode == ShowcaseMode::Xuan {
            xuan_brush.drop_ink([0.36, 0.48], InkColor::HuizhouBlack, 1.55, 0.044);
        }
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
            spatial_audio: true,
            spatial_reconn_t: 0.0,
            solar_wind_enabled: true,
            solar_wind_reconn_t: 0.0,
            audio_listen_enabled: false,
            audio_reconn_t: 0.0,
            aurora_kp: 0.24,
            audio_capture: WasapiLoopbackCapture::new(),
            mhd_wave: MhdWaveState::new(),
            last_audio_snap: AudioSpectrumSnapshot::default(),
            xuan_brush,
            xuan_frame_input: None,
            xuan_drop_seq: 0,
            ferro: FerrofluidState::new(),
            ferro_magnet_follow: true,
            ferro_auto_pulse: true,
            theme_engine: ThemeEngine::new(Self::preset_for(mode, true)),
            mood_ripple: ThemeRippleState::default(),
            viewport_logical: (WIN_W, WIN_H),
        }
    }

    const fn preset_for(mode: ShowcaseMode, bento_is_light: bool) -> StylePreset {
        match mode {
            ShowcaseMode::Bento if bento_is_light => StylePreset::NordicClean,
            ShowcaseMode::Bento => StylePreset::InkMinimal,
            ShowcaseMode::Xuan => StylePreset::NordicClean,
            ShowcaseMode::Aurora | ShowcaseMode::Ferro => StylePreset::Liuli {
                palette: LiuliPalette::TwilightInk,
                tier: GlassTier::Balanced,
            },
        }
    }

    pub fn ferro_stage_rect(&self) -> Rect<LogicalPx> {
        let (w, h) = self.viewport_logical;
        Rect::new(
            LogicalPx(24.0),
            LogicalPx(82.0),
            LogicalPx((w - 48.0 - 292.0 - 14.0).max(200.0)),
            LogicalPx((h - 170.0).max(200.0)),
        )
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
        let prev_preset = self.theme_engine.preset();
        self.mode = target;
        if target == ShowcaseMode::Xuan && self.xuan_brush.drop_count() == 0 {
            self.xuan_brush.drop_ink([0.36, 0.48], InkColor::HuizhouBlack, 1.50, 0.044);
        }
        let next_preset = Self::preset_for(self.mode, self.bento_is_light);
        let (mat_id, ring_color) = match target {
            ShowcaseMode::Xuan => (
                MaterialId::TRANSITION_INK_BLOOM,
                Color::from_rgba8(176, 54, 40, 225),
            ),
            ShowcaseMode::Aurora => (
                MaterialId::TRANSITION_AURORA_CURTAIN,
                self.aurora_mood.swatches()[0],
            ),
            ShowcaseMode::Bento | ShowcaseMode::Ferro => (
                MaterialId::TRANSITION_PRISM_BLADE,
                next_preset.resolve(None).semantic.accent,
            ),
        };
        if prev_preset != next_preset {
            self.theme_engine.switch_preset_with_material(
                next_preset,
                Some(origin),
                Some(mat_id),
                [0.0; 4],
            );
        } else {
            self.mood_ripple
                .trigger_with_material(origin, ring_color, Some(mat_id), [0.0; 4]);
        }
        self.theme_engine.sync_ui_context(ctx);
    }

    fn toggle_bento_theme(&mut self, ctx: &mut UiContext) {
        let origin = self.ripple_origin(ctx);
        self.bento_is_light = !self.bento_is_light;
        self.theme_engine.switch_preset_with_material(
            Self::preset_for(self.mode, self.bento_is_light),
            Some(origin),
            Some(MaterialId::TRANSITION_PRISM_BLADE),
            [0.0; 4],
        );
        self.theme_engine.sync_ui_context(ctx);
    }

    fn toggle_audio_listen(&mut self) {
        self.audio_listen_enabled = !self.audio_listen_enabled;
        self.audio_reconn_t = 0.01;
        if self.audio_listen_enabled {
            let _ = self.audio_capture.start();
        } else {
            self.audio_capture.stop();
            self.last_audio_snap = AudioSpectrumSnapshot::default();
        }
    }

    fn drop_preset_ink(&mut self, color: InkColor) {
        const BLACK: [[f32; 2]; 5] = [[0.34, 0.48], [0.48, 0.36], [0.24, 0.62], [0.54, 0.58], [0.39, 0.30]];
        const RED: [[f32; 2]; 4] = [[0.57, 0.64], [0.21, 0.34], [0.45, 0.72], [0.60, 0.35]];
        let idx = self.xuan_drop_seq;
        self.xuan_drop_seq = idx.wrapping_add(1);
        match color {
            InkColor::HuizhouBlack => self.xuan_brush.drop_ink(BLACK[idx % BLACK.len()], color, 1.55, 0.045),
            InkColor::CinnabarRed => self.xuan_brush.drop_ink(RED[idx % RED.len()], color, 1.45, 0.028),
        }
    }

    fn build_header(&self) -> Div {
        let (is_xuan, is_ferro, is_aurora) = (
            self.mode == ShowcaseMode::Xuan,
            self.mode == ShowcaseMode::Ferro,
            self.mode == ShowcaseMode::Aurora,
        );
        let is_light = is_xuan || (self.mode == ShowcaseMode::Bento && self.bento_is_light);
        let (title_col, sub_col) = if is_xuan {
            (Color::from_rgba8(28, 27, 24, 255), Color::from_rgba8(108, 100, 88, 235))
        } else if is_light {
            (Color::from_rgba8(15, 23, 42, 255), Color::from_rgba8(100, 116, 139, 255))
        } else {
            (Color::WHITE, Color::from_rgba8(202, 214, 238, 215))
        };
        let (logo_top, logo_bot, subtitle) = match self.mode {
            ShowcaseMode::Aurora => (self.aurora_mood.swatches()[0], self.aurora_mood.swatches()[1], "3D 体积电离层极光 · MHD 音频频谱共振与 15k 太阳风绕卡"),
            ShowcaseMode::Xuan => (Color::from_rgba8(182, 46, 36, 255), Color::from_rgba8(146, 32, 24, 255), "宣纸水墨特效库 · 手工纸纤维毛细晕染与干湿沉淀"),
            ShowcaseMode::Ferro => (Color::from_rgba8(96, 118, 148, 255), Color::from_rgba8(32, 40, 56, 255), "液态磁流体特效库 · 3D 磁尖刺与液态铬银水银拉桥"),
            ShowcaseMode::Bento => (Color::from_rgba8(37, 99, 235, 255), Color::from_rgba8(29, 78, 216, 255), "便当盒通用库 · 黑白强反差与清晰数据分区"),
        };

        let left = row()
            .align(Align::Center).gap(12.0)
            .child(
                row().width(36.0).height(36.0).align(Align::Center).justify(Justify::Center).radius(12.0)
                    .bg_gradient(logo_top, logo_bot).shadow(14.0, 4.0, logo_top.with_alpha(0.32))
                    .child(kit_icon(KitIcon::Layers, 18.0, Color::WHITE)),
            )
            .child(
                col().gap(2.0)
                    .child(Text::new("Prism 界面风格展台").size(16.0).semibold().color(title_col))
                    .child(Text::new(subtitle).size(12.0).color(sub_col)),
            );

        let (track_bg, track_border) = if is_xuan {
            (Color::from_rgba8(242, 236, 223, 215), Color::from_rgba8(44, 41, 36, 36))
        } else if is_light {
            (Color::from_rgba8(226, 232, 240, 220), Color::from_rgba8(15, 23, 42, 18))
        } else if is_ferro {
            (Color::from_rgba8(24, 29, 40, 225), Color::from_rgba8(190, 210, 236, 40))
        } else {
            (Color::from_rgba8(255, 255, 255, 24), Color::from_rgba8(255, 255, 255, 48))
        };

        let tabs = [
            (ID_MODE_BENTO, ACT_MODE_BENTO, "便当盒", KitIcon::Layout, ShowcaseMode::Bento),
            (ID_MODE_AURORA, ACT_MODE_AURORA, "极光流彩", KitIcon::Sparkles, ShowcaseMode::Aurora),
            (ID_MODE_XUAN, ACT_MODE_XUAN, "宣纸水墨", KitIcon::File, ShowcaseMode::Xuan),
            (ID_MODE_FERRO, ACT_MODE_FERRO, "液态磁流体", KitIcon::Activity, ShowcaseMode::Ferro),
        ];
        let mut switcher = row()
            .align(Align::Center).gap(4.0).padding_xy(4.0, 4.0).radius(999.0)
            .bg(track_bg).border(1.0, track_border).backdrop_glass(if is_aurora { 0.72 } else { 0.0 });
        for (id, act, lbl, icon, m) in tabs {
            switcher = switcher.child(mode_tab_btn(id, act, lbl, icon, self.mode == m, self.mode, is_light, self.aurora_mood));
        }
        row().align(Align::Center).justify(Justify::SpaceBetween).height(46.0).child(left).child(switcher)
    }
}

#[allow(clippy::too_many_arguments)]
fn mode_tab_btn(
    id: WidgetId, action_tag: u32, label: &str, icon: KitIcon,
    active: bool, cur_mode: ShowcaseMode, is_light: bool, mood: AuroraMood,
) -> Div {
    let [c0, c1, _] = mood.swatches();
    let (bg_top, bg_bot, fg) = if active {
        match cur_mode {
            ShowcaseMode::Xuan => (Color::from_rgba8(34, 33, 30, 255), Color::from_rgba8(22, 21, 19, 255), Color::from_rgba8(250, 246, 238, 255)),
            ShowcaseMode::Ferro => (Color::from_rgba8(82, 106, 138, 255), Color::from_rgba8(44, 58, 82, 255), Color::from_rgba8(242, 248, 255, 255)),
            ShowcaseMode::Bento if is_light => (Color::WHITE, Color::from_rgba8(248, 250, 252, 255), Color::from_rgba8(15, 23, 42, 255)),
            _ => (c0.with_alpha(0.92), c1.with_alpha(0.90), Color::WHITE),
        }
    } else if cur_mode == ShowcaseMode::Xuan {
        (Color::TRANSPARENT, Color::TRANSPARENT, Color::from_rgba8(78, 72, 62, 245))
    } else if is_light {
        (Color::TRANSPARENT, Color::TRANSPARENT, Color::from_rgba8(71, 85, 105, 255))
    } else {
        (Color::TRANSPARENT, Color::TRANSPARENT, Color::from_rgba8(212, 222, 242, 225))
    };
    let fx = match cur_mode {
        ShowcaseMode::Ferro if active => WidgetFxMode::Ferrofluid(0.88),
        ShowcaseMode::Aurora if active => WidgetFxMode::AuroraBeam(0.88),
        ShowcaseMode::Xuan if active => WidgetFxMode::XuanInk(0.85),
        _ => WidgetFxMode::None,
    };
    let sh_col = if active { Color::from_rgba8(15, 23, 42, if is_light { 28 } else { 64 }) } else { Color::TRANSPARENT };

    row()
        .align(Align::Center).gap(6.0).padding_xy(13.0, 7.0).radius(999.0)
        .bg_gradient(bg_top, bg_bot).widget_fx(fx)
        .shadow(if active { 10.0 } else { 0.0 }, if active { 3.0 } else { 0.0 }, sh_col)
        .on_click(id, action_tag)
        .child(kit_icon(icon, 13.5, fg))
        .child(Text::new(label).size(12.5).semibold().color(fg))
}

#[inline]
fn drag_ratio(x: f32, target: Rect<LogicalPx>, inset: f32) -> f32 {
    let span = (target.width.0 - inset * 2.0).max(12.0);
    ((x - (target.x.0 + inset)).clamp(0.0, span) / span).clamp(0.0, 1.0)
}

impl PrismApplication for StyleShowcaseApp {
    fn on_event(&mut self, event: &AppEvent, _ctx: &mut UiContext, _sink: &mut AppCommandSink) {
        match event {
            AppEvent::Drag(d) if matches!(d.phase, DragPhase::Start | DragPhase::Move) && d.drag_tag == DRAG_WAVE_PROGRESS => {
                self.wave_progress = drag_ratio(d.position.x.0, d.target_rect, 10.0);
                self.mhd_wave.inject_impulse(self.wave_progress, 3.2);
            }
            AppEvent::Drag(d) if matches!(d.phase, DragPhase::Start | DragPhase::Move) && d.drag_tag == DRAG_AURORA_KP => {
                self.aurora_kp = drag_ratio(d.position.x.0, d.target_rect, 12.0);
            }
            AppEvent::Drag(d) if matches!(d.phase, DragPhase::Start | DragPhase::Move) && d.drag_tag == DRAG_FERRO_FIELD => {
                self.ferro.field_strength = 0.40 + drag_ratio(d.position.x.0, d.target_rect, 10.0) * 1.40;
            }
            AppEvent::Drag(d) if matches!(d.phase, DragPhase::Start | DragPhase::Move) && d.drag_tag == DRAG_FERRO_SPIKE => {
                self.ferro.spike_sharpness = 0.30 + drag_ratio(d.position.x.0, d.target_rect, 10.0) * 1.50;
            }
            AppEvent::Drag(d) if d.drag_tag == DRAG_XUAN_BRUSH => {
                let uv = [
                    (d.position.x.0 / self.viewport_logical.0.max(1.0)).clamp(0.0, 1.0),
                    (d.position.y.0 / self.viewport_logical.1.max(1.0)).clamp(0.0, 1.0),
                ];
                match d.phase {
                    DragPhase::Start => self.xuan_brush.on_pointer_down(uv),
                    DragPhase::Move => self.xuan_brush.on_pointer_move(uv, 1.0 / 60.0),
                    DragPhase::End => self.xuan_brush.on_pointer_up(),
                }
            }
            AppEvent::PointerMoved { position, .. } if self.mode == ShowcaseMode::Ferro => {
                self.ferro.set_pointer_logical(self.ferro_magnet_follow.then_some(*position), self.ferro_stage_rect());
            }
            AppEvent::PointerLeft if self.mode == ShowcaseMode::Ferro => {
                self.ferro.set_pointer_logical(None, self.ferro_stage_rect());
            }
            _ => {}
        }
    }

    fn on_actions(&mut self, actions: &[DispatchedAction], ctx: &mut UiContext, _sink: &mut AppCommandSink) {
        for act in actions {
            match act.action_tag {
                ACT_MODE_BENTO => self.switch_mode(ShowcaseMode::Bento, ctx),
                ACT_MODE_AURORA => self.switch_mode(ShowcaseMode::Aurora, ctx),
                ACT_MODE_XUAN => self.switch_mode(ShowcaseMode::Xuan, ctx),
                ACT_MODE_FERRO => self.switch_mode(ShowcaseMode::Ferro, ctx),
                ACT_BENTO_THEME_TOGGLE => self.toggle_bento_theme(ctx),
                ACT_PLAY_TOGGLE => self.is_playing = !self.is_playing,
                ACT_PREV_TRACK => { self.track_index = (self.track_index + 2) % 3; self.wave_progress = 0.18; }
                ACT_NEXT_TRACK => { self.track_index = (self.track_index + 1) % 3; self.wave_progress = 0.18; }
                ACT_LIKE_TOGGLE => self.liked = !self.liked,
                ACT_FOCUS_TOGGLE => self.focus_running = !self.focus_running,
                ACT_FOCUS_RESET => { self.focus_remaining_secs = 25.0 * 60.0; self.focus_running = true; }
                ACT_FLOW_TOGGLE => self.flow_enabled = !self.flow_enabled,
                ACT_AURORA_SPATIAL_SW => { self.spatial_audio = !self.spatial_audio; self.spatial_reconn_t = 0.01; }
                ACT_AURORA_SOLAR_SW => { self.solar_wind_enabled = !self.solar_wind_enabled; self.solar_wind_reconn_t = 0.01; }
                ACT_AURORA_AUDIO_SW => self.toggle_audio_listen(),
                t if (ACT_MOOD_BASE..ACT_MOOD_BASE + 3).contains(&t) => {
                    let mood = AuroraMood::from_id((t - ACT_MOOD_BASE) as u8);
                    if mood != self.aurora_mood {
                        self.mood_ripple.trigger_with_material(
                            self.ripple_origin(ctx),
                            mood.swatches()[0],
                            Some(MaterialId::TRANSITION_AURORA_CURTAIN),
                            [0.0; 4],
                        );
                    }
                    self.aurora_mood = mood;
                    self.track_index = mood.id() as usize;
                }
                ACT_XUAN_DROP_BLACK => self.drop_preset_ink(InkColor::HuizhouBlack),
                ACT_XUAN_DROP_RED => self.drop_preset_ink(InkColor::CinnabarRed),
                ACT_XUAN_INK_BLACK => self.xuan_brush.ink_color = InkColor::HuizhouBlack,
                ACT_XUAN_INK_RED => self.xuan_brush.ink_color = InkColor::CinnabarRed,
                ACT_XUAN_WET_HIGH => { self.xuan_brush.wetness = 1.15; self.xuan_brush.dry_rate = 0.34; }
                ACT_XUAN_WET_MID => { self.xuan_brush.wetness = 0.62; self.xuan_brush.dry_rate = 0.56; }
                ACT_XUAN_CLEAR => self.xuan_brush.clear_paper(),
                ACT_FERRO_STAGE_CLICK => self.ferro.trigger_pulse(ctx.pointer_pos, self.ferro_stage_rect(), ctx.scale_factor),
                ACT_FERRO_PULSE => self.ferro.trigger_pulse(None, self.ferro_stage_rect(), ctx.scale_factor),
                ACT_FERRO_RESET => { self.ferro.field_strength = 1.10; self.ferro.spike_sharpness = 1.15; self.ferro_magnet_follow = true; }
                ACT_FERRO_FOLLOW_SW => {
                    self.ferro_magnet_follow = !self.ferro_magnet_follow;
                    if !self.ferro_magnet_follow { self.ferro.set_pointer_logical(None, self.ferro_stage_rect()); }
                }
                ACT_FERRO_PULSE_SW => self.ferro_auto_pulse = !self.ferro_auto_pulse,
                ACT_FERRO_FIELD_LOW => { self.ferro.field_strength = 0.65; self.ferro.spike_sharpness = 0.72; }
                ACT_FERRO_FIELD_MID => { self.ferro.field_strength = 1.10; self.ferro.spike_sharpness = 1.15; }
                ACT_FERRO_FIELD_HIGH => { self.ferro.field_strength = 1.62; self.ferro.spike_sharpness = 1.68; }
                _ => {}
            }
        }
    }

    fn on_tick(&mut self, dt_secs: f32, _ctx: &mut UiContext, _sink: &mut AppCommandSink) {
        let dt = dt_secs.clamp(0.0005, 0.04);
        let _ = self.theme_engine.tick(dt);
        let _ = self.mood_ripple.advance(dt);
        match self.mode {
            ShowcaseMode::Aurora if self.flow_enabled => {
                self.fluid_time = (self.fluid_time + dt) % 600.0;
                if self.is_playing { self.wave_progress = (self.wave_progress + dt * 0.008) % 1.0; }
                if self.focus_running && self.focus_remaining_secs > 0.0 {
                    self.focus_remaining_secs = (self.focus_remaining_secs - dt).max(0.0);
                }
                let live_snap = self.audio_listen_enabled.then(|| self.audio_capture.snapshot());
                self.last_audio_snap = live_snap.unwrap_or_default();
                self.mhd_wave.step(dt, self.is_playing, self.aurora_kp, live_snap.as_ref());
                for t in [&mut self.spatial_reconn_t, &mut self.solar_wind_reconn_t, &mut self.audio_reconn_t] {
                    if *t > 0.0 { *t += dt * 1.95; if *t >= 1.0 { *t = 0.0; } }
                }
            }
            ShowcaseMode::Xuan => {
                self.fluid_time = (self.fluid_time + dt) % 600.0;
                self.xuan_frame_input = Some(self.xuan_brush.step_fluid_input(dt));
            }
            ShowcaseMode::Ferro => { self.ferro.tick(dt); self.fluid_time = self.ferro.time_secs; }
            _ => {}
        }
    }

    fn backdrop(&self, _ctx: &UiContext) -> Option<SceneBackdrop> {
        match self.mode {
            ShowcaseMode::Bento => None,
            ShowcaseMode::Aurora => {
                let mut bg = self.aurora_mood.scene_backdrop(if self.flow_enabled { 0.72 + 0.68 * self.aurora_kp } else { 0.0 });
                bg.kp_index = self.aurora_kp;
                bg.aurora_hdr = true;
                bg.solar_wind = if self.solar_wind_enabled { 0.75 + 0.65 * self.aurora_kp } else { 0.0 };
                bg.audio_pulse = if self.flow_enabled { self.mhd_wave.audio_pulse() } else { 0.0 };
                bg.saturation_boost = 1.12 + 0.24 * self.aurora_kp;
                Some(bg)
            }
            ShowcaseMode::Xuan => Some(xuan_backdrop()),
            ShowcaseMode::Ferro => Some(ferro_backdrop()),
        }
    }

    fn theme_transition(&self, _ctx: &UiContext) -> Option<ThemeTransitionSpec> {
        self.theme_engine.theme_transition().or_else(|| self.mood_ripple.current_spec())
    }

    fn click_pulse(&self, _ctx: &UiContext) -> Option<ClickPulseSpec> {
        (self.mode == ShowcaseMode::Ferro).then(|| self.ferro.click_pulse_spec()).flatten()
    }

    fn fluid_params(&self, _ctx: &UiContext) -> (f32, f32) {
        match self.mode {
            ShowcaseMode::Aurora if self.flow_enabled => (self.fluid_time, 1.0),
            ShowcaseMode::Ferro => (self.ferro.time_secs, 1.0),
            _ => (self.fluid_time, 0.0),
        }
    }

    fn fluid_field_input(&self, _ctx: &UiContext) -> Option<FluidFieldInput> {
        (self.mode == ShowcaseMode::Xuan).then_some(self.xuan_frame_input).flatten()
    }

    fn metaball_field(&self, ctx: &UiContext) -> Option<MetaballFieldSpec> {
        (self.mode == ShowcaseMode::Ferro).then(|| self.ferro.to_metaball_spec(self.ferro_stage_rect(), ctx.scale_factor))
    }

    fn needs_animation_frame(&self) -> bool {
        self.theme_engine.needs_animation_frame()
            || self.mood_ripple.is_active()
            || (self.mode == ShowcaseMode::Aurora && self.flow_enabled)
            || (self.mode == ShowcaseMode::Xuan && self.xuan_brush.needs_animation_frame())
            || self.mode == ShowcaseMode::Ferro
    }

    fn view(&mut self, ctx: &mut UiContext, metrics: &EngineFrameMetrics) -> Element {
        self.viewport_logical = (metrics.viewport_logical.width.0, metrics.viewport_logical.height.0);
        let theme = self.theme_engine.theme().clone();
        let body = match self.mode {
            ShowcaseMode::Bento => bento_view::build_bento_view(self, ctx, &theme),
            ShowcaseMode::Aurora => aurora_view::build_aurora_view(self, ctx),
            ShowcaseMode::Xuan => xuan_view::build_xuan_view(self, ctx),
            ShowcaseMode::Ferro => ferro_view::build_ferro_view(self, ctx),
        };
        let mut root = col().width_full().height_full().padding_xy(24.0, 20.0).gap(16.0);
        if self.mode == ShowcaseMode::Bento {
            root = root.bg(if self.bento_is_light { Color::from_rgba8(238, 241, 246, 255) } else { Color::from_rgba8(10, 14, 23, 255) });
        }
        root.child(self.build_header()).child(body).into()
    }
}

fn main() {
    let opts = cli::parse_cli();
    let ran_batch = opts.has_batch_job();
    if let Some(p) = opts.headless_png { cli::exit_on_err("headless PNG", recording::export_headless_png(&p, opts.mode, opts.mood, opts.kp, opts.scale)); }
    if let Some(p) = opts.record_mp4 { cli::exit_on_err("MP4 recording", recording::record_aurora_mp4(&p, opts.scale)); }
    if let Some(p) = opts.record_aurora_30s_mp4 { cli::exit_on_err("Aurora 30s MP4", recording::record_aurora_3themes_30s_mp4(&p, opts.scale)); }
    if let Some(p) = opts.record_xuan_ferro_mp4 { cli::exit_on_err("Xuan+Ferro MP4", recording::record_xuan_ferro_mp4(&p, opts.scale)); }
    if let Some(p) = opts.record_widgets_mp4 { cli::exit_on_err("Widgets MP4", recording::record_widgets_showcase_mp4(&p, opts.scale)); }
    if ran_batch { return; }

    let cfg = WindowConfig {
        title: "Prism-Desk · 四合一视觉风格展台".to_string(),
        logical_width: WIN_W, logical_height: WIN_H, min_logical_width: 960.0, min_logical_height: 600.0,
        dark_mode: matches!(opts.mode, ShowcaseMode::Aurora | ShowcaseMode::Ferro),
    };
    let mut app = StyleShowcaseApp::new(opts.mode, opts.mood);
    if let Some(kp) = opts.kp { app.aurora_kp = kp; }
    if let Err(err) = run_app(cfg, app) {
        eprintln!("style_showcase failed: {err}");
        std::process::exit(1);
    }
}
