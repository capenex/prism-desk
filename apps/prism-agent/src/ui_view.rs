//! 齐边无缝三栏主壳层（44px 极简顶栏 + 1px 发丝线三栏骨架 + 28px 极安静底栏 + 标准外观浮窗叠层）

use crate::agent_worker::mask_key_preview;
use crate::state::{
    AgentAppState, ACT_DISMISS_TOAST, ACT_OPEN_SETTINGS, ACT_SETTINGS_BACKDROP,
    ACT_SETTINGS_CLEAR_KEY, ACT_SETTINGS_CLOSE, ACT_SETTINGS_PROVIDER_CYCLE, ACT_SETTINGS_SAVE,
    ACT_TOGGLE_POPOVER, ACT_TOGGLE_RIGHT_PANEL, ACT_WIN_CLOSE, ACT_WIN_MAX, ACT_WIN_MIN,
    APPEARANCE_ACTIONS, DRAG_LEFT_SPLITTER, DRAG_RIGHT_SPLITTER, ID_CFG_API_KEY, ID_CFG_BASE_URL,
    ID_CFG_MODEL, ID_LEFT_SPLITTER, ID_RIGHT_SPLITTER, ID_SETTINGS_BACKDROP, ID_TOAST_BASE,
};
use crate::ui_chat::build_center_stage;
use crate::ui_panels::{build_left_sidebar, build_right_inspector};
use prism_core::{
    col, divider, row, Align, Div, Element, EngineFrameMetrics, ImageSvg, Justify, Text,
    TextInput, ThemePalette, UiContext, WidgetId,
};
use prism_kit::modal::modal_view;
use prism_kit::recipes::{
    appearance_popover_tabbed, ghost_button, ghost_icon_button, primary_button, secondary_button,
    splitter_handle, SplitterAxis,
};
use prism_kit::theme::DesignTheme;
use prism_kit::toast::toast_stack_view;
use prism_kit::ToastAnchor;
use prism_math::Color;

const PRISM_TRIANGLE_SVG: &str = r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"><polygon points="12 3 21 19 3 19"/></svg>"#;
const APPEARANCE_SPARKLE_SVG: &str = r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round"><polygon points="12 2.5 14.5 9.5 21.5 12 14.5 14.5 12 21.5 9.5 14.5 2.5 12 9.5 9.5"/></svg>"#;
const SETTINGS_GEAR_SVG: &str = r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="3.2"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 0 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 0 1-2.83-2.83l.06-.06A1.65 1.65 0 0 0 4.68 15a1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 0 1 2.83-2.83l.06.06A1.65 1.65 0 0 0 9 4.68a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 0 1 2.83 2.83l-.06.06A1.65 1.65 0 0 0 19.4 9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/></svg>"#;
const INSPECTOR_ICON_SVG: &str = r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="4" width="18" height="16" rx="2.5"/><line x1="15" y1="4" x2="15" y2="20"/></svg>"#;
const WIN_MIN_SVG: &str = r#"<svg viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"><line x1="2" y1="6" x2="10" y2="6"/></svg>"#;
const WIN_MAX_SVG: &str = r#"<svg viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round"><rect x="2.1" y="2.1" width="7.8" height="7.8" rx="1.3"/></svg>"#;
const WIN_CLOSE_SVG: &str = r#"<svg viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"><line x1="2.3" y1="2.3" x2="9.7" y2="9.7"/><line x1="9.7" y1="2.3" x2="2.3" y2="9.7"/></svg>"#;

pub fn build_main_view(
    state: &AgentAppState,
    ctx: &mut UiContext,
    _metrics: &EngineFrameMetrics,
) -> Element {
    let theme = state.active_theme();
    let s = &theme.semantic;

    let mut body = row()
        .flex_grow(1.0)
        .min_height(0.0)
        .gap(0.0)
        .child(build_left_sidebar(state, ctx, theme))
        .child(splitter_handle(
            ctx,
            theme,
            WidgetId::from_label(ID_LEFT_SPLITTER),
            DRAG_LEFT_SPLITTER,
            SplitterAxis::Horizontal,
        ))
        .child(build_center_stage(state, ctx, theme));

    if state.animator.inspector_visible() {
        let insp_p = state.animator.inspector_t();
        body = body
            .child(
                splitter_handle(
                    ctx,
                    theme,
                    WidgetId::from_label(ID_RIGHT_SPLITTER),
                    DRAG_RIGHT_SPLITTER,
                    SplitterAxis::Horizontal,
                )
                .opacity(insp_p),
            )
            .child(build_right_inspector(state, ctx, theme, insp_p));
    }

    col()
        .width_full()
        .height_full()
        .gap(0.0)
        .bg(s.root_bg)
        .child(build_topbar(state, ctx, theme))
        .child(divider(s.hairline, false))
        .child(body)
        .child(divider(s.hairline, false))
        .child(build_footer(state, theme))
        .into()
}

