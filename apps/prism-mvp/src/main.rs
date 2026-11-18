#![windows_subsystem = "windows"]

//! Prism-Desk 高颜值交互式 GPU 引擎验收台 (prism-mvp)
//! 严守铁律 1：本应用层 0 行 windows / HWND / ID3D11 代码，100% 构建于声明式核心与 6 大原语之上！

use prism_core::{
    render_element_headless_png, run_app, Align, AppCommandSink, CanvasPainter, DispatchedAction,
    Div, Element, EngineDiagCommand, EngineFrameMetrics, ImageSvg, Justify, PrismApplication,
    ShaderCanvas, Text, TextInput, ThemePalette, UiContext, VectorIcon, VirtualList, WakeHandle,
    WidgetId, WindowCommand, WindowConfig,
};
use prism_kit::{
    button, spring_switch, status_badge, surface_card, theme_capsule_toggle, window_control_button,
    ButtonVariant,
};
use prism_math::{Color, LogicalPx, Point, Rect, ScaleFactor, Spring, SpringConfig};
use prism_webview_bridge::{
    open_detached_rich_window, EphemeralWindowReaper, RichContentSource, RuntimeStatus,
};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;

const EMBEDDED_RICH_DOC_HTML: &str = include_str!("../../../assets/rich_doc_demo.html");
const TOTAL_VIRTUAL_ROWS: usize = 100_000;

/// Stage 1 内联多色棱镜徽标 SVG（检验 `<polygon>` / `<path>` / `<circle>` 解析面积抗锯齿与预乘合成）
const SVG_STAGE1_PRISM_BADGE: &str = r##"<svg viewBox="0 0 48 48">
  <rect x="3" y="3" width="42" height="42" rx="10" fill="#EFF6FF" stroke="#BAE6FD" stroke-width="1.6"/>
  <polygon points="24,9 38,35 10,35" fill="#0284C7" fill-opacity="0.16" stroke="#0284C7" stroke-width="2.2" stroke-linejoin="round"/>
  <path d="M24 9 L24 35 L38 35 Z" fill="#0EA5E9" fill-opacity="0.28"/>
  <path d="M8 25 L21 22 L39 16" fill="none" stroke="#0284C7" stroke-width="2.0" stroke-linecap="round"/>
  <path d="M24 22 L39 25" fill="none" stroke="#10B981" stroke-width="2.0" stroke-linecap="round"/>
  <circle cx="24" cy="22" r="3.2" fill="#0284C7"/>
  <circle cx="38" cy="25" r="2.4" fill="#10B981"/>
</svg>"##;

/// Stage 1 内联主题跟随单色几何罗盘 SVG（检验多倍率整数物理像素对齐与 GPU 动态主题着色）
const SVG_STAGE1_COMPASS: &str = r##"<svg viewBox="0 0 24 24">
  <circle cx="12" cy="12" r="9.2" fill="none" stroke="currentColor" stroke-width="1.8"/>
  <polygon points="16.2,7.8 13.6,13.6 7.8,16.2 10.4,10.4" fill="currentColor" fill-opacity="0.24" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"/>
  <circle cx="12" cy="12" r="1.5" fill="currentColor"/>
</svg>"##;

// Action Tags
const ACT_TOGGLE_THEME: u32 = 1;
const ACT_TOGGLE_INSPECTOR: u32 = 2;
const ACT_OPEN_RICH_DOC: u32 = 3;
const ACT_WIN_MINIMIZE: u32 = 4;
const ACT_WIN_MAXIMIZE: u32 = 5;
const ACT_WIN_CLOSE: u32 = 6;

const ACT_SPRING_IMPULSE: u32 = 10;
const ACT_SPRING_REVERSE: u32 = 11;
const ACT_SIM_DEVICE_LOST: u32 = 12;
const ACT_TOGGLE_WARP: u32 = 13;
const ACT_TOGGLE_WIN10_CORNER: u32 = 14;

const ACT_TOGGLE_PASSTHROUGH: u32 = 20;
const ACT_TOGGLE_LIVE_WAVE: u32 = 21;

const ACT_VLIST_TOP: u32 = 30;
const ACT_VLIST_MID: u32 = 31;
const ACT_VLIST_END: u32 = 32;

struct PrismWorkbenchApp {
    demo_spring: Spring,
    demo_flip_high: bool,
    impulse_click_count: u32,
    wave_history: VecDeque<(f32, f32)>,
    live_harmonic_wave: bool,
    wave_phase: f32,

    passthrough_enabled: bool,
    wv2_status_label: String,
    reaper: EphemeralWindowReaper,
    rich_doc_path: PathBuf,
    wic_demo_png: Arc<[u8]>,
    wic_demo_bmp: Arc<[u8]>,
}

impl PrismWorkbenchApp {
    fn new() -> Self {
        // 预填充一条真实的二阶欠阻尼弹簧阶跃响应曲线供首帧静止态展示（零定时器、零空转 CPU）
        let mut sim = Spring::with_config(0.0, SpringConfig::BOUNCY_DEMO);
        sim.set_target(1.0);
        let mut history = VecDeque::with_capacity(140);
        for _ in 0..140 {
            sim.advance(1.0 / 120.0);
            history.push_back((sim.position, sim.velocity * 0.08));
        }

        let wv2_status = RuntimeStatus::probe().summary_label();
        let rich_doc_path = resolve_rich_doc_asset_path();
        let wic_demo_png = Arc::from(build_embedded_nordic_png());
        let wic_demo_bmp = Arc::from(build_embedded_glacier_bmp());

        Self {
            demo_spring: Spring::with_config(0.22, SpringConfig::BOUNCY_DEMO),
            demo_flip_high: false,
            impulse_click_count: 0,
            wave_history: history,
            live_harmonic_wave: false,
            wave_phase: 0.0,
            passthrough_enabled: false,
            wv2_status_label: wv2_status,
            reaper: EphemeralWindowReaper::new(),
            rich_doc_path,
            wic_demo_png,
            wic_demo_bmp,
        }
    }
}

impl PrismApplication for PrismWorkbenchApp {
    fn on_init(&mut self, _ctx: &mut UiContext, _wake: WakeHandle) {}

