pub mod builder;
pub mod context;
pub mod devtools;
pub mod executor;
mod headless_render;
pub mod host_io;
pub mod interaction;
mod interaction_text;
pub mod layout_engine;
pub mod primitives;
pub mod system_action;
pub mod theme;
pub mod virtual_list_index;

#[cfg(test)]
mod core_tests;
#[cfg(test)]
mod m3_text_tests;
#[cfg(test)]
mod v04_tests;

pub use builder::{col, divider, label, overlay_at, row, spacer, BoxStyle};
pub use context::{TextInputState, TextSelectionState, UiContext, VirtualListState, WidgetId};
pub use executor::BackgroundExecutor;
pub use headless_render::{
    render_app_headless_png, render_element_headless_png,
    render_element_with_backdrop_headless_png, render_element_with_overlays_headless_png,
    HeadlessAppDriver,
};
pub use host_io::{AppEvent, SystemIoCommand};
pub use interaction::{DispatchedAction, DragEvent, DragPhase};
pub use primitives::{
    Align, Axis, CanvasPainter, Div, Element, ImageFit, ImageSource, ImageSvg, Justify,
    ShaderCanvas, SpanStyle, Text, TextInput, TextSpan, VectorIcon, VirtualList,
};
pub use prism_platform_win32::{
    decode_placement, encode_placement, enumerate_monitor_work_areas, install_crash_hook,
    load_placement_file, query_system_theme, sanitize_and_clamp_placement, save_placement_file,
    AudioSpectrumSnapshot, ClipboardError, ClipboardPayload, CursorIcon, DropFilesEvent,
    GlobalHotkeySpec, HotkeyEvent, HotkeyModifiers, KeyCode, Modifiers, MonitorWorkArea,
    MouseButton, PlacementError, PlatformEvent, SystemThemeInfo, TrayEvent, TrayIconSpec,
    TrayMenuItem, WakeHandle, WasapiLoopbackCapture, WindowCommand, WindowConfig,
    WindowPlacementState,
};
pub use prism_renderer_d3d11::{
    save_headless_png, ClickPulseSpec, FluidFieldInput, FluidSimMode, FontRole, MetaballFieldSpec,
    MetaballOrb, RendererBackend, RendererTelemetry, SceneBackdrop, ThemeTransitionSpec,
    WidgetFxMode, MAX_METABALLS,
};
pub use system_action::{
    drain_clipboard_actions, ClipboardProvider, MemoryClipboard, SystemAction, SystemClipboard,
};
pub use theme::{ThemeId, ThemePalette};
pub use virtual_list_index::VariableHeightIndex;

use devtools::emit_f12_inspector_overlay;
use headless_render::emit_window_outer_chrome_border;
use host_io::HostIoRuntime;
use interaction::InteractionSystem;
use layout_engine::LayoutPipeline;
use prism_math::{LogicalPx, PhysicalPx, Point, ScaleFactor, Size};
use prism_platform_win32::{
    log_diagnostic_error, run_window_loop, FrameOutput, FrameSchedule,
};
use prism_renderer_d3d11::{D3d11Renderer, ScenePrimitiveList};
use std::time::Instant;

/// 实时传递给业务层展示状态栏的引擎帧级诊断快照（无任何底层平台句柄泄漏）
#[derive(Debug, Clone)]
pub struct EngineFrameMetrics {
    pub draw_calls: u32,
    pub frame_build_ms: f32,
    pub layout_ms: f32,
    pub text_shape_ms: f32,
    pub gpu_submit_ms: f32,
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
            layout_ms: 0.0,
            text_shape_ms: 0.0,
            gpu_submit_ms: 0.0,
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
    fn on_event(&mut self, _event: &AppEvent, _ctx: &mut UiContext, _sink: &mut AppCommandSink) {}
    fn on_actions(&mut self, actions: &[DispatchedAction], ctx: &mut UiContext, sink: &mut AppCommandSink);
    fn on_tick(&mut self, _dt_secs: f32, _ctx: &mut UiContext, _sink: &mut AppCommandSink) {}
    fn view(&mut self, ctx: &mut UiContext, metrics: &EngineFrameMetrics) -> Element;

