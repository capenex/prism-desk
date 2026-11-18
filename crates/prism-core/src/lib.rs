pub mod builder;
pub mod context;
pub mod devtools;
pub mod executor;
pub mod interaction;
pub mod layout_engine;
pub mod primitives;
pub mod system_action;
pub mod theme;

pub use builder::{col, divider, label, overlay_at, row, spacer, BoxStyle};
pub use system_action::{ClipboardProvider, MemoryClipboard, SystemAction};

pub use context::{TextInputState, UiContext, VirtualListState, WidgetId};
pub use executor::BackgroundExecutor;
pub use interaction::DispatchedAction;
pub use primitives::{
    Align, Axis, CanvasPainter, Div, Element, ImageSource, ImageSvg, Justify, ShaderCanvas, Text,
    TextInput, VectorIcon, VirtualList,
};
pub use prism_platform_win32::{install_crash_hook, WakeHandle, WindowCommand, WindowConfig};
pub use prism_renderer_d3d11::{save_headless_png, FontRole, RendererBackend, RendererTelemetry};
pub use theme::{ThemeId, ThemePalette};

use devtools::emit_f12_inspector_overlay;
use interaction::InteractionSystem;
use layout_engine::LayoutPipeline;
use prism_math::{Color, Corners, LogicalPx, PhysicalPx, Rect, ScaleFactor, Size};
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

pub struct AppCommandSink {
    pub window_commands: Vec<WindowCommand>,
    pub diag_commands: Vec<EngineDiagCommand>,
    pub force_continuous_tick: bool,
}

impl Default for AppCommandSink {
    fn default() -> Self {
        Self {
            window_commands: Vec::new(),
            diag_commands: Vec::new(),
            force_continuous_tick: false,
        }
    }
}

pub trait PrismApplication: 'static {
    fn on_init(&mut self, _ctx: &mut UiContext, _wake: WakeHandle) {}

    fn on_actions(
        &mut self,
        actions: &[DispatchedAction],
        ctx: &mut UiContext,
        sink: &mut AppCommandSink,
    );

    fn on_tick(&mut self, _dt_secs: f32, _ctx: &mut UiContext, _sink: &mut AppCommandSink) {}

    fn view(&mut self, ctx: &mut UiContext, metrics: &EngineFrameMetrics) -> Element;
}

