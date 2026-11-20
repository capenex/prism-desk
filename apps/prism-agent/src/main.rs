#![windows_subsystem = "windows"]

//! Prism Coder — 基于 `prism-kit` v0.8 标准设计系统的轻量纯 GPU 桌面编程助手 (`apps/prism-agent`)

mod agent_worker;
mod animator;
mod demo_recorder;
mod gemini_loop;
mod sandbox_tools;
mod state;
mod state_actions;
mod state_seed;
mod ui_chat;
mod ui_panels;
mod ui_view;
mod visual_prefs;
mod wallpaper_dialog;

use crate::state::AgentAppState;
use crate::ui_view::{build_main_view, build_overlays};
use prism_core::{
    interaction::InteractionSystem, layout_engine::LayoutPipeline, render_app_headless_png,
    run_app, AppCommandSink, AppEvent, ClickPulseSpec, DispatchedAction, Element,
    EngineFrameMetrics, PrismApplication, SceneBackdrop, ThemeTransitionSpec, UiContext,
    WakeHandle, WindowConfig,
};
use prism_kit::theme::{ContrastProfile, GlassTier, LiuliPalette, StylePreset};
use prism_math::{PhysicalPx, Point, ScaleFactor, Size};
use prism_renderer_d3d11::{
    render_headless_transition_rgba8, DirectWriteTextEngine, ScenePrimitiveList,
};
use std::path::{Path, PathBuf};

struct PrismCoderApp {
    state: AgentAppState,
}

impl PrismCoderApp {
    fn new_with_cli(cli: &CliArgs) -> Self {
        let mut state = AgentAppState::new_with_workspace(cli.workspace.clone());
        #[cfg(not(test))]
        if cli.headless_png.is_none() && cli.demo_ripple.is_none() && cli.record_demo.is_none() {
            state.load_persisted_visual_prefs();
        }
        state.apply_cli_overrides(cli.model.clone(), cli.base_url.clone());
        state.apply_theme_cli(
            cli.preset,
            cli.palette,
            cli.glass,
            cli.light,
            cli.open_popover,
            cli.open_tuning,
        );
        if let Some(cp) = cli.contrast_profile {
            state.theme_engine.set_contrast_profile(cp);
            state.refresh_preview_spans_cache();
        }
        if let Some(p) = cli.popover_progress {
            state.apply_popover_progress(p);
        }
        if let Some(wp) = &cli.wallpaper {
            if let Err(err) = state.apply_wallpaper_path(wp) {
                state.toasts.push(prism_kit::ToastKind::Error, err);
            }
        }
        Self { state }
    }
}

impl PrismApplication for PrismCoderApp {
    fn on_init(&mut self, ctx: &mut UiContext, wake: WakeHandle) {
        self.state.wake_handle = Some(wake);
        self.state.theme_engine.sync_ui_context(ctx);
    }

    fn on_event(&mut self, event: &AppEvent, ctx: &mut UiContext, sink: &mut AppCommandSink) {
        self.state.handle_event(event, ctx, sink);
    }

