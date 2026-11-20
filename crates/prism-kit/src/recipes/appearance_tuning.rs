//! 外观浮窗「参数精调」子页与预设页辅助控件（模糊滑条 / 自定义壁纸操作行）

use crate::motion::ThemeEngine;
use crate::recipes::appearance::AppearanceActions;
use crate::recipes::controls::{ghost_button, secondary_button, segmented_tabs, TabItem};
use crate::theme::{
    ContrastProfile, DesignTheme, LiquidPalette, StylePreset, BLUR_PRESETS_PX, CONTRAST_RANGE,
    EDGE_REFRACTION_RANGE, MAX_BLUR_RADIUS_PX, MIN_BLUR_RADIUS_PX, PANEL_OPACITY_RANGE,
    SATURATION_RANGE, TEXT_CONTRAST_RANGE,
};
use prism_core::{col, divider, row, Align, CursorIcon, Div, Justify, Text, UiContext, WidgetId};
use prism_math::{Color, Corners, LogicalPx};

/// 浮窗内宽 `308 - 28 = 280px`：减号(26) + 间距(8) + 滑轨(212) + 间距(8) + 加号(26) = 280px
const TUNING_BAR_TRACK_W: f32 = 212.0;

pub(crate) fn build_tuning_tab(
    ctx: &UiContext,
    engine: &ThemeEngine,
    theme: &DesignTheme,
    actions: &AppearanceActions,
) -> Div {
    let s = &theme.semantic;
    let t = engine.tuning();
    let is_glass = engine.preset().is_glass();

    let active_profile = engine.contrast_profile();
    let profile_items = [
        ("kit_tune_profile_soft", actions.profile_soft, ContrastProfile::Soft),
        ("kit_tune_profile_medium", actions.profile_medium, ContrastProfile::Medium),
        ("kit_tune_profile_high", actions.profile_high, ContrastProfile::High),
    ]
    .map(|(id, tag, p)| TabItem {
        id: WidgetId::from_label(id),
        action_tag: tag,
        label: p.label(),
        active: active_profile == Some(p),
    });
    let profile_status = active_profile.map(ContrastProfile::label).unwrap_or("自定义");
    let profile_section = col()
        .gap(5.0)
        .child(
            row()
                .align(Align::Center)
                .justify(Justify::SpaceBetween)
                .child(Text::new("对比度档位").size(11.0).color(s.text_muted))
                .child(Text::new(profile_status).size(11.0).mono().color(s.text_muted)),
        )
        .child(segmented_tabs(ctx, theme, &profile_items));

    let mut rows = col()
        .gap(8.0)
        .child(tuning_slider_row(
            ctx, theme, "全局对比度", format!("{:.2}", t.contrast),
            norm_ratio(t.contrast, CONTRAST_RANGE), "kit_tune_contrast",
            actions.contrast_dec, actions.contrast_inc, actions.contrast_drag,
        ))
        .child(tuning_slider_row(
            ctx, theme, "色彩饱和度", format!("{:.2}", t.saturation),
            norm_ratio(t.saturation, SATURATION_RANGE), "kit_tune_sat",
            actions.sat_dec, actions.sat_inc, actions.sat_drag,
        ));
    if is_glass {
        rows = rows.child(tuning_slider_row(
            ctx, theme, "面板遮罩浓度", format!("{:.2}", t.panel_opacity),
            norm_ratio(t.panel_opacity, PANEL_OPACITY_RANGE), "kit_tune_opacity",
            actions.opacity_dec, actions.opacity_inc, actions.opacity_drag,
        ));
    }
    rows = rows.child(tuning_slider_row(
        ctx, theme, "文字对比锐度", format!("{:.2}", t.text_contrast),
        norm_ratio(t.text_contrast, TEXT_CONTRAST_RANGE), "kit_tune_text",
        actions.text_dec, actions.text_inc, actions.text_drag,
    ));
    if is_glass {
        let blur = engine.effective_blur_px();
        let blur_ratio = norm_ratio(blur, (MIN_BLUR_RADIUS_PX, MAX_BLUR_RADIUS_PX));
        rows = rows
            .child(tuning_slider_row(
                ctx, theme, "边缘折射与光效", format!("{:.2}", t.edge_refraction),
                norm_ratio(t.edge_refraction, EDGE_REFRACTION_RANGE), "kit_tune_refract",
                actions.refract_dec, actions.refract_inc, actions.refract_drag,
            ))
            .child(tuning_slider_row(
                ctx, theme, "高斯模糊半径", format!("{:.0}px", blur), blur_ratio, "kit_tune_blur",
                actions.blur_dec, actions.blur_inc, actions.blur_drag,
            ));
    }

    let reset_btn = ghost_button(
        ctx, theme, WidgetId::from_label("kit_tune_reset"), actions.reset_tuning, "恢复默认", false,
    )
    .height(theme.metrics.control_md)
    .radius(theme.metrics.radius_md)
    .flex_grow(1.0)
    .justify(Justify::Center);
    let copy_btn = secondary_button(
        ctx, theme, WidgetId::from_label("kit_tune_copy"), actions.copy_tuning, "复制参数", true,
    );

    col()
        .gap(9.0)
        .child(profile_section)
        .child(rows)
        .child(divider(s.hairline, false))
        .child(row().gap(8.0).align(Align::Center).child(reset_btn).child(copy_btn))
}