    fn on_actions(
        &mut self,
        actions: &[DispatchedAction],
        ctx: &mut UiContext,
        sink: &mut AppCommandSink,
    ) {
        for act in actions {
            match act.action_tag {
                ACT_TOGGLE_THEME => {
                    let next = ctx.toggle_theme();
                    sink.window_commands
                        .push(WindowCommand::SetDarkTitlebarHint(next.is_dark()));
                }
                ACT_TOGGLE_INSPECTOR => {
                    ctx.inspector_open = !ctx.inspector_open;
                }
                ACT_OPEN_RICH_DOC => {
                    let slug = ctx.active_theme_id.slug();
                    let src = RichContentSource::FileOrEmbedded {
                        preferred_path: &self.rich_doc_path,
                        embedded_html: EMBEDDED_RICH_DOC_HTML,
                    };
                    if let Ok(win) = open_detached_rich_window(
                        "Prism-Desk 架构白皮书 · 独立富排版逃生舱",
                        src,
                        slug,
                    ) {
                        self.reaper.track(win);
                    }
                }
                ACT_WIN_MINIMIZE => sink.window_commands.push(WindowCommand::Minimize),
                ACT_WIN_MAXIMIZE => sink.window_commands.push(WindowCommand::ToggleMaximize),
                ACT_WIN_CLOSE => {
                    self.reaper.reap_all();
                    sink.window_commands.push(WindowCommand::Close);
                }
                ACT_SPRING_IMPULSE => {
                    self.impulse_click_count = self.impulse_click_count.wrapping_add(1);
                    // 演示速度平滑叠加继承：连续快速点击时瞬时速度不断累积！
                    let dir = if self.demo_spring.position > 0.65 {
                        -6.5
                    } else {
                        6.8
                    };
                    self.demo_spring.add_impulse(dir);
                }
                ACT_SPRING_REVERSE => {
                    self.demo_flip_high = !self.demo_flip_high;
                    self.demo_spring
                        .set_target(if self.demo_flip_high { 0.86 } else { 0.16 });
                }
                ACT_SIM_DEVICE_LOST => {
                    sink.diag_commands
                        .push(EngineDiagCommand::SimulateDeviceRemoved);
                }
                ACT_TOGGLE_WARP => {
                    sink.diag_commands
                        .push(EngineDiagCommand::ToggleWarpBackend);
                }
                ACT_TOGGLE_WIN10_CORNER => {
                    ctx.win10_corner_simulation = !ctx.win10_corner_simulation;
                    sink.window_commands.push(
                        WindowCommand::SetWin10CornerFallbackSimulation(
                            ctx.win10_corner_simulation,
                        ),
                    );
                }
                ACT_TOGGLE_PASSTHROUGH => {
                    self.passthrough_enabled = !self.passthrough_enabled;
                }
                ACT_TOGGLE_LIVE_WAVE => {
                    self.live_harmonic_wave = !self.live_harmonic_wave;
                }
                ACT_VLIST_TOP => {
                    let vl = ctx.virtual_list(WidgetId::from_label("main_100k_list"));
                    vl.scroll_spring.set_target(0.0);
                }
                ACT_VLIST_MID => {
                    let vl = ctx.virtual_list(WidgetId::from_label("main_100k_list"));
                    vl.scroll_spring
                        .set_target((50_000.0 * 30.0f32).max(0.0));
                }
                ACT_VLIST_END => {
                    let vl = ctx.virtual_list(WidgetId::from_label("main_100k_list"));
                    vl.scroll_spring
                        .set_target(((TOTAL_VIRTUAL_ROWS.saturating_sub(10)) as f32) * 30.0);
                }
                _ => {}
            }
        }
    }

    fn on_tick(&mut self, dt_secs: f32, ctx: &mut UiContext, sink: &mut AppCommandSink) {
        let spring_moving = self.demo_spring.advance(dt_secs);

        if spring_moving || !ctx.theme_mix_spring.is_settled() {
            if self.wave_history.len() >= 140 {
                self.wave_history.pop_front();
            }
            let sample_pos = if spring_moving {
                self.demo_spring.position
            } else {
                ctx.theme_mix_spring.position
            };
            let sample_vel = if spring_moving {
                self.demo_spring.velocity * 0.08
            } else {
                ctx.theme_mix_spring.velocity * 0.12
            };
            self.wave_history.push_back((sample_pos, sample_vel));
        } else if self.live_harmonic_wave {
            self.wave_phase = (self.wave_phase + dt_secs * 4.2) % core::f32::consts::TAU;
            if self.wave_history.len() >= 140 {
                self.wave_history.pop_front();
            }
            let p = self.wave_phase;
            let y = 0.5 + 0.32 * p.sin() + 0.12 * (p * 2.7).cos();
            let v = 0.28 * p.cos() - 0.10 * (p * 2.7).sin();
            self.wave_history.push_back((y, v));
        }

        if spring_moving || self.live_harmonic_wave {
            sink.force_continuous_tick = true;
        }
    }

    fn view(&mut self, ctx: &mut UiContext, metrics: &EngineFrameMetrics) -> Element {
        let pal = ctx.palette();
        let active_rich_count = self.reaper.active_count();
        let reaped_rich_count = self.reaper.total_reaped();

        let top_bar = self.build_titlebar(ctx, &pal);
        let left_col = self.build_left_controls(ctx, &pal);
        let right_col = self.build_right_showcase(ctx, &pal);
        let status_bar =
            self.build_status_bar(&pal, metrics, active_rich_count, reaped_rich_count);

        Div::col()
            .width_full()
            .height_full()
            .bg(pal.bg_canvas)
            .border(1.0, pal.border_default)
            .child(top_bar)
            .child(
                Div::row()
                    .flex_grow(1.0)
                    .padding_xy(18.0, 14.0)
                    .gap(16.0)
                    .child(left_col)
                    .child(right_col),
            )
            .child(status_bar)
            .into()
    }
}

