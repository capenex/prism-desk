//! 零重排合成器状态（`opacity` / `visual_offset` / `visual_scale` 级联）
//!
//! 严守零重排铁律：Taffy 逻辑布局树与 DirectWrite 排版缓存不受任何动效属性扰动，
//! 所有变换与不透明度仅在图元发射、命中登记与穿透区收集阶段 O(1) 合成。

use prism_math::{Color, Corners, LogicalPx, Rect};

/// 低于此阈值时整棵子树不可见，直接早退剪枝（0 图元、0 命中、0 穿透孔）
pub const OPACITY_CULL_EPSILON: f32 = 0.004;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CompositorState {
    pub opacity: f32,
    pub scale: f32,
    pub tx: f32,
    pub ty: f32,
}

impl Default for CompositorState {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl CompositorState {
    pub const IDENTITY: Self = Self {
        opacity: 1.0,
        scale: 1.0,
        tx: 0.0,
        ty: 0.0,
    };

    #[inline]
    pub fn is_culled(self) -> bool {
        self.opacity <= OPACITY_CULL_EPSILON
    }

    #[inline]
    pub fn is_identity_transform(self) -> bool {
        (self.scale - 1.0).abs() <= 1e-6 && self.tx.abs() <= 1e-6 && self.ty.abs() <= 1e-6
    }

    /// 组合当前 `Div` 的不透明度与围绕未变换逻辑盒中心的视觉缩放/平移。
    #[inline]
    pub fn combine_div(
        self,
        logical_rect: Rect<LogicalPx>,
        div_opacity: f32,
        visual_offset: (f32, f32),
        visual_scale: f32,
    ) -> Self {
        let eff_opacity = (self.opacity * div_opacity.clamp(0.0, 1.0)).clamp(0.0, 1.0);
        let ds = visual_scale.clamp(0.01, 4.0);
        let (dx, dy) = visual_offset;
        if (ds - 1.0).abs() <= 1e-6 && dx == 0.0 && dy == 0.0 {
            return Self {
                opacity: eff_opacity,
                scale: self.scale,
                tx: self.tx,
                ty: self.ty,
            };
        }
        let cx = logical_rect.x.0 + logical_rect.width.0 * 0.5;
        let cy = logical_rect.y.0 + logical_rect.height.0 * 0.5;
        Self {
            opacity: eff_opacity,
            scale: self.scale * ds,
            tx: self.tx + self.scale * (cx * (1.0 - ds) + dx),
            ty: self.ty + self.scale * (cy * (1.0 - ds) + dy),
        }
    }

    /// 将未变换的 Taffy 逻辑盒映射到合成后视觉逻辑盒（恒等态零误差直通）。
    #[inline]
    pub fn transform_rect(self, r: Rect<LogicalPx>) -> Rect<LogicalPx> {
        if self.is_identity_transform() {
            return r;
        }
        Rect::<LogicalPx>::from_xywh(
            r.x.0 * self.scale + self.tx,
            r.y.0 * self.scale + self.ty,
            r.width.0 * self.scale,
            r.height.0 * self.scale,
        )
    }

    #[inline]
    pub fn scale_length(self, len: LogicalPx) -> LogicalPx {
        if (self.scale - 1.0).abs() <= 1e-6 {
            len
        } else {
            LogicalPx(len.0 * self.scale)
        }
    }

    #[inline]
    pub fn scale_corners(self, c: Corners<LogicalPx>) -> Corners<LogicalPx> {
        if (self.scale - 1.0).abs() <= 1e-6 {
            c
        } else {
            Corners {
                top_left: LogicalPx(c.top_left.0 * self.scale),
                top_right: LogicalPx(c.top_right.0 * self.scale),
                bottom_right: LogicalPx(c.bottom_right.0 * self.scale),
                bottom_left: LogicalPx(c.bottom_left.0 * self.scale),
            }
        }
    }

    #[inline]
    pub fn modulate_color(self, c: Color) -> Color {
        if (self.opacity - 1.0).abs() <= 1e-6 {
            c
        } else {
            c.with_alpha((c.a * self.opacity).clamp(0.0, 1.0))
        }
    }

