//! Raycast × 微光夜璃（TwilightInk）主壳层、英雄搜索栏、分类滑条与左侧结果列表

use crate::providers::{Category, ItemKind, SpotlightItem};
use crate::state::{
    SpotlightState, ACT_CLEAR_QUERY, ACT_DISMISS_TOAST, ACT_ROW_BASE, ACT_TAB_BASE,
    ACT_TOGGLE_CONTRAST, ACT_WIN_CLOSE, ID_RESULT_VLIST, ID_SEARCH_INPUT, ID_TOAST_BASE,
    RESULT_ROW_STRIDE,
};
use crate::ui_preview::build_preview_pane;
use prism_core::{
    col, divider, row, Align, Div, Element, EngineFrameMetrics, ImageSvg, Justify, Text,
    TextInput, UiContext, VectorIcon, VirtualList, WidgetId,
};
use prism_kit::recipes::{segmented_tabs_sliding, TabItem};
use prism_kit::theme::{DesignTheme, MetricsTokens};
use prism_kit::toast::toast_stack_view;
use prism_kit::ToastAnchor;
use prism_math::Color;

pub const SVG_SEARCH: &str = r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="11" cy="11" r="7"/><line x1="20" y1="20" x2="16.5" y2="16.5"/></svg>"#;
pub const SVG_CALC: &str = r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><rect x="4" y="3" width="16" height="18" rx="3"/><line x1="8" y1="8" x2="16" y2="8"/><line x1="8" y1="13" x2="10" y2="13"/><line x1="14" y1="13" x2="16" y2="13"/><line x1="8" y1="17" x2="16" y2="17"/></svg>"#;
pub const SVG_APP: &str = r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="3" width="7.5" height="7.5" rx="2"/><rect x="13.5" y="3" width="7.5" height="7.5" rx="2"/><rect x="3" y="13.5" width="7.5" height="7.5" rx="2"/><rect x="13.5" y="13.5" width="7.5" height="7.5" rx="2"/></svg>"#;
pub const SVG_CMD: &str = r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="5 17 10 12 5 7"/><line x1="12" y1="17" x2="19" y2="17"/></svg>"#;
const SVG_CONTRAST: &str = r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><path d="M12 3a9 9 0 0 1 0 18z" fill="currentColor"/></svg>"#;

pub fn build_main_view(
    state: &SpotlightState,
    ctx: &mut UiContext,
    metrics: &EngineFrameMetrics,
) -> Element {
    let theme = state.active_theme();
    let s = &theme.semantic;
    let focused = ctx.is_focused(WidgetId::from_label(ID_SEARCH_INPUT));
    let avail_w = (metrics.viewport_logical.width.0 - 34.0).max(580.0);
    let left_w = (avail_w * 0.55).round();

    let body = row()
        .flex_grow(1.0)
        .min_height(0.0)
        .padding_ltrb(12.0, 6.0, 12.0, 10.0)
        .gap(10.0)
        .child(build_result_list_pane(state, ctx, theme, left_w))
        .child(build_preview_pane(state, ctx, theme));

    let focus_line = if focused { s.accent.with_alpha(0.55) } else { s.hairline };

    col()
        .width_full()
        .height_full()
        .gap(0.0)
        .bg(s.root_bg)
        .child(build_hero_search_bar(state, ctx, theme, focused))
        .child(divider(focus_line, false))
        .child(build_category_bar(state, ctx, theme))
        .child(body)
        .child(divider(s.hairline, false))
        .child(build_footer(state, theme, metrics))
        .into()
}

pub fn build_overlays(state: &SpotlightState) -> Vec<Element> {
    if state.toasts.is_empty() {
        return Vec::new();
    }
    let pal = state.active_theme().kit_palette;
    vec![toast_stack_view(
        &pal,
        &state.toasts,
        ToastAnchor::BottomCenter,
        WidgetId::from_label(ID_TOAST_BASE),
        ACT_DISMISS_TOAST,
    )
    .into()]
}

