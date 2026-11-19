//! 内置 F12 调试透视镜（Inspector）：一键叠加布局盒线框、局部穿透区染色与实时 GPU 遥测 HUD

use crate::layout_engine::{InspectorBox, InspectorTag};
use crate::EngineFrameMetrics;
use prism_math::{Color, Corners, LogicalPx, PhysicalPx, Point, Rect, ScaleFactor, Size};
use prism_renderer_d3d11::{
    FontRole, PaintLayer, RendererTelemetry, ScenePrimitiveList, SdfRectPrimitive,
    SdfSegmentPrimitive, TextRunPrimitive, ATLAS_SIZE,
};

pub fn emit_f12_inspector_overlay(
    boxes: &[InspectorBox],
    viewport_physical: Size<PhysicalPx>,
    scale: ScaleFactor,
    metrics: &EngineFrameMetrics,
    telemetry: &RendererTelemetry,
    scene: &mut ScenePrimitiveList,
) {
    let full_clip = Rect::<PhysicalPx>::from_xywh(
        0.0,
        0.0,
        viewport_physical.width.0,
        viewport_physical.height.0,
    );
    let one_px = PhysicalPx(1.0);

    // 1. 为所有布局盒叠加 1px 物理对齐分类线框（严格继承父容器裁剪框，防止虚拟列表预取行线框溢出底栏）
    for b in boxes {
        let phys = b.rect_logical.snap_to_pixel(scale);
        let box_clip = full_clip.intersect(b.clip_phys);
        if phys.width.0 < 2.0
            || phys.height.0 < 2.0
            || box_clip.width.0 < 1.0
            || box_clip.height.0 < 1.0
            || phys.intersect(box_clip).height.0 < 1.0
        {
            continue;
        }

        let (wire_color, fill_tint) = match b.tag {
            InspectorTag::Div => (Color::from_rgba8(56, 189, 248, 125), Color::TRANSPARENT),
            InspectorTag::Text => (Color::from_rgba8(52, 211, 153, 140), Color::TRANSPARENT),
            InspectorTag::TextInput => (
                Color::from_rgba8(251, 191, 36, 210),
                Color::from_rgba8(251, 191, 36, 18),
            ),
            InspectorTag::VirtualList => (
                Color::from_rgba8(167, 139, 250, 200),
                Color::from_rgba8(167, 139, 250, 14),
            ),
            InspectorTag::ImageSvg => (Color::from_rgba8(244, 114, 182, 180), Color::TRANSPARENT),
            InspectorTag::ShaderCanvas => (
                Color::from_rgba8(45, 212, 191, 210),
                Color::from_rgba8(45, 212, 191, 14),
            ),
            InspectorTag::PassthroughHole => (
                Color::from_rgba8(244, 63, 94, 240),
                Color::from_rgba8(244, 63, 94, 34),
            ),
        };

        scene.sdf_rects.push(SdfRectPrimitive {
            layer: PaintLayer::Overlay,
            rect: phys,
            clip: box_clip,
            radii: Corners::<PhysicalPx>::ZERO,
            fill_top: fill_tint,
            fill_bottom: fill_tint,
            border_color: wire_color,
            border_width: one_px,
            immune_to_punch_hole: true,
            ..Default::default()
        });

        if b.tag == InspectorTag::PassthroughHole {
            // 对角线扫描纹标注 HTTRANSPARENT 穿透区
            let step = (18.0 * scale.0).max(12.0);
            let mut offset = 0.0f32;
            while offset < phys.width.0 + phys.height.0 {
                let x0 = phys.x.0 + offset.min(phys.width.0);
                let y0 = phys.y.0 + (offset - phys.width.0).max(0.0);
                let x1 = phys.x.0 + (offset - phys.height.0).max(0.0);
                let y1 = phys.y.0 + offset.min(phys.height.0);
                scene.sdf_segments.push(SdfSegmentPrimitive {
                    layer: PaintLayer::Overlay,
                    p0: Point::new(PhysicalPx(x0), PhysicalPx(y0)),
                    p1: Point::new(PhysicalPx(x1), PhysicalPx(y1)),
                    half_thickness: PhysicalPx(0.75 * scale.0),
                    clip: phys.intersect(box_clip),
                    color_start: Color::from_rgba8(244, 63, 94, 150),
                    color_end: Color::from_rgba8(244, 63, 94, 150),
                });
                offset += step;
            }
        }
    }

    // 2. 右上角 F12 透视镜遥测面板（Overlay 合批：仅消耗 1 SDF + 1 Glyph DrawCall）
    let vp_logical = viewport_physical.to_logical(scale);
    let panel_w = 384.0f32;
    let panel_h = 220.0f32;
    let panel_logical = Rect::<LogicalPx>::from_xywh(
        (vp_logical.width.0 - panel_w - 18.0).max(12.0),
        56.0,
        panel_w,
        panel_h,
    );
    let panel_phys = panel_logical.snap_to_pixel(scale);

    scene.sdf_rects.push(SdfRectPrimitive {
        layer: PaintLayer::Overlay,
        rect: panel_phys,
        clip: full_clip,
        radii: Corners::all_px(10.0).to_physical_clamped(scale, panel_phys),
        fill_top: Color::from_rgba8(15, 23, 42, 238),
        fill_bottom: Color::from_rgba8(15, 23, 42, 244),
        border_color: Color::from_rgba8(56, 189, 248, 190),
        border_width: PhysicalPx::snap_stroke_width(LogicalPx(1.0), scale),
        shadow_color: Color::from_rgba8(0, 0, 0, 110),
        shadow_blur: PhysicalPx(14.0 * scale.0),
        shadow_offset_y: PhysicalPx(5.0 * scale.0),
        immune_to_punch_hole: true,
        ..Default::default()
    });

    let lines = [
        (
            "F12 INSPECTOR · GPU TELEMETRY HUD".to_string(),
            Color::from_rgba8(125, 211, 252, 255),
        ),
        (
            format!(
                "Frame Build : {:>5.2} ms  (SLA <= 1.50 ms)",
                metrics.frame_build_ms
            ),
            Color::from_rgba8(226, 232, 240, 255),
        ),
        (
            format!(
                "Timings : Layout {:.2} | Shape {:.2} | GPU {:.2} ms",
                metrics.layout_ms, metrics.text_shape_ms, metrics.gpu_submit_ms
            ),
            Color::from_rgba8(147, 197, 253, 255),
        ),
        (
            format!(
                "DrawCalls   : {:>5}     (Base 2 + HUD 2 <= 4)",
                telemetry.draw_calls_last_frame.max(2)
            ),
            Color::from_rgba8(110, 231, 183, 255),
        ),
        (
            format!(
                "Instances   : {} SDF  |  {} Glyphs  |  {} Boxes",
                telemetry.sdf_instances_last_frame,
                telemetry.glyph_instances_last_frame,
                boxes.len()
            ),
            Color::from_rgba8(203, 213, 225, 255),
        ),
        (
            format!(
                "Glyph Atlas : {:>5.2}% of {}x{} ({} cached)",
                telemetry.atlas_occupancy_ratio * 100.0,
                ATLAS_SIZE,
                ATLAS_SIZE,
                telemetry.atlas_entries
            ),
            Color::from_rgba8(203, 213, 225, 255),
        ),
        (
            format!(
                "Scale / DPI : {:.0}% ({} DPI)  |  Recoveries: {}",
                scale.0 * 100.0,
                scale.dpi(),
                telemetry.device_recovery_count
            ),
            Color::from_rgba8(203, 213, 225, 255),
        ),
        (
            format!(
                "Backend     : {} ({})",
                telemetry.backend.label(),
                if telemetry.uses_direct_composition {
                    "DComp Alpha"
                } else {
                    "Flip HWND"
                }
            ),
            Color::from_rgba8(253, 224, 71, 255),
        ),
        (
            format!("Font Stack  : {}", telemetry.resolved_fonts),
            Color::from_rgba8(148, 163, 184, 255),
        ),
    ];

    for (idx, (line, col)) in lines.iter().enumerate() {
        let ly = panel_logical.y.0 + 11.0 + (idx as f32) * 21.5;
        let pt = Point::new(LogicalPx(panel_logical.x.0 + 14.0), LogicalPx(ly)).snap_to_pixel(scale);
        scene.texts.push(TextRunPrimitive {
            layer: PaintLayer::Overlay,
            origin: pt,
            clip: panel_phys,
            text: line.clone(),
            font_role: FontRole::Mono,
            logical_font_size: LogicalPx(if idx == 0 { 12.5 } else { 11.8 }),
            color: *col,
            max_logical_width: Some(LogicalPx(panel_w - 24.0)),
            ellipsis: true,
        });
    }
}
