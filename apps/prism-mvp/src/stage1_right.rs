//! 右侧 Stage 1 展区（ShaderCanvas 阻尼波形、Emoji/SVG/WIC 管线、100,000 行虚拟日志流）

use crate::assets::{SVG_STAGE1_COMPASS, SVG_STAGE1_PRISM_BADGE};
use crate::state::{
    WorkbenchState, ACT_TOGGLE_LIVE_WAVE, ACT_VLIST_END, ACT_VLIST_MID, ACT_VLIST_TOP,
    TOTAL_VIRTUAL_ROWS,
};
use prism_core::{
    col, label, row, Align, BoxStyle, CanvasPainter, Div, Element, ImageSvg, Justify, ShaderCanvas,
    Text, ThemePalette, UiContext, VirtualList, WidgetId,
};
use prism_kit::{button, spring_switch, status_badge, ButtonVariant};
use prism_math::{Color, LogicalPx, Point, Rect};

pub fn build_oscilloscope_card(
    state: &WorkbenchState,
    ctx: &mut UiContext,
    pal: &ThemePalette,
) -> Div {
    let samples: Vec<(f32, f32)> = state.wave_history.iter().copied().collect();
    let p_copy = *pal;
    let canvas_el = ShaderCanvas::new(move |painter| {
        draw_damping_oscilloscope(painter, &samples, &p_copy);
    })
    .height(98.0)
    .chrome(pal.bg_code_block, pal.border_subtle, 9.0);

    col()
        .apply(&BoxStyle::card(pal).padding_xy(15.0, 11.0).gap(7.0))
        .child(
            row()
                .align(Align::Center)
                .justify(Justify::SpaceBetween)
                .child(
                    row()
                        .align(Align::Center)
                        .gap(8.0)
                        .child(
                            Text::new("ShaderCanvas · 实时物理阻尼波形")
                                .size(13.8)
                                .semibold()
                                .color(pal.text_primary),
                        )
                        .child(status_badge(
                            "GPU SDF INSTANCED",
                            pal.accent_primary,
                            pal.accent_subtle,
                            pal.accent_muted,
                        )),
                )
                .child(
                    row()
                        .align(Align::Center)
                        .gap(7.0)
                        .child(label("谐波激励", 12.0, pal.text_secondary))
                        .child(spring_switch(
                            ctx,
                            WidgetId::from_label("sw_live_wave"),
                            ACT_TOGGLE_LIVE_WAVE,
                            state.live_harmonic_wave,
                        )),
                ),
        )
        .child(canvas_el)
}

pub fn build_stage1_showcase_card(state: &WorkbenchState, pal: &ThemePalette) -> Div {
    let cell_style = BoxStyle::new()
        .bg(pal.bg_subtle)
        .radius(8.0)
        .border(1.0, pal.border_subtle)
        .padding_xy(10.0, 7.0)
        .gap(4.0);

    let emoji_cell = col()
        .flex_grow(1.15)
        .min_width(0.0)
        .apply(&cell_style)
        .child(
            Text::new("COLR/CPAL 彩色字形")
                .size(11.0)
                .mono()
                .color(pal.text_muted),
        )
        .child(
            Text::new("极光算力 🚀 ✨ 🎨 🛡️ ⚡ 🎯 🧭")
                .size(13.5)
                .semibold()
                .color(pal.text_primary)
                .ellipsis(),
        );

    let svg_cell = col()
        .flex_grow(0.95)
        .min_width(0.0)
        .apply(&cell_style)
        .child(
            Text::new("Analytic AA 内联 SVG")
                .size(11.0)
                .mono()
                .color(pal.text_muted),
        )
        .child(
            row()
                .align(Align::Center)
                .gap(7.0)
                .child(ImageSvg::svg(SVG_STAGE1_PRISM_BADGE, 28.0))
                .child(Div::new().width(1.0).height(18.0).bg(pal.border_default))
                .child(ImageSvg::svg_tinted(
                    SVG_STAGE1_COMPASS,
                    15.0,
                    pal.text_secondary,
                ))
                .child(ImageSvg::svg_tinted(
                    SVG_STAGE1_COMPASS,
                    20.0,
                    pal.accent_primary,
                ))
                .child(ImageSvg::svg_tinted(
                    SVG_STAGE1_COMPASS,
                    26.0,
                    pal.status_success,
                )),
        );

    let wic_cell = col()
        .flex_grow(0.95)
        .min_width(0.0)
        .apply(&cell_style)
        .child(
            Text::new("Win32 WIC PNG / BMP")
                .size(11.0)
                .mono()
                .color(pal.text_muted),
        )
        .child(
            row()
                .align(Align::Center)
                .gap(7.0)
                .child(ImageSvg::image_bytes(state.wic_demo_png.clone(), 44.0, 28.0))
                .child(ImageSvg::image_bytes(state.wic_demo_bmp.clone(), 28.0, 28.0))
                .child(
                    col()
                        .gap(1.0)
                        .child(
                            Text::new("PNG+BMP")
                                .size(11.0)
                                .semibold()
                                .color(pal.text_primary),
                        )
                        .child(
                            Text::new("32bppPRGBA")
                                .size(10.0)
                                .mono()
                                .color(pal.text_secondary),
                        ),
                ),
        );

    col()
        .apply(&BoxStyle::card(pal).padding_xy(15.0, 10.0).gap(7.0))
        .child(
            row()
                .align(Align::Center)
                .justify(Justify::SpaceBetween)
                .child(
                    row()
                        .align(Align::Center)
                        .gap(8.0)
                        .child(
                            Text::new("Stage 1 (v0.2) · Emoji / SVG / WIC 管线")
                                .size(13.8)
                                .semibold()
                                .color(pal.text_primary),
                        )
                        .child(status_badge(
                            "SHARED ATLAS",
                            pal.accent_primary,
                            pal.accent_subtle,
                            pal.accent_muted,
                        )),
                )
                .child(
                    Text::new("HLSL Mode 0/1/2")
                        .size(11.0)
                        .mono()
                        .color(pal.text_muted),
                ),
        )
        .child(row().gap(9.0).child(emoji_cell).child(svg_cell).child(wic_cell))
}

