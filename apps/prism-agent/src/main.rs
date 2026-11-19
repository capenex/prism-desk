#![windows_subsystem = "windows"]

//! Prism Coder — 基于 Prism 纯 GPU「琉璃 Liuli」毛玻璃引擎的轻量桌面编程助手 (`apps/prism-agent`)

mod agent_worker;
mod gemini_loop;
mod glass_palettes;
mod glass_themes;
mod sandbox_tools;
mod state;
mod state_seed;
mod syntax_hl;
mod ui_chat;
mod ui_panels;
mod ui_popover;
mod ui_view;

use crate::glass_themes::{GlassPalette, GlassTier};
use crate::state::AgentAppState;
use crate::ui_view::{build_main_view, build_overlays};
use prism_core::{
    render_app_headless_png, run_app, AppCommandSink, AppEvent, DispatchedAction, Element,
    EngineFrameMetrics, PrismApplication, SceneBackdrop, UiContext, WakeHandle, WindowConfig,
};
use prism_math::ScaleFactor;
use std::path::PathBuf;

struct PrismCoderApp {
    state: AgentAppState,
}

impl PrismCoderApp {
    fn new_with_cli(cli: &CliArgs) -> Self {
        let mut state = AgentAppState::new_with_workspace(cli.workspace.clone());
        state.apply_cli_overrides(cli.model.clone(), cli.base_url.clone());
        state.apply_theme_cli(cli.palette, cli.glass, cli.light, cli.open_popover);
        Self { state }
    }
}

impl PrismApplication for PrismCoderApp {
    fn on_init(&mut self, ctx: &mut UiContext, wake: WakeHandle) {
        self.state.wake_handle = Some(wake);
        ctx.active_theme_id = self.state.preferred_theme_id();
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

    fn on_tick(&mut self, dt_secs: f32, _ctx: &mut UiContext, sink: &mut AppCommandSink) {
        self.state.tick(dt_secs, sink);
    }

    fn view(&mut self, ctx: &mut UiContext, metrics: &EngineFrameMetrics) -> Element {
        build_main_view(&self.state, ctx, metrics)
    }

    fn overlays(&mut self, ctx: &mut UiContext, metrics: &EngineFrameMetrics) -> Vec<Element> {
        build_overlays(&self.state, ctx, metrics)
    }

    fn backdrop(&self, _ctx: &UiContext) -> Option<SceneBackdrop> {
        self.state.active_backdrop()
    }
}

#[derive(Default)]
struct CliArgs {
    workspace: Option<PathBuf>,
    batch_prompts: Vec<String>,
    model: Option<String>,
    base_url: Option<String>,
    headless_png: Option<PathBuf>,
    palette: Option<GlassPalette>,
    glass: Option<GlassTier>,
    open_popover: bool,
    light: bool,
    settings: bool,
}

fn parse_cli_args_from(args: &[String]) -> CliArgs {
    let mut cli = CliArgs::default();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--workspace" if i + 1 < args.len() => {
                cli.workspace = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--batch-prompt" if i + 1 < args.len() => {
                cli.batch_prompts.push(args[i + 1].clone());
                i += 2;
            }
            "--model" if i + 1 < args.len() => {
                cli.model = Some(args[i + 1].clone());
                i += 2;
            }
            "--base-url" if i + 1 < args.len() => {
                cli.base_url = Some(args[i + 1].clone());
                i += 2;
            }
            "--palette" if i + 1 < args.len() => {
                cli.palette = GlassPalette::from_cli(&args[i + 1]);
                i += 2;
            }
            "--glass" if i + 1 < args.len() => {
                cli.glass = GlassTier::from_cli(&args[i + 1]);
                i += 2;
            }
            "--headless-png" => {
                let path = args
                    .get(i + 1)
                    .filter(|s| !s.starts_with("--"))
                    .cloned()
                    .unwrap_or_else(|| "scripts/agent_capture.png".into());
                cli.headless_png = Some(PathBuf::from(path));
                i += if args.get(i + 1).is_some_and(|s| !s.starts_with("--")) { 2 } else { 1 };
            }
            "--open-popover" => {
                cli.open_popover = true;
                i += 1;
            }
            "--light" => {
                cli.light = true;
                i += 1;
            }
            "--settings" => {
                cli.settings = true;
                i += 1;
            }
            _ => {
                i += 1;
            }
        }
    }
    cli
}

fn parse_cli_args() -> CliArgs {
    let args: Vec<String> = std::env::args().skip(1).collect();
    parse_cli_args_from(&args)
}

fn try_run_headless_cli(cli: &CliArgs) -> Option<Result<(), String>> {
    let out_path = cli.headless_png.as_ref()?;
    let force_warp = std::env::var("PRISM_FORCE_WARP")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);

    let mut app = PrismCoderApp::new_with_cli(cli);
    if !cli.batch_prompts.is_empty() {
        app.state.run_batch_prompts_sync(&cli.batch_prompts);
    }

    let mut ctx = UiContext::new(app.state.preferred_theme_id());
    if cli.settings {
        app.state.sync_settings_inputs(&mut ctx);
        app.state.settings_open = true;
        app.state.modal_spring.snap_to(1.0);
    }

    Some(render_app_headless_png(
        &mut app,
        &mut ctx,
        1280,
        820,
        ScaleFactor::new(1.0),
        force_warp,
        out_path,
    ))
}

