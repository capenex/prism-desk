#![windows_subsystem = "windows"]

//! Prism Spotlight — Raycast 极简液态琉璃 Windows 启动器（微光夜璃 × 纯 GPU 零外部依赖）

mod math_eval;
mod providers;
mod state;
mod ui_preview;
mod ui_view;

use crate::state::SpotlightState;
use crate::ui_view::{build_main_view, build_overlays};
use prism_core::{
    render_app_headless_png, run_app, AppCommandSink, AppEvent, ClickPulseSpec, DispatchedAction,
    Element, EngineFrameMetrics, PrismApplication, SceneBackdrop, ThemeTransitionSpec, UiContext,
    WakeHandle, WindowConfig,
};
use prism_math::ScaleFactor;
use std::path::PathBuf;

const WINDOW_W: f32 = 740.0;
const WINDOW_H: f32 = 490.0;

struct SpotlightApp {
    state: SpotlightState,
}

impl SpotlightApp {
    fn new(cli: &CliArgs) -> Self {
        Self {
            state: SpotlightState::new(cli.query.clone(), cli.high_contrast),
        }
    }
}

impl PrismApplication for SpotlightApp {
    fn on_init(&mut self, ctx: &mut UiContext, wake: WakeHandle) {
        self.state.wake_handle = Some(wake);
        self.state.init_focus_and_query(ctx);
    }

    fn on_event(&mut self, event: &AppEvent, ctx: &mut UiContext, sink: &mut AppCommandSink) {
        self.state.handle_event(event, ctx, sink);
    }

    fn on_actions(
        &mut self,
        actions: &[DispatchedAction],
        ctx: &mut UiContext,
        sink: &mut AppCommandSink,
    ) {
        self.state.handle_actions(actions, ctx, sink);
    }

    fn on_tick(&mut self, dt_secs: f32, _ctx: &mut UiContext, _sink: &mut AppCommandSink) {
        self.state.tick(dt_secs);
    }

    fn view(&mut self, ctx: &mut UiContext, metrics: &EngineFrameMetrics) -> Element {
        build_main_view(&self.state, ctx, metrics)
    }

    fn overlays(&mut self, _ctx: &mut UiContext, _metrics: &EngineFrameMetrics) -> Vec<Element> {
        build_overlays(&self.state)
    }

    fn backdrop(&self, _ctx: &UiContext) -> Option<SceneBackdrop> {
        self.state.active_backdrop()
    }

    fn theme_transition(&self, _ctx: &UiContext) -> Option<ThemeTransitionSpec> {
        self.state.active_theme_transition()
    }

    fn click_pulse(&self, _ctx: &UiContext) -> Option<ClickPulseSpec> {
        self.state.active_click_pulse()
    }

    fn needs_animation_frame(&self) -> bool {
        self.state.needs_animation_frame()
    }
}

#[derive(Default, Debug, PartialEq, Eq)]
struct CliArgs {
    query: Option<String>,
    headless_png: Option<PathBuf>,
    high_contrast: bool,
}

fn parse_cli_args_from(args: &[String]) -> CliArgs {
    let mut cli = CliArgs::default();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--query" if i + 1 < args.len() => {
                cli.query = Some(args[i + 1].clone());
                i += 2;
            }
            "--headless-png" if i + 1 < args.len() => {
                cli.headless_png = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--high-contrast" => {
                cli.high_contrast = true;
                i += 1;
            }
            _ => i += 1,
        }
    }
    cli
}

fn try_run_headless(cli: &CliArgs) -> Option<Result<(), String>> {
    let out_path = cli.headless_png.as_ref()?;
    let force_warp = std::env::var("PRISM_FORCE_WARP")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    let mut app = SpotlightApp::new(cli);
    let mut ctx = UiContext::new(app.state.preferred_theme_id());
    app.state.init_focus_and_query(&mut ctx);
    let scale = ScaleFactor::new(2.0);
    let w = (WINDOW_W * scale.0) as u32;
    let h = (WINDOW_H * scale.0) as u32;
    Some(render_app_headless_png(&mut app, &mut ctx, w, h, scale, force_warp, out_path))
}

