pub mod builder;
pub mod context;
pub mod devtools;
pub mod executor;
pub mod host_io;
pub mod interaction;
pub mod layout_engine;
pub mod primitives;
pub mod system_action;
pub mod theme;
pub mod virtual_list_index;

#[cfg(test)]
mod core_tests;
#[cfg(test)]
mod v04_tests;

pub use builder::{col, divider, label, overlay_at, row, spacer, BoxStyle};
pub use context::{TextInputState, UiContext, VirtualListState, WidgetId};
pub use executor::BackgroundExecutor;
pub use host_io::{AppEvent, SystemIoCommand};
pub use interaction::DispatchedAction;
pub use primitives::{
    Align, Axis, CanvasPainter, Div, Element, ImageSource, ImageSvg, Justify, ShaderCanvas,
    SpanStyle, Text, TextInput, TextSpan, VectorIcon, VirtualList,
};
pub use virtual_list_index::VariableHeightIndex;
pub use prism_platform_win32::{
    decode_placement, encode_placement, enumerate_monitor_work_areas, install_crash_hook,
    load_placement_file, query_system_theme, sanitize_and_clamp_placement, save_placement_file,
    ClipboardError, ClipboardPayload, CursorIcon, DropFilesEvent, GlobalHotkeySpec, HotkeyEvent,
    HotkeyModifiers, KeyCode, Modifiers, MonitorWorkArea, MouseButton, PlacementError,
    SystemThemeInfo, TrayEvent, TrayIconSpec, TrayMenuItem, WakeHandle, WindowCommand,
    WindowConfig, WindowPlacementState,
};
pub use prism_renderer_d3d11::{save_headless_png, FontRole, RendererBackend, RendererTelemetry};
pub use system_action::{
    drain_clipboard_actions, ClipboardProvider, MemoryClipboard, SystemAction, SystemClipboard,
};
pub use theme::{ThemeId, ThemePalette};

use devtools::emit_f12_inspector_overlay;
use host_io::HostIoRuntime;
use interaction::InteractionSystem;
use layout_engine::LayoutPipeline;
use prism_math::{Color, Corners, LogicalPx, PhysicalPx, Point, Rect, ScaleFactor, Size};
use prism_platform_win32::{
    log_diagnostic_error, run_window_loop, FrameOutput, FrameSchedule, PlatformEvent,
};
use prism_renderer_d3d11::{D3d11Renderer, PaintLayer, ScenePrimitiveList, SdfRectPrimitive};
use std::time::Instant;

/// 实时传递给业务层展示状态栏的引擎帧级诊断快照（无任何底层平台句柄泄漏）
#[derive(Debug, Clone)]
pub struct EngineFrameMetrics {
    pub draw_calls: u32,
    pub frame_build_ms: f32,
    pub scale_factor: ScaleFactor,
    pub viewport_logical: Size<LogicalPx>,
    pub pointer_pos: Option<Point<LogicalPx>>,
    pub is_maximized: bool,
    pub backend_label: &'static str,
    pub adapter_name: String,
    pub uses_direct_composition: bool,
    pub atlas_occupancy_pct: f32,
    pub atlas_entries: usize,
    pub device_recoveries: u32,
    pub resolved_fonts: String,
}

impl Default for EngineFrameMetrics {
    fn default() -> Self {
        Self {
            draw_calls: 2,
            frame_build_ms: 0.18,
            scale_factor: ScaleFactor::default(),
            viewport_logical: Size::new(LogicalPx(1200.0), LogicalPx(780.0)),
            pointer_pos: None,
            is_maximized: false,
            backend_label: "Hardware D3D11",
            adapter_name: String::new(),
            uses_direct_composition: true,
            atlas_occupancy_pct: 1.48,
            atlas_entries: 196,
            device_recoveries: 0,
            resolved_fonts: String::new(),
        }
    }
}

/// 业务层向底层渲染管线发出的诊断请求（用于门禁演练按钮）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineDiagCommand {
    SimulateDeviceRemoved,
    ToggleWarpBackend,
}

