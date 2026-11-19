//! `TextInput`（单行输入框与多行 `TextArea`）原语布局与图元发射子模块（支持 Base 与 Overlay 双渲染层）

use super::compositor::CompositorState;
use super::{LayoutFrameArtifacts, LayoutPipeline};
use crate::context::{char_to_byte_idx, TextInputState, UiContext, WidgetId};
use crate::interaction::{HitTarget, InteractionSystem, InteractiveKind};
use crate::interaction_text::{TEXT_AREA_PAD_Y, TEXT_INPUT_PAD_X};
use crate::primitives::TextInput;
use prism_math::{Color, Corners, LogicalPx, PhysicalPx, Point, Rect, ScaleFactor};
use prism_platform_win32::CursorIcon;
use prism_renderer_d3d11::{
    DirectWriteTextEngine, PaintLayer, ScenePrimitiveList, SdfRectPrimitive, TextRunPrimitive,
};

fn compose_display_text(state: &TextInputState) -> (String, bool, usize) {
    let has_preedit = !state.preedit_text.is_empty();
    let display_text = if has_preedit {
        let split_byte = char_to_byte_idx(&state.text, state.cursor_chars);
        let prefix = state.text.get(..split_byte).unwrap_or(state.text.as_str());
        let suffix = state.text.get(split_byte..).unwrap_or("");
        format!("{prefix}{}{suffix}", state.preedit_text)
    } else {
        state.text.clone()
    };

    let caret_char = if has_preedit {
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

    (display_text, has_preedit, caret_char)
}

impl LayoutPipeline {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn emit_text_input(
        &self,
        ti: &TextInput,
        logical_rect: Rect<LogicalPx>,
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

        if is_overlay && logical_rect.y.0 < artifacts.hit_regions.caption_height.0 {
            artifacts
                .hit_regions
                .caption_interactive_rects
                .push(logical_rect);
        }

        let pad_x = TEXT_INPUT_PAD_X * comp.scale;
        let inner_w = (logical_rect.width.0 - pad_x * 2.0).max(4.0);

        interaction.focus_order.push(ti.id);
        interaction.hit_targets.push(HitTarget {
            id: ti.id,
            rect: logical_rect,
            cursor: CursorIcon::Text,
            kind: InteractiveKind::TextInput {
                font_size_tenths: (ti.font_size.0 * 10.0).round() as u32,
                multiline: ti.multiline,
                font_role: ti.font_role,
                inner_width_tenths: (inner_w * 10.0).round() as u32,
            },
        });

        let is_focused = ctx.is_focused(ti.id);
        let is_borderless =
            ti.borderless || (ti.border_color.a <= 0.001 && ti.border_focus_color.a <= 0.001);
        let eff_bg = comp.modulate_color(ti.bg);
        let eff_radius = comp.scale_length(ti.radius);

        // 无边框模式绝对不绘制内框描边与焦点内阴影；仅在非 `.borderless()` 且存在非透明底色时绘制纯底色
        if !is_borderless {
            let focus_t = ctx.spring_value(
                WidgetId::raw(ti.id.0 ^ 0xF0C5_0001),
                if is_focused { 1.0 } else { 0.0 },
                prism_math::SpringConfig::MICRO_HOVER,
            );
            let border_c =
                comp.modulate_color(ti.border_color.lerp_linear(ti.border_focus_color, focus_t));
            let border_w = PhysicalPx::snap_stroke_width(
                comp.scale_length(LogicalPx(1.0 + 0.6 * focus_t)),
                scale,
            );
            let radii = Corners::all(eff_radius).to_physical_clamped(scale, phys_rect);
            let shadow_c = comp.modulate_color(ti.border_focus_color.with_alpha(0.14 * focus_t));
            scene.sdf_rects.push(SdfRectPrimitive {
                layer,
                rect: phys_rect,
                clip: clip_phys,
                radii,
                fill_top: eff_bg,
                fill_bottom: eff_bg,
                border_color: border_c,
                border_width: border_w,
                shadow_color: shadow_c,
                shadow_blur: PhysicalPx(6.0 * comp.scale * scale.0 * focus_t),
                shadow_offset_y: PhysicalPx::ZERO,
                immune_to_punch_hole: is_overlay,
                ..Default::default()
            });
        } else if !ti.borderless && eff_bg.a > 0.001 {
            let radii = Corners::all(eff_radius).to_physical_clamped(scale, phys_rect);
            scene.sdf_rects.push(SdfRectPrimitive {
                layer,
                rect: phys_rect,
                clip: clip_phys,
                radii,
                fill_top: eff_bg,
                fill_bottom: eff_bg,
                border_color: Color::TRANSPARENT,
                border_width: PhysicalPx::ZERO,
                shadow_color: Color::TRANSPARENT,
                shadow_blur: PhysicalPx::ZERO,
                shadow_offset_y: PhysicalPx::ZERO,
                immune_to_punch_hole: is_overlay,
                ..Default::default()
            });
        }

        let state = ctx.text_input(ti.id, &ti.default_value);
        state.multiline = ti.multiline;
        state.clamp_invariants();

        if ti.multiline {
            self.emit_multiline_body(
                ti,
                state,
                is_focused,
                logical_rect,
                pad_x,
                inner_w,
                clip_phys,
                scale,
                comp,
                text_engine,
                scene,
                artifacts,
            );
            return;
        }

        let inner_logical = Rect::<LogicalPx>::from_xywh(
            logical_rect.x.0 + pad_x,
            logical_rect.y.0 + 1.0,
            inner_w,
            (logical_rect.height.0 - 2.0).max(4.0),
        );
        let inner_clip = clip_phys.intersect(inner_logical.snap_to_pixel(scale));
        let (display_text, has_preedit, caret_char_in_display) = compose_display_text(state);

        let caret_x_unscrolled = text_engine
            .caret_x_at_char(
                &display_text,
                caret_char_in_display,
                ti.font_role,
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
            ti.font_role,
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
                    .caret_x_at_char(&display_text, sel_s, ti.font_role, ti.font_size, scale)
                    .0
                    - scroll_x;
                let x1 = text_engine
                    .caret_x_at_char(&display_text, sel_e, ti.font_role, ti.font_size, scale)
                    .0
                    - scroll_x;
                let sel_rect = Rect::<LogicalPx>::from_xywh(
                    inner_logical.x.0 + x0,
                    text_y_logical - 1.0,
                    (x1 - x0).max(2.0),
                    text_size.height.0 + 2.0,
                )
                .snap_to_pixel(scale);
                let sel_color = comp.modulate_color(ti.selection_bg);
                scene.sdf_rects.push(SdfRectPrimitive {
                    layer,
                    rect: sel_rect,
                    clip: inner_clip,
                    radii: Corners::all(LogicalPx(3.0)).to_physical_clamped(scale, sel_rect),
                    fill_top: sel_color,
                    fill_bottom: sel_color,
                    border_color: Color::TRANSPARENT,
                    border_width: PhysicalPx::ZERO,
                    immune_to_punch_hole: is_overlay,
                    ..Default::default()
                });
            }
        } else {
            // IME 组字串底部分段高亮条
            let pre_s = state.cursor_chars;
            let pre_e = pre_s + state.preedit_text.chars().count();
            let x0 = text_engine
                .caret_x_at_char(&display_text, pre_s, ti.font_role, ti.font_size, scale)
                .0
                - scroll_x;
            let x1 = text_engine
                .caret_x_at_char(&display_text, pre_e, ti.font_role, ti.font_size, scale)
                .0
                - scroll_x;
            let ul_rect = Rect::<LogicalPx>::from_xywh(
                inner_logical.x.0 + x0,
                text_y_logical + text_size.height.0 - 1.0,
                (x1 - x0).max(4.0),
                2.0,
            )
            .snap_to_pixel(scale);
            let ul_color = comp.modulate_color(ti.caret_color);
            scene.sdf_rects.push(SdfRectPrimitive {
                layer,
                rect: ul_rect,
                clip: inner_clip,
                radii: Corners::<PhysicalPx>::ZERO,
                fill_top: ul_color,
                fill_bottom: ul_color,
                border_color: Color::TRANSPARENT,
                border_width: PhysicalPx::ZERO,
                immune_to_punch_hole: is_overlay,
                ..Default::default()
            });
        }

        // 文本或占位符绘制
        if display_text.is_empty() {
            if !ti.placeholder.is_empty() {
                let origin =
                    Point::new(inner_logical.x, LogicalPx(text_y_logical)).snap_to_pixel(scale);
                scene.texts.push(TextRunPrimitive {
                    layer,
                    origin,
                    clip: inner_clip,
                    text: ti.placeholder.clone(),
                    font_role: ti.font_role,
                    logical_font_size: ti.font_size,
                    color: comp.modulate_color(ti.placeholder_color),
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
                layer,
                origin,
                clip: inner_clip,
                text: display_text,
                font_role: ti.font_role,
                logical_font_size: ti.font_size,
                color: comp.modulate_color(ti.text_color),
                max_logical_width: None,
                ellipsis: false,
            });
        }

        // 激活焦点时绘制闪烁光标并上报真实 IME 候选框锚点坐标
        if is_focused {
            let text_box_h = (text_size.height.0 - 2.0).max(ti.font_size.0);
            let caret_h = (ti.font_size.0 * 1.16).min(text_box_h);
            let caret_y = text_y_logical + ((text_box_h - caret_h) * 0.5).max(0.0);
            let caret_logical = Rect::<LogicalPx>::from_xywh(
                inner_logical.x.0 + caret_x_unscrolled - scroll_x,
                caret_y,
                1.5,
                caret_h,
            );
            artifacts.active_ime_caret = Some(caret_logical);

            if state.blink_visible {
                self.emit_caret_bar(caret_logical, inner_clip, scale, comp, ti.caret_color, scene);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_multiline_body(
        &self,
        ti: &TextInput,
        state: &mut TextInputState,
        is_focused: bool,
        logical_rect: Rect<LogicalPx>,
        pad_x: f32,
        inner_w: f32,
        clip_phys: Rect<PhysicalPx>,
        scale: ScaleFactor,
        comp: CompositorState,
        text_engine: &mut DirectWriteTextEngine,
        scene: &mut ScenePrimitiveList,
        artifacts: &mut LayoutFrameArtifacts,
    ) {
        let layer = self.current_layer;
        let is_overlay = layer == PaintLayer::Overlay;
        let pad_y = TEXT_AREA_PAD_Y * comp.scale;
        let inner_logical = Rect::<LogicalPx>::from_xywh(
            logical_rect.x.0 + pad_x,
            logical_rect.y.0 + pad_y,
            inner_w,
            (logical_rect.height.0 - pad_y * 2.0).max(4.0),
        );
        let inner_clip = clip_phys.intersect(inner_logical.snap_to_pixel(scale));
        let (display_text, has_preedit, caret_char_in_display) = compose_display_text(state);
        let max_w = Some(inner_logical.width);

        let (caret_x, caret_y, line_h) = text_engine.caret_rect_wrapped(
            &display_text,
            caret_char_in_display,
            ti.font_role,
            ti.font_size,
            max_w,
            scale,
        );
        let content_h = text_engine
            .measure_text_height_wrapped(&display_text, ti.font_role, ti.font_size, max_w, scale)
            .0;
        let view_h = inner_logical.height.0;
        let max_scroll_y = (content_h - view_h).max(0.0);

        // 仅在光标移动或编辑后自动追踪可见区域，避免覆盖用户滚轮浏览位置
        if state.caret_scroll_dirty {
            if caret_y < state.scroll_y {
                state.scroll_y = caret_y;
            } else if caret_y + line_h > state.scroll_y + view_h {
                state.scroll_y = caret_y + line_h - view_h;
            }
            state.caret_scroll_dirty = false;
        }
        state.scroll_y = state.scroll_y.clamp(0.0, max_scroll_y);
        let scroll_y = state.scroll_y;

        // 跨行选区高亮底色或 IME 预编辑下划线（直接合批至 SDF Pass，0 额外 DrawCall）
        if !has_preedit {
            if let Some((sel_s, sel_e)) = state.selected_range() {
                let rects = text_engine.selection_rects_wrapped(
                    &display_text,
                    sel_s,
                    sel_e,
                    ti.font_role,
                    ti.font_size,
                    max_w,
                    scale,
                );
                let sel_color = comp.modulate_color(ti.selection_bg);
                for r in rects {
                    let sel_phys = Rect::<LogicalPx>::from_xywh(
                        inner_logical.x.0 + r.x.0,
                        inner_logical.y.0 + r.y.0 - scroll_y,
                        r.width.0.max(2.0),
                        r.height.0,
                    )
                    .snap_to_pixel(scale);
                    scene.sdf_rects.push(SdfRectPrimitive {
                        layer,
                        rect: sel_phys,
                        clip: inner_clip,
                        radii: Corners::all(LogicalPx(3.0)).to_physical_clamped(scale, sel_phys),
                        fill_top: sel_color,
                        fill_bottom: sel_color,
                        border_color: Color::TRANSPARENT,
                        border_width: PhysicalPx::ZERO,
                        immune_to_punch_hole: is_overlay,
                        ..Default::default()
                    });
                }
            }
        } else {
            let pre_s = state.cursor_chars;
            let pre_e = pre_s + state.preedit_text.chars().count();
            let rects = text_engine.selection_rects_wrapped(
                &display_text,
                pre_s,
                pre_e,
                ti.font_role,
                ti.font_size,
                max_w,
                scale,
            );
            let ul_color = comp.modulate_color(ti.caret_color);
            for r in rects {
                let ul_phys = Rect::<LogicalPx>::from_xywh(
                    inner_logical.x.0 + r.x.0,
                    inner_logical.y.0 + r.y.0 - scroll_y + r.height.0 - 2.0,
                    r.width.0.max(4.0),
                    2.0,
                )
                .snap_to_pixel(scale);
                scene.sdf_rects.push(SdfRectPrimitive {
                    layer,
                    rect: ul_phys,
                    clip: inner_clip,
                    radii: Corners::<PhysicalPx>::ZERO,
                    fill_top: ul_color,
                    fill_bottom: ul_color,
                    border_color: Color::TRANSPARENT,
                    border_width: PhysicalPx::ZERO,
                    immune_to_punch_hole: is_overlay,
                    ..Default::default()
                });
            }
        }

        // 多行正文或占位符发射
        if display_text.is_empty() {
            if !ti.placeholder.is_empty() {
                let origin = Point::new(inner_logical.x, inner_logical.y).snap_to_pixel(scale);
                scene.texts.push(TextRunPrimitive {
                    layer,
                    origin,
                    clip: inner_clip,
                    text: ti.placeholder.clone(),
                    font_role: ti.font_role,
                    logical_font_size: ti.font_size,
                    color: comp.modulate_color(ti.placeholder_color),
                    max_logical_width: max_w,
                    ellipsis: false,
                });
            }
        } else {
            let origin = Point::new(inner_logical.x, LogicalPx(inner_logical.y.0 - scroll_y))
                .snap_to_pixel(scale);
            scene.texts.push(TextRunPrimitive {
                layer,
                origin,
                clip: inner_clip,
                text: display_text,
                font_role: ti.font_role,
                logical_font_size: ti.font_size,
                color: comp.modulate_color(ti.text_color),
                max_logical_width: max_w,
                ellipsis: false,
            });
        }

        // 多行溢出时在右侧绘制极简细滚动指示条（0 额外 DrawCall）
        if max_scroll_y > 1.0 {
            let thumb_h = ((view_h / content_h.max(1.0)) * view_h).clamp(20.0, view_h);
            let thumb_y = inner_logical.y.0 + (scroll_y / max_scroll_y) * (view_h - thumb_h);
            let thumb_phys = Rect::<LogicalPx>::from_xywh(
                logical_rect.x.0 + logical_rect.width.0 - 6.0,
                thumb_y,
                3.0,
                thumb_h,
            )
            .snap_to_pixel(scale);
            let thumb_c = comp.modulate_color(ti.placeholder_color.with_alpha(0.45));
            scene.sdf_rects.push(SdfRectPrimitive {
                layer,
                rect: thumb_phys,
                clip: clip_phys,
                radii: Corners::all(LogicalPx(2.0)).to_physical_clamped(scale, thumb_phys),
                fill_top: thumb_c,
                fill_bottom: thumb_c,
                border_color: Color::TRANSPARENT,
                border_width: PhysicalPx::ZERO,
                immune_to_punch_hole: is_overlay,
                ..Default::default()
            });
        }

        // 激活焦点时绘制 1.16 * font_size 竖线光标并上报 IME 坐标
        if is_focused {
            let caret_h = (ti.font_size.0 * 1.16).min(line_h.max(ti.font_size.0));
            let caret_top =
                inner_logical.y.0 + caret_y - scroll_y + ((line_h - caret_h) * 0.5).max(0.0);
            let caret_logical =
                Rect::<LogicalPx>::from_xywh(inner_logical.x.0 + caret_x, caret_top, 1.5, caret_h);
            artifacts.active_ime_caret = Some(caret_logical);

            if state.blink_visible {
                self.emit_caret_bar(caret_logical, inner_clip, scale, comp, ti.caret_color, scene);
            }
        }
    }

    fn emit_caret_bar(
        &self,
        caret_logical: Rect<LogicalPx>,
        inner_clip: Rect<PhysicalPx>,
        scale: ScaleFactor,
        comp: CompositorState,
        caret_color: Color,
        scene: &mut ScenePrimitiveList,
    ) {
        let mut caret_phys = caret_logical.snap_to_pixel(scale);
        caret_phys.width = PhysicalPx((1.5 * scale.0).round().max(2.0));
        let caret_c = comp.modulate_color(caret_color);
        scene.sdf_rects.push(SdfRectPrimitive {
            layer: self.current_layer,
            rect: caret_phys,
            clip: inner_clip,
            radii: Corners::all(LogicalPx(1.0)).to_physical_clamped(scale, caret_phys),
            fill_top: caret_c,
            fill_bottom: caret_c,
            border_color: Color::TRANSPARENT,
            border_width: PhysicalPx::ZERO,
            immune_to_punch_hole: self.current_layer == PaintLayer::Overlay,
            ..Default::default()
        });
    }
}
