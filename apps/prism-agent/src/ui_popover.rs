//! 自定义毛玻璃「外观与琉璃材质」弹出浮窗（挂载在 `PaintLayer::Overlay`，锚定 `top: 52px, right: 16px`, `width: 288px`）

use crate::glass_themes::{
    GlassPalette, GlassThemeTokens, GlassTier, BLUR_PRESETS_PX, MAX_BLUR_RADIUS_PX,
    MIN_BLUR_RADIUS_PX,
};
use crate::state::{
    AgentAppState, ACT_BLUR_DEC, ACT_BLUR_INC, ACT_BLUR_PRESET_BASE, ACT_CLOSE_POPOVER,
    ACT_GLASS_AIRY, ACT_GLASS_BALANCED, ACT_GLASS_FROSTED, ACT_PALETTE_AMBER, ACT_PALETTE_ICE,
    ACT_PALETTE_NORDIC, ACT_PALETTE_SAKURA, ACT_PALETTE_TWILIGHT, ACT_POPOVER_NOOP,
};
use prism_core::{col, row, Align, Div, Justify, Text, UiContext, WidgetId};
use prism_math::Color;

fn palette_tag(pal: GlassPalette) -> u32 {
    match pal {
        GlassPalette::TwilightInk => ACT_PALETTE_TWILIGHT,
        GlassPalette::IceSky => ACT_PALETTE_ICE,
        GlassPalette::SakuraDay => ACT_PALETTE_SAKURA,
        GlassPalette::MorningAmber => ACT_PALETTE_AMBER,
        GlassPalette::NordicFrost => ACT_PALETTE_NORDIC,
    }
}

fn tier_tag(tier: GlassTier) -> u32 {
    match tier {
        GlassTier::Airy => ACT_GLASS_AIRY,
        GlassTier::Balanced => ACT_GLASS_BALANCED,
        GlassTier::Frosted => ACT_GLASS_FROSTED,
    }
}

/// 构建全视口透明点击遮罩 + 右上锚定 `288px` 琉璃外观浮窗
pub fn build_appearance_popover(
    state: &AgentAppState,
    ctx: &mut UiContext,
    tk: &GlassThemeTokens,
) -> Div {
    let header = row()
        .align(Align::Center)
        .justify(Justify::SpaceBetween)
        .child(Text::new("外观与琉璃材质").size(12.0).semibold().color(tk.text_primary))
        .child(Text::new(format!("r = {:.0}px", state.blur_radius_px)).size(11.0).mono().color(tk.text_muted));

    let theme_row_1 = row()
        .gap(6.0)
        .child(theme_option(ctx, state, tk, GlassPalette::IceSky, true))
        .child(theme_option(ctx, state, tk, GlassPalette::SakuraDay, true));
    let theme_row_2 = row()
        .gap(6.0)
        .child(theme_option(ctx, state, tk, GlassPalette::MorningAmber, true))
        .child(theme_option(ctx, state, tk, GlassPalette::NordicFrost, true));
    let theme_row_3 = theme_option(ctx, state, tk, GlassPalette::TwilightInk, false);

    let theme_section = col()
        .gap(6.0)
        .child(Text::new("配色主题").size(11.0).color(tk.text_muted))
        .child(theme_row_1)
        .child(theme_row_2)
        .child(theme_row_3);

    let mut tier_track = row().padding_all(3.0).gap(3.0).radius(10.0).bg(tk.tab_track_bg);
    for tier in GlassTier::ALL {
        tier_track = tier_track.child(tier_option(ctx, state, tk, tier));
    }
    let tier_section = col()
        .gap(6.0)
        .child(Text::new("通透与磨砂档位").size(11.0).color(tk.text_muted))
        .child(tier_track);

    let blur_section = build_blur_section(state, ctx, tk);

    let p = state.animator.popover_t();
    let top_pad = 52.0 - (1.0 - p) * 14.0;
    let card_bg = tk.popover_bg.with_alpha(tk.popover_bg.a * p);
    let card_border = tk.popover_border.with_alpha(tk.popover_border.a * p);
    let card_shadow = tk.popover_shadow.with_alpha(tk.popover_shadow.a * p);

    let card = col()
        .width(288.0)
        .padding_all(14.0)
        .gap(12.0)
        .radius(12.0)
        .bg(card_bg)
        .backdrop_glass(tk.popover_glass * p)
        .specular_rim(tk.popover_rim * p)
        .hover_sheen(tk.card_hover_sheen * p)
        .border(1.0, card_border)
        .shadow(28.0, 12.0, card_shadow)
        .immune_to_punch_hole(true)
        .on_click(WidgetId::from_label("appearance_popover_card"), ACT_POPOVER_NOOP)
        .child(header)
        .child(theme_section)
        .child(tier_section)
        .child(blur_section);

    col()
        .width_full()
        .height_full()
        .padding_ltrb(0.0, top_pad, 16.0, 0.0)
        .justify(Justify::Start)
        .align(Align::End)
        .on_click(WidgetId::from_label("appearance_popover_backdrop"), ACT_CLOSE_POPOVER)
        .child(card)
}