fn main() {
    prism_core::install_crash_hook();
    let cli = parse_cli_args();

    if let Some(res) = try_run_headless_cli(&cli) {
        if res.is_err() {
            std::process::exit(1);
        }
        return;
    }

    let app = PrismCoderApp::new_with_cli(&cli);
    let config = WindowConfig {
        title: "Prism Coder · 琉璃毛玻璃编程助手".to_string(),
        logical_width: 1280.0,
        logical_height: 820.0,
        min_logical_width: 980.0,
        min_logical_height: 680.0,
        dark_mode: !app.state.glass_palette.is_light(),
    };

    if run_app(config, app).is_err() {
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_worker::{build_rich_report_html, read_file_preview, scan_workspace_files};
    use crate::gemini_loop::{mask_key_preview, mask_secret};
    use crate::sandbox_tools::{resolve_sandboxed_path, validate_sandbox_command};

    #[test]
    fn workspace_scanner_finds_prism_agent_sources() {
        let state = AgentAppState::new();
        let files = scan_workspace_files(&state.workspace_root);
        assert!(!files.is_empty());
        assert!(files.iter().any(|f| f.rel_path.ends_with("Cargo.toml")));
        let preview = read_file_preview(&state.workspace_root, "Cargo.toml", 10);
        assert!(preview.contains("[workspace]"));
    }

    #[test]
    fn sandbox_path_jail_blocks_escape_and_absolute_paths() {
        let state = AgentAppState::new();
        assert!(resolve_sandboxed_path(&state.workspace_root, "Cargo.toml").is_ok());
        assert!(resolve_sandboxed_path(&state.workspace_root, "../../../../../E:/antigravity/prism-desk/Cargo.toml").is_err());
        assert!(resolve_sandboxed_path(&state.workspace_root, "../secret.txt").is_err());
        assert!(resolve_sandboxed_path(&state.workspace_root, "E:/antigravity/prism-desk/Cargo.toml").is_err());
        assert!(validate_sandbox_command("python test_algo.py").is_ok());
        assert!(validate_sandbox_command("type ..\\Cargo.toml").is_err());
        assert!(validate_sandbox_command("type E:\\antigravity\\prism-desk\\Cargo.toml").is_err());
        assert!(validate_sandbox_command("type C:\\Windows\\win.ini").is_err());
    }

    #[test]
    fn mask_secret_redacts_api_keys() {
        assert_eq!(mask_key_preview("AIzaSyDummySecret123456789"), "AIza****");
        assert_eq!(mask_key_preview("AQ.Ab8RN6DummySecret123456"), "AQ.A****");
        let redacted = mask_secret("GET https://example.com?key=AIzaSyDummySecret123456789 failed");
        assert!(!redacted.contains("DummySecret"));
        assert!(redacted.contains("key=****"));
    }

    #[test]
    fn view_and_popover_build_cleanly_across_all_five_palettes_and_three_tiers() {
        let metrics = EngineFrameMetrics::default();
        for pal in GlassPalette::ALL {
            for tier in GlassTier::ALL {
                let cli = CliArgs {
                    palette: Some(pal),
                    glass: Some(tier),
                    open_popover: true,
                    ..Default::default()
                };
                let mut app = PrismCoderApp::new_with_cli(&cli);
                let mut ctx = UiContext::new(app.state.preferred_theme_id());
                let bd = app.backdrop(&ctx);
                assert!(bd.is_some());
                assert_eq!(bd.map(|b| b.window_opacity), Some(1.0));
                assert!(matches!(app.view(&mut ctx, &metrics), Element::Div(_)));
                assert_eq!(app.overlays(&mut ctx, &metrics).len(), 1);
            }
        }
        let default_app = PrismCoderApp::new_with_cli(&CliArgs::default());
        assert_eq!(default_app.state.glass_palette, GlassPalette::TwilightInk);
        assert_eq!(default_app.state.glass_tier, GlassTier::Balanced);
        assert_eq!(default_app.state.blur_radius_px, 22.0);
    }

    #[test]
    fn cli_parses_new_and_legacy_palette_glass_and_popover_flags() {
        let raw: Vec<String> = [
            "--palette", "sakura-day", "--glass", "frosted", "--open-popover", "--headless-png", "out.png",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let cli = parse_cli_args_from(&raw);
        assert_eq!(cli.palette, Some(GlassPalette::SakuraDay));
        assert_eq!(cli.glass, Some(GlassTier::Frosted));
        assert!(cli.open_popover);
        assert_eq!(cli.headless_png, Some(PathBuf::from("out.png")));
    }

    #[test]
    fn rich_report_html_escapes_special_chars() {
        let state = AgentAppState::new();
        let html = build_rich_report_html(
            &state.workspace_root,
            &state.turns,
            Some(("test<file>.rs", "fn main() { let x = 1 < 2; }")),
        );
        assert!(html.contains("&lt;file&gt;"));
        assert!(html.contains("1 &lt; 2"));
    }
}
