//! Taffy (Flexbox) 逻辑布局桥接器与物理整数像素网格对齐发射管线（铁律 4 & 铁律 8）

mod style;
mod text_input_emit;
mod virtual_list_emit;

use crate::context::UiContext;
use crate::interaction::{HitTarget, InteractionSystem, InteractiveKind};
use crate::primitives::image_svg::emit_image_svg_on_layer;
use crate::primitives::{CanvasPainter, Div, Element, ImageSvg, ShaderCanvas, Text};
use prism_math::{Color, Corners, LogicalPx, PhysicalPx, Point, Rect, ScaleFactor, Size};
use prism_platform_win32::HitTestRegions;
use prism_renderer_d3d11::{
    DirectWriteTextEngine, FontRole, PaintLayer, PunchOutHole, RichTextRunPrimitive, RichTextSpan,
    ScenePrimitiveList, SdfRectPrimitive, TextRunPrimitive,
};
use style::{measure_leaf, to_rich_spans};
use taffy::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InspectorTag {
    Div,
    Text,
    TextInput,
    VirtualList,
    ImageSvg,
    ShaderCanvas,
    PassthroughHole,
}

#[derive(Debug, Clone, Copy)]
pub struct InspectorBox {
    pub rect_logical: Rect<LogicalPx>,
    pub clip_phys: Rect<PhysicalPx>,
    pub tag: InspectorTag,
}

pub(super) enum LeafMeasureCtx {
    Text {
        text: String,
        spans: Option<Vec<RichTextSpan>>,
        role: FontRole,
        size: LogicalPx,
        wrap: bool,
    },
    FixedSize(Size<LogicalPx>),
}

pub struct LayoutFrameArtifacts {
    pub hit_regions: HitTestRegions,
    pub active_ime_caret: Option<Rect<LogicalPx>>,
    pub inspector_boxes: Vec<InspectorBox>,
}

pub struct LayoutPipeline {
    pub(super) taffy: TaffyTree<LeafMeasureCtx>,
    pub(super) current_layer: PaintLayer,
}

impl Default for LayoutPipeline {
    fn default() -> Self {
        Self::new()
    }
}