impl PrismWorkbenchApp {
    /// 46px 极简自定义无边框顶栏（严格对齐 ui-aesthetic-baseline 单行工具栏标准）
    fn build_titlebar(&self, ctx: &mut UiContext, pal: &ThemePalette) -> Div {
        let inspector_variant = if ctx.inspector_open {
            ButtonVariant::Primary
        } else {
            ButtonVariant::Subtle
        };

        let left_brand = Div::row()
            .align(Align::Center)
            .gap(10.0)
            .child(
                Div::row()
                    .align(Align::Center)
                    .justify(Justify::Center)
                    .width(28.0)
                    .height(28.0)
                    .radius(7.0)
                    .bg(pal.accent_subtle)
                    .border(1.0, pal.accent_muted)
                    .child(ImageSvg::icon(
                        VectorIcon::PrismMark,
                        16.0,
                        pal.accent_primary,
                    )),
            )
            .child(
                Text::new("Prism-Desk · 自研轻量 GPU 引擎验收台")
                    .size(14.0)
                    .semibold()
                    .color(pal.text_primary),
            )
            .child(status_badge(
                "D3D11 + DWrite · 0 WebView2 Resident",
                pal.accent_primary,
                pal.accent_subtle,
                pal.accent_muted,
            ));

        let right_actions = Div::row()
            .align(Align::Center)
            .gap(8.0)
            .child(theme_capsule_toggle(
                ctx,
                WidgetId::from_label("btn_theme_toggle"),
                ACT_TOGGLE_THEME,
            ))
            .child(button(
                ctx,
                WidgetId::from_label("btn_f12_inspector"),
                ACT_TOGGLE_INSPECTOR,
                if ctx.inspector_open {
                    "F12 透视镜 [ON]"
                } else {
                    "F12 透视镜"
                },
                Some(VectorIcon::InspectorEye),
                inspector_variant,
                true,
            ))
            .child(button(
                ctx,
                WidgetId::from_label("btn_open_rich_doc"),
                ACT_OPEN_RICH_DOC,
                "打开富排版阅读窗",
                Some(VectorIcon::ExternalWindow),
                ButtonVariant::Secondary,
                true,
            ))
            .child(
                Div::new()
                    .width(1.0)
                    .height(18.0)
                    .bg(pal.border_subtle),
            )
            .child(window_control_button(
                ctx,
                WidgetId::from_label("win_min"),
                ACT_WIN_MINIMIZE,
                VectorIcon::Minimize,
                false,
            ))
            .child(window_control_button(
                ctx,
                WidgetId::from_label("win_max"),
                ACT_WIN_MAXIMIZE,
                VectorIcon::Maximize,
                false,
            ))
            .child(window_control_button(
                ctx,
                WidgetId::from_label("win_close"),
                ACT_WIN_CLOSE,
                VectorIcon::Close,
                true,
            ));

        Div::row()
            .height(46.0)
            .align(Align::Center)
            .justify(Justify::SpaceBetween)
            .padding_xy(16.0, 0.0)
            .bg(pal.bg_card)
            .border(1.0, pal.border_subtle)
            .child(left_brand)
            .child(right_actions)
    }

    fn build_left_controls(&self, ctx: &mut UiContext, pal: &ThemePalette) -> Div {
        // 卡片 1：二阶阻尼弹簧物理与野生环境门禁演练
        let spring_settled = self.demo_spring.is_settled() && !ctx.has_active_animations();
        let bar_norm = self.demo_spring.position.clamp(0.02, 1.0);

        let spring_card = surface_card(pal)
            .child(
                Div::row()
                    .align(Align::Center)
                    .justify(Justify::SpaceBetween)
                    .child(
                        Text::new("1. 二阶阻尼弹簧与门禁自愈实验")
                            .size(14.5)
                            .semibold()
                            .color(pal.text_primary),
                    )
                    .child(status_badge(
                        if spring_settled {
                            "SETTLED · 0% CPU"
                        } else {
                            "SPRING ACTIVE"
                        },
                        if spring_settled {
                            pal.status_success
                        } else {
                            pal.accent_primary
                        },
                        pal.bg_subtle,
                        pal.border_subtle,
                    )),
            )
            .child(
                Text::new("连续快速点击「注入冲量」观察瞬时速度 velocity 叠加继承；收敛后自动挂起 WaitMessage 归零 CPU。")
                    .size(12.5)
                    .color(pal.text_secondary)
                    .wrap(),
            )
            .child(
                // 弹簧物理滑轨可视化条
                Div::col()
                    .gap(5.0)
                    .child(
                        Div::row()
                            .height(14.0)
                            .radius(999.0)
                            .bg(pal.bg_subtle)
                            .border(1.0, pal.border_subtle)
                            .padding_xy(2.0, 2.0)
                            .child(
                                Div::new()
                                    .width((392.0 * bar_norm).clamp(12.0, 392.0))
                                    .height(8.0)
                                    .radius(999.0)
                                    .bg(pal.accent_primary),
                            ),
                    )
                    .child(
                        Div::row()
                            .justify(Justify::SpaceBetween)
                            .child(
                                Text::new(format!(
                                    "x = {:+6.3}   v = {:+6.2} /s",
                                    self.demo_spring.position, self.demo_spring.velocity
                                ))
                                .size(11.5)
                                .mono()
                                .color(pal.text_muted),
                            )
                            .child(
                                Text::new(format!("连点冲量计数: #{}", self.impulse_click_count))
                                    .size(11.5)
                                    .mono()
                                    .color(pal.text_muted),
                            ),
                    ),
            )
            .child(
                Div::row()
                    .gap(8.0)
                    .child(button(
                        ctx,
                        WidgetId::from_label("btn_spring_impulse"),
                        ACT_SPRING_IMPULSE,
                        "注入弹簧冲量 (连点叠加)",
                        Some(VectorIcon::Bolt),
                        ButtonVariant::Primary,
                        false,
                    ))
                    .child(button(
                        ctx,
                        WidgetId::from_label("btn_spring_reverse"),
                        ACT_SPRING_REVERSE,
                        "中途反向打断",
                        None,
                        ButtonVariant::Secondary,
                        false,
                    )),
            )
            .child(
                Div::row()
                    .align(Align::Center)
                    .justify(Justify::SpaceBetween)
                    .gap(6.0)
                    .child(button(
                        ctx,
                        WidgetId::from_label("btn_sim_device_lost"),
                        ACT_SIM_DEVICE_LOST,
                        "模拟显卡重置自愈",
                        None,
                        ButtonVariant::Subtle,
                        false,
                    ))
                    .child(button(
                        ctx,
                        WidgetId::from_label("btn_toggle_warp"),
                        ACT_TOGGLE_WARP,
                        "切换硬件 / WARP",
                        None,
                        ButtonVariant::Subtle,
                        false,
                    ))
                    .child(
                        Div::row()
                            .align(Align::Center)
                            .gap(6.0)
                            .child(
                                Text::new("Win10 圆角")
                                    .size(12.0)
                                    .color(pal.text_secondary),
                            )
                            .child(spring_switch(
                                ctx,
                                WidgetId::from_label("sw_win10_corner"),
                                ACT_TOGGLE_WIN10_CORNER,
                                ctx.win10_corner_simulation,
                            )),
                    ),
            );

        // 卡片 2：真实中文输入法 (IMM32) 光标跟随输入框
        let input_id = WidgetId::from_label("ime_demo_input");
        let default_sample = "双子星引擎 🚀✨ · 点击体验中文输入法光标跟随";
        let (char_count, has_ime_preedit) = {
            let st = ctx.text_input(input_id, default_sample);
            (st.char_len(), !st.preedit_text.is_empty())
        };

        let ime_card = surface_card(pal)
            .child(
                Div::row()
                    .align(Align::Center)
                    .justify(Justify::SpaceBetween)
                    .child(
                        Text::new("2. TextInput 原生中文输入法跟随")
                            .size(14.5)
                            .semibold()
                            .color(pal.text_primary),
                    )
                    .child(status_badge(
                        if has_ime_preedit {
                            "IME COMPOSING"
                        } else {
                            "IMM32 READY"
                        },
                        if has_ime_preedit {
                            pal.status_warning
                        } else {
                            pal.text_muted
                        },
                        pal.bg_subtle,
                        pal.border_subtle,
                    )),
            )
            .child(
                TextInput::new(input_id)
                    .default_value(default_sample)
                    .placeholder("在此输入中英文、Emoji，支持 Ctrl+A/C/V/X/Z...")
                    .height(38.0)
                    .style_colors(
                        pal.bg_canvas,
                        pal.border_default,
                        pal.border_focus,
                        pal.text_primary,
                        pal.text_disabled,
                        pal.accent_primary,
                    ),
            )
            .child(
                Div::row()
                    .align(Align::Center)
                    .justify(Justify::SpaceBetween)
                    .gap(10.0)
                    .child(
                        Text::new("候选词窗锚点: ImmSetCompositionWindow + CandidateExclude")
                            .size(11.0)
                            .color(pal.text_muted)
                            .ellipsis(),
                    )
                    .child(
                        Text::new(format!("{char_count} chars"))
                            .size(11.5)
                            .mono()
                            .color(pal.text_muted),
                    ),
            );

        // 卡片 3：局部 HTTRANSPARENT 鼠标穿透实验舱（开启后卡片内镂空直达背后桌面窗口！）
        let passthrough_viewport = if self.passthrough_enabled {
            Div::col()
                .flex_grow(1.0)
                .min_height(104.0)
                .align(Align::Center)
                .justify(Justify::Center)
                .radius(10.0)
                .border(1.5, pal.accent_primary)
                .passthrough_hole(true)
                .child(
                    Text::new("穿透已激活 · 鼠标移入此镂空框可直接操作底层桌面窗口")
                        .size(12.5)
                        .semibold()
                        .color(pal.accent_primary),
                )
        } else {
            Div::col()
                .flex_grow(1.0)
                .min_height(104.0)
                .align(Align::Center)
                .justify(Justify::Center)
                .gap(6.0)
                .padding_xy(16.0, 10.0)
                .radius(10.0)
                .bg(pal.bg_subtle)
                .border(1.0, pal.border_default)
                .child(ImageSvg::icon(
                    VectorIcon::PassthroughTarget,
                    20.0,
                    pal.text_muted,
                ))
                .child(
                    Text::new("开启右上角开关，将此区域切换为全透明镂空 + 真实鼠标穿透孔洞")
                        .size(12.5)
                        .color(pal.text_secondary)
                        .wrap(),
                )
        };

        let passthrough_card = surface_card(pal)
            .flex_grow(1.0)
            .child(
                Div::row()
                    .align(Align::Center)
                    .justify(Justify::SpaceBetween)
                    .child(
                        Div::row()
                            .align(Align::Center)
                            .gap(7.0)
                            .child(ImageSvg::icon(
                                VectorIcon::PassthroughTarget,
                                15.0,
                                pal.accent_primary,
                            ))
                            .child(
                                Text::new("3. 局部鼠标穿透实验舱 (HTTRANSPARENT)")
                                    .size(14.5)
                                    .semibold()
                                    .color(pal.text_primary),
                            ),
                    )
                    .child(spring_switch(
                        ctx,
                        WidgetId::from_label("sw_passthrough_hole"),
                        ACT_TOGGLE_PASSTHROUGH,
                        self.passthrough_enabled,
                    )),
            )
            .child(passthrough_viewport);

        Div::col()
            .width(432.0)
            .flex_shrink(0.0)
            .gap(14.0)
            .child(spring_card)
            .child(ime_card)
            .child(passthrough_card)
    }

