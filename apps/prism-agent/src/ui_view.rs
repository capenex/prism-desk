//! 声明式「琉璃 Liuli」纯 GPU 毛玻璃主界面壳层（悬浮顶栏 + 配色/透明胶囊 + 状态栏 + 叠层）

use crate::agent_worker::mask_key_preview;
use crate::glass_themes::{GlassPalette, GlassThemeTokens, GlassTier};
use crate::state::{
    AgentAppState, ACT_DISMISS_TOAST, ACT_GLASS_AIRY, ACT_GLASS_BALANCED, ACT_GLASS_FROSTED,
    ACT_OPEN_RICH_REPORT, ACT_OPEN_SETTINGS, ACT_PALETTE_AMBER, ACT_PALETTE_EMERALD,
    ACT_PALETTE_ICE, ACT_PALETTE_SAKURA, ACT_SETTINGS_BACKDROP, ACT_SETTINGS_CLEAR_KEY,
    ACT_SETTINGS_CLOSE, ACT_SETTINGS_PROVIDER_CYCLE, ACT_SETTINGS_SAVE, ACT_TOGGLE_GLASS_MODE,
    ACT_TOGGLE_RIGHT_PANEL, ACT_WIN_CLOSE, ACT_WIN_MAX, ACT_WIN_MIN, ID_CFG_API_KEY,
    ID_CFG_BASE_URL, ID_CFG_MODEL, ID_SETTINGS_BACKDROP, ID_TOAST_BASE,
};
use crate::ui_chat::{build_center_stream, glass_badge};
use crate::ui_panels::{build_left_sidebar, build_right_panel};
use prism_core::{
    col, row, Align, Div, Element, EngineFrameMetrics, ImageSvg, Justify, Text, TextInput,
    ThemePalette, UiContext, VectorIcon, WidgetId,
};
use prism_kit::modal::modal_view;
use prism_kit::toast::toast_stack_view;
use prism_kit::{button, ButtonVariant, ToastAnchor};
use prism_math::Color;

pub fn build_main_view(
    state: &AgentAppState,
    ctx: &mut UiContext,
    metrics: &EngineFrameMetrics,
) -> Element {
    let tk = state.active_glass_tokens(ctx);
    let mut body = row().flex_grow(1.0).min_height(0.0).gap(12.0)
        .child(build_left_sidebar(state, ctx, &tk))
        .child(build_center_stream(state, ctx, &tk));

    if state.right_panel_open {
        body = body.child(build_right_panel(state, ctx, &tk));
    }

    let mut root = col().width_full().height_full().padding_xy(12.0, 10.0).gap(10.0).bg(tk.root_bg)
        .child(build_titlebar(state, ctx, &tk))
        .child(body)
        .child(build_status_bar(state, &tk, metrics));

    if !tk.glass_enabled {
        root = root.border(1.0, tk.panel_border);
    }
    root.into()
}

fn palette_action_tag(pal: GlassPalette) -> u32 {
    match pal {
        GlassPalette::IceCyan => ACT_PALETTE_ICE,
        GlassPalette::SakuraMist => ACT_PALETTE_SAKURA,
        GlassPalette::AmberSunset => ACT_PALETTE_AMBER,
        GlassPalette::EmeraldGlade => ACT_PALETTE_EMERALD,
    }
}

fn tier_action_tag(tier: GlassTier) -> u32 {
    match tier {
        GlassTier::Airy => ACT_GLASS_AIRY,
        GlassTier::Balanced => ACT_GLASS_BALANCED,
        GlassTier::Frosted => ACT_GLASS_FROSTED,
    }
}

