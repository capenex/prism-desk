#![windows_subsystem = "windows"]

//! Prism-Desk Standalone Starter Template (`--headless-png <path> [--dark]`)

use prism_desk::prelude::*;
use std::path::PathBuf;

const ACT_WIN_MIN: u32 = 1;
const ACT_WIN_MAX: u32 = 2;
const ACT_WIN_CLOSE: u32 = 3;
const ACT_TOGGLE_THEME: u32 = 10;
const ACT_COUNT_DEC: u32 = 20;
const ACT_COUNT_INC: u32 = 21;
const ACT_COUNT_RESET: u32 = 22;
const ACT_TOGGLE_FLOW: u32 = 30;

struct StarterApp {
    counter: i32,
    shader_flow: bool,
    phase_secs: f32,
}

impl StarterApp {
    fn new() -> Self {
        Self { counter: 42, shader_flow: false, phase_secs: 1.45 }
    }

    fn build_titlebar(&self, ctx: &mut UiContext, pal: &ThemePalette) -> Div {
        let brand = row()
            .align(Align::Center).gap(10.0)
            .child(
                row().center().width(28.0).height(28.0).radius(7.0)
                    .bg(pal.accent_subtle).border(1.0, pal.accent_muted)
                    .child(ImageSvg::icon(VectorIcon::PrismMark, 16.0, pal.accent_primary)),
            )
            .child(Text::new("Prism Starter").size(14.0).semibold().color(pal.text_primary))
            .child(status_badge("Pure GPU · D3D11 + DWrite", pal.accent_primary, pal.accent_subtle, pal.accent_muted));

        let controls = row()
            .align(Align::Center).gap(8.0)
            .child(theme_capsule_toggle(ctx, WidgetId::from_label("starter_theme_toggle"), ACT_TOGGLE_THEME))
            .child(Div::new().width(1.0).height(18.0).bg(pal.border_subtle))
            .child(window_control_button(ctx, WidgetId::from_label("starter_win_min"), ACT_WIN_MIN, VectorIcon::Minimize, false))
            .child(window_control_button(ctx, WidgetId::from_label("starter_win_max"), ACT_WIN_MAX, VectorIcon::Maximize, false))
            .child(window_control_button(ctx, WidgetId::from_label("starter_win_close"), ACT_WIN_CLOSE, VectorIcon::Close, true));

        row()
            .height(46.0).align(Align::Center).justify(Justify::SpaceBetween)
            .padding_xy(16.0, 0.0).bg(pal.bg_card).border(1.0, pal.border_subtle)
            .child(brand).child(controls)
    }

    fn build_left_card(&self, ctx: &mut UiContext, pal: &ThemePalette) -> Div {
        let counter_panel = row()
            .align(Align::Center).justify(Justify::SpaceBetween)
            .padding_all(16.0).radius(10.0).bg(pal.bg_subtle).border(1.0, pal.border_subtle)
            .child(
                col().gap(4.0)
                    .child(Text::new("二阶弹簧交互计数").size(12.0).semibold().color(pal.text_secondary))
                    .child(Text::new(format!("{}", self.counter)).size(30.0).bold().mono().color(pal.text_primary)),
            )
            .child(
                row().align(Align::Center).gap(8.0)
                    .child(button(ctx, WidgetId::from_label("btn_count_dec"), ACT_COUNT_DEC, "− 1", None, ButtonVariant::Secondary, false))
                    .child(button(ctx, WidgetId::from_label("btn_count_inc"), ACT_COUNT_INC, "+ 1", None, ButtonVariant::Primary, false))
                    .child(button(ctx, WidgetId::from_label("btn_count_reset"), ACT_COUNT_RESET, "重置", None, ButtonVariant::Subtle, false)),
            );

        let switch_panel = row()
            .align(Align::Center).justify(Justify::SpaceBetween).gap(14.0)
            .padding_xy(16.0, 14.0).radius(10.0).bg(pal.bg_subtle).border(1.0, pal.border_subtle)
            .child(
                col().flex_grow(1.0).min_width(0.0).gap(3.0)
                    .child(Text::new("全息材质实时流动 (VSync)").size(13.5).semibold().color(pal.text_primary))
                    .child(Text::new("开启后锁步推进着色器相位，关闭立即恢复 0.0% Idle CPU").size(12.0).wrap().color(pal.text_secondary)),
            )
            .child(spring_switch(ctx, WidgetId::from_label("sw_shader_flow"), ACT_TOGGLE_FLOW, self.shader_flow));

        let badge_row = row().align(Align::Center).gap(8.0)
            .child(status_badge("0 Third-Party DLL", pal.status_success, pal.status_success.with_alpha(0.12), pal.status_success.with_alpha(0.35)))
            .child(status_badge("PerMonitorV2 DPI", pal.accent_primary, pal.accent_subtle, pal.accent_muted))
            .child(status_badge("Taffy Flexbox", pal.text_secondary, pal.bg_subtle, pal.border_default));

        surface_card(pal)
            .flex_grow(1.0).min_width(0.0).padding_all(24.0).gap(16.0)
            .child(
                col().gap(6.0)
                    .child(Text::new("STARTER WORKBENCH").size(11.0).bold().mono().color(pal.accent_primary))
                    .child(Text::new("显式原语与轻量 GPU 桌面起点").size(20.0).bold().color(pal.text_primary))
                    .child(Text::new("无需浏览器内核或隐式状态魔法：使用 Prism-Desk 统一门面构建高结构感、低内存且零外部依赖的原生 Windows 桌面应用。").size(13.0).wrap().color(pal.text_secondary)),
            )
            .child(divider(pal.border_subtle, false))
            .child(counter_panel)
            .child(switch_panel)
            .child(spacer())
            .child(badge_row)
    }