pub fn build_virtual_list_card(ctx: &mut UiContext, pal: &ThemePalette) -> Div {
    let vlist_id = WidgetId::from_label("main_100k_list");
    let current_top_row =
        ((ctx.virtual_list(vlist_id).scroll_spring.position / 30.0).floor() as usize) + 1;
    let pal_row = *pal;

    let virtual_list = VirtualList::new(vlist_id, TOTAL_VIRTUAL_ROWS, 30.0, move |row_idx| {
        build_virtual_log_row(row_idx, &pal_row)
    })
    .flex_grow(1.0)
    .chrome(
        pal.bg_code_block,
        pal.border_subtle,
        9.0,
        pal.border_subtle.with_alpha(0.45),
        pal.border_strong,
    );

    col()
        .apply(&BoxStyle::card(pal).padding_xy(15.0, 11.0).gap(7.0))
        .flex_grow(1.0)
        .child(
            row()
                .align(Align::Center)
                .justify(Justify::SpaceBetween)
                .child(
                    row()
                        .align(Align::Center)
                        .gap(8.0)
                        .child(
                            Text::new("VirtualList · 100,000 行虚拟日志流")
                                .size(13.8)
                                .semibold()
                                .color(pal.text_primary),
                        )
                        .child(status_badge(
                            format!("ROW #{current_top_row:06} / 100,000"),
                            pal.status_success,
                            pal.bg_subtle,
                            pal.border_subtle,
                        )),
                )
                .child(
                    row()
                        .gap(6.0)
                        .child(button(
                            ctx,
                            WidgetId::from_label("vl_top"),
                            ACT_VLIST_TOP,
                            "首行 #1",
                            None,
                            ButtonVariant::Subtle,
                            false,
                        ))
                        .child(button(
                            ctx,
                            WidgetId::from_label("vl_mid"),
                            ACT_VLIST_MID,
                            "中段 #50K",
                            None,
                            ButtonVariant::Subtle,
                            false,
                        ))
                        .child(button(
                            ctx,
                            WidgetId::from_label("vl_end"),
                            ACT_VLIST_END,
                            "末行 #100K",
                            None,
                            ButtonVariant::Subtle,
                            false,
                        )),
                ),
        )
        .child(virtual_list)
}

