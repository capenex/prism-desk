//! Liquid Glass 液态玻璃按钮交互演示与 1.5x HiDPI 视觉验收程序
//!
//! - 直接运行：启动可点击/悬停追光/拖拽调参/切深浅双主题的实机 D3D11 窗口
//! - `--headless-png <path> [--light]`：无窗口离屏渲染 1440×900 (1.5x HiDPI) 高清验收图

use prism_core::{
    col, render_app_headless_png, row, run_app, spacer, Align, AppCommandSink, AppEvent,
    ClickPulseSpec, DispatchedAction, Div, DragPhase, Element, EngineFrameMetrics, Justify,
    PrismApplication, SceneBackdrop, Text, ThemeId, UiContext, WidgetId, WindowConfig,
};
use prism_kit::{
    kit_icon, liquid_glass_button, liquid_glass_button_with_state, liquid_glass_icon_button,
    liquid_glass_pill_bar, ClickPulseState, GlassTier, KitIcon, LiquidGlassPillItem,
    LiquidGlassPreviewState, LiquidGlassSize, LiquidGlassVariant, LiuliPalette, StylePreset,
    ThemeEngine,
};
use prism_math::{Color, LogicalPx, PhysicalPx, Point, ScaleFactor};
use std::path::PathBuf;
use std::sync::Arc;

const WIN_W: f32 = 960.0;
const WIN_H: f32 = 600.0;
const WP_W: u32 = 1440;
const WP_H: u32 = 900;

const ACT_THEME_TOGGLE: u32 = 100;
const ACT_BTN_BASE: u32 = 200;
const ACT_ICON_BASE: u32 = 300;
const ACT_TAB_BASE: u32 = 400;
const ACT_REFRACT_DEC: u32 = 500;
const ACT_REFRACT_INC: u32 = 501;
const DRAG_REFRACT_SLIDER: u32 = 600;
const SLIDER_TRACK_W: f32 = 122.0;

struct LiquidGlassDemo {
    theme_engine: ThemeEngine,
    is_light: bool,
    active_tab: usize,
    click_count: u32,
    refraction_scale: f32,
    click_pulse: ClickPulseState,
    headless_pulse: Option<ClickPulseSpec>,
    dark_wp_bmp: Arc<[u8]>,
    light_wp_bmp: Arc<[u8]>,
}