    fn build_right_showcase(&self, ctx: &mut UiContext, pal: &ThemePalette) -> Div {
        // 右上：ShaderCanvas 实时物理阻尼波形监控仪
        let samples: Vec<(f32, f32)> = self.wave_history.iter().copied().collect();
        let p_copy = *pal;
        let canvas_el = ShaderCanvas::new(move |painter| {
            draw_damping_oscilloscope(painter, &samples, &p_copy);
        })
        .height(128.0)
        .chrome(pal.bg_code_block, pal.border_subtle, 9.0);

        let shader_card = surface_card(pal)
            .child(
                Div::row()
                    .align(Align::Center)
                    .justify(Justify::SpaceBetween)
                    .child(
                        Div::row()
                            .align(Align::Center)
                            .gap(8.0)
                            .child(
                                Text::new("ShaderCanvas · 实时物理阻尼波形监控仪")
                                    .size(14.5)
                                    .semibold()
                                    .color(pal.text_primary),
                            )
                            .child(status_badge(
                                "GPU SDF INSTANCED",
                                pal.accent_primary,
                                pal.accent_subtle,
                                pal.accent_muted,
                            )),
                    )
                    .child(
                        Div::row()
                            .align(Align::Center)
                            .gap(8.0)
                            .child(
                                Text::new("持续谐波激励")
                                    .size(12.5)
                                    .color(pal.text_secondary),
                            )
                            .child(spring_switch(
                                ctx,
                                WidgetId::from_label("sw_live_wave"),
                                ACT_TOGGLE_LIVE_WAVE,
                                self.live_harmonic_wave,
                            )),
                    ),
            )
            .child(canvas_el);

        // 右中：Stage 1 (v0.2) 实机视觉验收展区（彩色字形 + 内联多倍率抗锯齿 SVG + 原生 WIC 内存 PNG/BMP 解码）
        let stage1_card = self.build_stage1_showcase_card(pal);

        // 右下：VirtualList 100,000 行秒级丝滑日志流
        let vlist_id = WidgetId::from_label("main_100k_list");
        let current_top_row = ((ctx.virtual_list(vlist_id).scroll_spring.position / 30.0).floor()
            as usize)
            + 1;
        let pal_row = *pal;

        let virtual_list = VirtualList::new(vlist_id, TOTAL_VIRTUAL_ROWS, 30.0, move |row_idx| {
            build_virtual_log_row(row_idx, &pal_row)
        })
        .flex_grow(1.0)
        .chrome(
            pal.bg_code_block,
            pal.border_subtle,
            9.0,
            pal.border_subtle.with_alpha(0.45),
            pal.border_strong,
        );

        let vlist_card = surface_card(pal)
            .flex_grow(1.0)
            .child(
                Div::row()
                    .align(Align::Center)
                    .justify(Justify::SpaceBetween)
                    .child(
                        Div::row()
                            .align(Align::Center)
                            .gap(8.0)
                            .child(
                                Text::new("VirtualList · 100,000 行零抖动虚拟日志流")
                                    .size(14.5)
                                    .semibold()
                                    .color(pal.text_primary),
                            )
                            .child(status_badge(
                                format!("ROW #{current_top_row:06} / 100,000"),
                                pal.status_success,
                                pal.bg_subtle,
                                pal.border_subtle,
                            )),
                    )
                    .child(
                        Div::row()
                            .gap(6.0)
                            .child(button(
                                ctx,
                                WidgetId::from_label("vl_top"),
                                ACT_VLIST_TOP,
                                "首行 #1",
                                None,
                                ButtonVariant::Subtle,
                                false,
                            ))
                            .child(button(
                                ctx,
                                WidgetId::from_label("vl_mid"),
                                ACT_VLIST_MID,
                                "中段 #50,000",
                                None,
                                ButtonVariant::Subtle,
                                false,
                            ))
                            .child(button(
                                ctx,
                                WidgetId::from_label("vl_end"),
                                ACT_VLIST_END,
                                "末行 #100,000",
                                None,
                                ButtonVariant::Subtle,
                                false,
                            )),
                    ),
            )
            .child(virtual_list);

        Div::col()
            .flex_grow(1.0)
            .min_width(0.0)
            .gap(14.0)
            .child(shader_card)
            .child(stage1_card)
            .child(vlist_card)
    }

