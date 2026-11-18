#![windows_subsystem = "windows"]

//! Prism-Desk 高颜值交互式 GPU 引擎验收台 (prism-mvp)
//! 严守铁律 1：本应用层 0 行 windows / HWND / ID3D11 代码，100% 构建于声明式核心与 6 大原语之上！

mod actions;
mod assets;
mod events;
mod overlays_view;
mod stage1_left;
mod stage1_right;
mod stage2_panels;
mod state;
mod status_bar;

use crate::overlays_view::build_overlays;
use crate::stage1_left::{
    build_ime_card, build_passthrough_card, build_spring_card, build_titlebar,
};
use crate::stage1_right::{
    build_oscilloscope_card, build_stage1_showcase_card, build_virtual_list_card,
};
use crate::stage2_panels::{build_stage2_kit_rpc_card, build_stage2_system_io_card};
use crate::state::WorkbenchState;
use crate::status_bar::build_status_bar;
use prism_core::{
    col, render_element_with_overlays_headless_png, row, run_app, AppCommandSink, AppEvent,
    DispatchedAction, Element, EngineFrameMetrics, PrismApplication, ThemeId, UiContext, WakeHandle,
    WindowConfig,
};
use prism_kit::ToastKind;
use prism_math::{LogicalPx, ScaleFactor, Size};
use std::path::PathBuf;

struct PrismWorkbenchApp {
    state: WorkbenchState,
}

impl PrismWorkbenchApp {
    fn new() -> Self {
        Self {
            state: WorkbenchState::new(),
        }
    }
}

impl PrismApplication for PrismWorkbenchApp {
    fn on_init(&mut self, _ctx: &mut UiContext, _wake: WakeHandle) {}

    fn on_event(
        &mut self,
        event: &AppEvent,
        ctx: &mut UiContext,
        sink: &mut AppCommandSink,
    ) {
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

    fn on_tick(&mut self, dt_secs: f32, ctx: &mut UiContext, sink: &mut AppCommandSink) {
        self.state.tick(dt_secs, ctx, sink);
    }

    fn view(&mut self, ctx: &mut UiContext, metrics: &EngineFrameMetrics) -> Element {
        let pal = ctx.palette();
        let top_bar = build_titlebar(ctx, &pal);

        let left_col = col()
            .width(444.0)
            .flex_shrink(0.0)
            .gap(10.0)
            .child(build_spring_card(&self.state, ctx, &pal))
            .child(build_ime_card(ctx, &pal))
            .child(build_passthrough_card(&self.state, ctx, &pal))
            .child(build_stage2_system_io_card(&self.state, ctx, &pal));

        let right_col = col()
            .flex_grow(1.0)
            .min_width(0.0)
            .gap(10.0)
            .child(build_oscilloscope_card(&self.state, ctx, &pal))
            .child(build_stage1_showcase_card(&self.state, &pal))
            .child(build_stage2_kit_rpc_card(&self.state, ctx, &pal))
            .child(build_virtual_list_card(ctx, &pal));

        let status_bar = build_status_bar(&self.state, &pal, metrics);

        col()
            .width_full()
            .height_full()
            .bg(pal.bg_canvas)
            .border(1.0, pal.border_default)
            .child(top_bar)
            .child(
                row()
                    .flex_grow(1.0)
                    .padding_xy(16.0, 12.0)
                    .gap(14.0)
                    .child(left_col)
                    .child(right_col),
            )
            .child(status_bar)
            .into()
    }

    fn overlays(&mut self, ctx: &mut UiContext, metrics: &EngineFrameMetrics) -> Vec<Element> {
        build_overlays(&self.state, ctx, metrics)
    }
}

/// 命令行离屏快照模式：`prism-mvp.exe --headless-png <out.png> [--dark] [--inspector] [--passthrough] [--overlays]`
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
        ThemeId::InkNight
    } else {
        ThemeId::NordicFrost
    });
    if args.iter().any(|a| a == "--inspector") {
        ctx.inspector_open = true;
    }
    if args.iter().any(|a| a == "--passthrough") {
        app.state.passthrough_enabled = true;
    }
    if args.iter().any(|a| a == "--overlays") {
        app.state.modal_open = true;
        app.state.modal_spring.snap_to(1.0);
        app.state
            .push_toast(ToastKind::Success, "Headless Overlay 验收快照");
    }

    let mut metrics = EngineFrameMetrics::default();
    metrics.viewport_logical = Size::new(LogicalPx(1280.0), LogicalPx(860.0));
    let root = app.view(&mut ctx, &metrics);
    let overlays = app.overlays(&mut ctx, &metrics);
    Some(render_element_with_overlays_headless_png(
        &root,
        &overlays,
        &mut ctx,
        1280,
        860,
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
        title: "Prism-Desk · 自研轻量 GPU 桌面引擎验收台 v0.3".to_string(),
        logical_width: 1280.0,
        logical_height: 860.0,
        min_logical_width: 980.0,
        min_logical_height: 700.0,
        dark_mode: false,
    };

    if run_app(config, PrismWorkbenchApp::new()).is_err() {
        std::process::exit(1);
    }
}