impl LiquidGlassDemo {
    fn new(is_light: bool) -> Self {
        Self {
            theme_engine: ThemeEngine::new(Self::preset_for(is_light)),
            is_light,
            active_tab: 0,
            click_count: 0,
            refraction_scale: 1.40,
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
        self.is_light = !self.is_light;
        self.theme_engine
            .switch_preset(Self::preset_for(self.is_light), ctx.pointer_pos_physical());
        self.theme_engine.sync_ui_context(ctx);
    }

    fn trigger_pulse(&mut self, ctx: &UiContext) {
        if let Some(pos) = ctx.pointer_pos_physical() {
            let color = if self.is_light {
                Color::from_rgba8(56, 168, 255, 220)
            } else {
                Color::from_rgba8(180, 232, 255, 240)
            };
            self.click_pulse.trigger(pos, color, 0.72);
        }
    }

    fn build_backdrop(&self) -> SceneBackdrop {
        let (key, bytes) = if self.is_light {
            (0x4C47_0002, self.light_wp_bmp.clone())
        } else {
            (0x4C47_0001, self.dark_wp_bmp.clone())
        };
        SceneBackdrop {
            base_top: if self.is_light { Color::from_rgba8(236, 244, 255, 255) } else { Color::from_rgba8(8, 12, 26, 255) },
            base_bottom: if self.is_light { Color::from_rgba8(226, 238, 252, 255) } else { Color::from_rgba8(12, 18, 38, 255) },
            blur_radius_px: 14.0,
            grain_strength: 0.0,
            window_opacity: 1.0,
            saturation_boost: 1.12,
            refraction_scale: self.refraction_scale,
            contrast_boost: 1.04,
            ..Default::default()
        }
        .with_wallpaper(key, Some(bytes))
    }

    fn section_label(&self, title: &str, sub: &str) -> Div {
        let (t_col, s_col) = if self.is_light {
            (Color::from_rgba8(14, 28, 52, 232), Color::from_rgba8(38, 60, 92, 186))
        } else {
            (Color::from_rgba8(242, 248, 255, 236), Color::from_rgba8(188, 210, 238, 188))
        };
        row()
            .align(Align::Center)
            .gap(10.0)
            .child(Text::new(title).size(12.5).semibold().color(t_col))
            .child(Text::new(sub).size(11.5).color(s_col))
    }

    fn build_refraction_control(&self, ctx: &mut UiContext) -> Div {
        let theme = self.theme_engine.theme();
        let fill_w = (SLIDER_TRACK_W * (self.refraction_scale / 2.0).clamp(0.0, 1.0)).max(10.0);
        let (t_bg, f_top, f_bot, l_col, v_col, c_top, c_bot, c_bdr) = if self.is_light {
            (
                Color::from_rgba8(255, 255, 255, 112), Color::from_rgba8(24, 134, 255, 215),
                Color::from_rgba8(56, 189, 248, 215), Color::from_rgba8(16, 32, 58, 230),
                Color::from_rgba8(12, 84, 204, 245), Color::from_rgba8(255, 255, 255, 70),
                Color::from_rgba8(236, 244, 255, 34), Color::from_rgba8(255, 255, 255, 130),
            )
        } else {
            (
                Color::from_rgba8(255, 255, 255, 38), Color::from_rgba8(56, 189, 248, 230),
                Color::from_rgba8(129, 140, 248, 230), Color::from_rgba8(232, 242, 255, 224),
                Color::from_rgba8(125, 211, 252, 248), Color::from_rgba8(255, 255, 255, 24),
                Color::from_rgba8(210, 230, 255, 10), Color::from_rgba8(255, 255, 255, 44),
            )
        };

        let track = row()
            .width(SLIDER_TRACK_W)
            .height(24.0)
            .align(Align::Center)
            .on_drag(WidgetId::raw(0x7100), DRAG_REFRACT_SLIDER)
            .child(
                row()
                    .width(SLIDER_TRACK_W)
                    .height(7.0)
                    .radius(999.0)
                    .bg(t_bg)
                    .border(1.0, Color::from_rgba8(255, 255, 255, 110))
                    .clip()
                    .child(Div::new().width(fill_w).height(7.0).radius(999.0).bg_gradient(f_top, f_bot)),
            );

        row()
            .align(Align::Center)
            .gap(8.0)
            .height(42.0)
            .padding_xy(12.0, 0.0)
            .flex_shrink(0.0)
            .radius(999.0)
            .bg_gradient(c_top, c_bot)
            .border(1.0, c_bdr)
            .backdrop_glass(0.96)
            .liquid_lens(0.88)
            .specular_rim(0.88)
            .hover_sheen(0.75)
            .child(kit_icon(KitIcon::Sliders, 14.0, l_col))
            .child(Text::new("折射率").size(12.5).medium().color(l_col))
            .child(liquid_glass_icon_button(ctx, theme, WidgetId::raw(0x7101), ACT_REFRACT_DEC, KitIcon::Minus, LiquidGlassVariant::Clear, LiquidGlassSize::Sm))
            .child(track)
            .child(liquid_glass_icon_button(ctx, theme, WidgetId::raw(0x7102), ACT_REFRACT_INC, KitIcon::Plus, LiquidGlassVariant::Clear, LiquidGlassSize::Sm))
            .child(Text::new(format!("{:.2}x", self.refraction_scale)).size(12.5).mono().color(v_col))
    }
}

impl PrismApplication for LiquidGlassDemo {
    fn on_event(&mut self, event: &AppEvent, _ctx: &mut UiContext, _sink: &mut AppCommandSink) {
        if let AppEvent::Drag(drag) = event {
            if drag.drag_tag == DRAG_REFRACT_SLIDER && matches!(drag.phase, DragPhase::Start | DragPhase::Move) {
                let local_x = (drag.position.x.0 - drag.target_rect.x.0).clamp(0.0, SLIDER_TRACK_W);
                self.refraction_scale = ((local_x / SLIDER_TRACK_W) * 2.0).clamp(0.0, 2.0);
            }
        }
    }