    fn build_right_column(&self, ctx: &mut UiContext, pal: &ThemePalette) -> Div {
        let boost = if self.shader_flow { 0.85 } else { 0.32 };
        let holo = MaterialAttachment::new(MaterialId::DEMO_HOLO)
            .uniform0([0.009, 0.016, 0.038, 0.98])
            .uniform1([1.0, 0.64, boost, 1.7]);
        let holo_chip = MaterialAttachment::new(MaterialId::DEMO_HOLO)
            .uniform0([0.005, 0.011, 0.026, 0.94])
            .uniform1([0.8, 0.36, 0.15, 1.1]);
        let holo_btn_id = WidgetId::from_label("btn_holo_flow");
        let btn_hovered = ctx.hovered_widget == Some(holo_btn_id);
        let holo_btn = MaterialAttachment::new(MaterialId::DEMO_HOLO)
            .uniform0([0.012, 0.072, 0.135, 0.98])
            .uniform1([1.2, 0.78, if btn_hovered { 0.95 } else { 0.50 }, 1.3]);

        let text_hi = Color::from_rgba8(244, 249, 255, 255);
        let text_mid = Color::from_rgba8(196, 214, 240, 255);
        let text_dim = Color::from_rgba8(142, 170, 208, 255);

        let spec_chip = |k: &str, v: &str| {
            col().flex_grow(1.0).padding_xy(12.0, 10.0).gap(3.0).radius(9.0).material(holo_chip)
                .child(Text::new(k).size(10.5).mono().color(text_dim))
                .child(Text::new(v).size(12.5).semibold().mono().color(text_hi))
        };

        let holo_card = col()
            .flex_grow(1.0).padding_all(24.0).gap(14.0).radius(14.0).material(holo)
            .child(
                row().align(Align::Center).justify(Justify::SpaceBetween)
                    .child(Div::row().align(Align::Center).height(24.0).padding_xy(10.0, 0.0).radius(999.0).material(holo_btn)
                        .child(Text::new("HLSL CARTRIDGE").size(10.5).bold().mono().color(Color::from_rgba8(224, 248, 255, 255))))
                    .child(Div::row().align(Align::Center).height(24.0).padding_xy(10.0, 0.0).radius(999.0).material(holo_chip)
                        .child(Text::new(if self.shader_flow { "FLOW ACTIVE" } else { "STATIC · 0% CPU" }).size(10.5).mono().color(text_hi))),
            )
            .child(
                col().gap(7.0)
                    .child(Text::new("demo_holo · 可插拔全息箔材质").size(18.5).bold().color(text_hi))
                    .child(Text::new("一行 Div::material(...) 挂载独立 HLSL 像素着色器，自动继承圆角 SDF 抗锯齿、裁剪矩形与 64B Uniforms。").size(12.5).wrap().color(text_mid)),
            )
            .child(row().gap(10.0).child(spec_chip("SHADER PROFILE", "ps_4_0 · DXBC")).child(spec_chip("USER UNIFORMS", "64B (4 × float4)")))
            .child(spacer())
            .child(
                row().align(Align::Center).justify(Justify::SpaceBetween)
                    .child(
                        row().align(Align::Center).justify(Justify::Center).height(34.0).padding_xy(16.0, 0.0).radius(8.0)
                            .material(holo_btn).on_click(holo_btn_id, ACT_TOGGLE_FLOW)
                            .child(Text::new(if self.shader_flow { "❚❚  暂停材质流动" } else { "▶  启动材质流动" }).size(13.0).semibold().color(text_hi)),
                    )
                    .child(Text::new(format!("phase = {:.2}s", self.phase_secs)).size(11.5).mono().color(text_mid)),
            );

        let tip_card = surface_card(pal)
            .padding_xy(18.0, 14.0).gap(5.0)
            .child(Text::new("开发期热重载 · 发布期零外部依赖").size(13.0).semibold().color(pal.text_primary))
            .child(Text::new("Debug 下配置 PRISM_SHADER_HOT_RELOAD=1 可实时编辑 HLSL；Release 离线预编译字节码，零 d3dcompiler_47.dll。").size(12.0).wrap().color(pal.text_secondary));

        col().width(430.0).flex_shrink(0.0).gap(14.0).child(holo_card).child(tip_card)
    }