fn main() {
    prism_core::install_crash_hook();
    let raw: Vec<String> = std::env::args().skip(1).collect();
    let cli = parse_cli_args_from(&raw);

    if let Some(res) = try_run_headless(&cli) {
        if let Err(err) = res {
            eprintln!("headless render error: {err}");
            std::process::exit(1);
        }
        return;
    }

    let app = SpotlightApp::new(&cli);
    let config = WindowConfig {
        title: "Prism Spotlight".to_string(),
        logical_width: WINDOW_W,
        logical_height: WINDOW_H,
        min_logical_width: 640.0,
        min_logical_height: 420.0,
        dark_mode: true,
    };
    if run_app(config, app).is_err() {
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math_eval::{eval_expression, try_eval_expression};
    use crate::providers::{
        build_catalog, current_timestamp_snapshot, generate_uuid_v4, query_items, Category,
        ItemKind,
    };
    use prism_core::{KeyCode, Modifiers, SystemAction, WidgetId, WindowCommand};
    use prism_kit::theme::{ContrastProfile, GlassTier, LiuliPalette, StylePreset};

    #[test]
    fn math_evaluator_handles_precedence_parens_hex_funcs_and_safety() {
        let r = try_eval_expression("(1280*800)/1024 + sqrt(256)").expect("valid expr");
        assert_eq!(r.formatted, "1016");
        assert_eq!(r.hex.as_deref(), Some("0x3F8"));
        assert_eq!(r.bin.as_deref(), Some("0b11_1111_1000"));

        assert_eq!(try_eval_expression("0xFF").map(|m| m.formatted), Some("255".into()));
        assert!((eval_expression("2 ^ 3 ^ 2").expect("right assoc") - 512.0).abs() < 1e-9);
        assert!((eval_expression("-3 * (4 + 2) + abs(-5)").expect("unary") + 13.0).abs() < 1e-9);
        assert!((eval_expression("sin(pi / 2) + cos(0) + log(100)").expect("fn") - 4.0).abs() < 1e-9);
        assert!((eval_expression("pow(2, 10) + round(3.6)").expect("pow round") - 1028.0).abs() < 1e-9);
        assert_eq!(eval_expression("10 % 3").expect("mod"), 1.0);

        assert!(eval_expression("1 / 0").is_err());
        assert!(eval_expression("10 % 0").is_err());
        assert!(eval_expression("sqrt(-4)").is_err());
        assert!(try_eval_expression("e").is_none());
        assert!(try_eval_expression("prism").is_none());
        assert!(try_eval_expression("=pi").is_some());
    }

    #[test]
    fn fuzzy_search_ranks_prism_and_places_math_on_top() {
        let catalog = build_catalog();
        assert!(!catalog.is_empty());

        let prism_hits = query_items(&catalog, "prism", Category::All);
        assert!(prism_hits.iter().any(|it| it.title == "Prism Coder"));
        assert!(prism_hits.iter().any(|it| it.title.contains("工作区")));

        let initial_hits = query_items(&catalog, "pc", Category::Apps);
        assert!(initial_hits.first().is_some_and(|it| it.title == "Prism Coder"));

        let math_hits = query_items(&catalog, "12 * 8 + 4", Category::All);
        assert!(matches!(math_hits.first().map(|i| &i.kind), Some(ItemKind::Calc(m)) if m.formatted == "100"));

        let uuid = generate_uuid_v4(42);
        assert_eq!(uuid.len(), 36);
        assert_eq!(&uuid[14..15], "4");
        let ts = current_timestamp_snapshot();
        assert!(ts.iso_utc.ends_with('Z'));
        assert!(ts.iso_local_cst.ends_with("+08:00"));
    }

    #[test]
    fn twilight_ink_view_keyboard_nav_and_zero_idle_convergence() {
        let cli = parse_cli_args_from(&[
            "--query".into(),
            "(1280*800)/1024 + sqrt(256)".into(),
            "--high-contrast".into(),
            "--headless-png".into(),
            "out.png".into(),
        ]);
        assert!(cli.high_contrast);
        assert_eq!(cli.query.as_deref(), Some("(1280*800)/1024 + sqrt(256)"));

        let mut app = SpotlightApp::new(&CliArgs::default());
        assert_eq!(
            app.state.theme_engine.preset(),
            StylePreset::Liuli {
                palette: LiuliPalette::TwilightInk,
                tier: GlassTier::Balanced,
            }
        );
        assert_eq!(app.state.theme_engine.contrast_profile(), Some(ContrastProfile::Medium));

        let mut ctx = UiContext::new(app.state.preferred_theme_id());
        app.state.init_focus_and_query(&mut ctx);
        let bd = app.backdrop(&ctx).expect("liuli backdrop");
        assert_eq!(bd.window_opacity, 1.0);
        assert!(matches!(app.view(&mut ctx, &EngineFrameMetrics::default()), Element::Div(_)));
        assert!(!app.needs_animation_frame());

        // Tab 切类 + 搜索框保持焦点 + 弹簧收敛回 0 空转
        let mut sink = AppCommandSink::default();
        app.on_event(
            &AppEvent::KeyDown { key: KeyCode::Tab, modifiers: Modifiers::empty() },
            &mut ctx,
            &mut sink,
        );
        assert_eq!(app.state.category, Category::Apps);
        assert!(ctx.is_focused(WidgetId::from_label(crate::state::ID_SEARCH_INPUT)));
        assert!(app.needs_animation_frame());
        for _ in 0..90 {
            app.on_tick(0.016, &mut ctx, &mut sink);
        }
        assert!(!app.needs_animation_frame());

        // 算式 Enter 复制剪贴板 + Esc 清空 -> 再次 Esc 退出
        app.state.set_category(Category::All, &mut ctx, None);
        let search_id = WidgetId::from_label(crate::state::ID_SEARCH_INPUT);
        ctx.text_input(search_id, "").text = "6 * 7".into();
        app.state.sync_query_from_ctx(&mut ctx);
        app.on_event(
            &AppEvent::KeyDown { key: KeyCode::Enter, modifiers: Modifiers::empty() },
            &mut ctx,
            &mut sink,
        );
        assert!(sink.system_actions.iter().any(|a| matches!(a, SystemAction::SetClipboardText(s) if s == "42")));

        app.on_event(
            &AppEvent::KeyDown { key: KeyCode::Escape, modifiers: Modifiers::empty() },
            &mut ctx,
            &mut sink,
        );
        assert!(app.state.query.is_empty());
        app.on_event(
            &AppEvent::KeyDown { key: KeyCode::Escape, modifiers: Modifiers::empty() },
            &mut ctx,
            &mut sink,
        );
        assert!(sink.window_commands.contains(&WindowCommand::Close));

        // 对比度一键切换（Medium <-> High）
        app.state.toggle_contrast(None);
        assert_eq!(app.state.theme_engine.contrast_profile(), Some(ContrastProfile::High));
        app.state.toggle_contrast(None);
        assert_eq!(app.state.theme_engine.contrast_profile(), Some(ContrastProfile::Medium));
    }
}