    /// Stage 1 (`v0.2`) 核心图形通路集中验收展板（严格遵循 nordic-frost / ink-night 克制高结构感基线）
    fn build_stage1_showcase_card(&self, pal: &ThemePalette) -> Div {
        // 单元 A：Segoe UI Emoji 彩色字形拆解 + 中英逐字形亚像素紧包围盒缓存
        let emoji_cell = Div::col()
            .flex_grow(1.18)
            .min_width(0.0)
            .gap(5.0)
            .padding_xy(11.0, 9.0)
            .radius(8.0)
            .bg(pal.bg_subtle)
            .border(1.0, pal.border_subtle)
            .child(
                Text::new("COLR/CPAL 彩色字形混排")
                    .size(11.2)
                    .mono()
                    .color(pal.text_muted),
            )
            .child(
                Text::new("极光算力 🚀 ✨ 🎨 🛡️ ⚡ 🎯 🧭")
                    .size(14.0)
                    .semibold()
                    .color(pal.text_primary)
                    .ellipsis(),
            )
            .child(
                Text::new("DirectWrite 逐字形紧包围盒 (<5% Atlas)")
                    .size(11.3)
                    .color(pal.text_secondary)
                    .ellipsis(),
            );

        // 单元 B：内联多色 SVG 徽标 + 多倍率（16/24/32px）主题跟随抗锯齿矢量图标
        let svg_cell = Div::col()
            .flex_grow(0.96)
            .min_width(0.0)
            .gap(6.0)
            .padding_xy(11.0, 9.0)
            .radius(8.0)
            .bg(pal.bg_subtle)
            .border(1.0, pal.border_subtle)
            .child(
                Text::new("Analytic AA 内联多倍率 SVG")
                    .size(11.2)
                    .mono()
                    .color(pal.text_muted),
            )
            .child(
                Div::row()
                    .align(Align::Center)
                    .gap(8.0)
                    .child(ImageSvg::svg(SVG_STAGE1_PRISM_BADGE, 34.0))
                    .child(
                        Div::new()
                            .width(1.0)
                            .height(22.0)
                            .bg(pal.border_default),
                    )
                    .child(ImageSvg::svg_tinted(
                        SVG_STAGE1_COMPASS,
                        16.0,
                        pal.text_secondary,
                    ))
                    .child(ImageSvg::svg_tinted(
                        SVG_STAGE1_COMPASS,
                        24.0,
                        pal.accent_primary,
                    ))
                    .child(ImageSvg::svg_tinted(
                        SVG_STAGE1_COMPASS,
                        32.0,
                        pal.status_success,
                    )),
            );

        // 单元 C：内嵌合法 RFC-2083 PNG + 32bpp BMP 内存字节经原生 Win32 WIC 解码缩放微缩图样
        let wic_cell = Div::col()
            .flex_grow(0.96)
            .min_width(0.0)
            .gap(6.0)
            .padding_xy(11.0, 9.0)
            .radius(8.0)
            .bg(pal.bg_subtle)
            .border(1.0, pal.border_subtle)
            .child(
                Text::new("Win32 WIC 原生 PNG / BMP")
                    .size(11.2)
                    .mono()
                    .color(pal.text_muted),
            )
            .child(
                Div::row()
                    .align(Align::Center)
                    .gap(8.0)
                    .child(ImageSvg::image_bytes(self.wic_demo_png.clone(), 52.0, 34.0))
                    .child(ImageSvg::image_bytes(self.wic_demo_bmp.clone(), 34.0, 34.0))
                    .child(
                        Div::col()
                            .gap(2.0)
                            .child(
                                Text::new("PNG + BMP")
                                    .size(11.5)
                                    .semibold()
                                    .color(pal.text_primary),
                            )
                            .child(
                                Text::new("32bppPRGBA")
                                    .size(10.5)
                                    .mono()
                                    .color(pal.text_secondary),
                            ),
                    ),
            );

        surface_card(pal)
            .padding_xy(18.0, 14.0)
            .gap(10.0)
            .child(
                Div::row()
                    .align(Align::Center)
                    .justify(Justify::SpaceBetween)
                    .child(
                        Div::row()
                            .align(Align::Center)
                            .gap(8.0)
                            .child(
                                Text::new("Stage 1 (v0.2) · 彩色字形、内联 SVG 与原生 WIC 管线")
                                    .size(14.5)
                                    .semibold()
                                    .color(pal.text_primary),
                            )
                            .child(status_badge(
                                "SHARED ATLAS · 0 3RD-PARTY DLL",
                                pal.accent_primary,
                                pal.accent_subtle,
                                pal.accent_muted,
                            )),
                    )
                    .child(
                        Text::new("HLSL Mode 0/1/2")
                            .size(11.5)
                            .mono()
                            .color(pal.text_muted),
                    ),
            )
            .child(
                Div::row()
                    .gap(10.0)
                    .child(emoji_cell)
                    .child(svg_cell)
                    .child(wic_cell),
            )
    }

