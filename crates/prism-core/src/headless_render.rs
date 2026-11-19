//! 无窗口离屏 PNG 快照渲染与无边框窗口外轮廓描边发射（与实机主循环共享 100% 一致管线）

use crate::context::UiContext;
use crate::devtools::emit_f12_inspector_overlay;
use crate::interaction::InteractionSystem;
use crate::layout_engine::LayoutPipeline;
use crate::primitives::Element;
use crate::{EngineFrameMetrics, PrismApplication};
use prism_math::{Color, Corners, LogicalPx, PhysicalPx, Rect, ScaleFactor, Size};
use prism_renderer_d3d11::{
    save_headless_png, ClickPulseSpec, PaintLayer, RendererBackend, RendererTelemetry,
    SceneBackdrop, ScenePrimitiveList, SdfRectPrimitive,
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
    root: &Element,
    ctx: &mut UiContext,
    width: u32,
    height: u32,
    scale: ScaleFactor,
    force_warp: bool,
    out_path: &std::path::Path,
) -> Result<(), String> {
    render_element_with_backdrop_headless_png(
        root,
        &[],
        None,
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
    render_element_with_backdrop_headless_png(
        root,
        overlays,
        None,
        ctx,
        width,
        height,
        scale,
        force_warp,
        out_path,
    )
}

/// 无窗口离屏渲染主视图树 + 顶层叠加层 + 可选纯 GPU 毛玻璃氛围底图（`SceneBackdrop`）为 PNG 快照
#[allow(clippy::too_many_arguments)]
pub fn render_element_with_backdrop_headless_png(
    root: &Element,
    overlays: &[Element],
    backdrop: Option<SceneBackdrop>,
    ctx: &mut UiContext,
    width: u32,
    height: u32,
    scale: ScaleFactor,
    force_warp: bool,
    out_path: &std::path::Path,
) -> Result<(), String> {
    render_element_with_backdrop_and_pulse_headless_png(
        root, overlays, backdrop, None, ctx, width, height, scale, force_warp, out_path,
    )
}

#[allow(clippy::too_many_arguments)]
fn render_element_with_backdrop_and_pulse_headless_png(
    root: &Element,
    overlays: &[Element],
    backdrop: Option<SceneBackdrop>,
    click_pulse: Option<ClickPulseSpec>,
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
        backdrop,
        cursor_pos: ctx.pointer_pos.map(|pt| pt.to_physical(scale)),
        click_pulse,
        ..Default::default()
    };
    let mut text_engine = prism_renderer_d3d11::DirectWriteTextEngine::new()?;
    let vp = Size::new(PhysicalPx(width as f32), PhysicalPx(height as f32));
    let layout_start = std::time::Instant::now();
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
    let layout_ms = layout_start.elapsed().as_secs_f32() * 1000.0;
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
            draw_calls_last_frame: if scene.backdrop.is_some() { 3 } else { 4 },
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
            text_shape_ms: 0.0,
            gpu_submit_ms: 0.0,
        };
        let hud_metrics = EngineFrameMetrics {
            frame_build_ms: 0.21,
            layout_ms,
            ..Default::default()
        };
        emit_f12_inspector_overlay(&artifacts.inspector_boxes, vp, scale, &hud_metrics, &tel, &mut scene);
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
    let metrics = EngineFrameMetrics {
        draw_calls: if backdrop.is_some() { 3 } else { 2 },
        scale_factor: scale,
        viewport_logical: vp.to_logical(scale),
        ..Default::default()
    };
    let root = app.view(ctx, &metrics);
    let overlays = app.overlays(ctx, &metrics);
    render_element_with_backdrop_and_pulse_headless_png(
        &root, &overlays, backdrop, click_pulse, ctx, width, height, scale, force_warp, out_path,
    )
}
