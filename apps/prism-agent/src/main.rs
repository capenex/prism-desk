#![windows_subsystem = "windows"]

//! Prism Coder — 基于 Prism 纯 GPU 引擎的轻量桌面编程助手 (`apps/prism-agent`)

mod agent_worker;
mod gemini_loop;
mod sandbox_tools;
mod state;
mod ui_view;

use crate::state::AgentAppState;
use crate::ui_view::{build_main_view, build_overlays};
use prism_core::{
    render_element_with_overlays_headless_png, run_app, AppCommandSink, AppEvent,
    DispatchedAction, Element, EngineFrameMetrics, PrismApplication, ThemeId, UiContext, WakeHandle,
    WindowConfig,
};
use prism_math::{LogicalPx, ScaleFactor, Size};
use std::path::PathBuf;

struct PrismCoderApp {
    state: AgentAppState,
}

impl PrismCoderApp {
    fn new_with_cli(cli: &CliArgs) -> Self {
        let mut state = AgentAppState::new_with_workspace(cli.workspace.clone());
        state.apply_cli_overrides(cli.model.clone(), cli.base_url.clone());
        Self { state }
    }
}

impl PrismApplication for PrismCoderApp {
    fn on_init(&mut self, _ctx: &mut UiContext, wake: WakeHandle) {
        self.state.wake_handle = Some(wake);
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
}

#[derive(Default)]
struct CliArgs {
    workspace: Option<PathBuf>,
    batch_prompts: Vec<String>,
    model: Option<String>,
    base_url: Option<String>,
    headless_png: Option<PathBuf>,
    light: bool,
    settings: bool,
}

fn parse_cli_args() -> CliArgs {
    let args: Vec<String> = std::env::args().skip(1).collect();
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
            "--headless-png" => {
                let path = args
                    .get(i + 1)
                    .filter(|s| !s.starts_with("--"))
                    .cloned()
                    .unwrap_or_else(|| "scripts/agent_capture.png".into());
                cli.headless_png = Some(PathBuf::from(path));
                i += if args.get(i + 1).is_some_and(|s| !s.starts_with("--")) { 2 } else { 1 };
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

fn try_run_headless_cli(cli: &CliArgs) -> Option<Result<(), String>> {
    let out_path = cli.headless_png.as_ref()?;
    let force_warp = std::env::var("PRISM_FORCE_WARP")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);

    let mut app = PrismCoderApp::new_with_cli(cli);
    if !cli.batch_prompts.is_empty() {
        app.state.run_batch_prompts_sync(&cli.batch_prompts);
    }

    let mut ctx = UiContext::new(if cli.light {
        ThemeId::NordicFrost
    } else {
        ThemeId::InkNight
    });
    if cli.settings {
        app.state.sync_settings_inputs(&mut ctx);
        app.state.settings_open = true;
        app.state.modal_spring.snap_to(1.0);
    }

    let metrics = EngineFrameMetrics {
        viewport_logical: Size::new(LogicalPx(1280.0), LogicalPx(820.0)),
        ..Default::default()
    };
    let root = app.view(&mut ctx, &metrics);
    let overlays = app.overlays(&mut ctx, &metrics);
    Some(render_element_with_overlays_headless_png(
        &root,
        &overlays,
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

    let config = WindowConfig {
        title: "Prism Coder · 沙箱安全编程助手".to_string(),
        logical_width: 1280.0,
        logical_height: 820.0,
        min_logical_width: 980.0,
        min_logical_height: 680.0,
        dark_mode: true,
    };

    if run_app(config, PrismCoderApp::new_with_cli(&cli)).is_err() {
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
    fn view_builds_cleanly_in_both_themes() {
        let mut app = PrismCoderApp::new_with_cli(&CliArgs::default());
        let metrics = EngineFrameMetrics::default();
        for theme in [ThemeId::InkNight, ThemeId::NordicFrost] {
            let mut ctx = UiContext::new(theme);
            let root = app.view(&mut ctx, &metrics);
            assert!(matches!(root, Element::Div(_)));
            let overlays = app.overlays(&mut ctx, &metrics);
            assert!(overlays.is_empty());
        }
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