    fn build_status_bar(
        &self,
        pal: &ThemePalette,
        metrics: &EngineFrameMetrics,
        active_rich: usize,
        reaped_rich: u32,
    ) -> Div {
        let left_metrics = Div::row()
            .align(Align::Center)
            .gap(14.0)
            .child(
                Text::new(format!("DrawCalls: {} (<=4 SLA)", metrics.draw_calls))
                    .size(11.8)
                    .mono()
                    .color(pal.status_success),
            )
            .child(
                Text::new(format!(
                    "Atlas: {:>4.2}% ({} entries)",
                    metrics.atlas_occupancy_pct, metrics.atlas_entries
                ))
                .size(11.8)
                .mono()
                .color(pal.accent_primary),
            )
            .child(
                Text::new(format!(
                    "Build: {:>4.2} ms",
                    metrics.frame_build_ms
                ))
                .size(11.8)
                .mono()
                .color(pal.text_secondary),
            )
            .child(
                Text::new(format!(
                    "Scale: {:.2}x ({} DPI)",
                    metrics.scale_factor.0,
                    metrics.scale_factor.dpi()
                ))
                .size(11.8)
                .mono()
                .color(pal.text_secondary),
            );

        let right_metrics = Div::row()
            .align(Align::Center)
            .gap(16.0)
            .child(
                Text::new(format!(
                    "{} (Active: {} · Reaped: {})",
                    self.wv2_status_label, active_rich, reaped_rich
                ))
                .size(11.5)
                .mono()
                .color(pal.text_muted),
            )
            .child(
                Text::new(format!("Backend: {}", metrics.backend_label))
                    .size(11.8)
                    .mono()
                    .color(pal.accent_primary),
            );

        Div::row()
            .height(30.0)
            .align(Align::Center)
            .justify(Justify::SpaceBetween)
            .padding_xy(18.0, 0.0)
            .bg(pal.bg_card)
            .border(1.0, pal.border_subtle)
            .child(left_metrics)
            .child(right_metrics)
    }
}

/// GPU ShaderCanvas 实时绘制二阶阻尼谐振波形、理论衰减包络与速度相轨迹（全合批 0 额外 DrawCall）
fn draw_damping_oscilloscope(
    painter: &mut CanvasPainter<'_>,
    samples: &[(f32, f32)],
    pal: &ThemePalette,
) {
    let w = painter.bounds_logical.width.0.max(40.0);
    let h = painter.bounds_logical.height.0.max(40.0);
    let pad_l = 14.0f32;
    let pad_r = 14.0f32;
    let plot_w = (w - pad_l - pad_r).max(20.0);
    let mid_y = h * 0.52;
    let amp = h * 0.34;

    // 1. 水平参考网格线（平衡基线 + 上下包络边界）
    let grid_col = pal.border_default.with_alpha(0.55);
    for &factor in &[-1.0f32, -0.5, 0.0, 0.5, 1.0] {
        let y = mid_y + factor * amp;
        let thick = if factor.abs() < 0.01 { 1.2 } else { 0.8 };
        painter.draw_line(
            Point::new(LogicalPx(pad_l), LogicalPx(y)),
            Point::new(LogicalPx(w - pad_r), LogicalPx(y)),
            thick,
            grid_col,
        );
    }

    // 2. 右下角频谱能量柱（根据最近弹簧幅值与速度动态起伏）
    let bar_count = 16usize;
    let bar_area_w = 118.0f32;
    let bar_start_x = (w - pad_r - bar_area_w).max(pad_l);
    let latest = samples.last().copied().unwrap_or((0.5, 0.0));
    for b in 0..bar_count {
        let phase = (b as f32) * 0.42 + latest.0 * 4.5;
        let energy =
            (0.18 + 0.55 * (-0.14 * (b as f32)).exp() * (1.0 + latest.1.abs() * 1.8) * phase.sin().abs())
                .clamp(0.08, 0.92);
        let bh = energy * (h * 0.42);
        let bx = bar_start_x + (b as f32) * 7.2;
        painter.fill_rounded_rect(
            Rect::<LogicalPx>::from_xywh(bx, h - 10.0 - bh, 4.5, bh),
            2.0,
            pal.accent_primary.with_alpha(0.32),
            pal.accent_primary.with_alpha(0.08),
        );
    }

    if samples.len() < 2 {
        return;
    }

    // 3. 速度相移副波 v(t)（柔和琥珀/次级色细曲线）
    let n = samples.len();
    let vel_col = pal.status_warning.with_alpha(0.68);
    for i in 0..(n - 1) {
        let x0 = pad_l + (i as f32 / (n - 1) as f32) * plot_w;
        let x1 = pad_l + ((i + 1) as f32 / (n - 1) as f32) * plot_w;
        let y0 = (mid_y - samples[i].1.clamp(-1.1, 1.1) * amp).clamp(8.0, h - 8.0);
        let y1 = (mid_y - samples[i + 1].1.clamp(-1.1, 1.1) * amp).clamp(8.0, h - 8.0);
        painter.draw_line(
            Point::new(LogicalPx(x0), LogicalPx(y0)),
            Point::new(LogicalPx(x1), LogicalPx(y1)),
            1.35,
            vel_col,
        );
    }

    // 4. 主弹簧位移轨迹 x(t)（高辨识度抗锯齿主曲线）
    for i in 0..(n - 1) {
        let x0 = pad_l + (i as f32 / (n - 1) as f32) * plot_w;
        let x1 = pad_l + ((i + 1) as f32 / (n - 1) as f32) * plot_w;
        let norm0 = (samples[i].0 - 0.5) * 1.45;
        let norm1 = (samples[i + 1].0 - 0.5) * 1.45;
        let y0 = (mid_y - norm0.clamp(-1.15, 1.15) * amp).clamp(8.0, h - 8.0);
        let y1 = (mid_y - norm1.clamp(-1.15, 1.15) * amp).clamp(8.0, h - 8.0);
        painter.draw_line(
            Point::new(LogicalPx(x0), LogicalPx(y0)),
            Point::new(LogicalPx(x1), LogicalPx(y1)),
            2.3,
            pal.accent_primary,
        );
    }

    painter.draw_mono_label(
        Point::new(LogicalPx(14.0), LogicalPx(10.0)),
        "m*x'' + c*x' + k*(x - x_target) = 0   |   Primary: Displacement x(t)   Secondary: Velocity v(t)",
        11.2,
        pal.text_muted,
    );
}