/// 为无边框根窗口叠加与圆角裁切严丝合缝的 1px 外轮廓描边（并入同一 Base SDF 批次，0 额外 DrawCall）
fn emit_window_outer_chrome_border(
    viewport_phys: Size<PhysicalPx>,
    scale: ScaleFactor,
    is_maximized: bool,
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
        layer: PaintLayer::Base,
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
    let mut pipe = LayoutPipeline::new();
    let mut interaction = InteractionSystem::default();
    let mut scene = ScenePrimitiveList::default();
    scene.clear_color = ctx.palette().bg_canvas;
    let mut text_engine = prism_renderer_d3d11::DirectWriteTextEngine::new()?;
    let vp = Size::new(PhysicalPx(width as f32), PhysicalPx(height as f32));
    let artifacts = pipe.evaluate_and_emit(
        root,
        vp,
        scale,
        ctx,
        &mut interaction,
        &mut text_engine,
        &mut scene,
    );
    emit_window_outer_chrome_border(vp, scale, false, ctx, &mut scene);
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
                }
                PlatformEvent::DpiChanged {
                    scale_factor: sf,
                    physical_size,
                } => {
                    scale_factor = sf;
                    viewport_phys = physical_size;
                    is_minimized = false;
                }
                PlatformEvent::CloseRequested => {
                    should_exit = true;
                }
                _ => {}
            }
        }

        if should_exit {
            frame_out.schedule = FrameSchedule::Exit;
            return frame_out;
        }

        // 窗口最小化（0x0）期间暂停交换链缩放与 GPU 绘制，保持 0.0% CPU 阻塞挂起
        if is_minimized || viewport_phys.width.0 < 1.0 || viewport_phys.height.0 < 1.0 {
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

        if !interaction_res.actions.is_empty() {
            app.on_actions(&interaction_res.actions, &mut ui_ctx, &mut sink);
        }

        let springs_moving = ui_ctx.advance_animations(dt_secs);
        app.on_tick(dt_secs, &mut ui_ctx, &mut sink);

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

        // 3. 构建声明式视图树 -> Taffy 布局 -> 物理像素整数对齐 -> 无状态图元合批
        metrics.scale_factor = scale_factor;
        metrics.is_maximized = is_maximized;
        let root_el = app.view(&mut ui_ctx, &metrics);

        scene.clear();
        scene.clear_color = ui_ctx.palette().bg_canvas;

        let artifacts = layout_pipe.evaluate_and_emit(
            &root_el,
            viewport_phys,
            scale_factor,
            &mut ui_ctx,
            &mut interaction,
            rend.text_engine_mut(),
            &mut scene,
        );
        emit_window_outer_chrome_border(
            viewport_phys,
            scale_factor,
            is_maximized,
            &ui_ctx,
            &mut scene,
        );

        let build_elapsed_ms = build_start.elapsed().as_secs_f32() * 1000.0;
        // 指数移动平滑展示帧构建耗时，避免瞬时抖动跳字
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

        // 4. 提交 D3D11 单帧绘制（常规帧严格 2 DrawCalls；开启 F12 透视镜时 4 DrawCalls！）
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

#[cfg(test)]
mod tests {
    use super::*;
    use prism_math::Color;
    use prism_renderer_d3d11::render_headless_rgba8;

    #[test]
    fn passthrough_hole_punches_exact_zero_rgba_over_opaque_ancestors() {
        let mut ctx = UiContext::new(ThemeId::NordicFrost);
        let pal = ctx.palette();
        let scale = ScaleFactor::new(1.5);
        let width = 600u32;
        let height = 450u32;

        // Opaque Root Canvas -> Opaque White Surface Card -> Transparent Passthrough Hole
        let root: Element = Div::col()
            .width_full()
            .height_full()
            .padding_all(24.0)
            .bg(pal.bg_canvas)
            .child(
                Div::col()
                    .flex_grow(1.0)
                    .padding_all(20.0)
                    .radius(12.0)
                    .bg(pal.bg_card)
                    .border(1.0, pal.border_subtle)
                    .shadow(14.0, 4.0, pal.shadow_card)
                    .child(Text::new("Card Header").size(14.0).color(pal.text_primary))
                    .child(
                        Div::col()
                            .flex_grow(1.0)
                            .radius(10.0)
                            .border(1.5, pal.accent_primary)
                            .passthrough_hole(true),
                    ),
            )
            .into();

        let mut pipe = LayoutPipeline::new();
        let mut interaction = InteractionSystem::default();
        let mut scene = ScenePrimitiveList::default();
        scene.clear_color = pal.bg_canvas;
        let mut text_engine = prism_renderer_d3d11::DirectWriteTextEngine::new().expect("dwrite");
        let vp = Size::new(PhysicalPx(width as f32), PhysicalPx(height as f32));

        let artifacts = pipe.evaluate_and_emit(
            &root,
            vp,
            scale,
            &mut ctx,
            &mut interaction,
            &mut text_engine,
            &mut scene,
        );

        assert_eq!(
            artifacts.hit_regions.passthrough_rects.len(),
            1,
            "Passthrough hit-test region must be emitted"
        );
        assert!(
            scene.punch_out_hole.is_some(),
            "ScenePrimitiveList must carry punch_out_hole"
        );

        let buf =
            render_headless_rgba8(&scene, width, height, scale, true).expect("render headless");

        let pixel_at = |x: u32, y: u32| -> [u8; 4] {
            let idx = ((y * width + x) * 4) as usize;
            [buf[idx], buf[idx + 1], buf[idx + 2], buf[idx + 3]]
        };

        // 1. Opaque outer canvas & card header must have Alpha == 255
        assert_eq!(pixel_at(10, 10)[3], 255, "Root canvas outside hole must be opaque");
        assert_eq!(pixel_at(80, 60)[3], 255, "Card header outside hole must be opaque");

        // 2. Center of passthrough hole must be exact RGBA = (0, 0, 0, 0) for DirectComposition see-through!
        assert_eq!(
            pixel_at(width / 2, height / 2 + 40),
            [0, 0, 0, 0],
            "Passthrough hole interior must erase opaque root & card backgrounds to exact RGBA=(0,0,0,0)"
        );

        let _ = Color::TRANSPARENT;
    }

    #[test]
    fn utf8_cjk_emoji_text_input_click_ime_and_edit_never_panic() {
        use prism_math::Point;
        use prism_platform_win32::{KeyCode, Modifiers, MouseButton};

        let mut ctx = UiContext::new(ThemeId::NordicFrost);
        let pal = ctx.palette();
        let scale = ScaleFactor::new(1.5);
        let vp = Size::new(PhysicalPx(900.0), PhysicalPx(300.0));
        let mut pipe = LayoutPipeline::new();
        let mut interaction = InteractionSystem::default();
        let mut scene = ScenePrimitiveList::default();
        let mut text_engine = prism_renderer_d3d11::DirectWriteTextEngine::new().expect("dwrite");

        let input_id = WidgetId::from_label("cjk_stress_input");
        let sample = "双子星轻量引擎 · 点击体验中文输入法候选框紧贴光标🚀✨";

        for iter in 0..120usize {
            let root: Element = Div::col()
                .width_full()
                .height_full()
                .padding_all(20.0)
                .bg(pal.bg_canvas)
                .child(TextInput::new(input_id).default_value(sample).height(38.0))
                .into();

            scene.clear();
            let _ = pipe.evaluate_and_emit(
                &root,
                vp,
                scale,
                &mut ctx,
                &mut interaction,
                &mut text_engine,
                &mut scene,
            );

            let click_x = 10.0 + (iter as f32) * 4.3;
            let evs = [
                PlatformEvent::PointerDown {
                    position: Point::new(LogicalPx(click_x), LogicalPx(38.0)),
                    button: MouseButton::Left,
                    modifiers: if iter % 3 == 0 {
                        Modifiers::SHIFT
                    } else {
                        Modifiers::empty()
                    },
                },
                PlatformEvent::PointerUp {
                    position: Point::new(LogicalPx(click_x), LogicalPx(38.0)),
                    button: MouseButton::Left,
                    modifiers: Modifiers::empty(),
                },
                PlatformEvent::ImePreedit {
                    text: "shuangzixing双子星🎯".to_string(),
                    cursor_utf16: iter % 25,
                },
                PlatformEvent::ImeCommit("星辰".to_string()),
                PlatformEvent::KeyDown {
                    key: KeyCode::Backspace,
                    modifiers: Modifiers::empty(),
                },
                PlatformEvent::KeyDown {
                    key: KeyCode::Left,
                    modifiers: Modifiers::SHIFT,
                },
                PlatformEvent::KeyDown {
                    key: KeyCode::Delete,
                    modifiers: Modifiers::empty(),
                },
            ];
            let _ = interaction.process_events(&evs, &mut ctx, &mut text_engine, scale);
        }

        // Final commit after 120 fuzz iterations to confirm focus & insertion still work cleanly
        let _ = interaction.process_events(
            &[
                PlatformEvent::PointerDown {
                    position: Point::new(LogicalPx(40.0), LogicalPx(38.0)),
                    button: MouseButton::Left,
                    modifiers: Modifiers::empty(),
                },
                PlatformEvent::PointerUp {
                    position: Point::new(LogicalPx(40.0), LogicalPx(38.0)),
                    button: MouseButton::Left,
                    modifiers: Modifiers::empty(),
                },
                PlatformEvent::ImeCommit("双子星稳如泰山✨".to_string()),
            ],
            &mut ctx,
            &mut text_engine,
            scale,
        );
        let st = ctx.text_input(input_id, sample);
        assert!(st.text.contains("双子星稳如泰山✨"));
        assert!(st.cursor_chars <= st.char_len());
    }

    #[test]
    fn stage1_image_svg_and_emoji_text_render_without_dark_fringes() {
        let mut ctx = UiContext::new(ThemeId::NordicFrost);
        let pal = ctx.palette();
        let scale = ScaleFactor::new(1.5);
        let width = 480u32;
        let height = 220u32;

        // Valid 2x2 32bpp semi-transparent white BMP (BGRA = [255, 255, 255, 128])
        let mut white_bmp = Vec::with_capacity(70);
        white_bmp.extend_from_slice(b"BM");
        white_bmp.extend_from_slice(&(70u32).to_le_bytes());
        white_bmp.extend_from_slice(&0u32.to_le_bytes());
        white_bmp.extend_from_slice(&(54u32).to_le_bytes());
        white_bmp.extend_from_slice(&(40u32).to_le_bytes());
        white_bmp.extend_from_slice(&(2i32).to_le_bytes());
        white_bmp.extend_from_slice(&(-2i32).to_le_bytes());
        white_bmp.extend_from_slice(&(1u16).to_le_bytes());
        white_bmp.extend_from_slice(&(32u16).to_le_bytes());
        white_bmp.extend_from_slice(&0u32.to_le_bytes());
        white_bmp.extend_from_slice(&(16u32).to_le_bytes());
        white_bmp.extend_from_slice(&2835i32.to_le_bytes());
        white_bmp.extend_from_slice(&2835i32.to_le_bytes());
        white_bmp.extend_from_slice(&0u32.to_le_bytes());
        white_bmp.extend_from_slice(&0u32.to_le_bytes());
        for _ in 0..4 {
            white_bmp.extend_from_slice(&[255, 255, 255, 128]);
        }

        let white_svg = r##"<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="10" fill="#FFFFFF" fill-opacity="0.5"/></svg>"##;

        let root: Element = Div::col()
            .width_full()
            .height_full()
            .padding_all(16.0)
            .bg(Color::WHITE)
            .gap(10.0)
            .child(
                Text::new("Stage 1 彩色混排 🚀 ✨ 🎨 ⚡")
                    .size(15.0)
                    .semibold()
                    .color(pal.text_primary),
            )
            .child(
                Div::row()
                    .gap(12.0)
                    .child(ImageSvg::image_bytes(white_bmp, 32.0, 32.0))
                    .child(ImageSvg::svg(white_svg, 32.0))
                    .child(ImageSvg::svg_tinted(white_svg, 24.0, pal.accent_primary)),
            )
            .into();

        let mut pipe = LayoutPipeline::new();
        let mut interaction = InteractionSystem::default();
        let mut scene = ScenePrimitiveList::default();
        scene.clear_color = Color::WHITE;
        let mut text_engine = prism_renderer_d3d11::DirectWriteTextEngine::new().expect("dwrite");
        let vp = Size::new(PhysicalPx(width as f32), PhysicalPx(height as f32));

        let _ = pipe.evaluate_and_emit(
            &root,
            vp,
            scale,
            &mut ctx,
            &mut interaction,
            &mut text_engine,
            &mut scene,
        );
        assert_eq!(scene.bitmaps.len(), 3);

        let buf = render_headless_rgba8(&scene, width, height, scale, true).expect("render");
        // Verify 50% semi-transparent white BMP & SVG over pure white card stay pure white (>= 253) with zero dark fringe!
        for sample_x in [40u32, 110u32] {
            let sample_y = 95u32;
            let idx = ((sample_y * width + sample_x) * 4) as usize;
            let px = &buf[idx..idx + 4];
            assert!(
                px[0] >= 253 && px[1] >= 253 && px[2] >= 253 && px[3] == 255,
                "50% white premul bitmap/SVG over white card darkened at ({sample_x},{sample_y}): {px:?}"
            );
        }
    }
}
