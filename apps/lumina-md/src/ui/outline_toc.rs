//! Track C leaf: Right-side outline TOC panel.

use crate::contract::{LuminaState, ACT_TOC_ITEM_BASE, WIDGET_TOC_LIST};
use prism_core::{
    col, label, row, Align, Div, Justify, Text, ThemePalette, VirtualList, WidgetId,
};

pub fn build_toc_panel(state: &LuminaState, pal: &ThemePalette) -> Div {
    let toc = state
        .active_tab()
        .map(|t| t.toc.clone())
        .unwrap_or_default();
    let total = toc.len();
    let active_line = state.active_tab().map(|t| t.active_line).unwrap_or(1);
    let p = *pal;

    let list = VirtualList::new(WidgetId::from_label(WIDGET_TOC_LIST), total, 28.0, move |idx| {
        let Some(item) = toc.get(idx) else {
            return Div::new().height(28.0).into();
        };
        let indent = (item.level.saturating_sub(1) as f32) * 10.0 + 8.0;
        let active = item.line_number == active_line;
        row()
            .height(28.0)
            .padding_xy(indent, 0.0)
            .align(Align::Center)
            .bg(if active { p.accent_subtle } else { p.bg_card })
            .on_click(
                WidgetId::raw(0x70C0_0000 + idx as u64),
                ACT_TOC_ITEM_BASE + (idx.min(99) as u32),
            )
            .child(
                Text::new(&item.title)
                    .size(12.0)
                    .color(if active { p.accent_primary } else { p.text_secondary })
                    .ellipsis(),
            )
            .into()
    })
    .flex_grow(1.0)
    .chrome(pal.bg_card, pal.border_subtle, 8.0, pal.bg_subtle, pal.border_strong);

    col()
        .width(220.0)
        .flex_shrink(0.0)
        .padding_all(8.0)
        .gap(6.0)
        .bg(pal.bg_elevated)
        .border(1.0, pal.border_subtle)
        .child(
            row()
                .height(24.0)
                .align(Align::Center)
                .justify(Justify::SpaceBetween)
                .child(label("文档大纲", 12.0, pal.text_secondary))
                .child(label(format!("{total} 节"), 11.0, pal.text_muted)),
        )
        .child(list)
}