/// 100,000 行虚拟滚动单行构建器（仅在当前视口可见时按需调用，零全量分配）
fn build_virtual_log_row(row_idx: usize, pal: &ThemePalette) -> Element {
    let n = row_idx + 1;
    let (tag, tag_col, msg) = match row_idx % 6 {
        0 => (
            "[D3D11-BATCH]",
            pal.accent_primary,
            "Instanced SDF + Glyph Atlas merged into 2 DrawCalls · Linear Premultiplied Alpha",
        ),
        1 => (
            "[DWRITE-EMOJI]",
            pal.status_success,
            "DirectWrite per-glyph bbox + Segoe UI Emoji COLR/CPAL layers 🚀✨ · Atlas < 2.0%",
        ),
        2 => (
            "[WIC-SVG-GPU ]",
            pal.status_warning,
            "Native IWICImagingFactory PRGBA + Analytic AA SVG merged into single Atlas pass",
        ),
        3 => (
            "[SPRING-ODE ]",
            pal.accent_primary,
            "2nd-order damped oscillator converged -> WaitMessage kernel sleep (0.00% idle CPU)",
        ),
        4 => (
            "[TAFFY-FLEX ]",
            pal.status_success,
            "LogicalPx layout solved in 0.14 ms -> snapped to PhysicalPx non-integer DPI grid",
        ),
        _ => (
            "[WV2-ESCAPE ]",
            pal.text_muted,
            "Ephemeral rich-document host decoupled · 0.0 MB resident WebView overhead in GPU core",
        ),
    };

    let sec = (row_idx / 120) % 60;
    let ms = (row_idx * 7) % 1000;
    let stripe_bg = if row_idx % 2 == 1 {
        pal.bg_subtle.with_alpha(0.38)
    } else {
        Color::TRANSPARENT
    };

    Div::row()
        .height(30.0)
        .align(Align::Center)
        .padding_xy(12.0, 0.0)
        .gap(12.0)
        .bg(stripe_bg)
        .child(
            Text::new(format!("#{n:06}"))
                .size(12.0)
                .mono()
                .color(pal.text_muted),
        )
        .child(
            Text::new(format!("12:04:{sec:02}.{ms:03}"))
                .size(11.8)
                .mono()
                .color(pal.text_disabled),
        )
        .child(Text::new(tag).size(12.0).mono().color(tag_col))
        .child(
            Text::new(msg)
                .size(12.5)
                .color(pal.text_secondary)
                .ellipsis(),
        )
        .into()
}

fn resolve_rich_doc_asset_path() -> PathBuf {
    let rel = PathBuf::from("assets").join("rich_doc_demo.html");
    if rel.is_file() {
        return rel;
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for anc in [
                dir.join("assets").join("rich_doc_demo.html"),
                dir.join("..")
                    .join("..")
                    .join("assets")
                    .join("rich_doc_demo.html"),
            ] {
                if anc.is_file() {
                    return anc;
                }
            }
        }
    }
    rel
}

/// 生成合法的 RFC-2083 标准 RGBA8 PNG 内存字节流（96x60 北欧冰川山脊微缩画，供原生 Win32 WIC 解码与三次插值缩放验收）
fn build_embedded_nordic_png() -> Vec<u8> {
    const W: u32 = 96;
    const H: u32 = 60;

    fn crc32_ieee(bytes: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFFu32;
        for &b in bytes {
            crc ^= b as u32;
            for _ in 0..8 {
                crc = if (crc & 1) != 0 {
                    (crc >> 1) ^ 0xEDB8_8320
                } else {
                    crc >> 1
                };
            }
        }
        !crc
    }

    fn write_png_chunk(out: &mut Vec<u8>, tag: &[u8; 4], payload: &[u8]) {
        out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
        let crc_start = out.len();
        out.extend_from_slice(tag);
        out.extend_from_slice(payload);
        let crc = crc32_ieee(&out[crc_start..]);
        out.extend_from_slice(&crc.to_be_bytes());
    }

    let mut raw_scanlines = Vec::with_capacity((H * (1 + W * 4)) as usize);
    for y in 0..H {
        raw_scanlines.push(0u8); // Filter: None
        let yf = y as f32 / (H - 1) as f32;
        for x in 0..W {
            let xf = x as f32 / (W - 1) as f32;

            // 圆角抗锯齿透明外框（检验 WIC 32bppPRGBA 半透明边缘叠加白卡零黑边！）
            let rx = 7.0f32;
            let qx = ((x as f32 + 0.5) - W as f32 * 0.5).abs() - (W as f32 * 0.5 - rx);
            let qy = ((y as f32 + 0.5) - H as f32 * 0.5).abs() - (H as f32 * 0.5 - rx);
            let dist = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - rx;
            let mask_a = (0.5 - dist).clamp(0.0, 1.0);

            // 天空冷雾渐变 (#E0F2FE -> #BAE6FD)
            let mut r = 224.0 + (186.0 - 224.0) * yf;
            let mut g = 242.0 + (230.0 - 242.0) * yf;
            let mut b = 254.0 + (253.0 - 254.0) * yf;

            // 暖阳圆盘
            let sun_d = ((x as f32 - 70.0).hypot(y as f32 - 17.0)) - 8.5;
            let sun_cov = (0.6 - sun_d).clamp(0.0, 1.0);
            r = r + (251.0 - r) * sun_cov;
            g = g + (191.0 - g) * sun_cov;
            b = b + (36.0 - b) * sun_cov;

            // 远景冰川山脊 (#0284C7)
            let ridge_far = 36.0 - 13.0 * (1.0 - ((xf - 0.34) * 3.1).abs()).max(0.0);
            let far_cov = ((y as f32 - ridge_far) * 0.9).clamp(0.0, 1.0);
            r = r + (2.0 - r) * far_cov;
            g = g + (132.0 - g) * far_cov;
            b = b + (199.0 - b) * far_cov;

            // 近景深岩山峰 (#1E293B)
            let ridge_near = 43.0 - 15.0 * (1.0 - ((xf - 0.66) * 2.9).abs()).max(0.0);
            let near_cov = ((y as f32 - ridge_near) * 0.95).clamp(0.0, 1.0);
            r = r + (30.0 - r) * near_cov;
            g = g + (41.0 - g) * near_cov;
            b = b + (59.0 - b) * near_cov;

            // 1px 内描边
            let border_cov = (1.1 - dist.abs()).clamp(0.0, 1.0) * 0.38;
            r = r + (2.0 - r) * border_cov;
            g = g + (132.0 - g) * border_cov;
            b = b + (199.0 - b) * border_cov;

            raw_scanlines.extend_from_slice(&[
                r.round().clamp(0.0, 255.0) as u8,
                g.round().clamp(0.0, 255.0) as u8,
                b.round().clamp(0.0, 255.0) as u8,
                (mask_a * 255.0).round().clamp(0.0, 255.0) as u8,
            ]);
        }
    }

    // Adler-32 校验和
    let mut s1 = 1u32;
    let mut s2 = 0u32;
    for &byte in &raw_scanlines {
        s1 = (s1 + byte as u32) % 65_521;
        s2 = (s2 + s1) % 65_521;
    }
    let adler32 = (s2 << 16) | s1;

    // 单块非压缩 Zlib 流（raw_scanlines 长度 23,100 <= 65,535）
    let block_len = raw_scanlines.len() as u16;
    let mut zlib = Vec::with_capacity(raw_scanlines.len() + 11);
    zlib.extend_from_slice(&[0x78, 0x01, 0x01]);
    zlib.extend_from_slice(&block_len.to_le_bytes());
    zlib.extend_from_slice(&(!block_len).to_le_bytes());
    zlib.extend_from_slice(&raw_scanlines);
    zlib.extend_from_slice(&adler32.to_be_bytes());

    let mut png = Vec::with_capacity(zlib.len() + 64);
    png.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);

    let mut ihdr = [0u8; 13];
    ihdr[0..4].copy_from_slice(&W.to_be_bytes());
    ihdr[4..8].copy_from_slice(&H.to_be_bytes());
    ihdr[8] = 8; // 8-bit
    ihdr[9] = 6; // RGBA
    write_png_chunk(&mut png, b"IHDR", &ihdr);
    write_png_chunk(&mut png, b"IDAT", &zlib);
    write_png_chunk(&mut png, b"IEND", &[]);
    png
}