    fn on_actions(&mut self, actions: &[DispatchedAction], ctx: &mut UiContext, _sink: &mut AppCommandSink) {
        for act in actions {
            self.trigger_pulse(ctx);
            match act.action_tag {
                ACT_THEME_TOGGLE => self.toggle_theme(ctx),
                ACT_REFRACT_DEC => self.refraction_scale = (self.refraction_scale - 0.15).clamp(0.0, 2.0),
                ACT_REFRACT_INC => self.refraction_scale = (self.refraction_scale + 0.15).clamp(0.0, 2.0),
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
    }

    fn backdrop(&self, _ctx: &UiContext) -> Option<SceneBackdrop> {
        Some(self.build_backdrop())
    }

    fn click_pulse(&self, _ctx: &UiContext) -> Option<ClickPulseSpec> {
        self.click_pulse.current_spec().or(self.headless_pulse)
    }

    fn needs_animation_frame(&self) -> bool {
        self.theme_engine.needs_animation_frame() || self.click_pulse.is_active()
    }

    fn view(&mut self, ctx: &mut UiContext, _metrics: &EngineFrameMetrics) -> Element {
        let theme = self.theme_engine.theme().clone();
        let (heading_col, muted_col) = if self.is_light {
            (Color::from_rgba8(12, 24, 46, 246), Color::from_rgba8(38, 58, 90, 202))
        } else {
            (Color::from_rgba8(250, 253, 255, 248), Color::from_rgba8(198, 216, 242, 196))
        };

        let header = row()
            .align(Align::Center)
            .gap(12.0)
            .child(
                col().gap(2.0)
                    .child(Text::new("Liquid Glass · 液态玻璃光学引擎").size(19.0).semibold().color(heading_col))
                    .child(Text::new("Apple iOS 26 / macOS Tahoe 级凸透镜折射 · RGB 色散 · 双极菲涅尔高光 · 0 额外 DrawCall").size(12.0).color(muted_col)),
            )
            .child(spacer())
            .child(liquid_glass_button(
                ctx, &theme, WidgetId::raw(0x1001), ACT_THEME_TOGGLE,
                if self.is_light { "深色极光" } else { "浅色晨曦" },
                Some(if self.is_light { KitIcon::Moon } else { KitIcon::Sun }),
                LiquidGlassVariant::Clear, LiquidGlassSize::Sm,
            ))
            .child(liquid_glass_button(
                ctx, &theme, WidgetId::raw(0x1002), ACT_BTN_BASE,
                format!("交互 {} 次", self.click_count), Some(KitIcon::Activity),
                LiquidGlassVariant::Tinted, LiquidGlassSize::Sm,
            ));

        let variants_row = row().align(Align::Center).gap(16.0)
            .child(liquid_glass_button(ctx, &theme, WidgetId::raw(0x2001), ACT_BTN_BASE + 1, "透明液态 Clear", Some(KitIcon::Sparkles), LiquidGlassVariant::Clear, LiquidGlassSize::Md))
            .child(liquid_glass_button(ctx, &theme, WidgetId::raw(0x2002), ACT_BTN_BASE + 2, "蓝琉璃 Tinted", Some(KitIcon::Layers), LiquidGlassVariant::Tinted, LiquidGlassSize::Md))
            .child(liquid_glass_button(ctx, &theme, WidgetId::raw(0x2003), ACT_BTN_BASE + 3, "光学主按钮 Accent", Some(KitIcon::Play), LiquidGlassVariant::Accent, LiquidGlassSize::Md))
            .child(liquid_glass_button(ctx, &theme, WidgetId::raw(0x2004), ACT_BTN_BASE + 4, "琥珀绯红 Danger", Some(KitIcon::Trash2), LiquidGlassVariant::Danger, LiquidGlassSize::Md));

        let sizes_row = row().align(Align::Center).gap(16.0)
            .child(liquid_glass_button(ctx, &theme, WidgetId::raw(0x2101), ACT_BTN_BASE + 5, "精巧小号 Sm", Some(KitIcon::Search), LiquidGlassVariant::Clear, LiquidGlassSize::Sm))
            .child(liquid_glass_button(ctx, &theme, WidgetId::raw(0x2102), ACT_BTN_BASE + 6, "标准尺寸 Md", Some(KitIcon::Sliders), LiquidGlassVariant::Tinted, LiquidGlassSize::Md))
            .child(liquid_glass_button(ctx, &theme, WidgetId::raw(0x2103), ACT_BTN_BASE + 7, "大号水滴透镜 Lg · 强弯曲折射", Some(KitIcon::Sparkles), LiquidGlassVariant::Clear, LiquidGlassSize::Lg));

        let icon_specs = [
            (KitIcon::Play, LiquidGlassVariant::Clear), (KitIcon::Heart, LiquidGlassVariant::Danger),
            (KitIcon::Star, LiquidGlassVariant::Clear), (KitIcon::Bell, LiquidGlassVariant::Tinted),
            (KitIcon::Settings, LiquidGlassVariant::Clear), (KitIcon::Download, LiquidGlassVariant::Accent),
        ];
        let mut icons_row = row().align(Align::Center).gap(12.0);
        for (i, (ic, var)) in icon_specs.iter().enumerate() {
            icons_row = icons_row.child(liquid_glass_icon_button(
                ctx, &theme, WidgetId::raw(0x3000 + i as u64), ACT_ICON_BASE + i as u32, *ic, *var, LiquidGlassSize::Md,
            ));
        }

        let tab_items = [
            LiquidGlassPillItem { id: WidgetId::raw(0x4000), action_tag: ACT_TAB_BASE, label: "全部", icon: Some(KitIcon::Layers), active: self.active_tab == 0 },
            LiquidGlassPillItem { id: WidgetId::raw(0x4001), action_tag: ACT_TAB_BASE + 1, label: "透明", icon: Some(KitIcon::Sparkles), active: self.active_tab == 1 },
            LiquidGlassPillItem { id: WidgetId::raw(0x4002), action_tag: ACT_TAB_BASE + 2, label: "琉璃", icon: Some(KitIcon::Sun), active: self.active_tab == 2 },
            LiquidGlassPillItem { id: WidgetId::raw(0x4003), action_tag: ACT_TAB_BASE + 3, label: "高光", icon: Some(KitIcon::Star), active: self.active_tab == 3 },
        ];
        let icons_and_pills = row().align(Align::Center).gap(20.0)
            .child(icons_row)
            .child(spacer())
            .child(liquid_glass_pill_bar(ctx, &theme, &tab_items, LiquidGlassSize::Md));

        let states_row = row().align(Align::Center).gap(12.0)
            .child(liquid_glass_button_with_state(ctx, &theme, WidgetId::raw(0x5001), ACT_BTN_BASE + 20, "静息 Rest", Some(KitIcon::Lock), LiquidGlassVariant::Clear, LiquidGlassSize::Md, LiquidGlassPreviewState::Auto))
            .child(liquid_glass_button_with_state(ctx, &theme, WidgetId::raw(0x5002), ACT_BTN_BASE + 21, "悬停 Hover", Some(KitIcon::Sparkles), LiquidGlassVariant::Clear, LiquidGlassSize::Md, LiquidGlassPreviewState::Hovered))
            .child(liquid_glass_button_with_state(ctx, &theme, WidgetId::raw(0x5003), ACT_BTN_BASE + 22, "按压 Pressed", Some(KitIcon::Check), LiquidGlassVariant::Tinted, LiquidGlassSize::Md, LiquidGlassPreviewState::Pressed))
            .child(spacer())
            .child(self.build_refraction_control(ctx));

        let footer = row().align(Align::Center).justify(Justify::SpaceBetween)
            .child(Text::new("实时交互：悬停体验流体追光与弹簧微浮 · 点击触发 280ms 玻璃脉冲 · 拖拽右侧滑块调节凸透镜折射率").size(11.5).color(muted_col))
            .child(Text::new("Prism-Desk · D3D11 Pure-GPU · 3 DrawCalls").size(11.5).mono().color(muted_col));

        col().width_full().height_full().padding_xy(34.0, 26.0).gap(20.0)
            .child(header)
            .child(col().gap(13.0).child(self.section_label("01 · 语义材质与透镜尺寸", "Clear / Tinted / Accent / Danger · Sm / Md / Lg")).child(variants_row).child(sizes_row))
            .child(col().gap(13.0).child(self.section_label("02 · 正圆图标按钮与分段胶囊栏", "KitIcon 线性图标光学居中 · 双层嵌套液态透镜")).child(icons_and_pills))
            .child(col().gap(13.0).child(self.section_label("03 · 交互三态对比与实时光学参数", "二阶弹簧缩放 (1.035x / 0.96x) · 流体追光 · 实时折射率")).child(states_row))
            .child(spacer())
            .child(footer)
            .into()
    }
}

/// 在内存生成丝绸极光流光 + 清晰光学折射线 + 精致几何参考网格的 32-bit BMP（0 外部文件依赖）
fn generate_optical_wallpaper_bmp(w: u32, h: u32, is_light: bool) -> Arc<[u8]> {
    let pixel_bytes = (w as usize) * (h as usize) * 4;
    let mut buf = Vec::with_capacity(54 + pixel_bytes);
    buf.extend_from_slice(b"BM");
    buf.extend_from_slice(&((54 + pixel_bytes) as u32).to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&54u32.to_le_bytes());
    buf.extend_from_slice(&40u32.to_le_bytes());
    buf.extend_from_slice(&(w as i32).to_le_bytes());
    buf.extend_from_slice(&(-(h as i32)).to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes());
    buf.extend_from_slice(&32u16.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&(pixel_bytes as u32).to_le_bytes());
    buf.extend_from_slice(&[0u8; 16]);

    let (inv_w, inv_h, aspect) = (1.0 / w.max(1) as f32, 1.0 / h.max(1) as f32, w as f32 / h.max(1) as f32);
    for y in 0..h {
        let v = (y as f32 + 0.5) * inv_h;
        for x in 0..w {
            let u = (x as f32 + 0.5) * inv_w;
            let [r, g, b] = eval_optical_backdrop_pixel(u, v, x as f32, y as f32, aspect, is_light);
            buf.push((b.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
            buf.push((g.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
            buf.push((r.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
            buf.push(255);
        }
    }
    Arc::from(buf)
}

#[inline]
fn smooth_band(dist: f32, half_w: f32) -> f32 {
    let t = (1.0 - (dist.abs() / half_w)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

fn eval_optical_backdrop_pixel(u: f32, v: f32, px: f32, py: f32, aspect: f32, is_light: bool) -> [f32; 3] {
    let diag_a = (v - 0.30) + (u - 0.42) * 0.42 + (u * 4.8).sin() * 0.052;
    let diag_b = (v - 0.62) - (u - 0.52) * 0.34 + (u * 4.2 + 1.5).cos() * 0.055;
    let diag_c = (v - 0.80) + (u - 0.28) * 0.28 - (u * 5.6 + 0.5).sin() * 0.036;

    // 精致参考网格（54px 间距，玻璃边缘穿透后肉眼清晰可见凸透镜弯曲）
    let gx = ((px % 54.0) - 27.0).abs();
    let gy = ((py % 54.0) - 27.0).abs();
    let grid = ((1.0 - (gx / 1.25).min(1.0)).max(1.0 - (gy / 1.25).min(1.0))).powi(2);

    // 精选丝绸折射线（间距 156px，穿过按钮群边缘激发真实弯曲与色散而不凌乱）
    let stripe_phase = ((px * 0.54 + py * 0.84) % 156.0) - 78.0;
    let stripe = smooth_band(stripe_phase, 3.0);

    // 柔和光学同心双环
    let rad = (((u - 0.66) * aspect).powi(2) + (v - 0.50).powi(2)).sqrt();
    let ring = smooth_band(rad - 0.27, 0.0065) + smooth_band(rad - 0.42, 0.0055) * 0.75;

    if is_light {
        let mut col = lerp3([0.92, 0.96, 1.00], [0.96, 0.92, 0.99], (u * 0.60 + v * 0.40).clamp(0.0, 1.0));
        col = lerp3(col, [0.87, 0.95, 0.99], smooth_band(v - 0.86, 0.38) * 0.62);
        col = lerp3(col, [0.18, 0.68, 0.98], smooth_band(diag_a, 0.14) * 0.52);
        col = lerp3(col, [0.04, 0.50, 0.94], smooth_band(diag_a, 0.026) * 0.64);
        col = lerp3(col, [0.94, 0.44, 0.72], smooth_band(diag_b, 0.15) * 0.48);
        col = lerp3(col, [0.86, 0.26, 0.58], smooth_band(diag_b, 0.028) * 0.56);
        col = lerp3(col, [0.98, 0.64, 0.28], smooth_band(diag_c, 0.13) * 0.46);
        col = lerp3(col, [0.10, 0.76, 0.66], smooth_band(diag_c, 0.024) * 0.54);
        col = lerp3(col, [0.22, 0.38, 0.68], grid * 0.19);
        col = lerp3(col, [0.08, 0.46, 0.90], stripe * 0.24);
        lerp3(col, [0.88, 0.28, 0.62], ring.min(1.0) * 0.34)
    } else {
        let mut col = lerp3([0.032, 0.052, 0.128], [0.058, 0.034, 0.145], (u * 0.55 + v * 0.45).clamp(0.0, 1.0));
        let (ra, rac) = (smooth_band(diag_a, 0.15), smooth_band(diag_a, 0.024));
        let (rb, rbc) = (smooth_band(diag_b - 0.05, 0.15), smooth_band(diag_b - 0.05, 0.024));
        let (rc, rcc) = (smooth_band(diag_c, 0.14), smooth_band(diag_c, 0.022));
        // 控制暗底丝绸波峰亮度 <= 0.74，确保深色下白色小标题与滑块标签始终锐利高对比
        col = [
            col[0] + ra * 0.04 + rac * 0.10 + rb * 0.36 + rbc * 0.15 + rc * 0.44 + rcc * 0.18,
            col[1] + ra * 0.44 + rac * 0.24 + rb * 0.10 + rbc * 0.06 + rc * 0.22 + rcc * 0.30,
            col[2] + ra * 0.68 + rac * 0.28 + rb * 0.54 + rbc * 0.18 + rc * 0.16 + rcc * 0.24,
        ];
        col = lerp3(col, [0.46, 0.78, 1.00], grid * 0.22);
        [
            (col[0] + stripe * 0.10 + ring * 0.16).min(0.76),
            (col[1] + stripe * 0.30 + ring * 0.30).min(0.78),
            (col[2] + stripe * 0.44 + ring * 0.40).min(0.86),
        ]
    }
}

fn parse_cli() -> (Option<PathBuf>, bool) {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (mut headless_png, mut light, mut i) = (None, false, 0);
    while i < args.len() {
        match args[i].as_str() {
            "--headless-png" if i + 1 < args.len() => {
                headless_png = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--light" => { light = true; i += 1; }
            _ => i += 1,
        }
    }
    (headless_png, light)
}

fn main() {
    let (headless_png, is_light) = parse_cli();
    if let Some(out_path) = headless_png {
        let mut app = LiquidGlassDemo::new(is_light);
        let scale = ScaleFactor::new(1.5);
        let mut ctx = UiContext::new(if is_light { ThemeId::NordicFrost } else { ThemeId::InkNight });
        // 虚拟指针精准停留在「悬停 Hover」按钮上，实时呈现流体追光高光
        ctx.pointer_pos = Some(Point::new(LogicalPx(232.0), LogicalPx(440.0)));
        // 在「按压 Pressed」按钮中心注入进行中的 ClickPulseSpec 涟漪
        app.headless_pulse = Some(ClickPulseSpec {
            origin: Point::new(PhysicalPx(378.0 * scale.0), PhysicalPx(440.0 * scale.0)),
            progress: 0.32,
            color: if is_light { Color::from_rgba8(64, 178, 255, 220) } else { Color::from_rgba8(186, 236, 255, 240) },
            strength: 0.68,
        });
        let force_warp = std::env::var("PRISM_FORCE_WARP")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
        if let Err(err) = render_app_headless_png(&mut app, &mut ctx, WP_W, WP_H, scale, force_warp, &out_path) {
            eprintln!("liquid_glass_demo headless render failed: {err}");
            std::process::exit(1);
        }
        return;
    }

    let cfg = WindowConfig {
        title: "Prism-Desk · Liquid Glass Button Showcase".to_string(),
        logical_width: WIN_W,
        logical_height: WIN_H,
        min_logical_width: 780.0,
        min_logical_height: 520.0,
        dark_mode: !is_light,
    };
    if let Err(err) = run_app(cfg, LiquidGlassDemo::new(is_light)) {
        eprintln!("liquid_glass_demo failed: {err}");
        std::process::exit(1);
    }
}
