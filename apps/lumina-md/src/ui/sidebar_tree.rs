//! Track C leaf: Virtualized workspace directory file tree sidebar.

use crate::contract::{LuminaState, ACT_TREE_ITEM_BASE, WIDGET_SIDEBAR_LIST};
use prism_core::{
    col, label, row, Align, Div, Justify, Text, ThemePalette, VirtualList, WidgetId,
};

pub fn build_sidebar(state: &LuminaState, pal: &ThemePalette) -> Div {
    let entries = state.workspace_entries.clone();
    let total = entries.len();
    let p = *pal;

    let list = VirtualList::new(WidgetId::from_label(WIDGET_SIDEBAR_LIST), total, 28.0, move |idx| {
        let Some(entry) = entries.get(idx) else {
            return Div::new().height(28.0).into();
        };
        let indent = (entry.depth as f32) * 12.0 + 8.0;
        let prefix = if entry.is_dir {
            if entry.expanded { "▾ " } else { "▸ " }
        } else {
            "  "
        };
        let tag = ACT_TREE_ITEM_BASE + (idx.min(99) as u32);
        row()
            .height(28.0)
            .padding_xy(indent, 0.0)
            .align(Align::Center)
            .justify(Justify::SpaceBetween)
            .on_click(WidgetId::raw(0x51DE_0000 + idx as u64), tag)
            .child(
                Text::new(format!("{prefix}{}", entry.name))
                    .size(12.0)
                    .color(if entry.is_dir { p.text_primary } else { p.text_secondary })
                    .ellipsis(),
            )
            .into()
    })
    .flex_grow(1.0)
    .chrome(pal.bg_card, pal.border_subtle, 8.0, pal.bg_subtle, pal.border_strong);

    col()
        .width(236.0)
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
                .child(label("工作区文件", 12.0, pal.text_secondary))
                .child(label(format!("{total} 项"), 11.0, pal.text_muted)),
        )
        .child(list)
}