fn theme_option(
    ctx: &mut UiContext,
    state: &AgentAppState,
    tk: &GlassThemeTokens,
    pal: GlassPalette,
    half_width: bool,
) -> Div {
    let wid = WidgetId::from_label(&format!("pop_theme_{}", pal.slug()));
    let active = state.glass_palette == pal;
    let hov = ctx.is_hovered(wid);
    let (sw_top, sw_bot, sw_border) = pal.swatch_gradient();

    let mut btn = row()
        .height(32.0)
        .padding_xy(10.0, 0.0)
        .gap(8.0)
        .radius(7.0)
        .align(Align::Center)
        .bg(if active {
            tk.active_fill
        } else if hov {
            tk.hover_fill
        } else {
            Color::TRANSPARENT
        })
        .on_click(wid, palette_tag(pal));
    if half_width {
        btn = btn.flex_grow(1.0).min_width(0.0);
    }

    let lbl = if active {
        Text::new(pal.popover_label_zh()).size(12.0).semibold().color(tk.text_primary)
    } else {
        Text::new(pal.popover_label_zh())
            .size(12.0)
            .color(if hov { tk.text_primary } else { tk.text_secondary })
    };

    btn.child(
        Div::new()
            .width(12.0)
            .height(12.0)
            .flex_shrink(0.0)
            .radius(999.0)
            .bg_gradient(sw_top, sw_bot)
            .border(1.0, sw_border),
    )
    .child(lbl)
}

fn tier_option(
    ctx: &mut UiContext,
    state: &AgentAppState,
    tk: &GlassThemeTokens,
    tier: GlassTier,
) -> Div {
    let wid = WidgetId::from_label(&format!("pop_tier_{}", tier.slug()));
    let active = state.glass_tier == tier;
    let hov = ctx.is_hovered(wid);
    let lbl = if active {
        Text::new(tier.short_label_zh()).size(12.0).semibold().color(tk.text_primary)
    } else {
        Text::new(tier.short_label_zh())
            .size(12.0)
            .color(if hov { tk.text_primary } else { tk.text_muted })
    };
    let mut opt = row()
        .flex_grow(1.0)
        .height(28.0)
        .radius(7.0)
        .center()
        .bg(if active {
            tk.tab_active_bg
        } else if hov {
            tk.hover_fill
        } else {
            Color::TRANSPARENT
        })
        .on_click(wid, tier_tag(tier))
        .child(lbl);
    if active {
        opt = opt.shadow(4.0, 1.0, tk.tab_active_shadow);
    }
    opt
}

fn build_blur_section(state: &AgentAppState, ctx: &mut UiContext, tk: &GlassThemeTokens) -> Div {
    let cur = state.blur_radius_px.round() as u32;
    let ratio = ((state.blur_radius_px - MIN_BLUR_RADIUS_PX)
        / (MAX_BLUR_RADIUS_PX - MIN_BLUR_RADIUS_PX))
        .clamp(0.0, 1.0);
    let fill_w = (ratio * 184.0).clamp(10.0, 184.0);

    let bar = row()
        .flex_grow(1.0)
        .height(6.0)
        .radius(999.0)
        .bg(tk.tab_track_bg)
        .align(Align::Center)
        .child(Div::new().width(fill_w).height(6.0).radius(999.0).bg(tk.accent));

    let stepper_row = row()
        .align(Align::Center)
        .gap(8.0)
        .child(blur_step_btn(ctx, tk, "pop_blur_dec", ACT_BLUR_DEC, "−"))
        .child(bar)
        .child(blur_step_btn(ctx, tk, "pop_blur_inc", ACT_BLUR_INC, "+"));

    let mut presets_row = row().gap(4.0);
    for px in BLUR_PRESETS_PX {
        let wid = WidgetId::from_label(&format!("pop_blur_{px}"));
        let active = cur == px;
        let hov = ctx.is_hovered(wid);
        presets_row = presets_row.child(
            row()
                .flex_grow(1.0)
                .height(28.0)
                .radius(6.0)
                .center()
                .bg(if active {
                    tk.active_fill
                } else if hov {
                    tk.hover_fill
                } else {
                    Color::TRANSPARENT
                })
                .on_click(wid, ACT_BLUR_PRESET_BASE + px)
                .child(
                    Text::new(format!("{px}"))
                        .size(11.0)
                        .mono()
                        .color(if active || hov { tk.text_primary } else { tk.text_muted }),
                ),
        );
    }

    col()
        .gap(7.0)
        .child(
            row()
                .align(Align::Center)
                .justify(Justify::SpaceBetween)
                .child(Text::new("高斯模糊半径").size(11.0).color(tk.text_muted))
                .child(Text::new(format!("{cur}px")).size(11.0).mono().color(tk.text_muted)),
        )
        .child(stepper_row)
        .child(presets_row)
}

fn blur_step_btn(ctx: &mut UiContext, tk: &GlassThemeTokens, id: &str, tag: u32, lbl: &str) -> Div {
    let wid = WidgetId::from_label(id);
    let hov = ctx.is_hovered(wid);
    row()
        .width(28.0)
        .height(28.0)
        .flex_shrink(0.0)
        .radius(6.0)
        .center()
        .bg(if hov { tk.active_fill } else { tk.hover_fill })
        .on_click(wid, tag)
        .child(Text::new(lbl).size(12.0).semibold().color(tk.text_primary))
}
