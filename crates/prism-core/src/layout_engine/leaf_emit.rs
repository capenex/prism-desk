//! 叶子原语（Text / ImageSvg / ShaderCanvas）发射子模块

use super::compositor::CompositorState;
use super::style::to_rich_spans;
use super::LayoutPipeline;
use crate::primitives::image_svg::emit_image_svg_on_layer_with_opacity;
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
        comp: CompositorState,
        scene: &mut ScenePrimitiveList,
    ) {
        let eff_color = comp.modulate_color(txt.color);
        if txt.content.is_empty() || eff_color.a <= 0.001 {
            return;
        }
        // 保持原始 Taffy 逻辑宽与字号不变，确保动效期间 100% 命中 DirectWrite 排版缓存且零抖动重排
        let max_w = if txt.wrap || txt.ellipsis {
            Some(LogicalPx(logical_rect.width.0.max(4.0)))
        } else {
            None
        };
        if let Some(spans) = &txt.spans {
            if spans.is_empty() {
                return;
            }
            // 严禁改写 spans 内前景色：batcher 已用 base_color.a 统一调制 span 覆写色与彩色 Emoji
            scene.rich_texts.push(RichTextRunPrimitive {
                layer: self.current_layer,
                origin: Point::new(phys_rect.x, phys_rect.y),
                clip: clip_phys,
                spans: to_rich_spans(spans),
                base_font_role: txt.font_role,
                logical_font_size: txt.size,
                base_color: eff_color,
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
            color: eff_color,
            max_logical_width: max_w,
            ellipsis: txt.ellipsis,
        });
    }

    pub(super) fn emit_svg(
        &self,
        img: &ImageSvg,
        visual_rect: Rect<LogicalPx>,
        clip_phys: Rect<PhysicalPx>,
        scale: ScaleFactor,
        comp: CompositorState,
        scene: &mut ScenePrimitiveList,
    ) {
        emit_image_svg_on_layer_with_opacity(
            img,
            self.current_layer,
            visual_rect,
            clip_phys,
            scale,
            comp.opacity,
            scene,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn emit_shader_canvas(
        &self,
        sc: &ShaderCanvas,
        visual_rect: Rect<LogicalPx>,
        phys_rect: Rect<PhysicalPx>,
        clip_phys: Rect<PhysicalPx>,
        scale: ScaleFactor,
        comp: CompositorState,
        scene: &mut ScenePrimitiveList,
    ) {
        let bg = comp.modulate_color(sc.bg);
        let border_color = comp.modulate_color(sc.border_color);
        if bg.a > 0.001 || border_color.a > 0.001 {
            let radii =
                Corners::all(comp.scale_length(sc.radius)).to_physical_clamped(scale, phys_rect);
            let border_w = if border_color.a > 0.001 {
                PhysicalPx::snap_stroke_width(comp.scale_length(LogicalPx(1.0)), scale)
            } else {
                PhysicalPx::ZERO
            };
            scene.sdf_rects.push(SdfRectPrimitive {
                layer: self.current_layer,
                rect: phys_rect,
                clip: clip_phys,
                radii,
                fill_top: bg,
                fill_bottom: bg,
                border_color,
                border_width: border_w,
                immune_to_punch_hole: self.current_layer == PaintLayer::Overlay,
                ..Default::default()
            });
        }
        let mut painter = CanvasPainter::new_on_layer_with_opacity(
            self.current_layer,
            visual_rect,
            clip_phys,
            scale,
            comp.opacity,
            scene,
        );
        (sc.draw_fn)(&mut painter);
    }
}