fn build_topbar(state: &AgentAppState, ctx: &UiContext, theme: &DesignTheme) -> Div {
    let s = &theme.semantic;
    let preset = state.theme_engine.preset();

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
                .radius(theme.metrics.radius_sm)
                .bg(s.accent_soft)
                .child(ImageSvg::svg_tinted(PRISM_TRIANGLE_SVG, 14.0, s.accent)),
        )
        .child(Text::new("Prism Coder").size(13.5).semibold().color(s.text_primary))
        .child(Text::new("/").size(12.0).color(s.text_muted))
        .child(Text::new(state.workspace_name.as_str()).size(12.0).mono().color(s.text_secondary))
        .child(
            row()
                .padding_ltrb(4.0, 0.0, 0.0, 0.0)
                .align(Align::Center)
                .gap(6.0)
                .child(Div::new().width(6.0).height(6.0).radius(999.0).bg(s.status_success))
                .child(Text::new("沙箱锁定").size(11.5).color(s.text_muted)),
        );

    let btn_sheen = theme.surface.hover_sheen * 0.72;
    let mut appearance_btn = ghost_icon_button(
        ctx,
        theme,
        WidgetId::from_label("btn_appearance_popover"),
        ACT_TOGGLE_POPOVER,
        ImageSvg::svg_tinted(APPEARANCE_SPARKLE_SVG, 13.5, s.accent),
        preset.label(),
        state.popover_open,
    )
    .hover_sheen(btn_sheen)
    .caption_interactive();
    if theme.surface.liquid_lens > 0.005 {
        let app_wid = WidgetId::from_label("btn_appearance_popover");
        let app_hov = ctx.is_hovered(app_wid);
        let pill_bg = if state.popover_open || app_hov {
            s.secondary_btn_hover_bg
        } else {
            s.secondary_btn_bg
        };
        let pill_bdr = if state.popover_open {
            s.accent_border
        } else {
            s.secondary_btn_border
        };
        appearance_btn = appearance_btn
            .padding_xy(11.0, 0.0)
            .radius(999.0)
            .bg(pill_bg)
            .border(1.0, pill_bdr)
            .shadow(8.0, 2.0, s.secondary_btn_shadow)
            .backdrop_glass(0.94)
            .liquid_lens(theme.surface.liquid_lens * 0.90)
            .specular_rim(if theme.is_light { 0.76 } else { 0.86 })
            .hover_sheen(theme.surface.hover_sheen);
    }

    let settings_wid = WidgetId::from_label("btn_open_settings");
    let settings_fg = if state.settings_open || ctx.is_hovered(settings_wid) {
        s.text_primary
    } else {
        s.text_secondary
    };
    let settings_btn = ghost_icon_button(
        ctx,
        theme,
        settings_wid,
        ACT_OPEN_SETTINGS,
        ImageSvg::svg_tinted(SETTINGS_GEAR_SVG, 14.0, settings_fg),
        "设置",
        state.settings_open,
    )
    .hover_sheen(btn_sheen)
    .caption_interactive();

    let insp_wid = WidgetId::from_label("btn_toggle_inspector");
    let insp_fg = if state.right_panel_open || ctx.is_hovered(insp_wid) {
        s.text_primary
    } else {
        s.text_secondary
    };
    let inspector_btn = ghost_icon_button(
        ctx,
        theme,
        insp_wid,
        ACT_TOGGLE_RIGHT_PANEL,
        ImageSvg::svg_tinted(INSPECTOR_ICON_SVG, 14.0, insp_fg),
        "检视",
        state.right_panel_open,
    )
    .hover_sheen(btn_sheen)
    .caption_interactive();

    let right = row()
        .align(Align::Center)
        .gap(4.0)
        .child(appearance_btn)
        .child(settings_btn)
        .child(inspector_btn)
        .child(
            row()
                .padding_xy(6.0, 0.0)
                .align(Align::Center)
                .child(Div::new().width(1.0).height(14.0).bg(s.input_border)),
        )
        .child(win_chrome_btn(ctx, theme, "win_min", ACT_WIN_MIN, WIN_MIN_SVG, false))
        .child(win_chrome_btn(ctx, theme, "win_max", ACT_WIN_MAX, WIN_MAX_SVG, false))
        .child(win_chrome_btn(ctx, theme, "win_close", ACT_WIN_CLOSE, WIN_CLOSE_SVG, true));

    row()
        .height(44.0)
        .flex_shrink(0.0)
        .padding_xy(14.0, 0.0)
        .bg(s.topbar_bg)
        .backdrop_glass(theme.surface.glass_strength)
        .align(Align::Center)
        .justify(Justify::SpaceBetween)
        .child(left)
        .child(right)
}