    fn build_status_bar(&self, ctx: &UiContext, pal: &ThemePalette, metrics: &EngineFrameMetrics) -> Div {
        let left_info = format!(
            "{}  ·  DrawCalls: {}  ·  DPI: {:.2}x  ·  {:.0}×{:.0}",
            metrics.backend_label, metrics.draw_calls, metrics.scale_factor.0,
            metrics.viewport_logical.width.0, metrics.viewport_logical.height.0,
        );
        let right_info = format!(
            "{}  ·  Theme: {}",
            if self.shader_flow { "VSync Animating" } else { "0.0% Idle CPU" },
            ctx.active_theme_id.slug(),
        );
        row()
            .height(32.0).align(Align::Center).justify(Justify::SpaceBetween)
            .padding_xy(18.0, 0.0).bg(pal.bg_card).border(1.0, pal.border_subtle)
            .child(Text::new(left_info).size(11.5).mono().color(pal.text_secondary))
            .child(Text::new(right_info).size(11.5).mono().color(pal.text_muted))
    }
}

impl PrismApplication for StarterApp {
    fn on_actions(&mut self, actions: &[DispatchedAction], ctx: &mut UiContext, sink: &mut AppCommandSink) {
        for act in actions {
            match act.action_tag {
                ACT_WIN_MIN => sink.window_commands.push(WindowCommand::Minimize),
                ACT_WIN_MAX => sink.window_commands.push(WindowCommand::ToggleMaximize),
                ACT_WIN_CLOSE => sink.window_commands.push(WindowCommand::Close),
                ACT_TOGGLE_THEME => {
                    let next = ctx.active_theme_id.toggle();
                    ctx.set_theme(next);
                }
                ACT_COUNT_DEC => self.counter = self.counter.saturating_sub(1),
                ACT_COUNT_INC => self.counter = self.counter.saturating_add(1),
                ACT_COUNT_RESET => self.counter = 0,
                ACT_TOGGLE_FLOW => self.shader_flow = !self.shader_flow,
                _ => {}
            }
        }
    }

    fn on_tick(&mut self, dt_secs: f32, _ctx: &mut UiContext, _sink: &mut AppCommandSink) {
        if self.shader_flow {
            self.phase_secs = (self.phase_secs + dt_secs) % 3600.0;
        }
    }

    fn fluid_params(&self, _ctx: &UiContext) -> (f32, f32) {
        (self.phase_secs, if self.shader_flow { 1.0 } else { 0.35 })
    }

    fn needs_animation_frame(&self) -> bool {
        self.shader_flow
    }

    fn view(&mut self, ctx: &mut UiContext, metrics: &EngineFrameMetrics) -> Element {
        let pal = ctx.palette();
        col()
            .width_full().height_full().bg(pal.bg_canvas).border(1.0, pal.border_default)
            .child(self.build_titlebar(ctx, &pal))
            .child(
                row().flex_grow(1.0).padding_xy(22.0, 20.0).gap(18.0)
                    .child(self.build_left_card(ctx, &pal))
                    .child(self.build_right_column(ctx, &pal)),
            )
            .child(self.build_status_bar(ctx, &pal, metrics))
            .into()
    }
}

fn try_run_headless_cli() -> Option<Result<(), String>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let pos = args.iter().position(|a| a == "--headless-png")?;
    let out_path = PathBuf::from(
        args.get(pos + 1).filter(|s| !s.starts_with("--")).cloned()
            .unwrap_or_else(|| "starter_preview.png".into()),
    );
    let dark = args.iter().any(|a| a == "--dark");
    let force_warp = std::env::var("PRISM_FORCE_WARP")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true")).unwrap_or(false);

    let mut app = StarterApp::new();
    let mut ctx = UiContext::new(if dark { ThemeId::InkNight } else { ThemeId::NordicFrost });
    ctx.pointer_pos = Some(Point::new(LogicalPx(810.0), LogicalPx(220.0)));

    let metrics = EngineFrameMetrics {
        viewport_logical: Size::new(LogicalPx(1080.0), LogicalPx(680.0)),
        draw_calls: 3,
        ..Default::default()
    };

    let root = app.view(&mut ctx, &metrics);
    Some(render_element_headless_png(&root, &mut ctx, 1080, 680, ScaleFactor::new(1.0), force_warp, &out_path))
}

fn main() {
    prism_desk::core::install_crash_hook();
    if let Some(res) = try_run_headless_cli() {
        if res.is_err() {
            std::process::exit(1);
        }
        return;
    }

    let config = WindowConfig {
        title: "Prism Starter".to_string(),
        logical_width: 1080.0,
        logical_height: 680.0,
        min_logical_width: 860.0,
        min_logical_height: 540.0,
        dark_mode: false,
    };
    if run_app(config, StarterApp::new()).is_err() {
        std::process::exit(1);
    }
}