    fn on_actions(&mut self, actions: &[DispatchedAction], ctx: &mut UiContext, sink: &mut AppCommandSink) {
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

    fn backdrop(&self, _ctx: &UiContext) -> Option<SceneBackdrop> { self.state.active_backdrop() }
    fn theme_transition(&self, _ctx: &UiContext) -> Option<ThemeTransitionSpec> { self.state.active_theme_transition() }
    fn click_pulse(&self, _ctx: &UiContext) -> Option<ClickPulseSpec> { self.state.active_click_pulse() }
    fn needs_animation_frame(&self) -> bool { self.state.needs_animation_frame() }
}

#[derive(Default)]
struct CliArgs {
    workspace: Option<PathBuf>,
    batch_prompts: Vec<String>,
    model: Option<String>,
    base_url: Option<String>,
    headless_png: Option<PathBuf>,
    demo_ripple: Option<PathBuf>,
    record_demo: Option<PathBuf>,
    preset: Option<StylePreset>,
    palette: Option<LiuliPalette>,
    glass: Option<GlassTier>,
    contrast_profile: Option<ContrastProfile>,
    popover_progress: Option<f32>,
    scale: Option<f32>,
    wallpaper: Option<PathBuf>,
    open_popover: bool,
    open_tuning: bool,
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
            "--preset" if i + 1 < args.len() => {
                cli.preset = StylePreset::from_cli_name(&args[i + 1]);
                i += 2;
            }
            "--palette" if i + 1 < args.len() => {
                cli.palette = LiuliPalette::from_cli_name(&args[i + 1]);
                i += 2;
            }
            "--glass" if i + 1 < args.len() => {
                cli.glass = GlassTier::from_cli_name(&args[i + 1]);
                i += 2;
            }
            "--contrast-profile" if i + 1 < args.len() => {
                cli.contrast_profile = ContrastProfile::from_cli_name(&args[i + 1]);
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
            "--demo-ripple" => {
                let path = args
                    .get(i + 1)
                    .filter(|s| !s.starts_with("--"))
                    .cloned()
                    .unwrap_or_else(|| "scripts/v07_ripple_midframe.png".into());
                cli.demo_ripple = Some(PathBuf::from(path));
                i += if args.get(i + 1).is_some_and(|s| !s.starts_with("--")) { 2 } else { 1 };
            }
            "--record-demo" if i + 1 < args.len() => {
                cli.record_demo = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--open-popover" => {
                cli.open_popover = true;
                i += 1;
            }
            "--open-tuning" => {
                cli.open_popover = true;
                cli.open_tuning = true;
                i += 1;
            }
            "--popover-progress" if i + 1 < args.len() => {
                if let Ok(val) = args[i + 1].parse::<f32>() {
                    cli.popover_progress = Some(val.clamp(0.0, 1.0));
                }
                i += 2;
            }
            "--scale" if i + 1 < args.len() => {
                if let Ok(val) = args[i + 1].parse::<f32>() {
                    if val.is_finite() {
                        cli.scale = Some(val.clamp(1.0, 3.0));
                    }
                }
                i += 2;
            }
            "--wallpaper" if i + 1 < args.len() => {
                cli.wallpaper = Some(PathBuf::from(&args[i + 1]));
                i += 2;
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

fn build_scene_for_app(
    app: &mut PrismCoderApp,
    width: u32,
    height: u32,
    scale: ScaleFactor,
    transition: Option<ThemeTransitionSpec>,
) -> Result<ScenePrimitiveList, String> {
    let mut ctx = UiContext::new(app.state.preferred_theme_id());
    let vp = Size::new(PhysicalPx(width as f32), PhysicalPx(height as f32));
    let backdrop = app.backdrop(&ctx);
    let metrics = EngineFrameMetrics {
        draw_calls: if backdrop.is_some() { 3 } else { 2 },
        scale_factor: scale,
        viewport_logical: vp.to_logical(scale),
        ..Default::default()
    };
    let root = app.view(&mut ctx, &metrics);
    let overlays = app.overlays(&mut ctx, &metrics);
    let mut pipe = LayoutPipeline::new();
    let mut interaction = InteractionSystem::default();
    let mut text_engine = DirectWriteTextEngine::new()?;
    let clear_color = if backdrop.is_some() {
        ctx.palette().bg_canvas
    } else {
        app.state.active_theme().semantic.root_bg
    };
    let mut scene = ScenePrimitiveList {
        clear_color,
        backdrop,
        theme_transition: transition,
        window_corner_clip_px: (8.0 * scale.0).round(),
        ..Default::default()
    };
    let mut artifacts = pipe.evaluate_and_emit(
        &root, vp, scale, &mut ctx, &mut interaction, &mut text_engine, &mut scene,
    );
    if !overlays.is_empty() {
        pipe.evaluate_overlays_and_emit(
            &overlays, vp, scale, &mut ctx, &mut interaction, &mut text_engine, &mut scene,
            &mut artifacts,
        );
    }
    Ok(scene)
}

fn save_rgba8_png(path: &Path, rgba: &[u8], width: u32, height: u32) -> Result<(), String> {
    let mut bytes = Vec::with_capacity(rgba.len() / 3);
    {
        let mut enc = png::Encoder::new(&mut bytes, width, height);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().map_err(|e| format!("PNG header error: {e}"))?;
        writer.write_image_data(rgba).map_err(|e| format!("PNG encode error: {e}"))?;
    }
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
    }
    std::fs::write(path, bytes).map_err(|e| e.to_string())
}

fn render_demo_ripple_midframe(cli: &CliArgs, out_path: &Path, force_warp: bool) -> Result<(), String> {
    let (w, h, scale) = (1280u32, 820u32, ScaleFactor::new(1.0));
    let mut prev_cli = CliArgs {
        workspace: cli.workspace.clone(),
        preset: Some(StylePreset::Liuli {
            palette: LiuliPalette::TwilightInk,
            tier: GlassTier::Balanced,
        }),
        ..Default::default()
    };
    let mut prev_app = PrismCoderApp::new_with_cli(&prev_cli);
    let prev_scene = build_scene_for_app(&mut prev_app, w, h, scale, None)?;

    let target_preset = StylePreset::Liuli {
        palette: LiuliPalette::IceSky,
        tier: GlassTier::Balanced,
    };
    prev_cli.preset = Some(target_preset);
    let mut curr_app = PrismCoderApp::new_with_cli(&prev_cli);
    let ring_color = target_preset.resolve(None).semantic.accent;
    let spec = ThemeTransitionSpec {
        origin: Point::new(PhysicalPx(1060.0), PhysicalPx(28.0)),
        progress: 0.48,
        ring_color,
        capture_prev: true,
    };
    let curr_scene = build_scene_for_app(&mut curr_app, w, h, scale, Some(spec))?;
    let rgba = render_headless_transition_rgba8(&prev_scene, &curr_scene, w, h, scale, force_warp)?;
    save_rgba8_png(out_path, &rgba, w, h)
}

fn try_run_headless_cli(cli: &CliArgs) -> Option<Result<(), String>> {
    let force_warp = std::env::var("PRISM_FORCE_WARP")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);

    if let Some(out_path) = cli.demo_ripple.as_ref() {
        return Some(render_demo_ripple_midframe(cli, out_path, force_warp));
    }
    if let Some(out_path) = cli.record_demo.as_ref() {
        let mut app = PrismCoderApp::new_with_cli(cli);
        return Some(demo_recorder::record_demo_mp4(&mut app, out_path, force_warp));
    }

    let out_path = cli.headless_png.as_ref()?;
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

    let scale = ScaleFactor::new(cli.scale.unwrap_or(1.0));
    let phys_w = (1280.0 * scale.0).round() as u32;
    let phys_h = (820.0 * scale.0).round() as u32;
    Some(render_app_headless_png(
        &mut app,
        &mut ctx,
        phys_w,
        phys_h,
        scale,
        force_warp,
        out_path,
    ))
}

fn main() {
    prism_core::install_crash_hook();
    let cli = parse_cli_args();

    if let Some(res) = try_run_headless_cli(&cli) {
        if let Err(err) = res {
            eprintln!("headless cli error: {err}");
            std::process::exit(1);
        }
        return;
    }

    let app = PrismCoderApp::new_with_cli(&cli);
    let config = WindowConfig {
        title: "Prism Coder · 纯 GPU 编程助手".to_string(),
        logical_width: 1280.0,
        logical_height: 820.0,
        min_logical_width: 980.0,
        min_logical_height: 680.0,
        dark_mode: !app.state.active_theme().is_light,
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
    use crate::state::APPEARANCE_ACTIONS;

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
    fn view_and_popover_build_cleanly_across_all_four_preset_families() {
        let metrics = EngineFrameMetrics::default();
        for pal in LiuliPalette::ALL {
            for tier in GlassTier::ALL {
                let cli = CliArgs { palette: Some(pal), glass: Some(tier), open_popover: true, ..Default::default() };
                let mut app = PrismCoderApp::new_with_cli(&cli);
                let mut ctx = UiContext::new(app.state.preferred_theme_id());
                let bd = app.backdrop(&ctx);
                assert!(bd.is_some() && bd.map(|b| b.window_opacity) == Some(1.0));
                assert!(matches!(app.view(&mut ctx, &metrics), Element::Div(_)));
                assert_eq!(app.overlays(&mut ctx, &metrics).len(), 1);
            }
        }
        for liquid in StylePreset::all_liquid_presets() {
            let cli = CliArgs { preset: Some(liquid), open_popover: true, ..Default::default() };
            let mut app = PrismCoderApp::new_with_cli(&cli);
            let mut ctx = UiContext::new(app.state.preferred_theme_id());
            let expected_curve = app.state.active_theme().surface.curved_glass;
            assert!(expected_curve > 0.3 && app.backdrop(&ctx).map(|b| b.curved_glass) == Some(expected_curve));
            assert!(matches!(app.view(&mut ctx, &metrics), Element::Div(_)));
            assert_eq!(app.overlays(&mut ctx, &metrics).len(), 1);
        }
        for solid in StylePreset::all_solid_presets() {
            let cli = CliArgs { preset: Some(solid), open_popover: true, ..Default::default() };
            let mut app = PrismCoderApp::new_with_cli(&cli);
            let mut ctx = UiContext::new(app.state.preferred_theme_id());
            assert!(app.backdrop(&ctx).is_none() && app.state.active_theme().semantic.root_bg.a == 1.0);
            assert!(matches!(app.view(&mut ctx, &metrics), Element::Div(_)));
            assert_eq!(app.overlays(&mut ctx, &metrics).len(), 1);
        }
        let default_app = PrismCoderApp::new_with_cli(&CliArgs::default());
        assert_eq!(
            default_app.state.theme_engine.preset(),
            StylePreset::Liuli {
                palette: LiuliPalette::TwilightInk,
                tier: GlassTier::Balanced,
            }
        );
        assert_eq!(default_app.state.theme_engine.effective_blur_px(), 22.0);
    }

    #[test]
    fn cli_parses_preset_and_legacy_palette_glass_and_popover_flags() {
        let raw: Vec<String> = [
            "--preset", "kyoto-paper", "--palette", "sakura-day", "--glass", "frosted",
            "--open-popover", "--popover-progress", "0.35", "--wallpaper", "bg.png",
            "--headless-png", "out.png", "--demo-ripple", "ripple.png",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let cli = parse_cli_args_from(&raw);
        assert_eq!(cli.preset, Some(StylePreset::KyotoPaper));
        assert_eq!(cli.palette, Some(LiuliPalette::SakuraDay));
        assert_eq!(cli.glass, Some(GlassTier::Frosted));
        assert!(cli.open_popover);
        assert_eq!(cli.popover_progress, Some(0.35));
        assert_eq!(cli.wallpaper, Some(PathBuf::from("bg.png")));
        assert_eq!(cli.headless_png, Some(PathBuf::from("out.png")));
        assert_eq!(cli.demo_ripple, Some(PathBuf::from("ripple.png")));
        assert_eq!(parse_cli_args_from(&["--preset".into(), "liquid-slate".into()]).preset, StylePreset::from_slug("liquid-slate"));
        assert_eq!(parse_cli_args_from(&["--preset".into(), "liquid-gallery".into()]).preset, StylePreset::from_slug("liquid-gallery"));
    }

    #[test]
    fn preset_switch_triggers_ripple_across_glass_and_solid_then_stops() {
        let mut app = PrismCoderApp::new_with_cli(&CliArgs::default());
        let mut ctx = UiContext::new(app.state.preferred_theme_id());
        let mut sink = AppCommandSink::default();
        assert!(!app.needs_animation_frame());
        assert!(app.theme_transition(&ctx).is_none());

        app.on_actions(
            &[DispatchedAction {
                widget_id: prism_core::WidgetId::from_label("kit_pop_solid_kyoto-paper"),
                action_tag: APPEARANCE_ACTIONS.solid_kyoto_paper,
            }],
            &mut ctx,
            &mut sink,
        );
        assert_eq!(app.state.theme_engine.preset(), StylePreset::KyotoPaper);
        assert!(app.backdrop(&ctx).is_none());
        assert!(app.needs_animation_frame());
        app.on_tick(0.008, &mut ctx, &mut sink);
        let first = app.theme_transition(&ctx).expect("capture frame");
        assert!(first.capture_prev && first.progress == 0.0);

        for _ in 0..45 {
            app.on_tick(0.016, &mut ctx, &mut sink);
        }
        assert!(app.theme_transition(&ctx).is_none());
        assert!(!app.needs_animation_frame());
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

    #[test]
    fn inspector_drawer_uses_zero_reflow_visual_offset_and_caches_preview_spans() {
        let mut state = AgentAppState::new();
        let initial_spans = state.preview_spans().to_vec();
        assert!(!initial_spans.is_empty());
        let ctx = UiContext::new(state.preferred_theme_id());
        let p = 0.4;
        let drawer = crate::ui_panels::build_right_inspector(&state, &ctx, state.active_theme(), p);
        assert!(drawer.clip_children);
        assert_eq!(
            drawer.layout.width,
            Some(prism_math::LogicalPx(crate::animator::INSPECTOR_EXPANDED_WIDTH))
        );
        assert_eq!(drawer.layout.flex_shrink, 0.0);
        assert!((drawer.opacity - p).abs() < 1e-5);
        assert!(
            (drawer.visual_offset.0 - (1.0 - p) * crate::animator::INSPECTOR_EXPANDED_WIDTH).abs()
                < 1e-3
        );

        state.apply_theme_cli(Some(StylePreset::KyotoPaper), None, None, false, false, false);
        assert_ne!(state.preview_spans(), initial_spans.as_slice());
    }

    #[test]
    fn open_tuning_cli_and_tuning_copy_action_wire_clipboard_and_toast() {
        let raw: Vec<String> = ["--open-tuning", "--palette", "ice-sky", "--contrast-profile", "medium"]
            .into_iter().map(str::to_string).collect();
        let cli = parse_cli_args_from(&raw);
        assert!(cli.open_popover && cli.open_tuning);
        assert_eq!(cli.contrast_profile, Some(ContrastProfile::Medium));

        let mut app = PrismCoderApp::new_with_cli(&cli);
        assert_eq!(app.state.appearance_tab, prism_kit::recipes::AppearanceTab::Tuning);
        assert_eq!(app.state.theme_engine.contrast_profile(), Some(ContrastProfile::Medium));
        let mut ctx = UiContext::new(app.state.preferred_theme_id());
        let mut sink = AppCommandSink::default();
        let metrics = EngineFrameMetrics::default();
        assert_eq!(app.overlays(&mut ctx, &metrics).len(), 1);

        let c0 = app.state.theme_engine.tuning().contrast;
        assert!((c0 - 1.06).abs() < 1e-4);
        app.on_actions(
            &[
                DispatchedAction {
                    widget_id: prism_core::WidgetId::from_label("kit_tune_contrast_inc"),
                    action_tag: APPEARANCE_ACTIONS.contrast_inc,
                },
                DispatchedAction {
                    widget_id: prism_core::WidgetId::from_label("kit_tune_copy"),
                    action_tag: APPEARANCE_ACTIONS.copy_tuning,
                },
            ],
            &mut ctx,
            &mut sink,
        );
        assert!(app.state.theme_engine.tuning().contrast > c0);
        assert_eq!(app.state.theme_engine.contrast_profile(), None);
        app.on_actions(
            &[DispatchedAction { widget_id: prism_core::WidgetId::from_label("kit_tune_profile_soft"), action_tag: APPEARANCE_ACTIONS.profile_soft }],
            &mut ctx,
            &mut sink,
        );
        assert_eq!(app.state.theme_engine.contrast_profile(), Some(ContrastProfile::Soft));
        assert!(sink.system_actions.iter().any(|a| matches!(a, prism_core::SystemAction::SetClipboardText(s) if s.contains("contrast="))));
        assert!(!app.state.toasts.is_empty());

        let tmp_ini = std::env::temp_dir().join("prism_agent_v092_load_test.ini");
        let _ = crate::visual_prefs::save_visual_prefs_to(
            &tmp_ini,
            StylePreset::KyotoPaper,
            None,
            app.state.theme_engine.tuning(),
        );
        app.state.load_visual_prefs_from_path(&tmp_ini);
        let _ = std::fs::remove_file(&tmp_ini);
        assert_eq!(app.state.theme_engine.preset(), StylePreset::KyotoPaper);
    }

    #[test]
    fn click_pulse_and_sliding_tabs_converge_to_zero_idle_animation() {
        let mut app = PrismCoderApp::new_with_cli(&CliArgs::default());
        let mut ctx = UiContext::new(app.state.preferred_theme_id());
        let mut sink = AppCommandSink::default();
        assert!(!app.needs_animation_frame());
        assert!(app.click_pulse(&ctx).is_none());

        app.on_actions(
            &[DispatchedAction {
                widget_id: prism_core::WidgetId::from_label("tab_steps"),
                action_tag: crate::state::ACT_RIGHT_TAB_STEPS,
            }],
            &mut ctx,
            &mut sink,
        );
        assert!(app.click_pulse(&ctx).is_some());
        assert!(app.needs_animation_frame());

        for _ in 0..120 {
            app.on_tick(0.008, &mut ctx, &mut sink);
        }
        assert!(app.click_pulse(&ctx).is_none());
        assert!(!app.needs_animation_frame());
        assert!((app.state.animator.right_tab_slide.value() - 1.0).abs() < 1e-4);
    }
}
