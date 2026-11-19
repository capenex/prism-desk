//! `VirtualList` 十万行虚拟滚动列表布局与图元发射子模块（支持 Base 与 Overlay 双渲染层）

use super::compositor::CompositorState;
use super::{measure_leaf, LayoutFrameArtifacts, LayoutPipeline, LeafMeasureCtx};
use crate::context::{UiContext, WidgetId};
use crate::interaction::{HitTarget, InteractionSystem, InteractiveKind};
use crate::primitives::VirtualList;
use prism_math::{Color, Corners, LogicalPx, PhysicalPx, Point, Rect, ScaleFactor};
use prism_platform_win32::CursorIcon;
use prism_renderer_d3d11::{
    DirectWriteTextEngine, PaintLayer, ScenePrimitiveList, SdfRectPrimitive,
};
use taffy::prelude::*;

impl LayoutPipeline {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn emit_virtual_list(
        &mut self,
        vl: &VirtualList,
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
        artifacts: &mut LayoutFrameArtifacts,
    ) {
        let layer = self.current_layer;
        let is_overlay = layer == PaintLayer::Overlay;

        if is_overlay && visual_rect.y.0 < artifacts.hit_regions.caption_height.0 {
            artifacts
                .hit_regions
                .caption_interactive_rects
                .push(visual_rect);
        }

        let eff_bg = comp.modulate_color(vl.bg);
        let eff_border = comp.modulate_color(vl.border_color);
        let radii =
            Corners::all(comp.scale_length(vl.radius)).to_physical_clamped(scale, phys_rect);
        if eff_bg.a > 0.001 || eff_border.a > 0.001 {
            let border_w = if eff_border.a > 0.001 {
                PhysicalPx::snap_stroke_width(comp.scale_length(LogicalPx(1.0)), scale)
            } else {
                PhysicalPx::ZERO
            };
            scene.sdf_rects.push(SdfRectPrimitive {
                layer,
                rect: phys_rect,
                clip: clip_phys,
                radii,
                fill_top: eff_bg,
                fill_bottom: eff_bg,
                border_color: eff_border,
                border_width: border_w,
                immune_to_punch_hole: is_overlay,
                ..Default::default()
            });
        }

        let vp_clip = clip_phys.intersect(phys_rect);
        let row_h = vl.row_height.0.max(16.0);
        let view_h = logical_rect.height.0.max(1.0);

        let vp_hit_idx = interaction.hit_targets.len();
        interaction.focus_order.push(vl.id);
        interaction.hit_targets.push(HitTarget {
            id: vl.id,
            rect: visual_rect,
            cursor: CursorIcon::Default,
            kind: InteractiveKind::VirtualListViewport {
                total_rows: vl.total_items,
                row_height_tenths: (row_h * 10.0).round() as u32,
            },
        });

        let (total_h, max_scroll, scroll_y) = if vl.variable_height {
            self.emit_variable_rows(
                vl,
                logical_rect,
                vp_clip,
                row_h,
                view_h,
                scale,
                comp,
                ctx,
                interaction,
                text_engine,
                scene,
                artifacts,
            )
        } else {
            self.emit_fixed_rows(
                vl,
                logical_rect,
                vp_clip,
                row_h,
                view_h,
                scale,
                comp,
                ctx,
                interaction,
                text_engine,
                scene,
                artifacts,
            )
        };

        // 自定义主题同步滚动条轨道与可拖拽滑块
        if max_scroll > 0.0 {
            let track_logical = Rect::<LogicalPx>::from_xywh(
                logical_rect.right().0 - 9.0,
                logical_rect.y.0 + 4.0,
                5.0,
                (view_h - 8.0).max(8.0),
            );
            let track_phys = comp.transform_rect(track_logical).snap_to_pixel(scale);
            let eff_track = comp.modulate_color(vl.scrollbar_track);
            scene.sdf_rects.push(SdfRectPrimitive {
                layer,
                rect: track_phys,
                clip: vp_clip,
                radii: Corners::all(LogicalPx(99.0)).to_physical_clamped(scale, track_phys),
                fill_top: eff_track,
                fill_bottom: eff_track,
                border_color: Color::TRANSPARENT,
                border_width: PhysicalPx::ZERO,
                immune_to_punch_hole: is_overlay,
                ..Default::default()
            });

            let thumb_h = ((view_h / total_h.max(1.0)) * track_logical.height.0)
                .clamp(26.0, track_logical.height.0);
            let travel = (track_logical.height.0 - thumb_h).max(1.0);
            let thumb_y = track_logical.y.0 + (scroll_y / max_scroll) * travel;
            let thumb_logical =
                Rect::<LogicalPx>::from_xywh(track_logical.x.0 - 0.5, thumb_y, 6.0, thumb_h);
            let thumb_id = WidgetId::raw(vl.id.0 ^ 0x5C80_11B0);
            let thumb_hit_rect = comp.transform_rect(Rect::<LogicalPx>::from_xywh(
                track_logical.x.0 - 4.0,
                thumb_y,
                12.0,
                thumb_h,
            ));

            interaction.hit_targets.push(HitTarget {
                id: thumb_id,
                rect: thumb_hit_rect,
                cursor: CursorIcon::Pointer,
                kind: InteractiveKind::VirtualListThumb {
                    total_rows: vl.total_items,
                    row_height_tenths: (row_h * 10.0).round() as u32,
                    viewport_rect_idx: vp_hit_idx,
                },
            });

            let thumb_phys = comp.transform_rect(thumb_logical).snap_to_pixel(scale);
            let eff_thumb = comp.modulate_color(vl.scrollbar_thumb);
            scene.sdf_rects.push(SdfRectPrimitive {
                layer,
                rect: thumb_phys,
                clip: vp_clip,
                radii: Corners::all(LogicalPx(99.0)).to_physical_clamped(scale, thumb_phys),
                fill_top: eff_thumb,
                fill_bottom: eff_thumb,
                border_color: Color::TRANSPARENT,
                border_width: PhysicalPx::ZERO,
                immune_to_punch_hole: is_overlay,
                ..Default::default()
            });
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_fixed_rows(
        &mut self,
        vl: &VirtualList,
        logical_rect: Rect<LogicalPx>,
        vp_clip: Rect<PhysicalPx>,
        row_h: f32,
        view_h: f32,
        scale: ScaleFactor,
        comp: CompositorState,
        ctx: &mut UiContext,
        interaction: &mut InteractionSystem,
        text_engine: &mut DirectWriteTextEngine,
        scene: &mut ScenePrimitiveList,
        artifacts: &mut LayoutFrameArtifacts,
    ) -> (f32, f32, f32) {
        let total_h = (vl.total_items as f32) * row_h;
        let max_scroll = (total_h - view_h).max(0.0);

        let scroll_y = {
            let state = ctx.virtual_list(vl.id);
            state.last_total_height = Some(total_h);
            state.last_step_height = row_h;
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
        let row_clip_phys = vp_clip.intersect(comp.transform_rect(row_clip_logical).snap_to_pixel(scale));

        let mut sub_builder = LayoutPipeline {
            taffy: TaffyTree::<LeafMeasureCtx>::with_capacity(16),
            current_layer: self.current_layer,
        };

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
                |inputs, _, node_ctx, style| measure_leaf(inputs, node_ctx, style, text_engine, scale),
            );

            let row_y = logical_rect.y.0 + (row_idx as f32) * row_h - scroll_y;
            sub_builder.emit_element_recursive(
                &row_el,
                r_node,
                Point::new(LogicalPx(row_x), LogicalPx(row_y)),
                row_clip_phys,
                scale,
                comp,
                ctx,
                interaction,
                text_engine,
                scene,
                artifacts,
            );
        }

        (total_h, max_scroll, scroll_y)
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_variable_rows(
        &mut self,
        vl: &VirtualList,
        logical_rect: Rect<LogicalPx>,
        vp_clip: Rect<PhysicalPx>,
        est_row_h: f32,
        view_h: f32,
        scale: ScaleFactor,
        comp: CompositorState,
        ctx: &mut UiContext,
        interaction: &mut InteractionSystem,
        text_engine: &mut DirectWriteTextEngine,
        scene: &mut ScenePrimitiveList,
        artifacts: &mut LayoutFrameArtifacts,
    ) -> (f32, f32, f32) {
        let row_x = logical_rect.x.0 + 1.0;

        let (row_avail_w, scroll_y, first_idx, first_offset) = {
            let state = ctx.virtual_list(vl.id);
            let prelim_gutter = if state
                .last_total_height
                .unwrap_or((vl.total_items as f32) * est_row_h)
                > view_h
            {
                16.0f32
            } else {
                2.0f32
            };
            let mut avail_w = (logical_rect.width.0 - prelim_gutter - 2.0).max(20.0);
            state
                .height_index
                .sync_config(vl.total_items, est_row_h, avail_w);
            let mut total_h = state.height_index.total_height_px();
            let mut max_scroll = (total_h - view_h).max(0.0);

            let actual_gutter = if max_scroll > 0.0 { 16.0f32 } else { 2.0f32 };
            let next_avail_w = (logical_rect.width.0 - actual_gutter - 2.0).max(20.0);
            if (next_avail_w - avail_w).abs() > 0.1 {
                avail_w = next_avail_w;
                state
                    .height_index
                    .sync_config(vl.total_items, est_row_h, avail_w);
                total_h = state.height_index.total_height_px();
                max_scroll = (total_h - view_h).max(0.0);
            }

            if state.scroll_spring.target > max_scroll {
                state.scroll_spring.set_target(max_scroll);
            }
            let sy = state.scroll_spring.position.clamp(0.0, max_scroll);
            let f_idx = state.height_index.find_first_visible(sy);
            let f_off = state.height_index.offset_of(f_idx);
            (avail_w, sy, f_idx, f_off)
        };

        let row_clip_logical = Rect::<LogicalPx>::from_xywh(
            row_x,
            logical_rect.y.0 + 1.0,
            row_avail_w,
            (logical_rect.height.0 - 2.0).max(4.0),
        );
        let row_clip_phys = vp_clip.intersect(comp.transform_rect(row_clip_logical).snap_to_pixel(scale));

        let mut sub_builder = LayoutPipeline {
            taffy: TaffyTree::<LeafMeasureCtx>::with_capacity(16),
            current_layer: self.current_layer,
        };

        let mut cursor_y = logical_rect.y.0 + first_offset - scroll_y;
        let fill_limit_y = logical_rect.y.0 + view_h + est_row_h;
        let mut row_idx = first_idx;

        while row_idx < vl.total_items && cursor_y < fill_limit_y {
            let row_el = (vl.row_builder)(row_idx);
            sub_builder.taffy.clear();
            let Ok(r_node) = sub_builder.build_taffy_subtree(&row_el) else {
                break;
            };
            if let Ok(mut root_style) = sub_builder.taffy.style(r_node).cloned() {
                root_style.size.width = length(row_avail_w);
                root_style.max_size.width = length(row_avail_w);
                let _ = sub_builder.taffy.set_style(r_node, root_style);
            }
            let _ = sub_builder.taffy.compute_layout_with_measure(
                r_node,
                taffy::geometry::Size {
                    width: AvailableSpace::Definite(row_avail_w),
                    height: AvailableSpace::MaxContent,
                },
                |inputs, _, node_ctx, style| measure_leaf(inputs, node_ctx, style, text_engine, scale),
            );

            let measured_h = sub_builder
                .taffy
                .layout(r_node)
                .map(|l| l.size.height)
                .unwrap_or(est_row_h)
                .max(1.0);
            ctx.virtual_list(vl.id)
                .height_index
                .set_measured_height(row_idx, measured_h);

            sub_builder.emit_element_recursive(
                &row_el,
                r_node,
                Point::new(LogicalPx(row_x), LogicalPx(cursor_y)),
                row_clip_phys,
                scale,
                comp,
                ctx,
                interaction,
                text_engine,
                scene,
                artifacts,
            );

            cursor_y += measured_h;
            row_idx += 1;
        }

        let state = ctx.virtual_list(vl.id);
        let final_total_h = state.height_index.total_height_px();
        let final_max_scroll = (final_total_h - view_h).max(0.0);
        state.last_total_height = Some(final_total_h);
        state.last_step_height = est_row_h;
        if state.scroll_spring.target > final_max_scroll {
            state.scroll_spring.set_target(final_max_scroll);
        }
        let final_scroll_y = state.scroll_spring.position.clamp(0.0, final_max_scroll);

        (final_total_h, final_max_scroll, final_scroll_y)
    }
}
