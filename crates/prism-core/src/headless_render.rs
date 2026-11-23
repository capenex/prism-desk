//! 无窗口离屏 PNG 快照渲染与无边框窗口外轮廓描边发射（与实机主循环共享 100% 一致管线）

use crate::context::{UiContext, WidgetId};
use crate::devtools::emit_f12_inspector_overlay;
use crate::host_io::HostIoRuntime;
use crate::interaction::{DispatchedAction, HitTarget, InteractionSystem, InteractiveKind};
use crate::layout_engine::LayoutPipeline;
use crate::primitives::Element;
use crate::{AppCommandSink, EngineFrameMetrics, PrismApplication};
use prism_math::{Color, Corners, LogicalPx, PhysicalPx, Point, Rect, ScaleFactor, Size};
use prism_platform_win32::PlatformEvent;
use prism_renderer_d3d11::{
    save_headless_png, ClickPulseSpec, FluidFieldInput, HeadlessSession, HotReloadReport,
    MaterialId, MetaballFieldSpec, OffscreenPassSpec, PaintLayer, RendererBackend,
    RendererTelemetry, SceneBackdrop, ScenePrimitiveList, SdfRectPrimitive,
};

/// 为无边框根窗口叠加与圆角裁切严丝合缝的 1px 外轮廓描边（无浮层时并入 Base SDF 批次，0 额外 DrawCall）
pub(crate) fn emit_window_outer_chrome_border(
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
        immune_to_punch_hole: true,
        ..Default::default()
    });
}

/// 无窗口离屏渲染任意声明式 Element 树为 PNG 快照（自动化视觉回归专用）
pub fn render_element_headless_png(
    root: &Element, ctx: &mut UiContext, width: u32, height: u32,
    scale: ScaleFactor, force_warp: bool, out_path: &std::path::Path,
) -> Result<(), String> {
    render_element_with_backdrop_and_pulse_headless_png(
        root, &[], None, None, (0.0, 0.0), None, None, Vec::new(), ctx, width, height, scale, force_warp, out_path,
    )
}

/// 无窗口离屏渲染主视图树 + 任意数量顶层叠加层（`overlays`）为 PNG 快照
#[allow(clippy::too_many_arguments)]
pub fn render_element_with_overlays_headless_png(
    root: &Element, overlays: &[Element], ctx: &mut UiContext, width: u32, height: u32,
    scale: ScaleFactor, force_warp: bool, out_path: &std::path::Path,
) -> Result<(), String> {
    render_element_with_backdrop_and_pulse_headless_png(
        root, overlays, None, None, (0.0, 0.0), None, None, Vec::new(), ctx, width, height, scale, force_warp, out_path,
    )
}

/// 无窗口离屏渲染主视图树 + 顶层叠加层 + 可选纯 GPU 毛玻璃氛围底图（`SceneBackdrop`）为 PNG 快照
#[allow(clippy::too_many_arguments)]
pub fn render_element_with_backdrop_headless_png(
    root: &Element, overlays: &[Element], backdrop: Option<SceneBackdrop>, ctx: &mut UiContext,
    width: u32, height: u32, scale: ScaleFactor, force_warp: bool, out_path: &std::path::Path,
) -> Result<(), String> {
    render_element_with_backdrop_and_pulse_headless_png(
        root, overlays, backdrop, None, (0.0, 0.0), None, None, Vec::new(), ctx, width, height, scale, force_warp, out_path,
    )
}

/// 无窗口离屏渲染主视图树 + 自定义离屏乒乓/计算通道列表（`offscreen_passes`）为 PNG 快照
#[allow(clippy::too_many_arguments)]
pub fn render_element_with_offscreen_headless_png(
    root: &Element, overlays: &[Element], offscreen_passes: Vec<OffscreenPassSpec>,
    fluid_time: f32, ctx: &mut UiContext, width: u32, height: u32,
    scale: ScaleFactor, force_warp: bool, out_path: &std::path::Path,
) -> Result<(), String> {
    render_element_with_backdrop_and_pulse_headless_png(
        root, overlays, None, None, (fluid_time, 0.0), None, None, offscreen_passes,
        ctx, width, height, scale, force_warp, out_path,
    )
}