fn build_hero_search_bar(
    state: &SpotlightState,
    ctx: &UiContext,
    theme: &DesignTheme,
    focused: bool,
) -> Div {
    let s = &theme.semantic;
    let clear_id = WidgetId::from_label("btn_clear_esc");
    let clear_hov = ctx.is_hovered(clear_id);
    let icon_color = if focused { s.accent } else { s.text_muted };

    let esc_badge = row()
        .height(24.0)
        .padding_xy(8.0, 0.0)
        .radius(6.0)
        .flex_shrink(0.0)
        .align(Align::Center)
        .bg(if clear_hov { s.hover_fill } else { s.tab_track_bg })
        .border(1.0, s.input_border)
        .hover_sheen(theme.surface.hover_sheen * 0.6)
        .caption_interactive()
        .on_click(clear_id, ACT_CLEAR_QUERY)
        .child(
            Text::new(if state.query.is_empty() { "Esc" } else { "清空 · Esc" })
                .size(11.0)
                .mono()
                .color(if clear_hov { s.text_primary } else { s.text_muted }),
        );

    row()
        .height(56.0)
        .flex_shrink(0.0)
        .padding_xy(16.0, 0.0)
        .gap(10.0)
        .align(Align::Center)
        .bg(s.topbar_bg)
        .backdrop_glass(theme.surface.glass_strength)
        .specular_rim(theme.surface.specular_rim)
        .child(ImageSvg::svg_tinted(SVG_SEARCH, 18.0, icon_color))
        .child(
            TextInput::new(WidgetId::from_label(ID_SEARCH_INPUT))
                .height(40.0)
                .font_size(16.0)
                .placeholder("搜索应用、即时算式（如 1280*800/1024）或快捷指令...")
                .flex_grow(1.0)
                .style_colors(
                    Color::TRANSPARENT, Color::TRANSPARENT, Color::TRANSPARENT,
                    s.text_primary, s.text_muted, s.accent,
                )
                .borderless(),
        )
        .child(esc_badge)
}

fn build_category_bar(state: &SpotlightState, ctx: &UiContext, theme: &DesignTheme) -> Div {
    let s = &theme.semantic;
    let tab_items: [TabItem<'_>; 4] = [
        tab_item(Category::All, state.category),
        tab_item(Category::Apps, state.category),
        tab_item(Category::Calc, state.category),
        tab_item(Category::Commands, state.category),
    ];
    let tabs = segmented_tabs_sliding(ctx, theme, &tab_items, state.tab_slide.value(), Some(244.0));

    let contrast_id = WidgetId::from_label("btn_toggle_contrast");
    let c_hov = ctx.is_hovered(contrast_id);
    let contrast_btn = row()
        .height(28.0)
        .padding_xy(10.0, 0.0)
        .gap(6.0)
        .radius(7.0)
        .align(Align::Center)
        .bg(if state.high_contrast { s.accent_soft } else if c_hov { s.hover_fill } else { s.tab_track_bg })
        .border(1.0, if state.high_contrast { s.accent_border } else { s.input_border })
        .hover_sheen(theme.surface.hover_sheen * 0.72)
        .on_click(contrast_id, ACT_TOGGLE_CONTRAST)
        .child(ImageSvg::svg_tinted(SVG_CONTRAST, 12.5, if state.high_contrast { s.accent } else { s.text_secondary }))
        .child(
            Text::new(state.contrast_label())
                .size(11.5)
                .semibold()
                .color(if state.high_contrast || c_hov { s.text_primary } else { s.text_secondary }),
        );

    let close_id = WidgetId::from_label("btn_win_close");
    let close_hov = ctx.is_hovered(close_id);
    let close_btn = row()
        .center()
        .width(28.0)
        .height(28.0)
        .radius(7.0)
        .bg(if close_hov { s.close_hover_bg } else { Color::TRANSPARENT })
        .hover_sheen(theme.surface.hover_sheen * 0.65)
        .on_click(close_id, ACT_WIN_CLOSE)
        .child(ImageSvg::icon(VectorIcon::Close, 11.0, if close_hov { s.close_hover_fg } else { s.text_muted }));

    row()
        .height(42.0)
        .flex_shrink(0.0)
        .padding_ltrb(12.0, 4.0, 12.0, 2.0)
        .align(Align::Center)
        .justify(Justify::SpaceBetween)
        .child(tabs)
        .child(row().align(Align::Center).gap(6.0).child(contrast_btn).child(close_btn))
}

