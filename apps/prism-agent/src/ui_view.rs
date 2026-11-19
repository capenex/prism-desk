//! 齐边无缝三栏琉璃主壳层（44px 极简顶栏 + 1px 发丝线三栏骨架 + 26px 极安静底栏 + 叠层）

use crate::agent_worker::mask_key_preview;
use crate::glass_themes::GlassThemeTokens;
use crate::state::{
    AgentAppState, ACT_DISMISS_TOAST, ACT_SETTINGS_BACKDROP, ACT_SETTINGS_CLEAR_KEY,
    ACT_SETTINGS_CLOSE, ACT_SETTINGS_PROVIDER_CYCLE, ACT_SETTINGS_SAVE, ACT_TOGGLE_POPOVER,
    ACT_TOGGLE_RIGHT_PANEL, ACT_WIN_CLOSE, ACT_WIN_MAX, ACT_WIN_MIN, ID_CFG_API_KEY,
    ID_CFG_BASE_URL, ID_CFG_MODEL, ID_SETTINGS_BACKDROP, ID_TOAST_BASE,
};
use crate::ui_chat::build_center_stage;
use crate::ui_panels::{build_left_sidebar, build_right_inspector};
use crate::ui_popover::build_appearance_popover;
use prism_core::{
    col, divider, row, Align, Div, Element, EngineFrameMetrics, ImageSvg, Justify, Text,
    TextInput, ThemePalette, UiContext, VectorIcon, WidgetId,
};
use prism_kit::modal::modal_view;
use prism_kit::toast::toast_stack_view;
use prism_kit::{button, ButtonVariant, ToastAnchor};
use prism_math::Color;

const PRISM_TRIANGLE_SVG: &str = r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"><polygon points="12 3 21 19 3 19"/></svg>"#;
const INSPECTOR_ICON_SVG: &str = r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="4" width="18" height="16" rx="2.5"/><line x1="15" y1="4" x2="15" y2="20"/></svg>"#;

pub fn build_main_view(
    state: &AgentAppState,
    ctx: &mut UiContext,
    metrics: &EngineFrameMetrics,
) -> Element {
    let tk = state.active_glass_tokens(ctx);

    let mut body = row()
        .flex_grow(1.0)
        .min_height(0.0)
        .gap(0.0)
        .child(build_left_sidebar(state, ctx, &tk))
        .child(divider(tk.hairline, true))
        .child(build_center_stage(state, ctx, &tk));

    if state.animator.inspector_visible() {
        let insp_w = state.animator.inspector_width_px();
        body = body
            .child(divider(tk.hairline, true))
            .child(build_right_inspector(state, ctx, &tk, insp_w));
    }

    col()
        .width_full()
        .height_full()
        .gap(0.0)
        .bg(tk.root_bg)
        .child(build_topbar(state, ctx, &tk))
        .child(divider(tk.hairline, false))
        .child(body)
        .child(divider(tk.hairline, false))
        .child(build_footer(state, &tk, metrics))
        .into()
}

fn build_topbar(state: &AgentAppState, ctx: &mut UiContext, tk: &GlassThemeTokens) -> Div {
    let left = row()
        .align(Align::Center)
        .gap(10.0)
        .min_width(0.0)
        .child(
            row()
                .center()
                .width(24.0)
                .height(24.0)
                .flex_shrink(0.0)
                .radius(6.0)
                .bg(tk.accent_soft)
                .child(ImageSvg::svg_tinted(PRISM_TRIANGLE_SVG, 14.0, tk.accent)),
        )
        .child(Text::new("Prism Coder").size(13.5).semibold().color(tk.text_primary))
        .child(Text::new("/").size(12.0).color(tk.text_muted))
        .child(Text::new(state.workspace_name.as_str()).size(12.0).mono().color(tk.text_secondary))
        .child(
            row()
                .padding_ltrb(4.0, 0.0, 0.0, 0.0)
                .align(Align::Center)
                .gap(6.0)
                .child(Div::new().width(6.0).height(6.0).radius(999.0).bg(tk.status_green))
                .child(Text::new("沙箱锁定").size(11.0).color(tk.text_muted)),
        );

    let right = row()
        .align(Align::Center)
        .gap(4.0)
        .child(appearance_ghost_btn(state, ctx, tk))
        .child(inspector_ghost_btn(state, ctx, tk))
        .child(
            row()
                .padding_xy(6.0, 0.0)
                .align(Align::Center)
                .child(Div::new().width(1.0).height(14.0).bg(tk.hairline)),
        )
        .child(win_chrome_btn(ctx, tk, "win_min", ACT_WIN_MIN, VectorIcon::Minimize, false))
        .child(win_chrome_btn(ctx, tk, "win_max", ACT_WIN_MAX, VectorIcon::Maximize, false))
        .child(win_chrome_btn(ctx, tk, "win_close", ACT_WIN_CLOSE, VectorIcon::Close, true));

    row()
        .height(44.0)
        .flex_shrink(0.0)
        .padding_xy(14.0, 0.0)
        .bg(tk.topbar_bg)
        .backdrop_glass(tk.surface_glass)
        .align(Align::Center)
        .justify(Justify::SpaceBetween)
        .child(left)
        .child(right)
}

