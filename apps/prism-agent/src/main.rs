#![windows_subsystem = "windows"]

//! Prism Coder — 基于 Prism 纯 GPU 引擎的轻量桌面编程助手 (`apps/prism-agent`)

mod agent_worker;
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
    fn new() -> Self {
        Self {
            state: AgentAppState::new(),
        }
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

fn try_run_headless_cli() -> Option<Result<(), String>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let pos = args.iter().position(|a| a == "--headless-png")?;
    let out_path = PathBuf::from(
        args.get(pos + 1)
            .filter(|s| !s.starts_with("--"))
            .cloned()
            .unwrap_or_else(|| "scripts/agent_capture.png".into()),
    );
    let light = args.iter().any(|a| a == "--light");
    let force_warp = std::env::var("PRISM_FORCE_WARP")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);

    let mut app = PrismCoderApp::new();
    let mut ctx = UiContext::new(if light {
        ThemeId::NordicFrost
    } else {
        ThemeId::InkNight
    });
    if args.iter().any(|a| a == "--settings") {
        app.state.sync_settings_inputs(&mut ctx);
        app.state.settings_open = true;
        app.state.modal_spring.snap_to(1.0);
    }

    let mut metrics = EngineFrameMetrics::default();
    metrics.viewport_logical = Size::new(LogicalPx(1280.0), LogicalPx(820.0));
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
        title: "Prism Coder · 轻量编程助手".to_string(),
        logical_width: 1280.0,
        logical_height: 820.0,
        min_logical_width: 980.0,
        min_logical_height: 680.0,
        dark_mode: true,
    };

    if run_app(config, PrismCoderApp::new()).is_err() {
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_worker::{build_rich_report_html, read_file_preview, scan_workspace_files};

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
    fn view_builds_cleanly_in_both_themes() {
        let mut app = PrismCoderApp::new();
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