    /// 可选顶层弹出层叠加树列表（如 `overlay_at`、`modal_view`、`context_menu_view`、`tooltip_view`、`toast_stack_view`）。
    /// 每个元素作为独立全视口根节点布局，按顺序发射至 `PaintLayer::Overlay`（置于 Base 文本与图标之上），且命中优先级高于主视图树。
    fn overlays(&mut self, _ctx: &mut UiContext, _metrics: &EngineFrameMetrics) -> Vec<Element> { Vec::new() }
    /// 可选纯 GPU 氛围毛玻璃底图参数（返回 `Some(SceneBackdrop)` 后自动启用 13-tap 双程高斯模糊缓存与玻璃卡片采样）。
    fn backdrop(&self, _ctx: &UiContext) -> Option<SceneBackdrop> { None }
    /// 可选纯 GPU 径向波纹切主题转场参数（默认 `None` 时稳态 0 开销、0 额外 DrawCall）。
    fn theme_transition(&self, _ctx: &UiContext) -> Option<ThemeTransitionSpec> { None }
    /// 可选纯 GPU 点击高光脉冲参数（默认 `None` 时稳态 0 开销、0 额外 DrawCall）。
    fn click_pulse(&self, _ctx: &UiContext) -> Option<ClickPulseSpec> { None }
    /// 可选液态玻璃流体动效参数 `(time_secs, flow_intensity)`（默认 `(0.0, 0.0)` 静态零扰动）。
    fn fluid_params(&self, _ctx: &UiContext) -> (f32, f32) { (0.0, 0.0) }
    /// 可选 GPU 128×128 真·二维阻尼波动方程 + 交互式冷凝水雾物理场输入（默认 `None` 时 0 显存、0 额外 DrawCall）。
    fn fluid_field_input(&self, _ctx: &UiContext) -> Option<FluidFieldInput> { None }
    /// 可选 Smooth-Min 多水滴隐式液桥拓扑场（默认 `None` 时 0 额外开销）。
    fn metaball_field(&self, _ctx: &UiContext) -> Option<MetaballFieldSpec> { None }
    /// 按需唤醒硬件 VSync 动效帧：返回 `true` 时直走 DXGI `Present(1, 0)` 锁步推进；返回 `false` 立即 `WaitMessage` 休眠（0.000% 空闲 CPU）。
    fn needs_animation_frame(&self) -> bool { false }
}

/// 计算单帧物理时间步长：从静止休眠唤醒首帧（`!was_animating`）夹紧上限至 `0.008s`（`<= 0.012s`），
/// 防止静止数秒后点击按钮首帧吃到 `0.050s` 造成弹簧/波纹瞬跳；连续动画帧按 `[0.0005, 0.05]` 平滑推进。
#[inline]
pub(crate) fn compute_frame_dt_secs(raw_dt_secs: f32, was_animating: bool) -> f32 {
    let max_dt = if was_animating { 0.05 } else { 0.008 };
    raw_dt_secs.clamp(0.0005, max_dt)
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
    let (mut is_maximized, mut is_minimized, mut initialized, mut telemetry_primed) =
        (false, false, false, false);
    let mut was_animating = false;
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
            was_animating = false;
            frame_out.commands = min_sink.window_commands;
            frame_out.schedule = FrameSchedule::SleepUntilEvent;
            return frame_out;
        }

        let Some(rend) = renderer.as_mut() else {
            return frame_out;
        };

        // 2. 测量帧时间步进：从静止休眠唤醒首帧夹紧 dt <= 0.008s 防止弹簧瞬跳
        let now = Instant::now();
        let dt_secs = compute_frame_dt_secs(now.duration_since(last_tick).as_secs_f32(), was_animating);
        last_tick = now;

        let build_start = Instant::now();
        let mut sink = AppCommandSink::default();
        ui_ctx.scale_factor = scale_factor;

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
        for drag in &interaction_res.drags {
            app.on_event(&AppEvent::Drag(*drag), &mut ui_ctx, &mut sink);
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
        scene.backdrop = app.backdrop(&ui_ctx);
        scene.cursor_pos = ui_ctx
            .pointer_pos
            .or(interaction.pointer_pos)
            .map(|pt| pt.to_physical(scale_factor));
        scene.theme_transition = app.theme_transition(&ui_ctx);
        scene.click_pulse = app.click_pulse(&ui_ctx);
        let (fluid_time, fluid_intensity) = app.fluid_params(&ui_ctx);
        scene.fluid_time = fluid_time;
        scene.fluid_intensity = fluid_intensity;
        scene.fluid_field = app.fluid_field_input(&ui_ctx);
        scene.metaball_field = app.metaball_field(&ui_ctx);

        let layout_start = Instant::now();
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
        let layout_elapsed_ms = layout_start.elapsed().as_secs_f32() * 1000.0;
        metrics.layout_ms = metrics.layout_ms * 0.7 + layout_elapsed_ms * 0.3;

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
                &metrics,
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
                metrics.text_shape_ms = tel.text_shape_ms;
                metrics.gpu_submit_ms = tel.gpu_submit_ms;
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
            || app.needs_animation_frame()
            || sink.force_continuous_tick
            || needs_initial_telemetry_paint;
        was_animating = keep_animating;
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