impl LayoutPipeline {
    pub fn new() -> Self {
        Self {
            taffy: TaffyTree::with_capacity(256),
            current_layer: PaintLayer::Base,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn evaluate_and_emit(
        &mut self,
        root_element: &Element,
        viewport_physical: Size<PhysicalPx>,
        scale: ScaleFactor,
        ctx: &mut UiContext,
        interaction: &mut InteractionSystem,
        text_engine: &mut DirectWriteTextEngine,
        scene: &mut ScenePrimitiveList,
    ) -> LayoutFrameArtifacts {
        interaction.hit_targets.clear();
        interaction.focus_order.clear();

        let mut artifacts = LayoutFrameArtifacts {
            hit_regions: HitTestRegions {
                caption_height: LogicalPx(46.0),
                resize_border: LogicalPx(6.0),
                caption_interactive_rects: Vec::with_capacity(8),
                passthrough_rects: Vec::with_capacity(2),
            },
            active_ime_caret: None,
            inspector_boxes: Vec::with_capacity(if ctx.inspector_open { 128 } else { 0 }),
        };

        self.current_layer = PaintLayer::Base;
        self.evaluate_tree_into(
            root_element,
            viewport_physical,
            scale,
            ctx,
            interaction,
            text_engine,
            scene,
            &mut artifacts,
        );
        artifacts
    }

    /// 评估并发射零至多个独立视口级弹出层根节点（`overlay_at` / `Modal` / `ContextMenu` / `Tooltip` / `Toast`）。
    /// 所有图元自动归入 `PaintLayer::Overlay`（绘制于主界面文本之上，总 DrawCall <= 4），且命中优先级高于主视图树。
    #[allow(clippy::too_many_arguments)]
    pub fn evaluate_overlays_and_emit(
        &mut self,
        overlays: &[Element],
        viewport_physical: Size<PhysicalPx>,
        scale: ScaleFactor,
        ctx: &mut UiContext,
        interaction: &mut InteractionSystem,
        text_engine: &mut DirectWriteTextEngine,
        scene: &mut ScenePrimitiveList,
        artifacts: &mut LayoutFrameArtifacts,
    ) {
        if overlays.is_empty() {
            return;
        }
        let prev_layer = self.current_layer;
        self.current_layer = PaintLayer::Overlay;
        for overlay_el in overlays {
            self.evaluate_tree_into(
                overlay_el,
                viewport_physical,
                scale,
                ctx,
                interaction,
                text_engine,
                scene,
                artifacts,
            );
        }
        self.current_layer = prev_layer;
    }

    #[allow(clippy::too_many_arguments)]
    fn evaluate_tree_into(
        &mut self,
        root_element: &Element,
        viewport_physical: Size<PhysicalPx>,
        scale: ScaleFactor,
        ctx: &mut UiContext,
        interaction: &mut InteractionSystem,
        text_engine: &mut DirectWriteTextEngine,
        scene: &mut ScenePrimitiveList,
        artifacts: &mut LayoutFrameArtifacts,
    ) {
        self.taffy.clear();
        let vp_logical = viewport_physical.to_logical(scale);
        let root_clip_phys = Rect::<PhysicalPx>::from_xywh(
            0.0,
            0.0,
            viewport_physical.width.0,
            viewport_physical.height.0,
        );

        let Ok(root_node) = self.build_taffy_subtree(root_element) else {
            return;
        };

        let avail = taffy::geometry::Size {
            width: AvailableSpace::Definite(vp_logical.width.0),
            height: AvailableSpace::Definite(vp_logical.height.0),
        };

        let _ = self.taffy.compute_layout_with_measure(
            root_node,
            avail,
            |inputs, _node_id, node_ctx, style| {
                measure_leaf(inputs, node_ctx, style, text_engine, scale)
            },
        );

        self.emit_element_recursive(
            root_element,
            root_node,
            Point::<LogicalPx>::ZERO,
            root_clip_phys,
            scale,
            ctx,
            interaction,
            text_engine,
            scene,
            artifacts,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn emit_element_recursive(
        &mut self,
        el: &Element,
        node_id: NodeId,
        parent_origin: Point<LogicalPx>,
        clip_phys: Rect<PhysicalPx>,
        scale: ScaleFactor,
        ctx: &mut UiContext,
        interaction: &mut InteractionSystem,
        text_engine: &mut DirectWriteTextEngine,
        scene: &mut ScenePrimitiveList,
        artifacts: &mut LayoutFrameArtifacts,
    ) {
        let Ok(layout) = self.taffy.layout(node_id).copied() else {
            return;
        };

        let logical_rect = Rect::<LogicalPx>::from_xywh(
            parent_origin.x.0 + layout.location.x,
            parent_origin.y.0 + layout.location.y,
            layout.size.width,
            layout.size.height,
        );
        let phys_rect = logical_rect.snap_to_pixel(scale);

        match el {
            Element::Div(div) => {
                self.emit_div(
                    div,
                    node_id,
                    logical_rect,
                    phys_rect,
                    clip_phys,
                    scale,
                    ctx,
                    interaction,
                    text_engine,
                    scene,
                    artifacts,
                );
            }
            Element::Text(txt) => {
                if ctx.inspector_open {
                    artifacts.inspector_boxes.push(InspectorBox {
                        rect_logical: logical_rect,
                        clip_phys,
                        tag: InspectorTag::Text,
                    });
                }
                self.emit_text(txt, logical_rect, phys_rect, clip_phys, scene);
            }
            Element::TextInput(ti) => {
                if ctx.inspector_open {
                    artifacts.inspector_boxes.push(InspectorBox {
                        rect_logical: logical_rect,
                        clip_phys,
                        tag: InspectorTag::TextInput,
                    });
                }
                self.emit_text_input(
                    ti,
                    logical_rect,
                    phys_rect,
                    clip_phys,
                    scale,
                    ctx,
                    interaction,
                    text_engine,
                    scene,
                    artifacts,
                );
            }
            Element::VirtualList(vl) => {
                if ctx.inspector_open {
                    artifacts.inspector_boxes.push(InspectorBox {
                        rect_logical: logical_rect,
                        clip_phys,
                        tag: InspectorTag::VirtualList,
                    });
                }
                self.emit_virtual_list(
                    vl,
                    logical_rect,
                    phys_rect,
                    clip_phys,
                    scale,
                    ctx,
                    interaction,
                    text_engine,
                    scene,
                    artifacts,
                );
            }
            Element::ImageSvg(img) => {
                if ctx.inspector_open {
                    artifacts.inspector_boxes.push(InspectorBox {
                        rect_logical: logical_rect,
                        clip_phys,
                        tag: InspectorTag::ImageSvg,
                    });
                }
                self.emit_svg(img, logical_rect, clip_phys, scale, scene);
            }
            Element::ShaderCanvas(sc) => {
                if ctx.inspector_open {
                    artifacts.inspector_boxes.push(InspectorBox {
                        rect_logical: logical_rect,
                        clip_phys,
                        tag: InspectorTag::ShaderCanvas,
                    });
                }
                self.emit_shader_canvas(sc, logical_rect, phys_rect, clip_phys, scale, scene);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_div(
        &mut self,
        div: &Div,
        node_id: NodeId,
        logical_rect: Rect<LogicalPx>,
        phys_rect: Rect<PhysicalPx>,
        clip_phys: Rect<PhysicalPx>,
        scale: ScaleFactor,
        ctx: &mut UiContext,
        interaction: &mut InteractionSystem,
        text_engine: &mut DirectWriteTextEngine,
        scene: &mut ScenePrimitiveList,
        artifacts: &mut LayoutFrameArtifacts,
    ) {
        let is_overlay = self.current_layer == PaintLayer::Overlay;

        if ctx.inspector_open {
            artifacts.inspector_boxes.push(InspectorBox {
                rect_logical: logical_rect,
                clip_phys,
                tag: if div.passthrough_hole {
                    InspectorTag::PassthroughHole
                } else {
                    InspectorTag::Div
                },
            });
        }

        if div.caption_interactive
            || (is_overlay
                && div.action_tag.is_some()
                && logical_rect.y.0 < artifacts.hit_regions.caption_height.0)
        {
            artifacts
                .hit_regions
                .caption_interactive_rects
                .push(logical_rect);
        }

        if div.passthrough_hole && !is_overlay {
            artifacts.hit_regions.passthrough_rects.push(logical_rect);
            let r_phys = (div.corners.top_left.0 * scale.0).round();
            scene.punch_out_hole = Some(PunchOutHole {
                rect: phys_rect,
                radius: PhysicalPx(r_phys),
            });
        }

        if let Some(id) = div.id {
            let kind = match div.action_tag {
                Some(action_tag) => InteractiveKind::Clickable { action_tag },
                None => InteractiveKind::HoverOnly,
            };
            interaction.hit_targets.push(HitTarget {
                id,
                rect: logical_rect,
                cursor: div.cursor,
                kind,
            });
        }

        let has_fill = div.bg_top.map(|c| c.a > 0.001).unwrap_or(false)
            || div.bg_bottom.map(|c| c.a > 0.001).unwrap_or(false);
        let has_border = div.border_width.0 > 0.0 && div.border_color.a > 0.001;
        let has_shadow = div.shadow_blur.0 > 0.0 && div.shadow_color.a > 0.001;

        if is_overlay && (has_fill || div.action_tag.is_some()) {
            artifacts.hit_regions.passthrough_rects.retain(|r| {
                let ix = r.intersect(logical_rect);
                ix.width.0 <= 0.5 || ix.height.0 <= 0.5
            });
        }

        if has_fill || has_border || has_shadow {
            let radii_phys = div.corners.to_physical_clamped(scale, phys_rect);
            let border_w_phys = PhysicalPx::snap_stroke_width(div.border_width, scale);
            scene.sdf_rects.push(SdfRectPrimitive {
                layer: self.current_layer,
                rect: phys_rect,
                clip: clip_phys,
                radii: radii_phys,
                fill_top: div.bg_top.unwrap_or(Color::TRANSPARENT),
                fill_bottom: div
                    .bg_bottom
                    .or(div.bg_top)
                    .unwrap_or(Color::TRANSPARENT),
                border_color: div.border_color,
                border_width: border_w_phys,
                shadow_color: div.shadow_color,
                shadow_blur: div.shadow_blur.to_physical(scale),
                shadow_offset_y: div.shadow_offset_y.to_physical(scale),
                immune_to_punch_hole: is_overlay
                    || div.immune_to_punch_hole
                    || div.passthrough_hole,
            });
        }

        let next_clip = if div.clip_children {
            clip_phys.intersect(phys_rect)
        } else {
            clip_phys
        };

        let Ok(child_nodes) = self.taffy.children(node_id) else {
            return;
        };
        let origin = Point::new(logical_rect.x, logical_rect.y);
        for (child_el, child_node) in div.children.iter().zip(child_nodes) {
            self.emit_element_recursive(
                child_el,
                child_node,
                origin,
                next_clip,
                scale,
                ctx,
                interaction,
                text_engine,
                scene,
                artifacts,
            );
        }
    }

    fn emit_text(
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

    fn emit_svg(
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

    fn emit_shader_canvas(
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
                shadow_color: Color::TRANSPARENT,
                shadow_blur: PhysicalPx::ZERO,
                shadow_offset_y: PhysicalPx::ZERO,
                immune_to_punch_hole: self.current_layer == PaintLayer::Overlay,
            });
        }
        let mut painter =
            CanvasPainter::new_on_layer(self.current_layer, logical_rect, clip_phys, scale, scene);
        (sc.draw_fn)(&mut painter);
    }
}
