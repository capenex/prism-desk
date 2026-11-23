//! Taffy (Flexbox) 逻辑布局桥接器与物理整数像素网格对齐发射管线（铁律 4 & 铁律 8）

mod compositor;
mod leaf_emit;
mod style;
mod text_input_emit;
mod text_selection_geom;
mod virtual_list_emit;

pub use compositor::CompositorState;

use crate::context::UiContext;
use crate::interaction::{HitTarget, InteractionSystem, InteractiveKind};
use crate::primitives::{Div, Element};
use prism_math::{Color, Corners, LogicalPx, PhysicalPx, Point, Rect, ScaleFactor, Size};
use prism_platform_win32::HitTestRegions;
use prism_renderer_d3d11::{
    DirectWriteTextEngine, FontRole, MaterialPrimitive, PaintLayer, PunchOutHole, RichTextSpan,
    ScenePrimitiveList, SdfRectPrimitive,
};
use style::measure_leaf;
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
            CompositorState::IDENTITY,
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
        comp: CompositorState,
        ctx: &mut UiContext,
        interaction: &mut InteractionSystem,
        text_engine: &mut DirectWriteTextEngine,
        scene: &mut ScenePrimitiveList,
        artifacts: &mut LayoutFrameArtifacts,
    ) {
        if comp.is_culled() {
            return;
        }
        let Ok(layout) = self.taffy.layout(node_id).copied() else {
            return;
        };

        let logical_rect = Rect::<LogicalPx>::from_xywh(
            parent_origin.x.0 + layout.location.x,
            parent_origin.y.0 + layout.location.y,
            layout.size.width,
            layout.size.height,
        );

        if let Element::Div(div) = el {
            self.emit_div(
                div,
                node_id,
                logical_rect,
                clip_phys,
                scale,
                comp,
                ctx,
                interaction,
                text_engine,
                scene,
                artifacts,
            );
            return;
        }

        let visual_rect = comp.transform_rect(logical_rect);
        let phys_rect = visual_rect.snap_to_pixel(scale);

        if ctx.inspector_open {
            let tag = match el {
                Element::Div(_) => InspectorTag::Div,
                Element::Text(_) => InspectorTag::Text,
                Element::TextInput(_) => InspectorTag::TextInput,
                Element::VirtualList(_) => InspectorTag::VirtualList,
                Element::ImageSvg(_) => InspectorTag::ImageSvg,
                Element::ShaderCanvas(_) => InspectorTag::ShaderCanvas,
            };
            artifacts.inspector_boxes.push(InspectorBox {
                rect_logical: visual_rect,
                clip_phys,
                tag,
            });
        }

        match el {
            Element::Div(_) => {}
            Element::Text(txt) => {
                self.emit_text(
                    txt,
                    logical_rect,
                    visual_rect,
                    phys_rect,
                    clip_phys,
                    scale,
                    comp,
                    ctx,
                    interaction,
                    text_engine,
                    scene,
                );
            }
            Element::TextInput(ti) => {
                self.emit_text_input(
                    ti, visual_rect, phys_rect, clip_phys, scale, comp, ctx, interaction,
                    text_engine, scene, artifacts,
                );
            }
            Element::VirtualList(vl) => {
                self.emit_virtual_list(
                    vl, logical_rect, visual_rect, phys_rect, clip_phys, scale, comp, ctx,
                    interaction, text_engine, scene, artifacts,
                );
            }
            Element::ImageSvg(img) => {
                self.emit_svg(img, visual_rect, clip_phys, scale, comp, scene);
            }
            Element::ShaderCanvas(sc) => {
                self.emit_shader_canvas(sc, visual_rect, phys_rect, clip_phys, scale, comp, scene);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_div(
        &mut self,
        div: &Div,
        node_id: NodeId,
        logical_rect: Rect<LogicalPx>,
        clip_phys: Rect<PhysicalPx>,
        scale: ScaleFactor,
        parent_comp: CompositorState,
        ctx: &mut UiContext,
        interaction: &mut InteractionSystem,
        text_engine: &mut DirectWriteTextEngine,
        scene: &mut ScenePrimitiveList,
        artifacts: &mut LayoutFrameArtifacts,
    ) {
        let div_comp = parent_comp.combine_div(
            logical_rect,
            div.opacity,
            div.visual_offset,
            div.visual_scale,
        );
        if div_comp.is_culled() {
            return;
        }
        let visual_rect = div_comp.transform_rect(logical_rect);
        let phys_rect = visual_rect.snap_to_pixel(scale);
        let is_overlay = self.current_layer == PaintLayer::Overlay;

        if ctx.inspector_open {
            artifacts.inspector_boxes.push(InspectorBox {
                rect_logical: visual_rect,
                clip_phys,
                tag: if div.passthrough_hole {
                    InspectorTag::PassthroughHole
                } else {
                    InspectorTag::Div
                },
            });
        }

        let is_interactive = div.action_tag.is_some() || div.drag_tag.is_some();
        if div.caption_interactive
            || (is_overlay
                && is_interactive
                && visual_rect.y.0 < artifacts.hit_regions.caption_height.0)
        {
            artifacts
                .hit_regions
                .caption_interactive_rects
                .push(visual_rect);
        }

        if div.passthrough_hole && !is_overlay {
            artifacts.hit_regions.passthrough_rects.push(visual_rect);
            let r_phys = (div.corners.top_left.0 * div_comp.scale * scale.0).round();
            scene.punch_out_hole = Some(PunchOutHole {
                rect: phys_rect,
                radius: PhysicalPx(r_phys),
            });
        }

        if let Some(id) = div.id {
            let kind = if let Some(drag_tag) = div.drag_tag {
                InteractiveKind::Draggable {
                    drag_tag,
                    click_tag: div.action_tag,
                }
            } else if let Some(action_tag) = div.action_tag {
                InteractiveKind::Clickable { action_tag }
            } else {
                InteractiveKind::HoverOnly
            };
            interaction.hit_targets.push(HitTarget {
                id,
                rect: visual_rect,
                cursor: div.cursor,
                kind,
            });
            if div.focusable {
                interaction.focus_order.push(id);
            }
        }

        let fill_top = div.bg_top.map(|c| div_comp.modulate_color(c));
        let fill_bottom = div
            .bg_bottom
            .or(div.bg_top)
            .map(|c| div_comp.modulate_color(c));
        let border_color = div_comp.modulate_color(div.border_color);
        let shadow_color = div_comp.modulate_color(div.shadow_color);
        let glass_strength = div_comp.modulate_alpha(div.glass_strength);
        let specular_rim = div_comp.modulate_alpha(div.specular_rim);
        let hover_sheen = div_comp.modulate_alpha(div.hover_sheen);
        let liquid_lens = div_comp.modulate_alpha(div.liquid_lens);
        let widget_fx = div.widget_fx.modulate_alpha(div_comp.opacity);

        let has_fill = fill_top.map(|c| c.a > 0.001).unwrap_or(false)
            || fill_bottom.map(|c| c.a > 0.001).unwrap_or(false);
        let has_border = div.border_width.0 > 0.0 && border_color.a > 0.001;
        let has_shadow = div.shadow_blur.0 > 0.0 && shadow_color.a > 0.001;
        let has_glass = glass_strength > 0.005
            || specular_rim > 0.005
            || hover_sheen > 0.005
            || liquid_lens > 0.005
            || div.liquid_metaball_stage
            || div.ferrofluid_stage
            || widget_fx.is_active();

        if is_overlay && (has_fill || has_glass || div.material.is_some() || is_interactive) {
            artifacts.hit_regions.passthrough_rects.retain(|r| {
                let ix = r.intersect(visual_rect);
                ix.width.0 <= 0.5 || ix.height.0 <= 0.5
            });
        }

        let radii_phys = if has_fill || has_border || has_shadow || has_glass || div.material.is_some() {
            Some(
                div_comp
                    .scale_corners(div.corners)
                    .to_physical_clamped(scale, phys_rect),
            )
        } else {
            None
        };

        if has_fill || has_border || has_shadow || has_glass {
            let radii_phys = radii_phys.unwrap_or_default();
            let border_w_phys =
                PhysicalPx::snap_stroke_width(div_comp.scale_length(div.border_width), scale);
            scene.sdf_rects.push(SdfRectPrimitive {
                layer: self.current_layer,
                rect: phys_rect,
                clip: clip_phys,
                radii: radii_phys,
                fill_top: fill_top.unwrap_or(Color::TRANSPARENT),
                fill_bottom: fill_bottom.unwrap_or(Color::TRANSPARENT),
                border_color,
                border_width: border_w_phys,
                shadow_color,
                shadow_blur: div_comp.scale_length(div.shadow_blur).to_physical(scale),
                shadow_offset_y: div_comp.scale_length(div.shadow_offset_y).to_physical(scale),
                immune_to_punch_hole: is_overlay
                    || div.immune_to_punch_hole
                    || div.passthrough_hole,
                glass_strength,
                specular_rim,
                hover_sheen,
                liquid_lens,
                liquid_metaball_stage: div.liquid_metaball_stage,
                ferrofluid_stage: div.ferrofluid_stage,
                widget_fx,
            });
        }

        if div.focusable
            && div.id.is_some_and(|id| ctx.focused_widget == Some(id))
            && ctx.focus_via_keyboard
        {
            let ring_outset = div_comp.scale_length(LogicalPx(2.0));
            let ring_rect_phys = Rect::<LogicalPx>::from_xywh(
                visual_rect.x.0 - ring_outset.0,
                visual_rect.y.0 - ring_outset.0,
                visual_rect.width.0 + ring_outset.0 * 2.0,
                visual_rect.height.0 + ring_outset.0 * 2.0,
            )
            .snap_to_pixel(scale);
            let ring_corners = Corners {
                top_left: LogicalPx(div.corners.top_left.0 + 2.0),
                top_right: LogicalPx(div.corners.top_right.0 + 2.0),
                bottom_right: LogicalPx(div.corners.bottom_right.0 + 2.0),
                bottom_left: LogicalPx(div.corners.bottom_left.0 + 2.0),
            };
            let ring_radii_phys = div_comp
                .scale_corners(ring_corners)
                .to_physical_clamped(scale, ring_rect_phys);
            let ring_stroke_phys =
                PhysicalPx::snap_stroke_width(div_comp.scale_length(LogicalPx(2.0)), scale);
            let base_ring = div
                .resolved_focus_ring_color()
                .unwrap_or_else(|| ctx.palette().accent_primary);
            scene.sdf_rects.push(SdfRectPrimitive {
                layer: self.current_layer,
                rect: ring_rect_phys,
                clip: clip_phys,
                radii: ring_radii_phys,
                fill_top: Color::TRANSPARENT,
                fill_bottom: Color::TRANSPARENT,
                border_color: div_comp.modulate_color(base_ring.with_alpha(0.95)),
                border_width: ring_stroke_phys,
                shadow_color: div_comp.modulate_color(base_ring.with_alpha(0.28)),
                shadow_blur: div_comp.scale_length(LogicalPx(4.0)).to_physical(scale),
                shadow_offset_y: PhysicalPx::ZERO,
                immune_to_punch_hole: is_overlay
                    || div.immune_to_punch_hole
                    || div.passthrough_hole,
                ..Default::default()
            });
        }

        if let Some(mat) = div.material {
            let radii_phys = radii_phys.unwrap_or_default();
            let pad_phys = div_comp
                .scale_length(LogicalPx(mat.padding_logical.max(0.0)))
                .to_physical(scale)
                .0;
            scene.materials.push(MaterialPrimitive {
                layer: self.current_layer,
                rect: phys_rect.to_ltrb_array(),
                clip: clip_phys.to_ltrb_array(),
                radii: radii_phys.to_array(),
                material_id: mat.id,
                uniforms: mat.uniforms,
                opacity: div_comp.opacity.clamp(0.0, 1.0),
                needs_live_backdrop: mat.needs_live_backdrop,
                padding_px: pad_phys,
                offscreen_t3: mat.offscreen_t3,
                offscreen_t4: mat.offscreen_t4,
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
                div_comp,
                ctx,
                interaction,
                text_engine,
                scene,
                artifacts,
            );
        }
    }
}