#[allow(clippy::too_many_arguments)]
fn tuning_slider_row(
    ctx: &UiContext,
    theme: &DesignTheme,
    label: &str,
    value_text: String,
    ratio: f32,
    id_prefix: &str,
    dec_tag: u32,
    inc_tag: u32,
    drag_tag: u32,
) -> Div {
    let s = &theme.semantic;
    let track = draggable_slider_track(
        ctx,
        theme,
        WidgetId::from_label(&format!("{id_prefix}_slider")),
        drag_tag,
        ratio,
    );

    let head = row()
        .align(Align::Center)
        .justify(Justify::SpaceBetween)
        .child(Text::new(label).size(11.5).color(s.text_secondary))
        .child(Text::new(value_text).size(11.5).mono().semibold().color(s.text_primary));

    let stepper = row()
        .align(Align::Center)
        .gap(8.0)
        .child(step_mini_btn(ctx, theme, &format!("{id_prefix}_dec"), dec_tag, "−"))
        .child(track)
        .child(step_mini_btn(ctx, theme, &format!("{id_prefix}_inc"), inc_tag, "+"));

    col().gap(5.0).child(head).child(stepper)
}

/// 20px 高命中热区可拖拽连续滑轨：居中 6px 视觉轨道 + 末端圆点 thumb，悬停/拖拽中高亮
fn draggable_slider_track(
    ctx: &UiContext,
    theme: &DesignTheme,
    id: WidgetId,
    drag_tag: u32,
    ratio: f32,
) -> Div {
    let s = &theme.semantic;
    let r = ratio.clamp(0.0, 1.0);
    let active = ctx.is_hovered(id) || ctx.is_captured(id);
    let thumb_d = if active { 14.0 } else { 12.0 };
    let fill_span = (TUNING_BAR_TRACK_W - thumb_d).max(1.0);
    let fill_w = (r * fill_span).clamp(0.0, fill_span);
    let thumb_nudge = if fill_w > 2.0 { -1.5 } else { 0.0 };

    let mut bar = row()
        .width_full()
        .height(6.0)
        .radius(999.0)
        .bg(s.tab_track_bg)
        .border(1.0, if active { s.accent_border } else { s.hairline })
        .align(Align::Center);
    if fill_w > 0.5 {
        bar = bar.child(
            Div::new()
                .width(fill_w)
                .height(6.0)
                .flex_shrink(0.0)
                .corners(Corners {
                    top_left: LogicalPx(999.0),
                    top_right: LogicalPx(0.0),
                    bottom_right: LogicalPx(0.0),
                    bottom_left: LogicalPx(999.0),
                })
                .bg(s.accent),
        );
    }
    let thumb = Div::new()
        .width(thumb_d)
        .height(thumb_d)
        .flex_shrink(0.0)
        .radius(999.0)
        .bg(Color::WHITE)
        .border(if active { 2.0 } else { 1.5 }, s.accent)
        .shadow(if active { 8.0 } else { 5.0 }, 1.0, Color::rgba(0.0, 0.0, 0.0, 0.28))
        .visual_offset(thumb_nudge, 0.0);
    bar = bar.child(thumb);

    row()
        .flex_grow(1.0)
        .height(20.0)
        .align(Align::Center)
        .on_drag(id, drag_tag)
        .cursor(CursorIcon::Pointer)
        .child(bar)
}

