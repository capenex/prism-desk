//! Track C leaf: Frameless titlebar, 4-theme pill, rich escape-hatch button, and tab strip.

use crate::contract::{
    LuminaState, ACT_CLOSE_TAB_BASE, ACT_CYCLE_THEME, ACT_NEW_TAB, ACT_OPEN_RICH_PREVIEW,
    ACT_OPEN_SEARCH, ACT_SELECT_TAB_BASE, ACT_TOGGLE_SIDEBAR, ACT_TOGGLE_THEME_GALLERY,
    ACT_TOGGLE_TOC, ACT_TOGGLE_VIEW_MODE, ACT_WIN_CLOSE, ACT_WIN_MAXIMIZE, ACT_WIN_MINIMIZE,
};
use prism_core::{
    col, label, row, spacer, Align, Div, ImageSvg, Justify, Text, ThemePalette, UiContext,
    VectorIcon, WidgetId,
};
use prism_kit::{button, status_badge, window_control_button, ButtonVariant};

pub fn build_topbar_and_tabs(
    state: &LuminaState,
    ctx: &mut UiContext,
    pal: &ThemePalette,
) -> Div {
    let view_mode_label = state
        .active_tab()
        .map(|t| t.view_mode.label())
        .unwrap_or("阅读");

    let title_bar = row()
        .height(42.0)
        .padding_xy(12.0, 0.0)
        .align(Align::Center)
        .justify(Justify::SpaceBetween)
        .bg(pal.bg_elevated)
        .border(1.0, pal.border_subtle)
        .child(
            row()
                .align(Align::Center)
                .gap(8.0)
                .child(ImageSvg::icon(VectorIcon::PrismMark, 18.0, pal.accent_primary))
                .child(Text::new("Lumina MD").size(13.5).semibold().color(pal.text_primary))
                .child(status_badge(
                    "PURE GPU",
                    pal.accent_primary,
                    pal.accent_subtle,
                    pal.accent_muted,
                ))
                .child(button(
                    ctx,
                    WidgetId::from_label("btn_sidebar"),
                    ACT_TOGGLE_SIDEBAR,
                    "目录",
                    None,
                    ButtonVariant::Subtle,
                    true,
                ))
                .child(button(
                    ctx,
                    WidgetId::from_label("btn_toc"),
                    ACT_TOGGLE_TOC,
                    "大纲",
                    None,
                    ButtonVariant::Subtle,
                    true,
                )),
        )
        .child(
            row()
                .align(Align::Center)
                .gap(6.0)
                .child(button(
                    ctx,
                    WidgetId::from_label("btn_view_mode"),
                    ACT_TOGGLE_VIEW_MODE,
                    view_mode_label,
                    None,
                    ButtonVariant::Secondary,
                    true,
                ))
                .child(button(
                    ctx,
                    WidgetId::from_label("btn_search"),
                    ACT_OPEN_SEARCH,
                    "搜索",
                    None,
                    ButtonVariant::Subtle,
                    true,
                ))
                .child(button(
                    ctx,
                    WidgetId::from_label("btn_theme_cycle"),
                    ACT_CYCLE_THEME,
                    state.theme_id.display_name_zh(),
                    Some(if state.theme_id.is_dark() { VectorIcon::Moon } else { VectorIcon::Sun }),
                    ButtonVariant::Secondary,
                    true,
                ))
                .child(button(
                    ctx,
                    WidgetId::from_label("btn_theme_gallery"),
                    ACT_TOGGLE_THEME_GALLERY,
                    "主题",
                    None,
                    ButtonVariant::Subtle,
                    true,
                ))
                .child(button(
                    ctx,
                    WidgetId::from_label("btn_rich_preview"),
                    ACT_OPEN_RICH_PREVIEW,
                    "富排版精读",
                    Some(VectorIcon::ExternalWindow),
                    ButtonVariant::Primary,
                    true,
                ))
                .child(window_control_button(
                    ctx,
                    WidgetId::from_label("win_min"),
                    ACT_WIN_MINIMIZE,
                    VectorIcon::Minimize,
                    false,
                ))
                .child(window_control_button(
                    ctx,
                    WidgetId::from_label("win_max"),
                    ACT_WIN_MAXIMIZE,
                    VectorIcon::Maximize,
                    false,
                ))
                .child(window_control_button(
                    ctx,
                    WidgetId::from_label("win_close"),
                    ACT_WIN_CLOSE,
                    VectorIcon::Close,
                    true,
                )),
        );

    let mut tab_strip = row()
        .height(34.0)
        .padding_xy(10.0, 0.0)
        .gap(6.0)
        .align(Align::Center)
        .bg(pal.bg_canvas)
        .border(1.0, pal.border_subtle);

    for (idx, tab) in state.tabs.iter().enumerate().take(40) {
        let active = idx == state.active_tab_idx;
        let bg = if active { pal.bg_card } else { pal.bg_subtle };
        let fg = if active { pal.text_primary } else { pal.text_secondary };
        let border = if active { pal.accent_primary } else { pal.border_subtle };
        let title = if tab.is_dirty { format!("● {}", tab.title) } else { tab.title.clone() };

        tab_strip = tab_strip.child(
            row()
                .height(26.0)
                .padding_xy(10.0, 0.0)
                .gap(8.0)
                .radius(6.0)
                .align(Align::Center)
                .bg(bg)
                .border(1.0, border)
                .on_click(WidgetId::raw(0x7AB0_0000 + idx as u64), ACT_SELECT_TAB_BASE + idx as u32)
                .child(label(title, 12.0, fg))
                .child(
                    Div::row()
                        .padding_xy(3.0, 1.0)
                        .radius(4.0)
                        .on_click(
                            WidgetId::raw(0x7AB1_0000 + idx as u64),
                            ACT_CLOSE_TAB_BASE + idx as u32,
                        )
                        .child(label("×", 12.0, pal.text_muted)),
                ),
        );
    }

    tab_strip = tab_strip
        .child(
            Div::row()
                .height(24.0)
                .padding_xy(8.0, 0.0)
                .radius(6.0)
                .align(Align::Center)
                .bg(pal.bg_subtle)
                .border(1.0, pal.border_subtle)
                .on_click(WidgetId::from_label("btn_new_tab"), ACT_NEW_TAB)
                .child(label("+", 13.0, pal.text_secondary)),
        )
        .child(spacer());

    col().child(title_bar).child(tab_strip)
}
