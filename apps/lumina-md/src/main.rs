#![windows_subsystem = "windows"]

//! Lumina MD — Stage 3 Pure GPU Native Markdown Reader & Escaped Rich Viewer.

mod actions;
mod bridge;
mod contract;
mod controller;
mod doc;
mod ui;

use crate::bridge::theme_from_slug;
use crate::contract::LuminaThemeId;
use crate::controller::LuminaController;
use crate::ui::overlays_ui::{build_editor_context_menu, build_shortcut_help_modal};
use crate::ui::{build_app_overlays, build_app_view};
use prism_core::{
    render_element_with_overlays_headless_png, run_app, AppCommandSink, AppEvent, DispatchedAction,
    Element, EngineFrameMetrics, PrismApplication, UiContext, WakeHandle, WindowConfig,
};
use prism_math::{LogicalPx, ScaleFactor, Size};
use std::path::PathBuf;

struct CliOptions {
    headless_png: Option<PathBuf>,
    theme_id: LuminaThemeId,
    initial_path: Option<PathBuf>,
    inspector: bool,
    overlays: bool,
}

impl CliOptions {
    fn parse() -> Self {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let mut headless_png = None;
        let mut theme_id = LuminaThemeId::InkNight;
        let mut initial_path = None;
        let mut inspector = false;
        let mut overlays = false;

        let mut i = 0;
        while i < args.len() {
            match args[i].as_str() {
                "--headless-png" => {
                    let out = args
                        .get(i + 1)
                        .filter(|s| !s.starts_with("--"))
                        .cloned()
                        .unwrap_or_else(|| "headless_lumina.png".to_string());
                    headless_png = Some(PathBuf::from(out));
                    if args.get(i + 1).is_some_and(|s| !s.starts_with("--")) {
                        i += 1;
                    }
                }
                "--theme" => {
                    if let Some(slug) = args.get(i + 1) {
                        if let Some(parsed) = theme_from_slug(slug) {
                            theme_id = parsed;
                        }
                        i += 1;
                    }
                }
                "--inspector" => inspector = true,
                "--overlays" => overlays = true,
                "--dark" => theme_id = LuminaThemeId::InkNight,
                "--light" => theme_id = LuminaThemeId::NordicFrost,
                arg if !arg.starts_with("--") && initial_path.is_none() => {
                    initial_path = Some(PathBuf::from(arg));
                }
                _ => {}
            }
            i += 1;
        }

        Self {
            headless_png,
            theme_id,
            initial_path,
            inspector,
            overlays,
        }
    }
}

struct LuminaMdApp {
    ctrl: LuminaController,
}

impl LuminaMdApp {
    fn new(opts: &CliOptions) -> Self {
        Self {
            ctrl: LuminaController::new(opts.initial_path.as_deref(), opts.theme_id),
        }
    }
}

impl PrismApplication for LuminaMdApp {
    fn on_init(&mut self, _ctx: &mut UiContext, _wake: WakeHandle) {}

    fn on_event(&mut self, event: &AppEvent, ctx: &mut UiContext, sink: &mut AppCommandSink) {
        self.ctrl.handle_event(event, ctx, sink);
    }

    fn on_actions(
        &mut self,
        actions: &[DispatchedAction],
        ctx: &mut UiContext,
        sink: &mut AppCommandSink,
    ) {
        self.ctrl.handle_actions(actions, ctx, sink);
    }

    fn on_tick(&mut self, dt_secs: f32, ctx: &mut UiContext, sink: &mut AppCommandSink) {
        self.ctrl.tick(dt_secs, ctx, sink);
    }

    fn view(&mut self, ctx: &mut UiContext, metrics: &EngineFrameMetrics) -> Element {
        self.ctrl.sync_search_from_ctx(ctx);
        let pal = self.ctrl.state.palette;
        build_app_view(&self.ctrl.state, ctx, &pal, metrics)
    }

    fn overlays(&mut self, ctx: &mut UiContext, _metrics: &EngineFrameMetrics) -> Vec<Element> {
        let pal = self.ctrl.state.palette;
        let mut out = build_app_overlays(&self.ctrl.state, ctx, &pal);
        if self.ctrl.help_modal_open {
            out.push(
                build_shortcut_help_modal(&pal, 1.0, self.ctrl.state.theme_id.is_dark()).into(),
            );
        }
        if self.ctrl.context_menu_open {
            let dirty = self.ctrl.state.active_tab().is_some_and(|t| t.is_dirty);
            out.push(
                build_editor_context_menu(
                    &pal,
                    self.ctrl.context_menu_origin,
                    self.ctrl.last_viewport,
                    self.ctrl.context_menu_nav,
                    dirty,
                )
                .into(),
            );
        }
        out
    }
}

fn try_run_headless_cli(opts: &CliOptions) -> Option<Result<(), String>> {
    let out_path = opts.headless_png.as_ref()?;
    let force_warp = std::env::var("PRISM_FORCE_WARP")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);

    let mut app = LuminaMdApp::new(opts);
    let mut ctx = UiContext::new(opts.theme_id.to_core_theme_id());
    if opts.inspector {
        ctx.inspector_open = true;
    }
    if opts.overlays {
        app.ctrl.state.theme_gallery_open = true;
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
    let opts = CliOptions::parse();

    if let Some(res) = try_run_headless_cli(&opts) {
        if res.is_err() {
            std::process::exit(1);
        }
        return;
    }

    let config = WindowConfig {
        title: "Lumina MD · Prism-Desk".to_string(),
        logical_width: 1280.0,
        logical_height: 820.0,
        min_logical_width: 920.0,
        min_logical_height: 620.0,
        dark_mode: opts.theme_id.is_dark(),
    };
    if run_app(config, LuminaMdApp::new(&opts)).is_err() {
        std::process::exit(1);
    }
}