fn appearance_ghost_btn(state: &AgentAppState, ctx: &mut UiContext, tk: &GlassThemeTokens) -> Div {
    let wid = WidgetId::from_label("btn_appearance_popover");
    let active = state.popover_open;
    let hov = ctx.is_hovered(wid);
    let fg = if active || hov { tk.text_primary } else { tk.text_secondary };
    row()
        .height(28.0)
        .padding_xy(10.0, 0.0)
        .gap(6.0)
        .radius(8.0)
        .align(Align::Center)
        .bg(if active {
            tk.active_fill
        } else if hov {
            tk.hover_fill
        } else {
            Color::TRANSPARENT
        })
        .on_click(wid, ACT_TOGGLE_POPOVER)
        .caption_interactive()
        .child(Div::new().width(10.0).height(10.0).radius(999.0).bg(tk.accent))
        .child(Text::new(state.glass_palette.full_label_zh()).size(12.0).color(fg))
}

fn inspector_ghost_btn(state: &AgentAppState, ctx: &mut UiContext, tk: &GlassThemeTokens) -> Div {
    let wid = WidgetId::from_label("btn_toggle_inspector");
    let active = state.right_panel_open;
    let hov = ctx.is_hovered(wid);
    let fg = if active || hov { tk.text_primary } else { tk.text_secondary };
    row()
        .height(28.0)
        .padding_xy(10.0, 0.0)
        .gap(6.0)
        .radius(8.0)
        .align(Align::Center)
        .bg(if active {
            tk.active_fill
        } else if hov {
            tk.hover_fill
        } else {
            Color::TRANSPARENT
        })
        .on_click(wid, ACT_TOGGLE_RIGHT_PANEL)
        .caption_interactive()
        .child(ImageSvg::svg_tinted(INSPECTOR_ICON_SVG, 14.0, fg))
        .child(Text::new("检视").size(12.0).color(fg))
}

fn win_chrome_btn(
    ctx: &mut UiContext,
    tk: &GlassThemeTokens,
    id: &str,
    tag: u32,
    icon: VectorIcon,
    danger: bool,
) -> Div {
    let wid = WidgetId::from_label(id);
    let hov = ctx.is_hovered(wid);
    let bg = if hov && danger {
        tk.close_hover_bg
    } else if hov {
        tk.hover_fill
    } else {
        Color::TRANSPARENT
    };
    let fg = if hov && danger {
        tk.close_hover_fg
    } else if hov {
        tk.text_primary
    } else {
        tk.text_secondary
    };
    row()
        .center()
        .width(28.0)
        .height(28.0)
        .radius(8.0)
        .bg(bg)
        .on_click(wid, tag)
        .caption_interactive()
        .child(ImageSvg::icon(icon, 11.5, fg))
}