#[allow(clippy::too_many_arguments)]
fn render_element_with_backdrop_and_pulse_headless_png(
    root: &Element, overlays: &[Element], backdrop: Option<SceneBackdrop>,
    click_pulse: Option<ClickPulseSpec>, fluid_params: (f32, f32),
    fluid_field: Option<FluidFieldInput>, metaball_field: Option<MetaballFieldSpec>,
    offscreen_passes: Vec<OffscreenPassSpec>,
    ctx: &mut UiContext, width: u32,
    height: u32, scale: ScaleFactor, force_warp: bool, out_path: &std::path::Path,
) -> Result<(), String> {
    let mut pipe = LayoutPipeline::new();
    let mut interaction = InteractionSystem::default();
    let mut scene = ScenePrimitiveList {
        clear_color: ctx.palette().bg_canvas,
        backdrop,
        cursor_pos: ctx.pointer_pos.map(|pt| pt.to_physical(scale)),
        click_pulse,
        fluid_time: fluid_params.0,
        fluid_intensity: fluid_params.1,
        fluid_field,
        metaball_field,
        offscreen_passes,
        ..Default::default()
    };
    let mut text_engine = prism_renderer_d3d11::DirectWriteTextEngine::new()?;
    let vp = Size::new(PhysicalPx(width as f32), PhysicalPx(height as f32));
    let layout_start = std::time::Instant::now();
    let mut artifacts = pipe.evaluate_and_emit(
        root, vp, scale, ctx, &mut interaction, &mut text_engine, &mut scene,
    );
    if !overlays.is_empty() {
        pipe.evaluate_overlays_and_emit(
            overlays, vp, scale, ctx, &mut interaction, &mut text_engine, &mut scene, &mut artifacts,
        );
    }
    let layout_ms = layout_start.elapsed().as_secs_f32() * 1000.0;
    emit_window_outer_chrome_border(vp, scale, false, !overlays.is_empty(), ctx, &mut scene);
    if ctx.inspector_open {
        let glyphs = scene.texts.iter().map(|t| t.text.chars().count()).sum::<usize>()
            + scene.rich_texts.iter().flat_map(|rt| rt.spans.iter()).map(|s| s.text.chars().count()).sum::<usize>()
            + scene.bitmaps.len();
        let tel = RendererTelemetry {
            backend: if force_warp { RendererBackend::WarpSoftware } else { RendererBackend::HardwareD3d11 },
            adapter_name: "Headless Offscreen Target".to_string(),
            uses_direct_composition: false,
            draw_calls_last_frame: if scene.backdrop.is_some() { 3 } else { 4 },
            sdf_instances_last_frame: scene.sdf_rects.len() + scene.sdf_segments.len(),
            glyph_instances_last_frame: glyphs,
            atlas_occupancy_ratio: 0.016,
            atlas_entries: 180 + scene.bitmaps.len(),
            device_recovery_count: 0,
            resolved_fonts: text_engine.resolved_font_summary(),
            text_shape_ms: 0.0,
            gpu_submit_ms: 0.0,
        };
        let hud = EngineFrameMetrics { frame_build_ms: 0.21, layout_ms, ..Default::default() };
        emit_f12_inspector_overlay(&artifacts.inspector_boxes, vp, scale, &hud, &tel, &mut scene);
    }
    save_headless_png(out_path, &scene, width, height, scale, force_warp)
}