fn win_chrome_btn(
    ctx: &UiContext,
    theme: &DesignTheme,
    id: &str,
    tag: u32,
    svg_icon: &'static str,
    danger: bool,
) -> Div {
    let s = &theme.semantic;
    let wid = WidgetId::from_label(id);
    let hov = ctx.is_hovered(wid);
    let bg = if hov && danger {
        s.close_hover_bg
    } else if hov {
        s.hover_fill
    } else {
        Color::TRANSPARENT
    };
    let fg = if hov && danger {
        s.close_hover_fg
    } else if hov {
        s.text_primary
    } else {
        s.text_secondary
    };
    row()
        .center()
        .width(32.0)
        .height(theme.metrics.control_sm)
        .radius(theme.metrics.radius_sm)
        .bg(bg)
        .hover_sheen(theme.surface.hover_sheen * 0.65)
        .on_click(wid, tag)
        .caption_interactive()
        .child(ImageSvg::svg_tinted(svg_icon, 12.0, fg))
}

fn build_footer(state: &AgentAppState, theme: &DesignTheme) -> Div {
    let s = &theme.semantic;
    let preset = state.theme_engine.preset();

    row()
        .height(28.0)
        .flex_shrink(0.0)
        .padding_xy(14.0, 0.0)
        .bg(s.footer_bg)
        .backdrop_glass(theme.surface.glass_strength)
        .align(Align::Center)
        .justify(Justify::SpaceBetween)
        .child(
            Text::new("沙箱就绪 · Enter 发送 · F12 性能面板")
                .size(11.5)
                .color(s.text_muted),
        )
        .child(
            row()
                .align(Align::Center)
                .gap(8.0)
                .child(Text::new(state.mode_label_zh()).size(11.5).color(s.text_secondary))
                .child(Text::new("·").size(11.5).color(s.text_muted))
                .child(Text::new(preset.label()).size(11.5).color(s.text_muted)),
        )
}

pub fn build_overlays(
    state: &AgentAppState,
    ctx: &mut UiContext,
    _metrics: &EngineFrameMetrics,
) -> Vec<Element> {
    let theme = state.active_theme();
    let pal = theme.kit_palette;
    let mut out = Vec::with_capacity(3);

    if state.popover_open || state.animator.popover_visible() {
        out.push(
            appearance_popover_tabbed(
                ctx,
                &state.theme_engine,
                state.animator.popover_t(),
                state.appearance_tab,
                state.animator.appearance_tab_slide.value(),
                state.animator.tier_tab_slide.value(),
                &APPEARANCE_ACTIONS,
            )
            .into(),
        );
    }

    let motion = state.modal_motion(!theme.is_light);
    if state.settings_open || !motion.is_hidden() {
        let mut modal_theme = theme.clone();
        modal_theme.surface.liquid_lens = 0.0;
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
                    .child(secondary_button(
                        ctx,
                        &modal_theme,
                        WidgetId::from_label("cfg_provider"),
                        ACT_SETTINGS_PROVIDER_CYCLE,
                        state.draft_provider.label(),
                        false,
                    )),
            )
            .child(cfg_field(&pal, a, "Base URL", ID_CFG_BASE_URL, "https://generativelanguage.googleapis.com/v1beta"))
            .child(cfg_field(&pal, a, "Model", ID_CFG_MODEL, "gemini-4-neon / gemini-2.5-flash"))
            .child(cfg_field(&pal, a, &key_lbl, ID_CFG_API_KEY, "输入新 Key 以更新 (AIza**** / AQ.A****)"));
        let footer = row()
            .gap(8.0)
            .align(Align::Center)
            .child(ghost_button(ctx, &modal_theme, WidgetId::from_label("cfg_clear"), ACT_SETTINGS_CLEAR_KEY, "清空 Key", false))
            .child(secondary_button(ctx, &modal_theme, WidgetId::from_label("cfg_cancel"), ACT_SETTINGS_CLOSE, "取消", false))
            .child(primary_button(ctx, &modal_theme, WidgetId::from_label("cfg_save"), ACT_SETTINGS_SAVE, "保存配置", None));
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
                .height(32.0)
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