fn build_titlebar(state: &AgentAppState, ctx: &mut UiContext, tk: &GlassThemeTokens) -> Div {
    let left = row().align(Align::Center).gap(8.0)
        .child(
            row().center().width(26.0).height(26.0).radius(8.0)
                .bg(tk.ai_badge_bg).border(1.0, tk.ai_badge_border)
                .child(ImageSvg::icon(VectorIcon::PrismMark, 15.0, tk.ai_badge_text)),
        )
        .child(Text::new("Prism Coder").size(13.8).semibold().color(tk.ai_text_primary))
        .child(glass_badge(format!("WS: {}", state.workspace_name), tk.ai_badge_text, tk.ai_badge_bg, tk.ai_badge_border));

    let mut palette_tray = row().align(Align::Center).gap(3.0).padding_xy(4.0, 3.0)
        .radius(999.0).bg(tk.sub_surface).border(1.0, tk.panel_border);
    for pal in GlassPalette::ALL {
        palette_tray = palette_tray.child(palette_chip(ctx, state, tk, pal, palette_action_tag(pal)));
    }

    let mut tier_tray = row().align(Align::Center).gap(3.0).padding_xy(4.0, 3.0)
        .radius(999.0).bg(tk.sub_surface).border(1.0, tk.panel_border);
    for tier in GlassTier::ALL {
        tier_tray = tier_tray.child(tier_chip(ctx, state, tk, tier, tier_action_tag(tier)));
    }

    let right = row().align(Align::Center).gap(5.0)
        .child(title_action_btn(ctx, tk, "btn_glass_mode", ACT_TOGGLE_GLASS_MODE, if state.glass_enabled { "琉璃" } else { "纯色" }, None, state.glass_enabled))
        .child(title_action_btn(ctx, tk, "btn_api_cfg", ACT_OPEN_SETTINGS, "API", Some(VectorIcon::Bolt), false))
        .child(title_action_btn(ctx, tk, "btn_rich_report", ACT_OPEN_RICH_REPORT, "报告", Some(VectorIcon::ExternalWindow), false))
        .child(title_action_btn(ctx, tk, "btn_toggle_right", ACT_TOGGLE_RIGHT_PANEL, if state.right_panel_open { "收起" } else { "检视" }, None, false))
        .child(Div::new().width(1.0).height(18.0).bg(tk.panel_border))
        .child(glass_win_btn(ctx, tk, "win_min", ACT_WIN_MIN, VectorIcon::Minimize, false))
        .child(glass_win_btn(ctx, tk, "win_max", ACT_WIN_MAX, VectorIcon::Maximize, false))
        .child(glass_win_btn(ctx, tk, "win_close", ACT_WIN_CLOSE, VectorIcon::Close, true));

    row()
        .height(48.0).flex_shrink(0.0).padding_xy(12.0, 0.0).radius(14.0)
        .bg_gradient(tk.titlebar_bg_top, tk.titlebar_bg_bottom)
        .backdrop_glass(tk.panel_glass).specular_rim(tk.panel_rim)
        .border(1.0, tk.panel_border_strong).shadow(16.0, 5.0, tk.panel_shadow)
        .align(Align::Center).justify(Justify::SpaceBetween)
        .child(left)
        .child(row().align(Align::Center).gap(7.0).child(palette_tray).child(tier_tray))
        .child(right)
}

fn palette_chip(ctx: &mut UiContext, state: &AgentAppState, tk: &GlassThemeTokens, pal: GlassPalette, tag: u32) -> Div {
    let wid = WidgetId::from_label(&format!("chip_pal_{}", pal.slug()));
    let active = state.glass_enabled && state.glass_palette == pal;
    let hov = ctx.hovered_widget == Some(wid);
    let sw = pal.swatch_color();
    row()
        .height(24.0).padding_xy(8.0, 0.0).gap(5.0).radius(999.0).align(Align::Center)
        .bg(if active { sw.with_alpha(0.30) } else if hov { tk.sub_surface_hover } else { Color::TRANSPARENT })
        .border(1.0, if active { sw.with_alpha(0.85) } else { Color::TRANSPARENT })
        .on_click(wid, tag).caption_interactive()
        .child(Div::new().width(7.0).height(7.0).radius(999.0).bg(sw))
        .child(Text::new(pal.short_label_zh()).size(11.3).semibold().color(if active { Color::WHITE } else { tk.ai_text_secondary }))
}

fn tier_chip(ctx: &mut UiContext, state: &AgentAppState, tk: &GlassThemeTokens, tier: GlassTier, tag: u32) -> Div {
    let wid = WidgetId::from_label(&format!("chip_tier_{}", tier.slug()));
    let active = state.glass_enabled && state.glass_tier == tier;
    let hov = ctx.hovered_widget == Some(wid);
    row()
        .height(24.0).padding_xy(8.0, 0.0).radius(999.0).align(Align::Center)
        .bg(if active { tk.ai_badge_bg } else if hov { tk.sub_surface_hover } else { Color::TRANSPARENT })
        .border(1.0, if active { tk.ai_badge_border } else { Color::TRANSPARENT })
        .on_click(wid, tag).caption_interactive()
        .child(Text::new(tier.short_label_zh()).size(11.2).semibold().color(if active { tk.ai_badge_text } else { tk.ai_text_secondary }))
}

fn title_action_btn(ctx: &mut UiContext, tk: &GlassThemeTokens, id: &str, tag: u32, lbl: &str, icon: Option<VectorIcon>, accent: bool) -> Div {
    let wid = WidgetId::from_label(id);
    let hov = ctx.hovered_widget == Some(wid);
    let mut r = row()
        .height(28.0).padding_xy(9.0, 0.0).gap(5.0).radius(8.0).align(Align::Center)
        .bg(if accent { tk.ai_badge_bg } else if hov { tk.sub_surface_hover } else { tk.sub_surface })
        .border(1.0, if accent { tk.ai_badge_border } else { tk.panel_border })
        .on_click(wid, tag).caption_interactive();
    let fg = if accent { tk.ai_badge_text } else { tk.ai_text_primary };
    if let Some(ic) = icon { r = r.child(ImageSvg::icon(ic, 12.5, fg)); }
    r.child(Text::new(lbl).size(11.5).semibold().color(fg))
}

fn glass_win_btn(ctx: &mut UiContext, tk: &GlassThemeTokens, id: &str, tag: u32, icon: VectorIcon, danger: bool) -> Div {
    let wid = WidgetId::from_label(id);
    let hov = ctx.hovered_widget == Some(wid);
    let bg = if hov && danger { Color::from_rgba8(220, 62, 78, 225) } else if hov { tk.sub_surface_hover } else { Color::TRANSPARENT };
    row().center().width(28.0).height(26.0).radius(7.0).bg(bg).on_click(wid, tag).caption_interactive()
        .child(ImageSvg::icon(icon, 12.0, if hov && danger { Color::WHITE } else { tk.ai_text_secondary }))
}