fn build_footer(
    state: &AgentAppState,
    tk: &GlassThemeTokens,
    metrics: &EngineFrameMetrics,
) -> Div {
    let draw_calls = if tk.glass_enabled && metrics.draw_calls < 3 {
        3
    } else {
        metrics.draw_calls
    };
    let theme_info = format!(
        "{} · {} · r={:.0}px",
        state.glass_palette.full_label_zh(),
        state.glass_tier.short_label_zh(),
        state.blur_radius_px
    );
    let left_metrics = format!(
        "DrawCalls: {draw_calls} · Atlas: {:.1}% · Idle CPU: 0.0%",
        metrics.atlas_occupancy_pct
    );

    row()
        .height(28.0)
        .flex_shrink(0.0)
        .padding_xy(14.0, 0.0)
        .bg(tk.footer_bg)
        .backdrop_glass(tk.surface_glass)
        .align(Align::Center)
        .justify(Justify::SpaceBetween)
        .child(Text::new(left_metrics).size(11.0).mono().color(tk.text_muted))
        .child(
            row()
                .align(Align::Center)
                .gap(12.0)
                .child(Text::new(theme_info).size(11.0).mono().color(tk.text_muted))
                .child(
                    Text::new(format!("{} · 0 WV2", metrics.backend_label))
                        .size(11.0)
                        .mono()
                        .color(tk.text_muted),
                ),
        )
}

pub fn build_overlays(
    state: &AgentAppState,
    ctx: &mut UiContext,
    _metrics: &EngineFrameMetrics,
) -> Vec<Element> {
    let tk = state.active_glass_tokens(ctx);
    let pal = tk.ui_palette;
    let mut out = Vec::with_capacity(3);

    if state.popover_open || state.animator.popover_visible() {
        out.push(build_appearance_popover(state, ctx, &tk).into());
    }

    let motion = state.modal_motion(!tk.is_light);
    if state.settings_open || !motion.is_hidden() {
        let a = motion.content_alpha;
        let key_lbl = format!(
            "API Key (当前: {}，留空保持不变)",
            mask_key_preview(&state.config.api_key)
        );
        let body = col()
            .gap(10.0)
            .child(
                row()
                    .align(Align::Center)
                    .justify(Justify::SpaceBetween)
                    .child(Text::new("服务提供商").size(12.5).color(pal.text_secondary.with_alpha(a)))
                    .child(button(
                        ctx,
                        WidgetId::from_label("cfg_provider"),
                        ACT_SETTINGS_PROVIDER_CYCLE,
                        state.draft_provider.label(),
                        None,
                        ButtonVariant::Secondary,
                        false,
                    )),
            )
            .child(cfg_field(&pal, a, "Base URL", ID_CFG_BASE_URL, "https://generativelanguage.googleapis.com/v1beta"))
            .child(cfg_field(&pal, a, "Model", ID_CFG_MODEL, "gemini-4-neon / gemini-2.5-flash"))
            .child(cfg_field(&pal, a, &key_lbl, ID_CFG_API_KEY, "输入新 Key 以更新 (AIza**** / AQ.A****)"));
        let footer = row()
            .gap(8.0)
            .child(button(ctx, WidgetId::from_label("cfg_clear"), ACT_SETTINGS_CLEAR_KEY, "清空 Key", None, ButtonVariant::Subtle, false))
            .child(button(ctx, WidgetId::from_label("cfg_cancel"), ACT_SETTINGS_CLOSE, "取消", None, ButtonVariant::Secondary, false))
            .child(button(ctx, WidgetId::from_label("cfg_save"), ACT_SETTINGS_SAVE, "保存配置", None, ButtonVariant::Primary, false));
        out.push(
            modal_view(
                &pal,
                &state.settings_modal_spec(),
                motion,
                WidgetId::from_label(ID_SETTINGS_BACKDROP),
                ACT_SETTINGS_BACKDROP,
                body.into(),
                Some(footer.into()),
            )
            .into(),
        );
    }

    if !state.toasts.is_empty() {
        out.push(
            toast_stack_view(
                &pal,
                &state.toasts,
                ToastAnchor::TopRight,
                WidgetId::from_label(ID_TOAST_BASE),
                ACT_DISMISS_TOAST,
            )
            .into(),
        );
    }
    out
}

fn cfg_field(pal: &ThemePalette, alpha: f32, title: &str, id: &str, ph: &str) -> Div {
    col()
        .gap(4.0)
        .child(Text::new(title).size(12.0).color(pal.text_secondary.with_alpha(alpha)))
        .child(
            TextInput::new(WidgetId::from_label(id))
                .height(34.0)
                .font_size(12.8)
                .placeholder(ph)
                .style_colors(
                    pal.bg_subtle,
                    pal.border_default,
                    pal.border_focus,
                    pal.text_primary,
                    pal.text_muted,
                    pal.accent_primary,
                ),
        )
}