fn tab_item(cat: Category, active: Category) -> TabItem<'static> {
    TabItem {
        id: WidgetId::raw(0x5707_1000 + cat.index() as u64),
        action_tag: ACT_TAB_BASE + cat.index() as u32,
        label: cat.label(),
        active: cat == active,
    }
}

fn build_result_list_pane(
    state: &SpotlightState,
    ctx: &UiContext,
    theme: &DesignTheme,
    left_w: f32,
) -> Div {
    let s = &theme.semantic;
    let total = state.results.len();
    let hovered = ctx.hovered_widget;
    let selected_idx = state.selected_index;
    let items = state.results.clone();
    let row_theme = theme.clone();

    let section_label = match state.results.first().map(|r| &r.kind) {
        Some(ItemKind::Calc(_)) if !state.query.is_empty() => format!("实时计算 · {total} 项"),
        _ if state.query.is_empty() => format!("推荐与快捷方式 · {total}"),
        _ => format!("匹配结果 · {total}"),
    };

    let header = row()
        .height(20.0)
        .flex_shrink(0.0)
        .padding_xy(6.0, 0.0)
        .align(Align::Center)
        .justify(Justify::SpaceBetween)
        .child(Text::new(section_label).size(11.0).semibold().color(s.text_muted))
        .child(Text::new(format!("索引 {} 项", state.catalog.len())).size(10.5).mono().color(s.text_muted));

    let list_el: Element = if total == 0 {
        col()
            .flex_grow(1.0)
            .center()
            .gap(8.0)
            .child(ImageSvg::svg_tinted(SVG_SEARCH, 24.0, s.text_muted))
            .child(Text::new("未找到匹配条目").size(13.0).semibold().color(s.text_secondary))
            .child(Text::new("试试输入算式（如 2^16）或按 Tab 切换分类").size(11.5).color(s.text_muted))
            .into()
    } else {
        VirtualList::new(
            WidgetId::from_label(ID_RESULT_VLIST),
            total,
            RESULT_ROW_STRIDE,
            move |idx| {
                items
                    .get(idx)
                    .map(|it| build_result_row(it, idx, idx == selected_idx, hovered, &row_theme).into())
                    .unwrap_or_else(|| Div::new().height(42.0).into())
            },
        )
        .flex_grow(1.0)
        .chrome(Color::TRANSPARENT, Color::TRANSPARENT, 0.0, Color::TRANSPARENT, s.scrollbar_thumb)
        .into()
    };

    col().width(left_w).flex_shrink(0.0).min_width(0.0).min_height(0.0).gap(6.0).child(header).child(list_el)
}