/// 生成合法的 32-bit BGRA BMP 内存字节流（36x36 同心冰川几何图样，供原生 WIC BMP 解码器验收）
fn build_embedded_glacier_bmp() -> Vec<u8> {
    const S: i32 = 36;
    let pixel_bytes = (S * S * 4) as u32;
    let file_size = 54u32 + pixel_bytes;
    let mut bmp = Vec::with_capacity(file_size as usize);

    // BITMAPFILEHEADER (14 bytes)
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&file_size.to_le_bytes());
    bmp.extend_from_slice(&0u32.to_le_bytes());
    bmp.extend_from_slice(&54u32.to_le_bytes());

    // BITMAPINFOHEADER (40 bytes, negative height = top-down)
    bmp.extend_from_slice(&40u32.to_le_bytes());
    bmp.extend_from_slice(&S.to_le_bytes());
    bmp.extend_from_slice(&(-S).to_le_bytes());
    bmp.extend_from_slice(&1u16.to_le_bytes());
    bmp.extend_from_slice(&32u16.to_le_bytes());
    bmp.extend_from_slice(&0u32.to_le_bytes());
    bmp.extend_from_slice(&pixel_bytes.to_le_bytes());
    bmp.extend_from_slice(&2835i32.to_le_bytes());
    bmp.extend_from_slice(&2835i32.to_le_bytes());
    bmp.extend_from_slice(&0u32.to_le_bytes());
    bmp.extend_from_slice(&0u32.to_le_bytes());

    let c = S as f32 * 0.5;
    for y in 0..S {
        for x in 0..S {
            let dx = (x as f32 + 0.5) - c;
            let dy = (y as f32 + 0.5) - c;
            let d = dx.hypot(dy);
            let outer_a = (16.8 - d).clamp(0.0, 1.0);
            let ring = (1.0 - ((d - 11.2).abs() - 1.5).max(0.0)).clamp(0.0, 1.0);
            let core = (5.4 - d).clamp(0.0, 1.0);

            let mut r = 224.0;
            let mut g = 242.0;
            let mut b = 254.0;

            r += (2.0 - r) * ring;
            g += (132.0 - g) * ring;
            b += (199.0 - b) * ring;

            r += (16.0 - r) * core;
            g += (185.0 - g) * core;
            b += (129.0 - b) * core;

            bmp.extend_from_slice(&[
                b.round().clamp(0.0, 255.0) as u8,
                g.round().clamp(0.0, 255.0) as u8,
                r.round().clamp(0.0, 255.0) as u8,
                (outer_a * 255.0).round().clamp(0.0, 255.0) as u8,
            ]);
        }
    }
    bmp
}

/// 命令行离屏快照模式：`prism-mvp.exe --headless-png <out.png> [--dark]`
fn try_run_headless_cli() -> Option<Result<(), String>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let pos = args.iter().position(|a| a == "--headless-png")?;
    let out_path = PathBuf::from(
        args.get(pos + 1)
            .filter(|s| !s.starts_with("--"))
            .cloned()
            .unwrap_or_else(|| "headless_mvp.png".into()),
    );
    let dark = args.iter().any(|a| a == "--dark");
    let force_warp = std::env::var("PRISM_FORCE_WARP")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);

    let mut app = PrismWorkbenchApp::new();
    let mut ctx = UiContext::new(if dark {
        prism_core::ThemeId::InkNight
    } else {
        prism_core::ThemeId::NordicFrost
    });
    if args.iter().any(|a| a == "--inspector") {
        ctx.inspector_open = true;
    }
    if args.iter().any(|a| a == "--passthrough") {
        app.passthrough_enabled = true;
    }
    let metrics = EngineFrameMetrics::default();
    let root = app.view(&mut ctx, &metrics);
    Some(render_element_headless_png(
        &root,
        &mut ctx,
        1240,
        800,
        ScaleFactor::new(1.0),
        force_warp,
        &out_path,
    ))
}

fn main() {
    prism_core::install_crash_hook();

    if let Some(res) = try_run_headless_cli() {
        if res.is_err() {
            std::process::exit(1);
        }
        return;
    }

    let config = WindowConfig {
        title: "Prism-Desk · 自研轻量 GPU 桌面引擎验收台".to_string(),
        logical_width: 1240.0,
        logical_height: 800.0,
        min_logical_width: 960.0,
        min_logical_height: 620.0,
        dark_mode: false,
    };

    if run_app(config, PrismWorkbenchApp::new()).is_err() {
        std::process::exit(1);
    }
}
