//! 叶子原语（Text / ImageSvg / ShaderCanvas）发射子模块

use super::style::to_rich_spans;
use super::LayoutPipeline;
use crate::primitives::image_svg::emit_image_svg_on_layer;
use crate::primitives::{CanvasPainter, ImageSvg, ShaderCanvas, Text};
use prism_math::{Corners, LogicalPx, PhysicalPx, Point, Rect, ScaleFactor};
use prism_renderer_d3d11::{
    PaintLayer, RichTextRunPrimitive, ScenePrimitiveList, SdfRectPrimitive, TextRunPrimitive,
};

impl LayoutPipeline {
    pub(super) fn emit_text(
        &self,
        txt: &Text,
        logical_rect: Rect<LogicalPx>,
        phys_rect: Rect<PhysicalPx>,
        clip_phys: Rect<PhysicalPx>,
        scene: &mut ScenePrimitiveList,
    ) {
        if txt.content.is_empty() || txt.color.a <= 0.001 {
            return;
        }
        let max_w = if txt.wrap || txt.ellipsis {
            Some(LogicalPx(logical_rect.width.0.max(4.0)))
        } else {
            None
        };
        if let Some(spans) = &txt.spans {
            if spans.is_empty() {
                return;
            }
            scene.rich_texts.push(RichTextRunPrimitive {
                layer: self.current_layer,
                origin: Point::new(phys_rect.x, phys_rect.y),
                clip: clip_phys,
                spans: to_rich_spans(spans),
                base_font_role: txt.font_role,
                logical_font_size: txt.size,
                base_color: txt.color,
                max_logical_width: max_w,
                ellipsis: txt.ellipsis,
            });
            return;
        }
        scene.texts.push(TextRunPrimitive {
            layer: self.current_layer,
            origin: Point::new(phys_rect.x, phys_rect.y),
            clip: clip_phys,
            text: txt.content.clone(),
            font_role: txt.font_role,
            logical_font_size: txt.size,
            color: txt.color,
            max_logical_width: max_w,
            ellipsis: txt.ellipsis,
        });
    }

    pub(super) fn emit_svg(
        &self,
        img: &ImageSvg,
        logical_rect: Rect<LogicalPx>,
        clip_phys: Rect<PhysicalPx>,
        scale: ScaleFactor,
        scene: &mut ScenePrimitiveList,
    ) {
        emit_image_svg_on_layer(
            img,
            self.current_layer,
            logical_rect,
            clip_phys,
            scale,
            scene,
        );
    }

    pub(super) fn emit_shader_canvas(
        &self,
        sc: &ShaderCanvas,
        logical_rect: Rect<LogicalPx>,
        phys_rect: Rect<PhysicalPx>,
        clip_phys: Rect<PhysicalPx>,
        scale: ScaleFactor,
        scene: &mut ScenePrimitiveList,
    ) {
        if sc.bg.a > 0.001 || sc.border_color.a > 0.001 {
            let radii = Corners::all(sc.radius).to_physical_clamped(scale, phys_rect);
            scene.sdf_rects.push(SdfRectPrimitive {
                layer: self.current_layer,
                rect: phys_rect,
                clip: clip_phys,
                radii,
                fill_top: sc.bg,
                fill_bottom: sc.bg,
                border_color: sc.border_color,
                border_width: PhysicalPx::snap_stroke_width(
                    LogicalPx(if sc.border_color.a > 0.001 { 1.0 } else { 0.0 }),
                    scale,
                ),
                immune_to_punch_hole: self.current_layer == PaintLayer::Overlay,
                ..Default::default()
            });
        }
        let mut painter =
            CanvasPainter::new_on_layer(self.current_layer, logical_rect, clip_phys, scale, scene);
        (sc.draw_fn)(&mut painter);
    }
}