/// 直接离屏渲染完整 `PrismApplication`（自动采集 `view`、`overlays`、`backdrop` 与 `click_pulse`），确保离屏 PNG 与实机 100% 一致
pub fn render_app_headless_png<A: PrismApplication>(
    app: &mut A,
    ctx: &mut UiContext,
    width: u32,
    height: u32,
    scale: ScaleFactor,
    force_warp: bool,
    out_path: &std::path::Path,
) -> Result<(), String> {
    let vp = Size::new(PhysicalPx(width as f32), PhysicalPx(height as f32));
    ctx.scale_factor = scale;
    let backdrop = app.backdrop(ctx);
    let click_pulse = app.click_pulse(ctx);
    let fluid_params = app.fluid_params(ctx);
    let fluid_field = app.fluid_field_input(ctx);
    let metaball_field = app.metaball_field(ctx);
    let offscreen_passes = app.offscreen_passes(ctx);
    let metrics = EngineFrameMetrics {
        draw_calls: if backdrop.is_some() { 3 } else { 2 },
        scale_factor: scale,
        viewport_logical: vp.to_logical(scale),
        ..Default::default()
    };
    let root = app.view(ctx, &metrics);
    let overlays = app.overlays(ctx, &metrics);
    render_element_with_backdrop_and_pulse_headless_png(
        &root,
        &overlays,
        backdrop,
        click_pulse,
        fluid_params,
        fluid_field,
        metaball_field,
        offscreen_passes,
        ctx,
        width,
        height,
        scale,
        force_warp,
        out_path,
    )
}

/// 逐帧无窗口离屏应用驱动器：完整复刻实机 `run_app` 交互与动效管线并复用 `HeadlessSession` 输出 BGRA 帧
pub struct HeadlessAppDriver {
    session: HeadlessSession,
    layout_pipe: LayoutPipeline,
    interaction: InteractionSystem,
    scene: ScenePrimitiveList,
    metrics: EngineFrameMetrics,
    frame_bgra: Vec<u8>,
    last_actions: Vec<DispatchedAction>,
    scale: ScaleFactor,
    draw_cursor_overlay: bool,
}

impl HeadlessAppDriver {
    pub fn new(
        width: u32,
        height: u32,
        scale: ScaleFactor,
        force_warp: bool,
    ) -> Result<Self, String> {
        let session = HeadlessSession::new(width, height, force_warp)?;
        let vp = Size::new(
            PhysicalPx(session.width() as f32),
            PhysicalPx(session.height() as f32),
        );
        let metrics = EngineFrameMetrics {
            scale_factor: scale,
            viewport_logical: vp.to_logical(scale),
            ..Default::default()
        };
        let buf_len = (session.width() as usize) * (session.height() as usize) * 4;
        Ok(Self {
            session,
            layout_pipe: LayoutPipeline::new(),
            interaction: InteractionSystem::default(),
            scene: ScenePrimitiveList::default(),
            metrics,
            frame_bgra: Vec::with_capacity(buf_len),
            last_actions: Vec::with_capacity(8),
            scale,
            draw_cursor_overlay: true,
        })
    }

    pub fn set_draw_cursor_overlay(&mut self, enabled: bool) {
        self.draw_cursor_overlay = enabled;
    }

    pub fn register_material_dxbc(
        &mut self,
        id: MaterialId,
        dxbc: &[u8],
        dev_hlsl_path: Option<std::path::PathBuf>,
    ) -> Result<(), String> {
        self.session.register_material_dxbc(id, dxbc, dev_hlsl_path)
    }

    pub fn enable_material_hot_reload(&mut self, enabled: bool) {
        self.session.enable_material_hot_reload(enabled);
    }

    pub fn poll_material_hot_reload(&mut self) -> HotReloadReport {
        self.session.poll_material_hot_reload()
    }

    pub fn hit_targets(&self) -> &[HitTarget] {
        &self.interaction.hit_targets
    }

    pub fn hit_rect_by_id(&self, id: WidgetId) -> Option<Rect<LogicalPx>> {
        self.interaction
            .hit_targets
            .iter()
            .rev()
            .find(|h| h.id == id)
            .map(|h| h.rect)
    }

    pub fn hit_center_by_id(&self, id: WidgetId) -> Option<Point<LogicalPx>> {
        self.hit_rect_by_id(id).map(rect_center)
    }

