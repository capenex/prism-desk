//! 叶子原语（Text / ImageSvg / ShaderCanvas）发射子模块

use super::compositor::CompositorState;
use super::style::to_rich_spans;
use super::text_selection_geom::{
    default_selection_bg, emit_connected_selection_rects, is_dark_text_context,
};
use super::LayoutPipeline;
use crate::context::UiContext;
use crate::interaction::{HitTarget, InteractionSystem, InteractiveKind};
use crate::primitives::image_svg::emit_image_svg_on_layer_with_opacity;
use crate::primitives::{CanvasPainter, ImageSvg, ShaderCanvas, Text};
use prism_math::{Corners, LogicalPx, PhysicalPx, Point, Rect, ScaleFactor};
use prism_platform_win32::CursorIcon;
use prism_renderer_d3d11::{
    DirectWriteTextEngine, MaterialPrimitive, PaintLayer, RichTextRunPrimitive, ScenePrimitiveList,
    SdfRectPrimitive, TextRunPrimitive,
};

impl LayoutPipeline {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn emit_text(
        &self,
        txt: &Text,
        logical_rect: Rect<LogicalPx>,
        visual_rect: Rect<LogicalPx>,
        phys_rect: Rect<PhysicalPx>,
        clip_phys: Rect<PhysicalPx>,
        scale: ScaleFactor,
        comp: CompositorState,
        ctx: &mut UiContext,
        interaction: &mut InteractionSystem,
        text_engine: &mut DirectWriteTextEngine,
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
        let rich_spans = txt.spans.as_deref().map(to_rich_spans);

        // 只读划词选中：注册命中目标、同步纯文本与富文本快照，并在文本之前合批发射跨行选区底色（0 额外 DrawCall）
        if let Some(sel_id) = txt.selectable_id {
            interaction.hit_targets.push(HitTarget {
                id: sel_id,
                rect: visual_rect,
                cursor: CursorIcon::Text,
                kind: InteractiveKind::SelectableText {
                    font_role: txt.font_role,
                    font_size_tenths: (txt.size.0 * 10.0).round() as u32,
                    wrap: txt.wrap,
                },
            });

            let sel_range = {
                let sel = ctx.text_selection(sel_id);
                if sel.text_snapshot != txt.content {
                    sel.text_snapshot = txt.content.clone();
                }
                sel.spans_snapshot = rich_spans.clone();
                sel.clamp_invariants();
                sel.selected_range()
            };

            if let Some((sel_s, sel_e)) = sel_range {
                let sel_rects = if let Some(ref spans) = rich_spans {
                    text_engine.selection_rects_rich_wrapped(
                        spans,
                        &txt.content,
                        sel_s,
                        sel_e,
                        txt.font_role,
                        txt.size,
                        max_w,
                        scale,
                    )
                } else {
                    text_engine.selection_rects_wrapped(
                        &txt.content,
                        sel_s,
                        sel_e,
                        txt.font_role,
                        txt.size,
                        max_w,
                        scale,
                    )
                };
                let is_dark = is_dark_text_context(ctx.active_theme_id.is_dark(), txt.color);
                let base_sel_bg = txt
                    .selection_bg
                    .unwrap_or_else(|| default_selection_bg(is_dark));
                let sel_color = comp.modulate_color(base_sel_bg);
                emit_connected_selection_rects(
                    &sel_rects,
                    visual_rect.x.0,
                    visual_rect.y.0,
                    clip_phys,
                    self.current_layer,
                    scale,
                    comp,
                    sel_color,
                    scene,
                );
            }
        }

        if let Some(spans) = rich_spans {
            if spans.is_empty() {
                return;
            }
            // 严禁改写 spans 内前景色：batcher 已用 base_color.a 统一调制 span 覆写色与彩色 Emoji
            scene.rich_texts.push(RichTextRunPrimitive {
                layer: self.current_layer,
                origin: Point::new(phys_rect.x, phys_rect.y),
                clip: clip_phys,
                spans,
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
        if let Some(mat) = sc.material {
            let radii =
                Corners::all(comp.scale_length(sc.radius)).to_physical_clamped(scale, phys_rect);
            let pad_phys = comp
                .scale_length(LogicalPx(mat.padding_logical.max(0.0)))
                .to_physical(scale)
                .0;
            scene.materials.push(MaterialPrimitive {
                layer: self.current_layer,
                rect: phys_rect.to_ltrb_array(),
                clip: clip_phys.to_ltrb_array(),
                radii: radii.to_array(),
                material_id: mat.id,
                uniforms: mat.uniforms,
                opacity: comp.opacity.clamp(0.0, 1.0),
                needs_live_backdrop: mat.needs_live_backdrop,
                padding_px: pad_phys,
                offscreen_t3: mat.offscreen_t3,
                offscreen_t4: mat.offscreen_t4,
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