pub(crate) fn build_blur_section(
    ctx: &UiContext,
    engine: &ThemeEngine,
    theme: &DesignTheme,
    actions: &AppearanceActions,
) -> Div {
    let s = &theme.semantic;
    let blur = engine.effective_blur_px();
    let cur = blur.round() as u32;
    let ratio = if !engine.preset().is_glass() || blur <= 0.0 {
        0.0
    } else {
        norm_ratio(blur, (MIN_BLUR_RADIUS_PX, MAX_BLUR_RADIUS_PX))
    };

    let bar = draggable_slider_track(
        ctx,
        theme,
        WidgetId::from_label("kit_pop_blur_slider"),
        actions.blur_drag,
        ratio,
    );

    let stepper_row = row()
        .align(Align::Center)
        .gap(8.0)
        .child(step_mini_btn(ctx, theme, "kit_pop_blur_dec", actions.blur_dec, "−"))
        .child(bar)
        .child(step_mini_btn(ctx, theme, "kit_pop_blur_inc", actions.blur_inc, "+"));

    let mut presets_row = row().gap(4.0);
    for px in BLUR_PRESETS_PX {
        let wid = WidgetId::from_label(&format!("kit_pop_blur_{px}"));
        let active = engine.preset().is_glass() && cur == px;
        let hov = ctx.is_hovered(wid);
        presets_row = presets_row.child(
            row()
                .flex_grow(1.0)
                .height(theme.metrics.control_sm)
                .radius(theme.metrics.radius_sm)
                .center()
                .bg(if active { s.active_fill } else if hov { s.hover_fill } else { Color::TRANSPARENT })
                .on_click(wid, actions.blur_preset_base + px)
                .child(
                    Text::new(format!("{px}"))
                        .size(11.0)
                        .mono()
                        .color(if active || hov { s.text_primary } else { s.text_muted }),
                ),
        );
    }

    let val_label = if engine.preset().is_glass() { format!("{cur}px") } else { "关闭".into() };
    col()
        .gap(7.0)
        .child(
            row()
                .align(Align::Center)
                .justify(Justify::SpaceBetween)
                .child(Text::new("高斯模糊半径").size(11.0).color(s.text_muted))
                .child(Text::new(val_label).size(11.0).mono().color(s.text_muted)),
        )
        .child(stepper_row)
        .child(presets_row)
}

pub(crate) fn build_wallpaper_section(
    ctx: &UiContext,
    engine: &ThemeEngine,
    theme: &DesignTheme,
    actions: &AppearanceActions,
) -> Div {
    let s = &theme.semantic;
    let has_wp = engine.has_custom_wallpaper();
    let status = if has_wp {
        "背景壁纸：自定义壁纸"
    } else if let StylePreset::LiquidCrystal { palette } = engine.preset() {
        match palette {
            LiquidPalette::ObsidianSlate => "背景壁纸：默认极简石板",
            LiquidPalette::GalleryWhite => "背景壁纸：默认画廊白璃",
            LiquidPalette::Aurora | LiquidPalette::Daylight => "背景壁纸：默认光学流光",
        }
    } else {
        "背景壁纸：默认三层山脊"
    };
    row()
        .align(Align::Center)
        .justify(Justify::SpaceBetween)
        .gap(6.0)
        .child(
            row()
                .flex_grow(1.0)
                .min_width(0.0)
                .height(22.0)
                .align(Align::Center)
                .clip()
                .child(
                    Text::new(status)
                        .size(11.0)
                        .color(if has_wp { s.text_primary } else { s.text_muted })
                        .ellipsis(),
                ),
        )
        .child(
            row()
                .flex_shrink(0.0)
                .gap(4.0)
                .child(wp_mini_btn(ctx, theme, "kit_pop_wp_pick", actions.pick_wallpaper, "选择", true))
                .child(wp_mini_btn(ctx, theme, "kit_pop_wp_clear", actions.clear_wallpaper, "清除", has_wp)),
        )
}

pub(crate) fn step_mini_btn(
    ctx: &UiContext,
    theme: &DesignTheme,
    id: &str,
    tag: u32,
    lbl: &str,
) -> Div {
    let s = &theme.semantic;
    let wid = WidgetId::from_label(id);
    let hov = ctx.is_hovered(wid);
    row()
        .width(26.0)
        .height(26.0)
        .flex_shrink(0.0)
        .radius(theme.metrics.radius_sm)
        .center()
        .bg(if hov { s.active_fill } else { s.hover_fill })
        .border(1.0, if hov { s.accent_border } else { s.hairline })
        .on_click(wid, tag)
        .child(Text::new(lbl).size(12.0).semibold().color(s.text_primary))
}