#[derive(Default)]
pub struct AppCommandSink {
    pub window_commands: Vec<WindowCommand>,
    pub diag_commands: Vec<EngineDiagCommand>,
    pub system_commands: Vec<SystemIoCommand>,
    pub system_actions: Vec<SystemAction>,
    pub force_continuous_tick: bool,
}

pub trait PrismApplication: 'static {
    fn on_init(&mut self, _ctx: &mut UiContext, _wake: WakeHandle) {}

    fn on_event(
        &mut self,
        _event: &AppEvent,
        _ctx: &mut UiContext,
        _sink: &mut AppCommandSink,
    ) {
    }

    fn on_actions(
        &mut self,
        actions: &[DispatchedAction],
        ctx: &mut UiContext,
        sink: &mut AppCommandSink,
    );

    fn on_tick(&mut self, _dt_secs: f32, _ctx: &mut UiContext, _sink: &mut AppCommandSink) {}

    fn view(&mut self, ctx: &mut UiContext, metrics: &EngineFrameMetrics) -> Element;

    /// 可选顶层弹出层叠加树列表（如 `overlay_at`、`modal_view`、`context_menu_view`、`tooltip_view`、`toast_stack_view`）。
    /// 每个元素作为独立全视口根节点布局，按顺序发射至 `PaintLayer::Overlay`（置于 Base 文本与图标之上），且命中优先级高于主视图树。
    fn overlays(&mut self, _ctx: &mut UiContext, _metrics: &EngineFrameMetrics) -> Vec<Element> {
        Vec::new()
    }
}

/// 为无边框根窗口叠加与圆角裁切严丝合缝的 1px 外轮廓描边（无浮层时并入 Base SDF 批次，0 额外 DrawCall）
fn emit_window_outer_chrome_border(
    viewport_phys: Size<PhysicalPx>,
    scale: ScaleFactor,
    is_maximized: bool,
    has_overlays: bool,
    ctx: &UiContext,
    scene: &mut ScenePrimitiveList,
) {
    if is_maximized {
        scene.window_corner_clip_px = 0.0;
        return;
    }
    let corner_logical = if ctx.win10_corner_simulation {
        10.0
    } else {
        8.0
    };
    scene.window_corner_clip_px = (corner_logical * scale.0).round();

    let vp_rect = Rect::<PhysicalPx>::from_xywh(
        0.0,
        0.0,
        viewport_phys.width.0,
        viewport_phys.height.0,
    );
    let pal = ctx.palette();
    let border_col = if ctx.active_theme_id.is_dark() {
        pal.border_strong.with_alpha(0.88)
    } else {
        pal.border_strong.with_alpha(0.82)
    };
    scene.sdf_rects.push(SdfRectPrimitive {
        layer: if has_overlays {
            PaintLayer::Overlay
        } else {
            PaintLayer::Base
        },
        rect: vp_rect,
        clip: vp_rect,
        radii: Corners::all(LogicalPx(corner_logical)).to_physical_clamped(scale, vp_rect),
        fill_top: Color::TRANSPARENT,
        fill_bottom: Color::TRANSPARENT,
        border_color: border_col,
        border_width: PhysicalPx::snap_stroke_width(LogicalPx(1.0), scale),
        shadow_color: Color::TRANSPARENT,
        shadow_blur: PhysicalPx::ZERO,
        shadow_offset_y: PhysicalPx::ZERO,
        immune_to_punch_hole: true,
    });
}

/// 无窗口离屏渲染任意声明式 Element 树为 PNG 快照（自动化视觉回归专用）
pub fn render_element_headless_png(
    root: &Element,
    ctx: &mut UiContext,
    width: u32,
    height: u32,
    scale: ScaleFactor,
    force_warp: bool,
    out_path: &std::path::Path,
) -> Result<(), String> {
    render_element_with_overlays_headless_png(
        root,
        &[],
        ctx,
        width,
        height,
        scale,
        force_warp,
        out_path,
    )
}

