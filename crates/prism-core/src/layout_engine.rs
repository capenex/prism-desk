//! Taffy (Flexbox) 逻辑布局桥接器与物理整数像素网格对齐发射管线（铁律 4）

use crate::context::{char_to_byte_idx, UiContext, WidgetId};
use crate::interaction::{HitTarget, InteractionSystem, InteractiveKind};
use crate::primitives::image_svg::emit_image_svg;
use crate::primitives::{
    Align, Axis, CanvasPainter, Div, Element, ImageSvg, Justify, LayoutBoxStyle, ShaderCanvas,
    Text, TextInput, VirtualList,
};
use prism_math::{Color, Corners, LogicalPx, PhysicalPx, Point, Rect, ScaleFactor, Size};
use prism_platform_win32::{CursorIcon, HitTestRegions};
use prism_renderer_d3d11::{
    DirectWriteTextEngine, FontRole, PaintLayer, PunchOutHole, ScenePrimitiveList,
    SdfRectPrimitive, TextRunPrimitive,
};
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

enum LeafMeasureCtx {
    Text {
        text: String,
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
    taffy: TaffyTree<LeafMeasureCtx>,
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
        self.taffy.clear();
        interaction.hit_targets.clear();
        interaction.focus_order.clear();

        let vp_logical = viewport_physical.to_logical(scale);
        let root_clip_phys = Rect::<PhysicalPx>::from_xywh(
            0.0,
            0.0,
            viewport_physical.width.0,
            viewport_physical.height.0,
        );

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

        let Ok(root_node) = self.build_taffy_subtree(root_element) else {
            return artifacts;
        };

        let avail = taffy::geometry::Size {
            width: AvailableSpace::Definite(vp_logical.width.0),
            height: AvailableSpace::Definite(vp_logical.height.0),
        };

        let _ = self.taffy.compute_layout_with_measure(
            root_node,
            avail,
            |inputs, _node_id, node_ctx, style| {
                taffy::compute_leaf_layout(
                    inputs,
                    style,
                    |_, _| 0.0,
                    |known_dims, avail_space| match node_ctx {
                        None => taffy::geometry::Size::ZERO,
                        Some(LeafMeasureCtx::FixedSize(sz)) => taffy::geometry::Size {
                            width: known_dims.width.unwrap_or(sz.width.0),
                            height: known_dims.height.unwrap_or(sz.height.0),
                        },
                        Some(LeafMeasureCtx::Text {
                            text,
                            role,
                            size,
                            wrap,
                        }) => {
                            let max_w = if *wrap {
                                known_dims.width.or(match avail_space.width {
                                    AvailableSpace::Definite(w) => Some(w),
                                    _ => None,
                                })
                            } else {
                                None
                            };
                            let measured = text_engine.measure_text(
                                text,
                                *role,
                                *size,
                                scale,
                                max_w.map(LogicalPx),
                            );
                            taffy::geometry::Size {
                                width: known_dims.width.unwrap_or(measured.width.0),
                                height: known_dims.height.unwrap_or(measured.height.0),
                            }
                        }
                    },
                )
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
            &mut artifacts,
        );

        artifacts
    }

    fn build_taffy_subtree(&mut self, el: &Element) -> Result<NodeId, taffy::TaffyError> {
        match el {
            Element::Div(div) => {
                let mut child_ids = Vec::with_capacity(div.children.len());
                for c in &div.children {
                    child_ids.push(self.build_taffy_subtree(c)?);
                }
                let style = to_taffy_style(&div.layout);
                self.taffy.new_with_children(style, &child_ids)
            }
            Element::Text(txt) => {
                let style = Style {
                    flex_grow: if txt.ellipsis { 1.0 } else { 0.0 },
                    flex_shrink: txt.flex_shrink,
                    min_size: if txt.ellipsis || txt.wrap {
                        taffy::geometry::Size {
                            width: length(0.0),
                            height: auto(),
                        }
                    } else {
                        taffy::geometry::Size::auto()
                    },
                    ..Default::default()
                };
                self.taffy.new_leaf_with_context(
                    style,
                    LeafMeasureCtx::Text {
                        text: txt.content.clone(),
                        role: txt.font_role,
                        size: txt.size,
                        wrap: txt.wrap,
                    },
                )
            }
            Element::TextInput(ti) => {
                let style = Style {
                    flex_grow: ti.flex_grow,
                    flex_shrink: 1.0,
                    size: taffy::geometry::Size {
                        width: ti.width.map(|w| length(w.0)).unwrap_or_else(auto),
                        height: length(ti.height.0),
                    },
                    ..Default::default()
                };
                self.taffy.new_leaf(style)
            }
            Element::VirtualList(vl) => {
                let style = Style {
                    flex_grow: vl.flex_grow,
                    flex_shrink: 1.0,
                    min_size: taffy::geometry::Size {
                        width: length(0.0),
                        height: length(60.0),
                    },
                    size: taffy::geometry::Size {
                        width: auto(),
                        height: vl.height.map(|h| length(h.0)).unwrap_or_else(auto),
                    },
                    ..Default::default()
                };
                self.taffy.new_leaf(style)
            }
            Element::ImageSvg(img) => {
                let style = Style {
                    flex_shrink: 0.0,
                    size: taffy::geometry::Size {
                        width: length(img.width.0),
                        height: length(img.height.0),
                    },
                    ..Default::default()
                };
                self.taffy.new_leaf_with_context(
                    style,
                    LeafMeasureCtx::FixedSize(Size::new(img.width, img.height)),
                )
            }
            Element::ShaderCanvas(sc) => {
                let style = Style {
                    flex_grow: sc.flex_grow,
                    flex_shrink: 1.0,
                    min_size: taffy::geometry::Size {
                        width: length(0.0),
                        height: length(80.0),
                    },
                    size: taffy::geometry::Size {
                        width: auto(),
                        height: sc.height.map(|h| length(h.0)).unwrap_or_else(auto),
                    },
                    ..Default::default()
                };
                self.taffy.new_leaf(style)
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_element_recursive(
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

        if div.caption_interactive {
            artifacts
                .hit_regions
                .caption_interactive_rects
                .push(logical_rect);
        }

        if div.passthrough_hole {
            artifacts.hit_regions.passthrough_rects.push(logical_rect);
            let r_phys = (div.corners.top_left.0 * scale.0).round();
            scene.punch_out_hole = Some(PunchOutHole {
                rect: phys_rect,
                radius: PhysicalPx(r_phys),
            });
        }

        if let (Some(id), Some(action_tag)) = (div.id, div.action_tag) {
            interaction.hit_targets.push(HitTarget {
                id,
                rect: logical_rect,
                cursor: div.cursor,
                kind: InteractiveKind::Clickable { action_tag },
            });
        }

        let has_fill = div.bg_top.map(|c| c.a > 0.001).unwrap_or(false)
            || div.bg_bottom.map(|c| c.a > 0.001).unwrap_or(false);
        let has_border = div.border_width.0 > 0.0 && div.border_color.a > 0.001;
        let has_shadow = div.shadow_blur.0 > 0.0 && div.shadow_color.a > 0.001;

        if has_fill || has_border || has_shadow {
            let radii_phys = div.corners.to_physical_clamped(scale, phys_rect);
            let border_w_phys = PhysicalPx::snap_stroke_width(div.border_width, scale);
            scene.sdf_rects.push(SdfRectPrimitive {
                layer: PaintLayer::Base,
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
                immune_to_punch_hole: div.immune_to_punch_hole || div.passthrough_hole,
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
        for (child_el, child_node) in div.children.iter().zip(child_nodes.into_iter()) {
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
        scene.texts.push(TextRunPrimitive {
            layer: PaintLayer::Base,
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

    #[allow(clippy::too_many_arguments)]
    fn emit_text_input(
        &self,
        ti: &TextInput,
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
        interaction.focus_order.push(ti.id);
        interaction.hit_targets.push(HitTarget {
            id: ti.id,
            rect: logical_rect,
            cursor: CursorIcon::Text,
            kind: InteractiveKind::TextInput {
                font_size_tenths: (ti.font_size.0 * 10.0).round() as u32,
            },
        });

        let is_focused = ctx.focused_widget == Some(ti.id);
        let focus_t = ctx.spring_value(
            WidgetId::raw(ti.id.0 ^ 0xF0C5_0001),
            if is_focused { 1.0 } else { 0.0 },
            prism_math::SpringConfig::MICRO_HOVER,
        );

        let border_c = ti.border_color.lerp_linear(ti.border_focus_color, focus_t);
        let border_w = PhysicalPx::snap_stroke_width(LogicalPx(1.0 + 0.6 * focus_t), scale);
        let radii = Corners::all(ti.radius).to_physical_clamped(scale, phys_rect);

        // 输入框外框与柔和焦点光晕
        scene.sdf_rects.push(SdfRectPrimitive {
            layer: PaintLayer::Base,
            rect: phys_rect,
            clip: clip_phys,
            radii,
            fill_top: ti.bg,
            fill_bottom: ti.bg,
            border_color: border_c,
            border_width: border_w,
            shadow_color: ti.border_focus_color.with_alpha(0.14 * focus_t),
            shadow_blur: PhysicalPx(6.0 * scale.0 * focus_t),
            shadow_offset_y: PhysicalPx::ZERO,
            immune_to_punch_hole: false,
        });

        let pad_x = 12.0f32;
        let inner_logical = Rect::<LogicalPx>::from_xywh(
            logical_rect.x.0 + pad_x,
            logical_rect.y.0 + 2.0,
            (logical_rect.width.0 - pad_x * 2.0).max(4.0),
            (logical_rect.height.0 - 4.0).max(4.0),
        );
        let inner_clip = clip_phys.intersect(inner_logical.snap_to_pixel(scale));

        let state = ctx.text_input(ti.id, &ti.default_value);
        state.clamp_invariants();

        // 拼接展示串（已提交前缀 + IME 组字串 + 已提交后缀，使用安全 UTF-8 边界读取绝不 Panic）
        let has_preedit = !state.preedit_text.is_empty();
        let display_text = if has_preedit {
            let split_byte = char_to_byte_idx(&state.text, state.cursor_chars);
            let prefix = state.text.get(..split_byte).unwrap_or(state.text.as_str());
            let suffix = state.text.get(split_byte..).unwrap_or("");
            format!("{prefix}{}{suffix}", state.preedit_text)
        } else {
            state.text.clone()
        };

        let caret_char_in_display = if has_preedit {
            let preedit_chars = state
                .preedit_text
                .chars()
                .scan(0usize, |acc, c| {
                    let prev = *acc;
                    *acc += c.len_utf16();
                    Some(prev < state.preedit_cursor_utf16)
                })
                .filter(|&b| b)
                .count();
            state.cursor_chars + preedit_chars
        } else {
            state.cursor_chars
        };

        let caret_x_unscrolled = text_engine
            .caret_x_at_char(
                &display_text,
                caret_char_in_display,
                FontRole::UiRegular,
                ti.font_size,
                scale,
            )
            .0;

        // 自动横向视口跟随，保证光标始终处于可见区内
        let view_w = inner_logical.width.0;
        if caret_x_unscrolled - state.scroll_x > view_w - 6.0 {
            state.scroll_x = caret_x_unscrolled - (view_w - 6.0);
        } else if caret_x_unscrolled - state.scroll_x < 0.0 {
            state.scroll_x = caret_x_unscrolled.max(0.0);
        }
        let scroll_x = state.scroll_x;

        let text_size = text_engine.measure_text(
            if display_text.is_empty() {
                "Ag中"
            } else {
                &display_text
            },
            FontRole::UiRegular,
            ti.font_size,
            scale,
            None,
        );
        let text_y_logical =
            logical_rect.y.0 + ((logical_rect.height.0 - text_size.height.0) * 0.5).max(2.0);

        // 选区背景绘制
        if !has_preedit {
            if let Some((sel_s, sel_e)) = state.selected_range() {
                let x0 = text_engine
                    .caret_x_at_char(&display_text, sel_s, FontRole::UiRegular, ti.font_size, scale)
                    .0
                    - scroll_x;
                let x1 = text_engine
                    .caret_x_at_char(&display_text, sel_e, FontRole::UiRegular, ti.font_size, scale)
                    .0
                    - scroll_x;
                let sel_rect = Rect::<LogicalPx>::from_xywh(
                    inner_logical.x.0 + x0,
                    text_y_logical - 1.0,
                    (x1 - x0).max(2.0),
                    text_size.height.0 + 2.0,
                )
                .snap_to_pixel(scale);
                scene.sdf_rects.push(SdfRectPrimitive {
                    layer: PaintLayer::Base,
                    rect: sel_rect,
                    clip: inner_clip,
                    radii: Corners::all(LogicalPx(3.0)).to_physical_clamped(scale, sel_rect),
                    fill_top: ti.selection_bg,
                    fill_bottom: ti.selection_bg,
                    border_color: Color::TRANSPARENT,
                    border_width: PhysicalPx::ZERO,
                    shadow_color: Color::TRANSPARENT,
                    shadow_blur: PhysicalPx::ZERO,
                    shadow_offset_y: PhysicalPx::ZERO,
                    immune_to_punch_hole: false,
                });
            }
        } else {
            // IME 组字串底部分段虚线/高亮条
            let pre_s = state.cursor_chars;
            let pre_e = pre_s + state.preedit_text.chars().count();
            let x0 = text_engine
                .caret_x_at_char(&display_text, pre_s, FontRole::UiRegular, ti.font_size, scale)
                .0
                - scroll_x;
            let x1 = text_engine
                .caret_x_at_char(&display_text, pre_e, FontRole::UiRegular, ti.font_size, scale)
                .0
                - scroll_x;
            let ul_rect = Rect::<LogicalPx>::from_xywh(
                inner_logical.x.0 + x0,
                text_y_logical + text_size.height.0 - 1.0,
                (x1 - x0).max(4.0),
                2.0,
            )
            .snap_to_pixel(scale);
            scene.sdf_rects.push(SdfRectPrimitive {
                layer: PaintLayer::Base,
                rect: ul_rect,
                clip: inner_clip,
                radii: Corners::<PhysicalPx>::ZERO,
                fill_top: ti.caret_color,
                fill_bottom: ti.caret_color,
                border_color: Color::TRANSPARENT,
                border_width: PhysicalPx::ZERO,
                shadow_color: Color::TRANSPARENT,
                shadow_blur: PhysicalPx::ZERO,
                shadow_offset_y: PhysicalPx::ZERO,
                immune_to_punch_hole: false,
            });
        }

        // 文本或占位符绘制
        if display_text.is_empty() {
            if !ti.placeholder.is_empty() {
                let origin =
                    Point::new(inner_logical.x, LogicalPx(text_y_logical)).snap_to_pixel(scale);
                scene.texts.push(TextRunPrimitive {
                    layer: PaintLayer::Base,
                    origin,
                    clip: inner_clip,
                    text: ti.placeholder.clone(),
                    font_role: FontRole::UiRegular,
                    logical_font_size: ti.font_size,
                    color: ti.placeholder_color,
                    max_logical_width: Some(inner_logical.width),
                    ellipsis: true,
                });
            }
        } else {
            let origin = Point::new(
                LogicalPx(inner_logical.x.0 - scroll_x),
                LogicalPx(text_y_logical),
            )
            .snap_to_pixel(scale);
            scene.texts.push(TextRunPrimitive {
                layer: PaintLayer::Base,
                origin,
                clip: inner_clip,
                text: display_text,
                font_role: FontRole::UiRegular,
                logical_font_size: ti.font_size,
                color: ti.text_color,
                max_logical_width: None,
                ellipsis: false,
            });
        }

        // 激活焦点时绘制闪烁光标并上报真实 IME 候选框锚点坐标！
        if is_focused {
            let caret_logical = Rect::<LogicalPx>::from_xywh(
                inner_logical.x.0 + caret_x_unscrolled - scroll_x,
                text_y_logical,
                1.6,
                text_size.height.0,
            );
            artifacts.active_ime_caret = Some(caret_logical);

            if state.blink_visible {
                let mut caret_phys = caret_logical.snap_to_pixel(scale);
                caret_phys.width = PhysicalPx((1.6 * scale.0).round().max(2.0));
                scene.sdf_rects.push(SdfRectPrimitive {
                    layer: PaintLayer::Base,
                    rect: caret_phys,
                    clip: inner_clip,
                    radii: Corners::<PhysicalPx>::ZERO,
                    fill_top: ti.caret_color,
                    fill_bottom: ti.caret_color,
                    border_color: Color::TRANSPARENT,
                    border_width: PhysicalPx::ZERO,
                    shadow_color: Color::TRANSPARENT,
                    shadow_blur: PhysicalPx::ZERO,
                    shadow_offset_y: PhysicalPx::ZERO,
                    immune_to_punch_hole: false,
                });
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_virtual_list(
        &mut self,
        vl: &VirtualList,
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
        let radii = Corners::all(vl.radius).to_physical_clamped(scale, phys_rect);
        if vl.bg.a > 0.001 || vl.border_color.a > 0.001 {
            scene.sdf_rects.push(SdfRectPrimitive {
                layer: PaintLayer::Base,
                rect: phys_rect,
                clip: clip_phys,
                radii,
                fill_top: vl.bg,
                fill_bottom: vl.bg,
                border_color: vl.border_color,
                border_width: PhysicalPx::snap_stroke_width(
                    LogicalPx(if vl.border_color.a > 0.001 { 1.0 } else { 0.0 }),
                    scale,
                ),
                shadow_color: Color::TRANSPARENT,
                shadow_blur: PhysicalPx::ZERO,
                shadow_offset_y: PhysicalPx::ZERO,
                immune_to_punch_hole: false,
            });
        }

        let vp_clip = clip_phys.intersect(phys_rect);
        let row_h = vl.row_height.0.max(16.0);
        let total_h = (vl.total_items as f32) * row_h;
        let view_h = logical_rect.height.0.max(1.0);
        let max_scroll = (total_h - view_h).max(0.0);

        let vp_hit_idx = interaction.hit_targets.len();
        interaction.focus_order.push(vl.id);
        interaction.hit_targets.push(HitTarget {
            id: vl.id,
            rect: logical_rect,
            cursor: CursorIcon::Default,
            kind: InteractiveKind::VirtualListViewport {
                total_rows: vl.total_items,
                row_height_tenths: (row_h * 10.0).round() as u32,
            },
        });

        let scroll_y = {
            let state = ctx.virtual_list(vl.id);
            if state.scroll_spring.target > max_scroll {
                state.scroll_spring.set_target(max_scroll);
            }
            state.scroll_spring.position.clamp(0.0, max_scroll)
        };

        // O(visible_rows) 虚拟切片计算：即使 100,000 行也仅实例化约 16~24 行！
        let first_idx = ((scroll_y / row_h).floor() as usize).min(vl.total_items);
        let visible_rows = ((view_h / row_h).ceil() as usize) + 2;
        let end_idx = (first_idx + visible_rows).min(vl.total_items);

        let scrollbar_gutter = if max_scroll > 0.0 { 16.0f32 } else { 2.0f32 };
        let row_x = logical_rect.x.0 + 1.0;
        let row_avail_w = (logical_rect.width.0 - scrollbar_gutter - 2.0).max(20.0);
        let row_clip_logical = Rect::<LogicalPx>::from_xywh(
            row_x,
            logical_rect.y.0 + 1.0,
            row_avail_w,
            (logical_rect.height.0 - 2.0).max(4.0),
        );
        let row_clip_phys = vp_clip.intersect(row_clip_logical.snap_to_pixel(scale));

        let mut row_tree: TaffyTree<LeafMeasureCtx> = TaffyTree::with_capacity(16);
        let mut sub_builder = LayoutPipeline { taffy: row_tree };

        for row_idx in first_idx..end_idx {
            let row_el = (vl.row_builder)(row_idx);
            sub_builder.taffy.clear();
            let Ok(r_node) = sub_builder.build_taffy_subtree(&row_el) else {
                continue;
            };
            // 显式约束行根节点宽度为扣除右侧滚动条安全槽后的确定宽度，触发行尾 Text::ellipsis() 优雅截断绝不压住滚动条！
            if let Ok(mut root_style) = sub_builder.taffy.style(r_node).cloned() {
                root_style.size.width = length(row_avail_w);
                root_style.max_size.width = length(row_avail_w);
                let _ = sub_builder.taffy.set_style(r_node, root_style);
            }
            let _ = sub_builder.taffy.compute_layout_with_measure(
                r_node,
                taffy::geometry::Size {
                    width: AvailableSpace::Definite(row_avail_w),
                    height: AvailableSpace::Definite(row_h),
                },
                |inputs, _, node_ctx, style| {
                    taffy::compute_leaf_layout(inputs, style, |_, _| 0.0, |known, avail| match node_ctx {
                        None => taffy::geometry::Size::ZERO,
                        Some(LeafMeasureCtx::FixedSize(sz)) => taffy::geometry::Size {
                            width: known.width.unwrap_or(sz.width.0),
                            height: known.height.unwrap_or(sz.height.0),
                        },
                        Some(LeafMeasureCtx::Text {
                            text,
                            role,
                            size,
                            wrap,
                        }) => {
                            let mw = if *wrap {
                                known.width.or(match avail.width {
                                    AvailableSpace::Definite(w) => Some(w),
                                    _ => None,
                                })
                            } else {
                                None
                            };
                            let m = text_engine.measure_text(text, *role, *size, scale, mw.map(LogicalPx));
                            taffy::geometry::Size {
                                width: known.width.unwrap_or(m.width.0),
                                height: known.height.unwrap_or(m.height.0),
                            }
                        }
                    })
                },
            );

            let row_y = logical_rect.y.0 + (row_idx as f32) * row_h - scroll_y;
            sub_builder.emit_element_recursive(
                &row_el,
                r_node,
                Point::new(LogicalPx(row_x), LogicalPx(row_y)),
                row_clip_phys,
                scale,
                ctx,
                interaction,
                text_engine,
                scene,
                artifacts,
            );
        }
        row_tree = sub_builder.taffy;
        let _ = row_tree;

        // 自定义主题同步滚动条轨道与可拖拽滑块
        if max_scroll > 0.0 {
            let track_logical = Rect::<LogicalPx>::from_xywh(
                logical_rect.right().0 - 9.0,
                logical_rect.y.0 + 4.0,
                5.0,
                (view_h - 8.0).max(8.0),
            );
            let track_phys = track_logical.snap_to_pixel(scale);
            scene.sdf_rects.push(SdfRectPrimitive {
                layer: PaintLayer::Base,
                rect: track_phys,
                clip: vp_clip,
                radii: Corners::all(LogicalPx(99.0)).to_physical_clamped(scale, track_phys),
                fill_top: vl.scrollbar_track,
                fill_bottom: vl.scrollbar_track,
                border_color: Color::TRANSPARENT,
                border_width: PhysicalPx::ZERO,
                shadow_color: Color::TRANSPARENT,
                shadow_blur: PhysicalPx::ZERO,
                shadow_offset_y: PhysicalPx::ZERO,
                immune_to_punch_hole: false,
            });

            let thumb_h = ((view_h / total_h) * track_logical.height.0)
                .clamp(26.0, track_logical.height.0);
            let travel = (track_logical.height.0 - thumb_h).max(1.0);
            let thumb_y = track_logical.y.0 + (scroll_y / max_scroll) * travel;
            let thumb_logical =
                Rect::<LogicalPx>::from_xywh(track_logical.x.0 - 0.5, thumb_y, 6.0, thumb_h);
            let thumb_id = WidgetId::raw(vl.id.0 ^ 0x5C80_11B0);

            interaction.hit_targets.push(HitTarget {
                id: thumb_id,
                rect: Rect::<LogicalPx>::from_xywh(
                    track_logical.x.0 - 4.0,
                    thumb_y,
                    12.0,
                    thumb_h,
                ),
                cursor: CursorIcon::Pointer,
                kind: InteractiveKind::VirtualListThumb {
                    total_rows: vl.total_items,
                    row_height_tenths: (row_h * 10.0).round() as u32,
                    viewport_rect_idx: vp_hit_idx,
                },
            });

            let thumb_phys = thumb_logical.snap_to_pixel(scale);
            scene.sdf_rects.push(SdfRectPrimitive {
                layer: PaintLayer::Base,
                rect: thumb_phys,
                clip: vp_clip,
                radii: Corners::all(LogicalPx(99.0)).to_physical_clamped(scale, thumb_phys),
                fill_top: vl.scrollbar_thumb,
                fill_bottom: vl.scrollbar_thumb,
                border_color: Color::TRANSPARENT,
                border_width: PhysicalPx::ZERO,
                shadow_color: Color::TRANSPARENT,
                shadow_blur: PhysicalPx::ZERO,
                shadow_offset_y: PhysicalPx::ZERO,
                immune_to_punch_hole: false,
            });
        }
    }

    fn emit_svg(
        &self,
        img: &ImageSvg,
        logical_rect: Rect<LogicalPx>,
        clip_phys: Rect<PhysicalPx>,
        scale: ScaleFactor,
        scene: &mut ScenePrimitiveList,
    ) {
        emit_image_svg(img, logical_rect, clip_phys, scale, scene);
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
                layer: PaintLayer::Base,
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
                immune_to_punch_hole: false,
            });
        }
        let mut painter = CanvasPainter::new(logical_rect, clip_phys, scale, scene);
        (sc.draw_fn)(&mut painter);
    }
}

fn to_taffy_style(s: &LayoutBoxStyle) -> Style {
    Style {
        display: Display::Flex,
        flex_direction: match s.direction {
            Axis::Row => FlexDirection::Row,
            Axis::Column => FlexDirection::Column,
        },
        justify_content: match s.justify {
            Justify::Start => JustifyContent::FLEX_START,
            Justify::Center => JustifyContent::CENTER,
            Justify::End => JustifyContent::FLEX_END,
            Justify::SpaceBetween => JustifyContent::SPACE_BETWEEN,
        },
        align_items: match s.align {
            Align::Start => AlignItems::FLEX_START,
            Align::Center => AlignItems::CENTER,
            Align::End => AlignItems::FLEX_END,
            Align::Stretch => AlignItems::STRETCH,
        },
        gap: taffy::geometry::Size {
            width: length(s.gap.0),
            height: length(s.gap.0),
        },
        flex_grow: s.flex_grow,
        flex_shrink: s.flex_shrink,
        size: taffy::geometry::Size {
            width: if let Some(w) = s.width {
                length(w.0)
            } else if let Some(pct) = s.width_percent {
                percent(pct)
            } else {
                auto()
            },
            height: if let Some(h) = s.height {
                length(h.0)
            } else if let Some(pct) = s.height_percent {
                percent(pct)
            } else {
                auto()
            },
        },
        min_size: taffy::geometry::Size {
            width: s.min_width.map(|w| length(w.0)).unwrap_or_else(auto),
            height: s.min_height.map(|h| length(h.0)).unwrap_or_else(auto),
        },
        padding: taffy::geometry::Rect {
            left: length(s.padding.left.0),
            right: length(s.padding.right.0),
            top: length(s.padding.top.0),
            bottom: length(s.padding.bottom.0),
        },
        ..Default::default()
    }
}