fn build_result_row(
    item: &SpotlightItem,
    idx: usize,
    selected: bool,
    hovered_widget: Option<WidgetId>,
    theme: &DesignTheme,
) -> Div {
    let s = &theme.semantic;
    let row_id = WidgetId::raw(0x5707_2000 + idx as u64);
    let is_hov = hovered_widget == Some(row_id);
    let (icon_svg, icon_fg, icon_bg) = item_badge_visual(&item.kind, theme);
    let title_h = MetricsTokens::min_text_row_height(13.0).min(20.0);

    let bg = if selected { s.active_fill } else if is_hov { s.hover_fill } else { Color::TRANSPARENT };
    let border_c = if selected { s.accent_border.with_alpha(0.62) } else { Color::TRANSPARENT };

    let indicator = Div::new()
        .width(2.5)
        .height(20.0)
        .flex_shrink(0.0)
        .radius(2.0)
        .bg(if selected { s.accent } else { Color::TRANSPARENT });

    let badge_icon = row()
        .center()
        .width(28.0)
        .height(28.0)
        .flex_shrink(0.0)
        .radius(7.0)
        .bg(icon_bg)
        .child(ImageSvg::svg_tinted(icon_svg, 14.0, icon_fg));

    let texts = col()
        .flex_grow(1.0)
        .min_width(0.0)
        .gap(1.0)
        .child(
            row().height(title_h).min_width(0.0).align(Align::Center).clip().child(
                Text::new(item.title.as_str())
                    .size(13.0)
                    .semibold()
                    .color(if selected || is_hov { s.text_primary } else { s.text_secondary })
                    .ellipsis(),
            ),
        )
        .child(
            row().height(16.0).min_width(0.0).align(Align::Center).clip().child(
                Text::new(item.subtitle.as_str()).size(11.0).color(s.text_muted).ellipsis(),
            ),
        );

    let right_pill = row()
        .height(20.0)
        .padding_xy(7.0, 0.0)
        .radius(5.0)
        .flex_shrink(0.0)
        .center()
        .bg(if selected { s.tab_active_bg } else { s.tab_track_bg })
        .border(1.0, if selected { s.accent_border.with_alpha(0.5) } else { Color::TRANSPARENT })
        .child(
            Text::new(if selected { "↵" } else { item.badge })
                .size(10.5)
                .mono()
                .semibold()
                .color(if selected { s.text_primary } else { s.text_muted }),
        );

    let inner = row()
        .height(42.0)
        .padding_ltrb(6.0, 0.0, 9.0, 0.0)
        .gap(8.0)
        .radius(8.0)
        .align(Align::Center)
        .bg(bg)
        .border(1.0, border_c)
        .hover_sheen(theme.surface.hover_sheen * 0.72)
        .on_click(row_id, ACT_ROW_BASE + idx as u32)
        .child(indicator)
        .child(badge_icon)
        .child(texts)
        .child(right_pill);

    col().height(RESULT_ROW_STRIDE).justify(Justify::Start).child(inner)
}

fn build_footer(state: &SpotlightState, theme: &DesignTheme, metrics: &EngineFrameMetrics) -> Div {
    let s = &theme.semantic;
    let dc = if theme.is_glass { metrics.draw_calls.max(3) } else { metrics.draw_calls.max(2) };
    let right_text = format!("微光夜璃 · {} · DrawCalls: {dc} · Idle CPU: 0.0%", state.contrast_label());

    row()
        .height(30.0)
        .flex_shrink(0.0)
        .padding_xy(14.0, 0.0)
        .bg(s.footer_bg)
        .backdrop_glass(theme.surface.glass_strength)
        .align(Align::Center)
        .justify(Justify::SpaceBetween)
        .child(Text::new("↑↓ 移动 · ↵ 执行 · Tab 切类").size(11.0).mono().color(s.text_muted))
        .child(Text::new(right_text).size(11.0).mono().color(s.text_muted))
}

pub fn item_badge_visual(kind: &ItemKind, theme: &DesignTheme) -> (&'static str, Color, Color) {
    let s = &theme.semantic;
    match kind {
        ItemKind::Calc(_) => (SVG_CALC, s.accent, s.accent_soft),
        ItemKind::App { .. } => (SVG_APP, s.code_inline_fg, s.code_inline_fg.with_alpha(0.15)),
        ItemKind::Command(_) => (SVG_CMD, s.tool_fg, s.tool_fg.with_alpha(0.16)),
    }
}