/// 无窗口离屏渲染主视图树 + 任意数量顶层叠加层（`overlays`）为 PNG 快照
#[allow(clippy::too_many_arguments)]
pub fn render_element_with_overlays_headless_png(
    root: &Element,
    overlays: &[Element],
    ctx: &mut UiContext,
    width: u32,
    height: u32,
    scale: ScaleFactor,
    force_warp: bool,
    out_path: &std::path::Path,
) -> Result<(), String> {
    let mut pipe = LayoutPipeline::new();
    let mut interaction = InteractionSystem::default();
    let mut scene = ScenePrimitiveList {
        clear_color: ctx.palette().bg_canvas,
        ..Default::default()
    };
    let mut text_engine = prism_renderer_d3d11::DirectWriteTextEngine::new()?;
    let vp = Size::new(PhysicalPx(width as f32), PhysicalPx(height as f32));
    let mut artifacts = pipe.evaluate_and_emit(
        root,
        vp,
        scale,
        ctx,
        &mut interaction,
        &mut text_engine,
        &mut scene,
    );
    if !overlays.is_empty() {
        pipe.evaluate_overlays_and_emit(
            overlays,
            vp,
            scale,
            ctx,
            &mut interaction,
            &mut text_engine,
            &mut scene,
            &mut artifacts,
        );
    }
    emit_window_outer_chrome_border(vp, scale, false, !overlays.is_empty(), ctx, &mut scene);
    if ctx.inspector_open {
        let tel = RendererTelemetry {
            backend: if force_warp {
                RendererBackend::WarpSoftware
            } else {
                RendererBackend::HardwareD3d11
            },
            adapter_name: "Headless Offscreen Target".to_string(),
            uses_direct_composition: false,
            draw_calls_last_frame: 4,
            sdf_instances_last_frame: scene.sdf_rects.len() + scene.sdf_segments.len(),
            glyph_instances_last_frame: scene
                .texts
                .iter()
                .map(|t| t.text.chars().count())
                .sum::<usize>()
                + scene
                    .rich_texts
                    .iter()
                    .flat_map(|rt| rt.spans.iter())
                    .map(|s| s.text.chars().count())
                    .sum::<usize>()
                + scene.bitmaps.len(),
            atlas_occupancy_ratio: 0.016,
            atlas_entries: 180 + scene.bitmaps.len(),
            device_recovery_count: 0,
            resolved_fonts: text_engine.resolved_font_summary(),
        };
        emit_f12_inspector_overlay(&artifacts.inspector_boxes, vp, scale, 0.21, &tel, &mut scene);
    }
    save_headless_png(out_path, &scene, width, height, scale, force_warp)
}