    pub fn hit_center_by_action(&self, action_tag: u32) -> Option<Point<LogicalPx>> {
        self.interaction
            .hit_targets
            .iter()
            .rev()
            .find(|h| {
                matches!(h.kind, InteractiveKind::Clickable { action_tag: t } if t == action_tag)
                    || matches!(h.kind, InteractiveKind::Draggable { click_tag: Some(t), .. } if t == action_tag)
            })
            .map(|h| rect_center(h.rect))
    }

    pub fn last_actions(&self) -> &[DispatchedAction] {
        &self.last_actions
    }

    pub fn metrics(&self) -> &EngineFrameMetrics {
        &self.metrics
    }

    /// 推进单帧完整交互、弹簧动效、视图布局与真 D3D11 离屏绘制，返回本帧 BGRA 原始像素切片
    pub fn step_frame_bgra<A: PrismApplication>(
        &mut self,
        app: &mut A,
        ctx: &mut UiContext,
        events: &[PlatformEvent],
        dt_secs: f32,
    ) -> Result<&[u8], String> {
        let mut sink = AppCommandSink::default();
        ctx.scale_factor = self.scale;

        let interaction_res = self.interaction.process_events(
            events,
            ctx,
            self.session.text_engine_mut(),
            self.scale,
        );
        self.last_actions.clear();
        self.last_actions.extend_from_slice(&interaction_res.actions);

        for ev in events {
            if let Some(app_ev) = HostIoRuntime::translate_platform_event(ev, false) {
                app.on_event(&app_ev, ctx, &mut sink);
            }
        }
        for drag in &interaction_res.drags {
            app.on_event(&crate::host_io::AppEvent::Drag(*drag), ctx, &mut sink);
        }
        if !interaction_res.actions.is_empty() {
            app.on_actions(&interaction_res.actions, ctx, &mut sink);
        }

        let _springs_moving = ctx.advance_animations(dt_secs);
        app.on_tick(dt_secs, ctx, &mut sink);

        let vp = Size::new(
            PhysicalPx(self.session.width() as f32),
            PhysicalPx(self.session.height() as f32),
        );
        self.metrics.scale_factor = self.scale;
        self.metrics.viewport_logical = vp.to_logical(self.scale);
        self.metrics.pointer_pos = self.interaction.pointer_pos;
        self.metrics.is_maximized = false;

        let root_el = app.view(ctx, &self.metrics);
        let overlay_els = app.overlays(ctx, &self.metrics);

        self.scene.clear();
        self.scene.clear_color = ctx.palette().bg_canvas;
        self.scene.backdrop = app.backdrop(ctx);
        self.scene.cursor_pos = ctx
            .pointer_pos
            .or(self.interaction.pointer_pos)
            .map(|pt| pt.to_physical(self.scale));
        self.scene.theme_transition = app.theme_transition(ctx);
        self.scene.click_pulse = app.click_pulse(ctx);
        let (fluid_time, fluid_intensity) = app.fluid_params(ctx);
        self.scene.fluid_time = fluid_time;
        self.scene.fluid_intensity = fluid_intensity;
        self.scene.fluid_field = app.fluid_field_input(ctx);
        self.scene.metaball_field = app.metaball_field(ctx);
        self.scene.offscreen_passes = app.offscreen_passes(ctx);

        let layout_start = std::time::Instant::now();
        let mut artifacts = self.layout_pipe.evaluate_and_emit(
            &root_el,
            vp,
            self.scale,
            ctx,
            &mut self.interaction,
            self.session.text_engine_mut(),
            &mut self.scene,
        );
        if !overlay_els.is_empty() {
            self.layout_pipe.evaluate_overlays_and_emit(
                &overlay_els,
                vp,
                self.scale,
                ctx,
                &mut self.interaction,
                self.session.text_engine_mut(),
                &mut self.scene,
                &mut artifacts,
            );
        }
        self.metrics.layout_ms = layout_start.elapsed().as_secs_f32() * 1000.0;

        emit_window_outer_chrome_border(
            vp,
            self.scale,
            false,
            !overlay_els.is_empty(),
            ctx,
            &mut self.scene,
        );

        let dc = self
            .session
            .render_frame_bgra_into(&self.scene, self.scale, &mut self.frame_bgra)?;
        let tel = self.session.telemetry();
        self.metrics.draw_calls = dc;
        self.metrics.text_shape_ms = tel.text_shape_ms;
        self.metrics.gpu_submit_ms = tel.gpu_submit_ms;
        self.metrics.backend_label = tel.backend.label();
        self.metrics.adapter_name = tel.adapter_name;
        self.metrics.uses_direct_composition = tel.uses_direct_composition;
        self.metrics.atlas_occupancy_pct = tel.atlas_occupancy_ratio * 100.0;
        self.metrics.atlas_entries = tel.atlas_entries;
        self.metrics.resolved_fonts = tel.resolved_fonts;

        if self.draw_cursor_overlay {
            if let Some(pos) = self.scene.cursor_pos {
                draw_pointer_reticle_bgra(
                    &mut self.frame_bgra,
                    self.session.width(),
                    self.session.height(),
                    pos.x.0,
                    pos.y.0,
                    self.interaction.pointer_down,
                    (self.scale.0 / 1.5).max(1.0),
                );
            }
        }
        Ok(&self.frame_bgra)
    }
}