fn wp_mini_btn(
    ctx: &UiContext,
    theme: &DesignTheme,
    id: &str,
    tag: u32,
    lbl: &str,
    enabled: bool,
) -> Div {
    let s = &theme.semantic;
    let wid = WidgetId::from_label(id);
    let hov = ctx.is_hovered(wid);
    let fg = if !enabled { s.text_muted } else if hov { s.text_primary } else { s.text_secondary };
    row()
        .height(24.0)
        .padding_xy(8.0, 0.0)
        .radius(theme.metrics.radius_sm)
        .center()
        .bg(if enabled && hov { s.active_fill } else { s.hover_fill })
        .on_click(wid, tag)
        .child(Text::new(lbl).size(11.0).color(fg))
}

#[inline]
fn norm_ratio(val: f32, range: (f32, f32)) -> f32 {
    let span = (range.1 - range.0).max(1e-4);
    ((val - range.0) / span).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recipes::AppearanceEvent;
    use prism_core::{DragEvent, DragPhase};
    use prism_math::{Point, Rect};

    fn drag_at(tag: u32, x: f32) -> DragEvent {
        DragEvent {
            widget_id: WidgetId::from_label("slider_test"),
            drag_tag: tag,
            phase: DragPhase::Move,
            position: Point::new(LogicalPx(x), LogicalPx(10.0)),
            delta: (0.0, 0.0),
            total_delta: (0.0, 0.0),
            target_rect: Rect::<LogicalPx>::from_xywh(100.0, 0.0, 200.0, 20.0),
        }
    }

    #[test]
    fn appearance_handle_drag_updates_all_tuning_sliders_and_clamps() {
        let actions = AppearanceActions::from_base(70);
        let mut engine = ThemeEngine::default();

        // 50% 位置 -> 对比度范围中点
        let ev = actions.handle_drag(&drag_at(actions.contrast_drag, 200.0), &mut engine);
        assert!(matches!(ev, Some(AppearanceEvent::TuningChanged(_))));
        let mid_c = ((CONTRAST_RANGE.0 + CONTRAST_RANGE.1) * 0.5 * 100.0).round() / 100.0;
        assert!((engine.tuning().contrast - mid_c).abs() < 1e-4);

        // 超出右边界应钳制到最大值，超出左边界钳制到最小值
        let _ = actions.handle_drag(&drag_at(actions.sat_drag, 999.0), &mut engine);
        assert!((engine.tuning().saturation - SATURATION_RANGE.1).abs() < 1e-4);
        let _ = actions.handle_drag(&drag_at(actions.opacity_drag, -50.0), &mut engine);
        assert!((engine.tuning().panel_opacity - PANEL_OPACITY_RANGE.0).abs() < 1e-4);

        // 文字锐度与边缘折射
        let _ = actions.handle_drag(&drag_at(actions.text_drag, 300.0), &mut engine);
        assert!((engine.tuning().text_contrast - TEXT_CONTRAST_RANGE.1).abs() < 1e-4);
        let _ = actions.handle_drag(&drag_at(actions.refract_drag, 150.0), &mut engine);
        let q_refract =
            ((EDGE_REFRACTION_RANGE.0 + 0.25 * (EDGE_REFRACTION_RANGE.1 - EDGE_REFRACTION_RANGE.0))
                * 100.0)
                .round()
                / 100.0;
        assert!((engine.tuning().edge_refraction - q_refract).abs() < 1e-4);

        // 模糊半径按 1px 取整步进
        let blur_ev = actions.handle_drag(&drag_at(actions.blur_drag, 200.0), &mut engine);
        let expected_blur = ((MIN_BLUR_RADIUS_PX + MAX_BLUR_RADIUS_PX) * 0.5).round();
        assert_eq!(blur_ev, Some(AppearanceEvent::BlurChanged(expected_blur)));
        assert_eq!(engine.effective_blur_px(), expected_blur);

        // 未匹配 tag 返回 None
        assert_eq!(actions.handle_drag(&drag_at(9999, 200.0), &mut engine), None);
    }
}