/// 启动 Prism-Desk 自研轻量 GPU 桌面应用主循环
pub fn run_app<A: PrismApplication>(config: WindowConfig, mut app: A) -> Result<(), String> {
    install_crash_hook();
    prism_platform_win32::enable_per_monitor_v2_dpi();
    let mut ui_ctx = UiContext::new(if config.dark_mode {
        ThemeId::InkNight
    } else {
        ThemeId::NordicFrost
    });
    let mut interaction = InteractionSystem::default();
    let mut layout_pipe = LayoutPipeline::new();
    let mut scene = ScenePrimitiveList::default();
    let mut renderer: Option<D3d11Renderer> = None;
    let mut host_io = HostIoRuntime::new(config.min_logical_width, config.min_logical_height);
    let mut io_feedback = Vec::with_capacity(8);

    let mut viewport_phys = Size::new(PhysicalPx(1200.0), PhysicalPx(780.0));
    let mut scale_factor = ScaleFactor::default();
    let mut is_maximized = false;
    let mut is_minimized = false;
    let mut initialized = false;
    let mut telemetry_primed = false;
    let mut last_tick = Instant::now();
    let mut metrics = EngineFrameMetrics::default();

    run_window_loop(config, move |events, wake_handle| {
        if !initialized {
            app.on_init(&mut ui_ctx, wake_handle);
            initialized = true;
            last_tick = Instant::now();
        }

        let mut frame_out = FrameOutput::default();
        let mut should_exit = false;
        let mut should_refresh_placement = false;

        // 1. 处理窗口级生命周期、最小化、缩放与跨屏 DPI 事件（仅更新最终目标尺寸，绝不在循环内重复 ResizeBuffers！）
        for ev in events {
            match *ev {
                PlatformEvent::Created {
                    raw_handle,
                    physical_size,
                    scale_factor: sf,
                } => {
                    viewport_phys = physical_size;
                    scale_factor = sf;
                    is_minimized = false;
                    host_io.bind_window(raw_handle.0);
                    match D3d11Renderer::new(raw_handle.0, physical_size) {
                        Ok(r) => renderer = Some(r),
                        Err(e) => {
                            log_diagnostic_error(&format!("D3d11Renderer::new failed: {e}"));
                            should_exit = true;
                        }
                    }
                }
                PlatformEvent::Minimized => {
                    is_minimized = true;
                }
                PlatformEvent::Resized {
                    physical_size,
                    scale_factor: sf,
                    is_maximized: max_flag,
                } => {
                    viewport_phys = physical_size;
                    scale_factor = sf;
                    is_maximized = max_flag;
                    is_minimized = false;
                    should_refresh_placement = true;
                }
                PlatformEvent::DpiChanged {
                    scale_factor: sf,
                    physical_size,
                } => {
                    scale_factor = sf;
                    viewport_phys = physical_size;
                    is_minimized = false;
                    should_refresh_placement = true;
                }
                PlatformEvent::FocusChanged(_) => {
                    should_refresh_placement = true;
                }
                PlatformEvent::CloseRequested => {
                    should_exit = true;
                }
                _ => {}
            }
        }

        if should_refresh_placement && !should_exit {
            host_io.refresh_cached_placement();
        }

        if should_exit {
            let mut close_sink = AppCommandSink::default();
            app.on_event(&AppEvent::CloseRequested, &mut ui_ctx, &mut close_sink);
            io_feedback.clear();
            host_io.execute_commands(
                &mut close_sink.system_commands,
                &mut close_sink.system_actions,
                &mut io_feedback,
            );
            host_io.shutdown();
            frame_out.schedule = FrameSchedule::Exit;
            return frame_out;
        }

        // 窗口最小化（0x0）期间暂停交换链缩放与 GPU 绘制，但仍响应托盘与全局热键事件以支持唤醒恢复！
        if is_minimized || viewport_phys.width.0 < 1.0 || viewport_phys.height.0 < 1.0 {
            let mut min_sink = AppCommandSink::default();
            for ev in events {
                if let Some(app_ev) = HostIoRuntime::translate_platform_event(ev, is_maximized) {
                    app.on_event(&app_ev, &mut ui_ctx, &mut min_sink);
                }
            }
            io_feedback.clear();
            host_io.execute_commands(
                &mut min_sink.system_commands,
                &mut min_sink.system_actions,
                &mut io_feedback,
            );
            frame_out.commands = min_sink.window_commands;
            frame_out.schedule = FrameSchedule::SleepUntilEvent;
            return frame_out;
        }

        let Some(rend) = renderer.as_mut() else {
            return frame_out;
        };

        // 2. 测量帧时间步进，驱动二阶弹簧物理与输入命中系统
        let now = Instant::now();
        let dt_secs = now.duration_since(last_tick).as_secs_f32().clamp(0.0005, 0.05);
        last_tick = now;

        let build_start = Instant::now();
        let mut sink = AppCommandSink::default();

        let interaction_res = interaction.process_events(
            events,
            &mut ui_ctx,
            rend.text_engine_mut(),
            scale_factor,
        );
        sink.window_commands.extend(interaction_res.window_commands);

        for ev in events {
            if let Some(app_ev) = HostIoRuntime::translate_platform_event(ev, is_maximized) {
                app.on_event(&app_ev, &mut ui_ctx, &mut sink);
            }
        }

        if !interaction_res.actions.is_empty() {
            app.on_actions(&interaction_res.actions, &mut ui_ctx, &mut sink);
        }

        let springs_moving = ui_ctx.advance_animations(dt_secs);
        app.on_tick(dt_secs, &mut ui_ctx, &mut sink);

        io_feedback.clear();
        host_io.execute_commands(
            &mut sink.system_commands,
            &mut sink.system_actions,
            &mut io_feedback,
        );
        for fb in &io_feedback {
            app.on_event(fb, &mut ui_ctx, &mut sink);
        }
        if sink.window_commands.contains(&WindowCommand::Close) {
            host_io.shutdown();
        }

        for diag in &sink.diag_commands {
            match diag {
                EngineDiagCommand::SimulateDeviceRemoved => {
                    rend.trigger_simulated_device_removed();
                }
                EngineDiagCommand::ToggleWarpBackend => {
                    if let Err(e) = rend.toggle_warp_backend() {
                        log_diagnostic_error(&format!("toggle_warp_backend error: {e}"));
                    }
                }
            }
        }

        // 3. 构建声明式视图树（Base + 可选 Overlays） -> Taffy 布局 -> 物理像素整数对齐 -> 无状态图元合批
        metrics.scale_factor = scale_factor;
        metrics.viewport_logical = viewport_phys.to_logical(scale_factor);
        metrics.pointer_pos = interaction.pointer_pos;
        metrics.is_maximized = is_maximized;
        let root_el = app.view(&mut ui_ctx, &metrics);
        let overlay_els = app.overlays(&mut ui_ctx, &metrics);

        scene.clear();
        scene.clear_color = ui_ctx.palette().bg_canvas;

        let mut artifacts = layout_pipe.evaluate_and_emit(
            &root_el,
            viewport_phys,
            scale_factor,
            &mut ui_ctx,
            &mut interaction,
            rend.text_engine_mut(),
            &mut scene,
        );
        if !overlay_els.is_empty() {
            layout_pipe.evaluate_overlays_and_emit(
                &overlay_els,
                viewport_phys,
                scale_factor,
                &mut ui_ctx,
                &mut interaction,
                rend.text_engine_mut(),
                &mut scene,
                &mut artifacts,
            );
        }
        emit_window_outer_chrome_border(
            viewport_phys,
            scale_factor,
            is_maximized,
            !overlay_els.is_empty(),
            &ui_ctx,
            &mut scene,
        );

        let build_elapsed_ms = build_start.elapsed().as_secs_f32() * 1000.0;
        metrics.frame_build_ms = metrics.frame_build_ms * 0.7 + build_elapsed_ms * 0.3;

        if ui_ctx.inspector_open {
            let tel = rend.telemetry();
            emit_f12_inspector_overlay(
                &artifacts.inspector_boxes,
                viewport_phys,
                scale_factor,
                metrics.frame_build_ms,
                &tel,
                &mut scene,
            );
        }

        // 4. 提交 D3D11 单帧绘制（常规帧严格 2 DrawCalls；开启浮层或 F12 透视镜时 <= 4 DrawCalls！）
        let has_resize_in_batch = events
            .iter()
            .any(|e| matches!(e, PlatformEvent::Resized { .. } | PlatformEvent::DpiChanged { .. }));
        match rend.render_scene(&scene, viewport_phys, scale_factor, !has_resize_in_batch) {
            Ok(dc) => {
                let tel = rend.telemetry();
                metrics.draw_calls = dc;
                metrics.backend_label = tel.backend.label();
                metrics.adapter_name = tel.adapter_name;
                metrics.uses_direct_composition = tel.uses_direct_composition;
                metrics.atlas_occupancy_pct = tel.atlas_occupancy_ratio * 100.0;
                metrics.atlas_entries = tel.atlas_entries;
                metrics.device_recoveries = tel.device_recovery_count;
                metrics.resolved_fonts = tel.resolved_fonts;
            }
            Err(e) => {
                log_diagnostic_error(&format!("render_scene error: {e}"));
            }
        }

        // 5. 返回平台层调度指令：首帧同步真实 GPU 遥测后立即进入 WaitMessage 阻塞休眠（静止 CPU = 0.0%！）
        let needs_initial_telemetry_paint = !telemetry_primed && metrics.atlas_entries > 0;
        if needs_initial_telemetry_paint {
            telemetry_primed = true;
        }
        let keep_animating = springs_moving
            || ui_ctx.has_active_animations()
            || sink.force_continuous_tick
            || needs_initial_telemetry_paint;
        frame_out.schedule = if keep_animating {
            FrameSchedule::ContinueAnimation
        } else {
            FrameSchedule::SleepUntilEvent
        };
        frame_out.cursor = interaction.current_cursor(&ui_ctx);
        frame_out.hit_regions = artifacts.hit_regions;
        frame_out.active_ime_caret = artifacts.active_ime_caret;
        frame_out.commands = sink.window_commands;
        frame_out
    })
}