#[inline]
fn rect_center(r: Rect<LogicalPx>) -> Point<LogicalPx> {
    Point::new(
        LogicalPx(r.x.0 + r.width.0 * 0.5),
        LogicalPx(r.y.0 + r.height.0 * 0.5),
    )
}

fn draw_pointer_reticle_bgra(
    bgra: &mut [u8],
    width: u32,
    height: u32,
    cx: f32,
    cy: f32,
    pressed: bool,
    scale_rel: f32,
) {
    let s = scale_rel.clamp(1.0, 4.0);
    let ring_r = (if pressed { 5.4f32 } else { 7.0f32 }) * s;
    let outer_r = ring_r + 2.4 * s;
    let x0 = ((cx - outer_r - 1.0).floor() as i32).max(0);
    let y0 = ((cy - outer_r - 1.0).floor() as i32).max(0);
    let x1 = ((cx + outer_r + 1.0).ceil() as i32).min(width as i32 - 1);
    let y1 = ((cy + outer_r + 1.0).ceil() as i32).min(height as i32 - 1);

    for y in y0..=y1 {
        let dy = y as f32 + 0.5 - cy;
        for x in x0..=x1 {
            let dx = x as f32 + 0.5 - cx;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist > outer_r + 1.0 {
                continue;
            }
            let idx = ((y as usize) * (width as usize) + (x as usize)) * 4;
            if idx + 3 >= bgra.len() {
                continue;
            }
            let dark_a = (1.0 - ((dist - (ring_r + 1.1 * s)).abs() / (1.4 * s)).min(1.0)) * 0.52;
            let fill_a = (1.0 - ((dist - (ring_r - 1.1 * s)).max(0.0) / s).min(1.0))
                * if pressed { 0.42 } else { 0.22 };
            let ring_a = (1.0 - ((dist - ring_r).abs() / (1.25 * s)).min(1.0)) * 0.92;
            let dot_a = (1.0 - (dist / (2.2 * s)).min(1.0)) * 0.85;
            blend_bgra_pixel(&mut bgra[idx..idx + 4], 12.0, 14.0, 20.0, dark_a);
            blend_bgra_pixel(&mut bgra[idx..idx + 4], 255.0, 255.0, 255.0, fill_a.max(ring_a).max(dot_a));
        }
    }
}

#[inline]
fn blend_bgra_pixel(dst: &mut [u8], b: f32, g: f32, r: f32, alpha: f32) {
    let a = alpha.clamp(0.0, 1.0);
    if a <= 0.002 {
        return;
    }
    let inv = 1.0 - a;
    dst[0] = (dst[0] as f32 * inv + b * a).round().clamp(0.0, 255.0) as u8;
    dst[1] = (dst[1] as f32 * inv + g * a).round().clamp(0.0, 255.0) as u8;
    dst[2] = (dst[2] as f32 * inv + r * a).round().clamp(0.0, 255.0) as u8;
    dst[3] = 255;
}
