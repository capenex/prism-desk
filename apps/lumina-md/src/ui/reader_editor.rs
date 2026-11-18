//! Track C leaf: 144Hz VirtualList Markdown block reader and lightweight line editor.

use crate::contract::{
    DocViewMode, LuminaState, MdBlockKind, ACT_APPLY_LINE_EDIT, ACT_BLOCK_ITEM_BASE,
    WIDGET_LINE_EDIT_INPUT, WIDGET_READER_LIST,
};
use prism_core::{
    col, label, row, Align, BoxStyle, Div, Justify, Text, TextInput, ThemePalette, UiContext,
    VirtualList, WidgetId,
};
use prism_kit::{button, ButtonVariant};

pub fn build_reader_workspace(
    state: &LuminaState,
    ctx: &mut UiContext,
    pal: &ThemePalette,
) -> Div {
    let Some(tab) = state.active_tab() else {
        return col()
            .flex_grow(1.0)
            .align(Align::Center)
            .justify(Justify::Center)
            .child(label("暂无打开文档", 14.0, pal.text_muted));
    };

    let blocks = tab.blocks.clone();
    let total = blocks.len();
    let active_line = tab.active_line;
    let is_source = matches!(tab.view_mode, DocViewMode::Source);
    let p = *pal;

    let reader_list = VirtualList::new(
        WidgetId::from_label(WIDGET_READER_LIST),
        total,
        30.0,
        move |idx| {
            let Some(block) = blocks.get(idx) else {
                return Div::new().height(30.0).into();
            };
            let is_active = block.line_number == active_line;
            let row_bg = if is_active { p.accent_subtle } else { p.bg_card };
            let (fg, is_mono, is_bold, badge) = match &block.kind {
                MdBlockKind::Heading { level, .. } => {
                    (p.accent_primary, false, true, format!("H{level}"))
                }
                MdBlockKind::CodeFence { .. } => (p.text_secondary, true, false, "CODE".to_string()),
                MdBlockKind::MathBlock => (p.accent_primary, true, false, "MATH".to_string()),
                MdBlockKind::Callout { kind } => (p.status_warning, false, true, kind.clone()),
                MdBlockKind::TableRow => (p.text_secondary, true, false, "TBL".to_string()),
                MdBlockKind::Blockquote => (p.text_muted, false, false, "QUOTE".to_string()),
                _ => (p.text_primary, is_source, false, String::new()),
            };

            let display = if is_source {
                block.raw_text.as_str()
            } else {
                block.display_text.as_str()
            };

            let mut txt = Text::new(display).size(13.5).color(fg).ellipsis();
            if is_mono {
                txt = txt.mono();
            } else if is_bold {
                txt = txt.semibold();
            }

            row()
                .height(30.0)
                .padding_xy(12.0, 0.0)
                .gap(10.0)
                .align(Align::Center)
                .bg(row_bg)
                .on_click(
                    WidgetId::raw(0xB10C_0000 + idx as u64),
                    ACT_BLOCK_ITEM_BASE + idx as u32,
                )
                .child(
                    Text::new(format!("{:>4}", block.line_number))
                        .size(11.0)
                        .mono()
                        .color(p.text_muted),
                )
                .child_opt((!badge.is_empty()).then(|| {
                    Text::new(badge).size(10.5).mono().color(p.accent_primary)
                }))
                .child(txt)
                .into()
        },
    )
    .flex_grow(1.0)
    .chrome(pal.bg_card, pal.border_subtle, 10.0, pal.bg_subtle, pal.border_strong);

    let quick_edit_bar = state.quick_edit_open.then(|| {
        row()
            .padding_xy(10.0, 8.0)
            .gap(8.0)
            .align(Align::Center)
            .apply(&BoxStyle::card(pal).padding_xy(10.0, 6.0))
            .child(label(format!("L{}", tab.active_line), 12.0, pal.accent_primary))
            .child(
                TextInput::new(WidgetId::from_label(WIDGET_LINE_EDIT_INPUT))
                    .placeholder("编辑当前行内容并回车或点击应用...")
                    .height(32.0)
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
            .child(button(
                ctx,
                WidgetId::from_label("btn_apply_line_edit"),
                ACT_APPLY_LINE_EDIT,
                "应用",
                None,
                ButtonVariant::Primary,
                false,
            ))
    });

    col()
        .flex_grow(1.0)
        .min_width(0.0)
        .padding_all(10.0)
        .gap(8.0)
        .child(reader_list)
        .child_opt(quick_edit_bar)
}