fn build_status_bar(state: &AgentAppState, tk: &GlassThemeTokens, metrics: &EngineFrameMetrics) -> Div {
    let theme_lbl = if tk.glass_enabled {
        format!("琉璃: {} · {} (r={:.0}px)", tk.palette.full_label_zh(), tk.tier.short_label_zh(), tk.tier.blur_radius_px())
    } else {
        "纯色经典模式".into()
    };
    row()
        .height(28.0).flex_shrink(0.0).padding_xy(14.0, 0.0).radius(10.0)
        .bg(tk.statusbar_bg).backdrop_glass(tk.panel_glass * 0.90).specular_rim(tk.panel_rim * 0.55)
        .border(1.0, tk.panel_border).align(Align::Center).justify(Justify::SpaceBetween)
        .child(
            row().gap(12.0).align(Align::Center)
                .child(Text::new(format!("DrawCalls: {}", metrics.draw_calls)).size(11.0).mono().color(tk.tool_pill_dot))
                .child(Text::new(format!("Atlas: {:.2}% ({}) · Build: {:.2}ms", metrics.atlas_occupancy_pct, metrics.atlas_entries, metrics.frame_build_ms)).size(11.0).mono().color(tk.ai_text_secondary)),
        )
        .child(
            row().gap(12.0).align(Align::Center)
                .child(Text::new(theme_lbl).size(11.0).mono().color(tk.ai_inline_code))
                .child(Text::new(format!("Mode: {} · Key: {}", state.config.effective_mode_label(), mask_key_preview(&state.config.api_key))).size(11.0).mono().color(tk.ai_text_secondary))
                .child(Text::new(format!("{} · 0 Resident WV2", metrics.backend_label)).size(11.0).mono().color(tk.ai_text_muted)),
        )
}

pub fn build_overlays(state: &AgentAppState, ctx: &mut UiContext, _metrics: &EngineFrameMetrics) -> Vec<Element> {
    let tk = state.active_glass_tokens(ctx);
    let pal = tk.ui_palette;
    let mut out = Vec::with_capacity(2);
    let motion = state.modal_motion(state.glass_enabled || ctx.active_theme_id.is_dark());
    if state.settings_open || !motion.is_hidden() {
        let a = motion.content_alpha;
        let key_lbl = format!("API Key (当前: {}，留空保持不变)", mask_key_preview(&state.config.api_key));
        let body = col().gap(10.0)
            .child(
                row().align(Align::Center).justify(Justify::SpaceBetween)
                    .child(Text::new("服务提供商").size(12.5).color(pal.text_secondary.with_alpha(a)))
                    .child(button(ctx, WidgetId::from_label("cfg_provider"), ACT_SETTINGS_PROVIDER_CYCLE, state.draft_provider.label(), None, ButtonVariant::Secondary, false)),
            )
            .child(cfg_field(&pal, a, "Base URL", ID_CFG_BASE_URL, "https://generativelanguage.googleapis.com/v1beta"))
            .child(cfg_field(&pal, a, "Model", ID_CFG_MODEL, "gemini-4-neon / gemini-2.5-flash"))
            .child(cfg_field(&pal, a, &key_lbl, ID_CFG_API_KEY, "输入新 Key 以更新 (AIza**** / AQ.A****)"));
        let footer = row().gap(8.0)
            .child(button(ctx, WidgetId::from_label("cfg_clear"), ACT_SETTINGS_CLEAR_KEY, "清空 Key", None, ButtonVariant::Subtle, false))
            .child(button(ctx, WidgetId::from_label("cfg_cancel"), ACT_SETTINGS_CLOSE, "取消", None, ButtonVariant::Secondary, false))
            .child(button(ctx, WidgetId::from_label("cfg_save"), ACT_SETTINGS_SAVE, "保存配置", None, ButtonVariant::Primary, false));
        out.push(modal_view(&pal, &state.settings_modal_spec(), motion, WidgetId::from_label(ID_SETTINGS_BACKDROP), ACT_SETTINGS_BACKDROP, body.into(), Some(footer.into())).into());
    }
    if !state.toasts.is_empty() {
        out.push(toast_stack_view(&pal, &state.toasts, ToastAnchor::TopRight, WidgetId::from_label(ID_TOAST_BASE), ACT_DISMISS_TOAST).into());
    }
    out
}

fn cfg_field(pal: &ThemePalette, alpha: f32, title: &str, id: &str, ph: &str) -> Div {
    col().gap(4.0)
        .child(Text::new(title).size(12.0).color(pal.text_secondary.with_alpha(alpha)))
        .child(
            TextInput::new(WidgetId::from_label(id)).height(34.0).font_size(12.8).placeholder(ph)
                .style_colors(pal.bg_subtle, pal.border_default, pal.border_focus, pal.text_primary, pal.text_muted, pal.accent_primary),
        )
}