fn draw_damping_oscilloscope(
    painter: &mut CanvasPainter<'_>,
    samples: &[(f32, f32)],
    pal: &ThemePalette,
) {
    let w = painter.bounds_logical.width.0.max(40.0);
    let h = painter.bounds_logical.height.0.max(40.0);
    let pad_l = 14.0f32;
    let pad_r = 14.0f32;
    let plot_w = (w - pad_l - pad_r).max(20.0);
    let mid_y = h * 0.54;
    let amp = h * 0.32;

    let grid_col = pal.border_default.with_alpha(0.55);
    for &factor in &[-1.0f32, -0.5, 0.0, 0.5, 1.0] {
        let y = mid_y + factor * amp;
        let thick = if factor.abs() < 0.01 { 1.2 } else { 0.8 };
        painter.draw_line(
            Point::new(LogicalPx(pad_l), LogicalPx(y)),
            Point::new(LogicalPx(w - pad_r), LogicalPx(y)),
            thick,
            grid_col,
        );
    }

    let bar_count = 16usize;
    let bar_start_x = (w - pad_r - 118.0).max(pad_l);
    let latest = samples.last().copied().unwrap_or((0.5, 0.0));
    for b in 0..bar_count {
        let phase = (b as f32) * 0.42 + latest.0 * 4.5;
        let energy = (0.18
            + 0.55 * (-0.14 * (b as f32)).exp() * (1.0 + latest.1.abs() * 1.8) * phase.sin().abs())
            .clamp(0.08, 0.92);
        let bh = energy * (h * 0.40);
        let bx = bar_start_x + (b as f32) * 7.2;
        painter.fill_rounded_rect(
            Rect::<LogicalPx>::from_xywh(bx, h - 8.0 - bh, 4.5, bh),
            2.0,
            pal.accent_primary.with_alpha(0.32),
            pal.accent_primary.with_alpha(0.08),
        );
    }

    if samples.len() < 2 {
        return;
    }

    let n = samples.len();
    let vel_col = pal.status_warning.with_alpha(0.68);
    for i in 0..(n - 1) {
        let x0 = pad_l + (i as f32 / (n - 1) as f32) * plot_w;
        let x1 = pad_l + ((i + 1) as f32 / (n - 1) as f32) * plot_w;
        let y0 = (mid_y - samples[i].1.clamp(-1.1, 1.1) * amp).clamp(8.0, h - 8.0);
        let y1 = (mid_y - samples[i + 1].1.clamp(-1.1, 1.1) * amp).clamp(8.0, h - 8.0);
        painter.draw_line(
            Point::new(LogicalPx(x0), LogicalPx(y0)),
            Point::new(LogicalPx(x1), LogicalPx(y1)),
            1.35,
            vel_col,
        );
    }

    for i in 0..(n - 1) {
        let x0 = pad_l + (i as f32 / (n - 1) as f32) * plot_w;
        let x1 = pad_l + ((i + 1) as f32 / (n - 1) as f32) * plot_w;
        let norm0 = (samples[i].0 - 0.5) * 1.45;
        let norm1 = (samples[i + 1].0 - 0.5) * 1.45;
        let y0 = (mid_y - norm0.clamp(-1.15, 1.15) * amp).clamp(8.0, h - 8.0);
        let y1 = (mid_y - norm1.clamp(-1.15, 1.15) * amp).clamp(8.0, h - 8.0);
        painter.draw_line(
            Point::new(LogicalPx(x0), LogicalPx(y0)),
            Point::new(LogicalPx(x1), LogicalPx(y1)),
            2.2,
            pal.accent_primary,
        );
    }

    painter.draw_mono_label(
        Point::new(LogicalPx(14.0), LogicalPx(8.0)),
        "m*x'' + c*x' + k*(x - x_target) = 0  |  x(t) & v(t)",
        11.0,
        pal.text_muted,
    );
}

fn build_virtual_log_row(row_idx: usize, pal: &ThemePalette) -> Element {
    let n = row_idx + 1;
    let (tag, tag_col, msg) = match row_idx % 6 {
        0 => (
            "[D3D11-BATCH]",
            pal.accent_primary,
            "Instanced SDF + Glyph Atlas merged into 2 DrawCalls · Linear Premultiplied Alpha",
        ),
        1 => (
            "[DWRITE-EMOJI]",
            pal.status_success,
            "DirectWrite per-glyph bbox + Segoe UI Emoji COLR/CPAL layers 🚀✨ · Atlas < 2.0%",
        ),
        2 => (
            "[WIC-SVG-GPU ]",
            pal.status_warning,
            "Native IWICImagingFactory PRGBA + Analytic AA SVG merged into single Atlas pass",
        ),
        3 => (
            "[SPRING-ODE ]",
            pal.accent_primary,
            "2nd-order damped oscillator converged -> WaitMessage kernel sleep (0.00% idle CPU)",
        ),
        4 => (
            "[TAFFY-FLEX ]",
            pal.status_success,
            "LogicalPx layout solved in 0.14 ms -> snapped to PhysicalPx non-integer DPI grid",
        ),
        _ => (
            "[WV2-ESCAPE ]",
            pal.text_muted,
            "Ephemeral rich-document host decoupled · 0.0 MB resident WebView overhead in GPU core",
        ),
    };

    let sec = (row_idx / 120) % 60;
    let ms = (row_idx * 7) % 1000;
    let stripe_bg = if row_idx % 2 == 1 {
        pal.bg_subtle.with_alpha(0.38)
    } else {
        Color::TRANSPARENT
    };

    row()
        .height(30.0)
        .align(Align::Center)
        .padding_xy(12.0, 0.0)
        .gap(12.0)
        .bg(stripe_bg)
        .child(Text::new(format!("#{n:06}")).size(12.0).mono().color(pal.text_muted))
        .child(
            Text::new(format!("12:04:{sec:02}.{ms:03}"))
                .size(11.8)
                .mono()
                .color(pal.text_disabled),
        )
        .child(Text::new(tag).size(12.0).mono().color(tag_col))
        .child(
            Text::new(msg)
                .size(12.5)
                .color(pal.text_secondary)
                .ellipsis(),
        )
        .into()
}