    #[inline]
    pub fn modulate_alpha(self, alpha: f32) -> f32 {
        (alpha * self.opacity).clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::{UiContext, WidgetId};
    use crate::devtools::emit_f12_inspector_overlay;
    use crate::interaction::InteractionSystem;
    use crate::layout_engine::LayoutPipeline;
    use crate::primitives::{
        Div, Element, ImageSvg, ShaderCanvas, SpanStyle, Text, TextInput, TextSpan, VectorIcon,
        VirtualList,
    };
    use crate::theme::ThemeId;
    use crate::EngineFrameMetrics;
    use prism_math::{PhysicalPx, Point, ScaleFactor, Size};
    use prism_renderer_d3d11::{DirectWriteTextEngine, RendererTelemetry, ScenePrimitiveList};
    use std::rc::Rc;

    #[test]
    fn div_opacity_cascades_across_all_primitives() {
        let mut pipe = LayoutPipeline::new();
        let mut ctx = UiContext::new(ThemeId::InkNight);
        let mut interaction = InteractionSystem::default();
        let mut text_engine = DirectWriteTextEngine::new().expect("dwrite");
        let mut scene = ScenePrimitiveList::default();
        let scale = ScaleFactor::new(1.0);
        let vp = Size::new(PhysicalPx(600.0), PhysicalPx(500.0));

        let span_red = Color::from_rgba8(244, 63, 94, 255);
        let pixels = Rc::new(vec![255u8; 4 * 4 * 4]);
        let list_id = WidgetId::from_label("comp_vl");
        let ti_id = WidgetId::from_label("comp_ti");

        let root: Element = Div::col()
            .width(420.0)
            .height(420.0)
            .opacity(0.35)
            .bg(Color::WHITE)
            .border(1.0, Color::WHITE)
            .shadow(8.0, 2.0, Color::BLACK)
            .backdrop_glass(0.8)
            .specular_rim(0.6)
            .hover_sheen(0.4)
            .child(Text::new("Plain Fade").color(Color::WHITE))
            .child(
                Text::spans(vec![
                    TextSpan::plain("Rich "),
                    TextSpan::styled("Red", SpanStyle::new().color(span_red)),
                ])
                .color(Color::WHITE),
            )
            .child(ImageSvg::rgba(77, 4, 4, pixels, 20.0))
            .child(ImageSvg::icon(VectorIcon::Close, 16.0, Color::WHITE))
            .child(
                ShaderCanvas::new(|p| {
                    p.draw_line(
                        Point::new(LogicalPx(0.0), LogicalPx(0.0)),
                        Point::new(LogicalPx(20.0), LogicalPx(10.0)),
                        2.0,
                        Color::WHITE,
                    );
                    p.fill_rounded_rect(
                        Rect::<LogicalPx>::from_xywh(2.0, 2.0, 12.0, 8.0),
                        2.0,
                        Color::WHITE,
                        Color::WHITE,
                    );
                    p.draw_mono_label(
                        Point::new(LogicalPx(4.0), LogicalPx(12.0)),
                        "CV",
                        11.0,
                        Color::WHITE,
                    );
                })
                .height(40.0)
                .chrome(Color::WHITE, Color::WHITE, 4.0),
            )
            .child(
                TextInput::new(ti_id)
                    .placeholder("Hint")
                    .style_colors(
                        Color::WHITE,
                        Color::WHITE,
                        Color::WHITE,
                        Color::WHITE,
                        Color::WHITE,
                        Color::WHITE,
                    ),
            )
            .child(
                VirtualList::new(list_id, 2, 24.0, |i| {
                    Div::row()
                        .bg(Color::WHITE)
                        .child(Text::new(format!("Row {i}")).color(Color::WHITE))
                        .into()
                })
                .height(60.0)
                .chrome(Color::WHITE, Color::WHITE, 4.0, Color::WHITE, Color::WHITE),
            )
            .into();

        let _ = pipe.evaluate_and_emit(
            &root,
            vp,
            scale,
            &mut ctx,
            &mut interaction,
            &mut text_engine,
            &mut scene,
        );

        let root_rect = &scene.sdf_rects[0];
        assert!((root_rect.fill_top.a - 0.35).abs() < 1e-4);
        assert!((root_rect.border_color.a - 0.35).abs() < 1e-4);
        assert!((root_rect.shadow_color.a - 0.35).abs() < 1e-4);
        assert!((root_rect.glass_strength - 0.28).abs() < 1e-4);
        assert!((root_rect.specular_rim - 0.21).abs() < 1e-4);
        assert!((root_rect.hover_sheen - 0.14).abs() < 1e-4);

        // 所有纯文本（含 Plain、Canvas 标签、TextInput 占位符、VirtualList 行）全部按 0.35 淡出
        assert!(scene.texts.len() >= 5);
        for t in &scene.texts {
            assert!(
                (t.color.a - 0.35).abs() < 1e-4,
                "text '{}' expected alpha 0.35, got {}",
                t.text,
                t.color.a
            );
        }

        // RichText 仅乘 base_color.a，严禁改动 spans 内部颜色（防二次乘暗 + 100% 命中排版缓存）
        assert_eq!(scene.rich_texts.len(), 1);
        let rt = &scene.rich_texts[0];
        assert!((rt.base_color.a - 0.35).abs() < 1e-4);
        let styled_span_col = rt.spans[1].style.color.expect("span color preserved");
        assert!((styled_span_col.a - 1.0).abs() < 1e-4);

        // 位图 color_pm 四通道与矢量图标 / Canvas 线段 alpha 均按 0.35 缩放
        assert_eq!(scene.bitmaps.len(), 1);
        assert_eq!(scene.bitmaps[0].color_pm, [0.35, 0.35, 0.35, 0.35]);
        assert!(scene.sdf_segments.len() >= 3);
        for seg in &scene.sdf_segments {
            assert!((seg.color_start.a - 0.35).abs() < 1e-4);
            assert!((seg.color_end.a - 0.35).abs() < 1e-4);
        }
    }

    #[test]
    fn opacity_zero_culls_entire_subtree_primitives_hits_and_holes() {
        let mut pipe = LayoutPipeline::new();
        let mut ctx = UiContext::new(ThemeId::InkNight);
        ctx.inspector_open = true;
        let mut interaction = InteractionSystem::default();
        let mut text_engine = DirectWriteTextEngine::new().expect("dwrite");
        let mut scene = ScenePrimitiveList::default();
        let scale = ScaleFactor::new(1.0);
        let vp = Size::new(PhysicalPx(400.0), PhysicalPx(300.0));

        let pixels = Rc::new(vec![255u8; 4 * 2 * 2]);
        let root: Element = Div::col()
            .width(300.0)
            .height(240.0)
            .opacity(0.0)
            .bg(Color::WHITE)
            .on_click(WidgetId::from_label("culled_root"), 1)
            .caption_interactive()
            .child(
                Div::new()
                    .width(80.0)
                    .height(40.0)
                    .bg(Color::WHITE)
                    .passthrough_hole(true)
                    .on_click(WidgetId::from_label("culled_btn"), 2),
            )
            .child(Text::new("Should Not Emit"))
            .child(Text::spans(vec![TextSpan::plain("Rich Culled")]))
            .child(ImageSvg::rgba(99, 2, 2, pixels, 16.0))
            .child(ImageSvg::icon(VectorIcon::Bolt, 16.0, Color::WHITE))
            .child(TextInput::new(WidgetId::from_label("culled_ti")).placeholder("Hidden"))
            .into();

        let artifacts = pipe.evaluate_and_emit(
            &root,
            vp,
            scale,
            &mut ctx,
            &mut interaction,
            &mut text_engine,
            &mut scene,
        );

        assert!(scene.sdf_rects.is_empty());
        assert!(scene.sdf_segments.is_empty());
        assert!(scene.texts.is_empty());
        assert!(scene.rich_texts.is_empty());
        assert!(scene.bitmaps.is_empty());
        assert!(scene.punch_out_hole.is_none());
        assert!(interaction.hit_targets.is_empty());
        assert!(interaction.focus_order.is_empty());
        assert!(artifacts.hit_regions.passthrough_rects.is_empty());
        assert!(artifacts.hit_regions.caption_interactive_rects.is_empty());
        assert!(artifacts.inspector_boxes.is_empty());
    }

    #[test]
    fn visual_offset_and_scale_sync_render_and_hit_rects_with_zero_taffy_reflow() {
        let mut pipe = LayoutPipeline::new();
        let mut ctx = UiContext::new(ThemeId::NordicFrost);
        let mut interaction_base = InteractionSystem::default();
        let mut interaction_xf = InteractionSystem::default();
        let mut text_engine = DirectWriteTextEngine::new().expect("dwrite");
        let mut scene_base = ScenePrimitiveList::default();
        let mut scene_xf = ScenePrimitiveList::default();
        let scale = ScaleFactor::new(1.0);
        let vp = Size::new(PhysicalPx(500.0), PhysicalPx(400.0));

        let card_id = WidgetId::from_label("xf_card");
        let sibling_id = WidgetId::from_label("xf_sibling");

        let make_tree = |dx: f32, dy: f32, sc: f32| -> Element {
            Div::col()
                .width(400.0)
                .height(300.0)
                .child(
                    Div::col()
                        .width(200.0)
                        .height(100.0)
                        .bg(Color::WHITE)
                        .on_click(card_id, 10)
                        .visual_offset(dx, dy)
                        .visual_scale(sc)
                        .child(Text::new("Zero Reflow Label").wrap().color(Color::BLACK)),
                )
                .child(
                    Div::new()
                        .width(200.0)
                        .height(40.0)
                        .bg(Color::BLACK)
                        .on_click(sibling_id, 11),
                )
                .into()
        };

        let base_tree = make_tree(0.0, 0.0, 1.0);
        let xf_tree = make_tree(18.0, -10.0, 0.8);

        let _ = pipe.evaluate_and_emit(
            &base_tree,
            vp,
            scale,
            &mut ctx,
            &mut interaction_base,
            &mut text_engine,
            &mut scene_base,
        );
        let _ = pipe.evaluate_and_emit(
            &xf_tree,
            vp,
            scale,
            &mut ctx,
            &mut interaction_xf,
            &mut text_engine,
            &mut scene_xf,
        );

        // 兄弟节点纹丝不动：证明 Taffy 布局完全零重排
        let sib_base = interaction_base
            .hit_targets
            .iter()
            .find(|h| h.id == sibling_id)
            .expect("base sibling")
            .rect;
        let sib_xf = interaction_xf
            .hit_targets
            .iter()
            .find(|h| h.id == sibling_id)
            .expect("xf sibling")
            .rect;
        assert_eq!(sib_base, sib_xf);
        assert_eq!(scene_base.sdf_rects[1].rect, scene_xf.sdf_rects[1].rect);

        // 子 Text 的 max_logical_width 保持原始逻辑宽不变（100% 命中 DirectWrite 缓存）
        assert_eq!(
            scene_base.texts[0].max_logical_width,
            scene_xf.texts[0].max_logical_width
        );

        // 目标卡片围绕逻辑中心 (100, 50) 缩放 0.8 并平移 (18, -10)：
        // 视觉盒应为 x = 100 - 80 + 18 = 38, y = 50 - 40 - 10 = 0, w = 160, h = 80
        let card_hit = interaction_xf
            .hit_targets
            .iter()
            .find(|h| h.id == card_id)
            .expect("xf card")
            .rect;
        let card_phys = scene_xf.sdf_rects[0].rect;
        assert!((card_hit.x.0 - 38.0).abs() < 1e-3);
        assert!((card_hit.y.0 - 0.0).abs() < 1e-3);
        assert!((card_hit.width.0 - 160.0).abs() < 1e-3);
        assert!((card_hit.height.0 - 80.0).abs() < 1e-3);
        assert!((card_phys.x.0 - 38.0).abs() < 1.0);
        assert!((card_phys.y.0 - 0.0).abs() < 1.0);
        assert!((card_phys.width.0 - 160.0).abs() < 1.0);
        assert!((card_phys.height.0 - 80.0).abs() < 1.0);
    }

    #[test]
    fn f12_hud_emits_three_stage_timings_line_and_220px_panel() {
        let mut scene = ScenePrimitiveList::default();
        let metrics = EngineFrameMetrics {
            frame_build_ms: 0.72,
            layout_ms: 0.42,
            text_shape_ms: 0.15,
            gpu_submit_ms: 0.88,
            ..Default::default()
        };
        let tel = RendererTelemetry {
            backend: prism_renderer_d3d11::RendererBackend::HardwareD3d11,
            adapter_name: "Test GPU".to_string(),
            uses_direct_composition: true,
            draw_calls_last_frame: 2,
            sdf_instances_last_frame: 10,
            glyph_instances_last_frame: 40,
            atlas_occupancy_ratio: 0.02,
            atlas_entries: 64,
            device_recovery_count: 0,
            resolved_fonts: "Segoe UI".to_string(),
            text_shape_ms: 0.15,
            gpu_submit_ms: 0.88,
        };
        emit_f12_inspector_overlay(
            &[],
            Size::new(PhysicalPx(1200.0), PhysicalPx(780.0)),
            ScaleFactor::new(1.0),
            &metrics,
            &tel,
            &mut scene,
        );
        assert_eq!(scene.sdf_rects.len(), 1);
        assert!((scene.sdf_rects[0].rect.height.0 - 220.0).abs() < 1.0);
        assert!(scene
            .texts
            .iter()
            .any(|t| t.text == "Timings : Layout 0.42 | Shape 0.15 | GPU 0.88 ms"));
    }
}
