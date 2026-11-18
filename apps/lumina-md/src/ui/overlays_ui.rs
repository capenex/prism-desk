//! Track C leaf: Floating search bar, 4-theme gallery, and toast stack overlays.

use crate::contract::{
    LuminaState, LuminaThemeId, ACT_CLOSE_SEARCH, ACT_DISMISS_OVERLAYS, ACT_REAP_RICH_WINDOWS,
    ACT_SEARCH_NEXT, ACT_SEARCH_PREV, ACT_SELECT_THEME_BASE, WIDGET_SEARCH_INPUT,
};
use prism_core::{
    col, label, row, spacer, Align, BoxStyle, Div, Element, Justify, Text, TextInput,
    ThemePalette, WidgetId,
};
use prism_kit::toast::{toast_stack_view, ToastAnchor};

pub fn build_overlays(state: &LuminaState, pal: &ThemePalette) -> Vec<Element> {
    let mut out = Vec::new();

    if state.search.open {
        let match_info = if state.search.match_lines.is_empty() {
            "0 匹配".to_string()
        } else {
            format!(
                "{}/{}",
                state.search.current_match + 1,
                state.search.match_lines.len()
            )
        };
        let search_card = col()
            .width_full()
            .height_full()
            .padding_all(56.0)
            .align(Align::End)
            .justify(Justify::Start)
            .child(
                row()
                    .width(420.0)
                    .gap(8.0)
                    .align(Align::Center)
                    .apply(&BoxStyle::popup(pal).padding_xy(12.0, 8.0))
                    .child(
                        TextInput::new(WidgetId::from_label(WIDGET_SEARCH_INPUT))
                            .placeholder("文内查找...")
                            .height(30.0)
                            .flex_grow(1.0)
                            .style_colors(
                                pal.bg_subtle,
                                pal.border_default,
                                pal.border_focus,
                                pal.text_primary,
                                pal.text_muted,
                                pal.accent_primary,
                            ),
                    )
                    .child(label(match_info, 11.5, pal.text_muted))
                    .child(overlay_chip("↑", pal, ACT_SEARCH_PREV, 0x5E01))
                    .child(overlay_chip("↓", pal, ACT_SEARCH_NEXT, 0x5E02))
                    .child(overlay_chip("×", pal, ACT_CLOSE_SEARCH, 0x5E03)),
            );
        out.push(search_card.into());
    }

    if state.theme_gallery_open {
        let mut cards = col()
            .width(380.0)
            .gap(8.0)
            .apply(&BoxStyle::popup(pal).padding_all(16.0))
            .child(
                row()
                    .align(Align::Center)
                    .justify(Justify::SpaceBetween)
                    .child(Text::new("选择阅读主题（4 套经典）").size(14.0).semibold().color(pal.text_primary))
                    .child(overlay_chip("关闭", pal, ACT_DISMISS_OVERLAYS, 0x7E00)),
            );

        for (idx, theme_id) in LuminaThemeId::ALL.iter().enumerate() {
            let active = *theme_id == state.theme_id;
            cards = cards.child(
                row()
                    .padding_xy(12.0, 9.0)
                    .radius(8.0)
                    .align(Align::Center)
                    .justify(Justify::SpaceBetween)
                    .bg(if active { pal.accent_subtle } else { pal.bg_subtle })
                    .border(1.0, if active { pal.accent_primary } else { pal.border_subtle })
                    .on_click(
                        WidgetId::raw(0x7E10 + idx as u64),
                        ACT_SELECT_THEME_BASE + idx as u32,
                    )
                    .child(Text::new(theme_id.display_name_zh()).size(13.0).semibold().color(pal.text_primary))
                    .child(Text::new(theme_id.slug()).size(11.5).mono().color(pal.text_muted)),
            );
        }

        cards = cards.child(
            row()
                .align(Align::Center)
                .justify(Justify::SpaceBetween)
                .child(label(&state.rich_session.reaper_badge, 11.0, pal.text_muted))
                .child(overlay_chip("回收精读窗", pal, ACT_REAP_RICH_WINDOWS, 0x7E99)),
        );

        let modal = col()
            .width_full()
            .height_full()
            .padding_all(64.0)
            .align(Align::End)
            .justify(Justify::Start)
            .child(cards)
            .child(spacer());
        out.push(modal.into());
    }

    if state.toasts.visible().next().is_some() {
        out.push(
            toast_stack_view(
                pal,
                &state.toasts,
                ToastAnchor::BottomCenter,
                WidgetId::from_label("lumina_toasts"),
                ACT_DISMISS_OVERLAYS,
            )
            .into(),
        );
    }

    out
}

fn overlay_chip(text: &str, pal: &ThemePalette, action_tag: u32, id: u64) -> Div {
    Div::row()
        .height(26.0)
        .padding_xy(8.0, 0.0)
        .radius(6.0)
        .align(Align::Center)
        .bg(pal.bg_subtle)
        .border(1.0, pal.border_subtle)
        .on_click(WidgetId::raw(id), action_tag)
        .child(label(text, 11.5, pal.text_secondary))
}
