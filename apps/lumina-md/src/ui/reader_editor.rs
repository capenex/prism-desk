//! Track C leaf: 144Hz VirtualList block reader, split/source modes, inline search & quick edit.

use crate::contract::{
    DocTab, DocViewMode, LuminaState, MdBlock, MdBlockKind, SearchOverlayState,
    ACT_APPLY_LINE_EDIT, ACT_BLOCK_ITEM_BASE, ACT_CLOSE_SEARCH, ACT_OPEN_SEARCH, ACT_SAVE_TAB,
    ACT_SEARCH_NEXT, ACT_SEARCH_PREV, ACT_SEARCH_TOGGLE_CASE, ACT_TOGGLE_QUICK_EDIT,
    ACT_TOGGLE_VIEW_MODE, WIDGET_LINE_EDIT_INPUT, WIDGET_READER_LIST, WIDGET_SEARCH_INPUT,
};
use prism_core::{
    col, label, row, spacer, Align, BoxStyle, Div, Justify, Text, TextInput, ThemePalette,
    UiContext, VirtualList, WidgetId,
};
use prism_kit::{button, status_badge, ButtonVariant};

const WIDGET_SOURCE_LIST: &str = "lumina_source_vlist";
const READER_ROW_HEIGHT: f32 = 40.0;
const SOURCE_ROW_HEIGHT: f32 = 30.0;

pub fn build_reader_workspace(state: &LuminaState, ctx: &mut UiContext, pal: &ThemePalette) -> Div {
    let Some(tab) = state.active_tab() else {
        return col()
            .flex_grow(1.0)
            .align(Align::Center)
            .justify(Justify::Center)
            .child(label("暂无打开文档，可拖入本地文件或新建标签", 14.0, pal.text_muted));
    };

    let header_bar = build_doc_header_bar(state, tab, pal);
    let search_bar = state.search.open.then(|| build_inline_search_bar(&state.search, pal));

    let content_area = match tab.view_mode {
        DocViewMode::Reading => build_reading_vlist(tab, &state.search, pal),
        DocViewMode::Source => build_source_vlist(tab, &state.search, pal),
        DocViewMode::Split => row()
            .flex_grow(1.0)
            .min_height(0.0)
            .gap(8.0)
            .child(build_source_vlist(tab, &state.search, pal))
            .child(build_reading_vlist(tab, &state.search, pal)),
    };

    let show_edit =
        state.quick_edit_open || matches!(tab.view_mode, DocViewMode::Source | DocViewMode::Split);
    let quick_edit_bar = show_edit.then(|| build_quick_edit_bar(tab, ctx, pal));

    col()
        .flex_grow(1.0)
        .min_width(0.0)
        .padding_all(10.0)
        .gap(8.0)
        .child(header_bar)
        .child_opt(search_bar)
        .child(content_area)
        .child_opt(quick_edit_bar)
}

fn themed_input(id: &str, placeholder: &str, height: f32, pal: &ThemePalette) -> TextInput {
    TextInput::new(WidgetId::from_label(id))
        .placeholder(placeholder)
        .font_size(12.5)
        .height(height)
        .flex_grow(1.0)
        .style_colors(
            pal.bg_subtle,
            pal.border_default,
            pal.border_focus,
            pal.text_primary,
            pal.text_muted,
            pal.accent_primary,
        )
}

fn build_doc_header_bar(state: &LuminaState, tab: &DocTab, pal: &ThemePalette) -> Div {
    let path_label = tab.path.as_ref().and_then(|p| p.to_str()).unwrap_or(&tab.title);
    row()
        .height(34.0)
        .padding_xy(12.0, 0.0)
        .gap(8.0)
        .radius(8.0)
        .align(Align::Center)
        .bg(pal.bg_elevated)
        .border(1.0, pal.border_subtle)
        .child(Text::new(path_label).size(12.0).semibold().color(pal.text_primary).ellipsis())
        .child(status_badge(tab.file_kind.label(), pal.text_secondary, pal.bg_subtle, pal.border_subtle))
        .child(spacer())
        .child(header_chip(
            if state.search.open { "收起查找" } else { "文内查找" },
            state.search.open,
            pal,
            ACT_OPEN_SEARCH,
            0x4D01,
        ))
        .child(header_chip(
            tab.view_mode.label(),
            !matches!(tab.view_mode, DocViewMode::Reading),
            pal,
            ACT_TOGGLE_VIEW_MODE,
            0x4D02,
        ))
        .child(header_chip("行修订", state.quick_edit_open, pal, ACT_TOGGLE_QUICK_EDIT, 0x4D03))
        .child_opt(tab.is_dirty.then(|| header_chip("保存", true, pal, ACT_SAVE_TAB, 0x4D04)))
}

fn build_inline_search_bar(search: &SearchOverlayState, pal: &ThemePalette) -> Div {
    let match_info = if search.match_lines.is_empty() {
        "0 匹配".to_string()
    } else {
        format!("{}/{}", search.current_match + 1, search.match_lines.len())
    };
    row()
        .padding_xy(10.0, 6.0)
        .gap(8.0)
        .align(Align::Center)
        .apply(&BoxStyle::card(pal).padding_xy(10.0, 6.0))
        .child(label("查找", 12.0, pal.accent_primary))
        .child(themed_input(WIDGET_SEARCH_INPUT, "输入关键词跳转匹配行...", 30.0, pal))
        .child(label(match_info, 11.5, pal.text_muted))
        .child(header_chip("Aa", search.case_sensitive, pal, ACT_SEARCH_TOGGLE_CASE, 0x5E10))
        .child(header_chip("↑", false, pal, ACT_SEARCH_PREV, 0x5E11))
        .child(header_chip("↓", false, pal, ACT_SEARCH_NEXT, 0x5E12))
        .child(header_chip("×", false, pal, ACT_CLOSE_SEARCH, 0x5E13))
}

fn row_bg_for(is_active: bool, is_match: bool, pal: &ThemePalette) -> prism_math::Color {
    if is_active {
        pal.accent_subtle
    } else if is_match {
        pal.bg_hover
    } else {
        pal.bg_card
    }
}

fn build_reading_vlist(tab: &DocTab, search: &SearchOverlayState, pal: &ThemePalette) -> Div {
    let blocks = tab.blocks.clone();
    let total = blocks.len();
    let active_line = tab.active_line;
    let search_open = search.open;
    let match_lines = search.match_lines.clone();
    let p = *pal;

    let list = VirtualList::new(WidgetId::from_label(WIDGET_READER_LIST), total, READER_ROW_HEIGHT, move |idx| {
        let Some(block) = blocks.get(idx) else {
            return Div::new().height(READER_ROW_HEIGHT).into();
        };
        let is_active = block.line_number == active_line;
        let is_match = search_open && match_lines.contains(&block.line_number);
        render_reader_block_row(idx, block, is_active, is_match, &p)
    })
    .flex_grow(1.0)
    .chrome(pal.bg_card, pal.border_subtle, 10.0, pal.bg_subtle, pal.border_strong);

    col().flex_grow(1.0).min_width(0.0).min_height(0.0).child(list)
}

fn build_source_vlist(tab: &DocTab, search: &SearchOverlayState, pal: &ThemePalette) -> Div {
    let blocks = tab.blocks.clone();
    let total = blocks.len();
    let active_line = tab.active_line;
    let search_open = search.open;
    let match_lines = search.match_lines.clone();
    let p = *pal;

    let list = VirtualList::new(WidgetId::from_label(WIDGET_SOURCE_LIST), total, SOURCE_ROW_HEIGHT, move |idx| {
        let Some(block) = blocks.get(idx) else {
            return Div::new().height(SOURCE_ROW_HEIGHT).into();
        };
        let is_active = block.line_number == active_line;
        let is_match = search_open && match_lines.contains(&block.line_number);
        row()
            .height(SOURCE_ROW_HEIGHT)
            .padding_xy(14.0, 0.0)
            .gap(10.0)
            .align(Align::Center)
            .bg(row_bg_for(is_active, is_match, &p))
            .on_click(WidgetId::raw(0x5C00_0000 + idx as u64), ACT_BLOCK_ITEM_BASE + idx as u32)
            .child(
                Text::new(format!("{:>4}", block.line_number))
                    .size(11.0)
                    .mono()
                    .color(if is_active { p.accent_primary } else { p.text_muted }),
            )
            .child(Text::new(&block.raw_text).size(12.5).mono().color(p.text_primary).ellipsis())
            .into()
    })
    .flex_grow(1.0)
    .chrome(pal.bg_card, pal.border_subtle, 10.0, pal.bg_subtle, pal.border_strong);

    col().flex_grow(1.0).min_width(0.0).min_height(0.0).child(list)
}

pub fn heading_font_size(level: u8) -> f32 {
    match level {
        1 => 20.0,
        2 => 17.5,
        3 => 15.5,
        _ => 14.0,
    }
}

fn block_card_row(pal: &ThemePalette) -> Div {
    row().flex_grow(1.0).min_width(0.0).height(32.0).padding_xy(10.0, 0.0).gap(8.0).radius(6.0).align(Align::Center).bg(pal.bg_subtle)
}

fn render_reader_block_row(
    idx: usize,
    block: &MdBlock,
    is_active: bool,
    is_match: bool,
    pal: &ThemePalette,
) -> prism_core::Element {
    let click_id = WidgetId::raw(0xB10C_0000 + idx as u64);
    let click_tag = ACT_BLOCK_ITEM_BASE + idx as u32;
    let base_bg = row_bg_for(is_active, is_match, pal);

    if matches!(block.kind, MdBlockKind::ThematicBreak) {
        return row()
            .height(READER_ROW_HEIGHT)
            .padding_xy(28.0, 0.0)
            .align(Align::Center)
            .bg(base_bg)
            .on_click(click_id, click_tag)
            .child(Div::new().height(1.0).flex_grow(1.0).bg(pal.border_default))
            .into();
    }

    let inner = match &block.kind {
        MdBlockKind::Heading { level, .. } => col()
            .flex_grow(1.0)
            .min_width(0.0)
            .gap(4.0)
            .child(
                row()
                    .gap(8.0)
                    .align(Align::Center)
                    .child(Text::new(format!("H{level}")).size(10.5).mono().color(pal.accent_primary))
                    .child(Text::new(&block.display_text).size(heading_font_size(*level)).semibold().color(pal.text_primary).ellipsis()),
            )
            .child_opt((*level <= 2).then(|| Div::new().height(1.0).width_full().bg(pal.border_subtle))),
        MdBlockKind::CodeFence { lang } => {
            let badge = if lang.is_empty() { "CODE" } else { lang.as_str() };
            block_card_row(pal)
                .bg(pal.bg_code_block)
                .border(1.0, pal.border_subtle)
                .child(Text::new(badge).size(10.0).mono().color(pal.accent_primary))
                .child(Text::new(&block.display_text).size(12.5).mono().color(pal.text_primary).ellipsis())
                .child(spacer())
                .child(
                    Div::row()
                        .height(20.0)
                        .padding_xy(7.0, 0.0)
                        .radius(4.0)
                        .align(Align::Center)
                        .bg(pal.bg_elevated)
                        .border(1.0, pal.border_default)
                        .on_click(WidgetId::raw(0xC0DE_0000 + idx as u64), click_tag)
                        .child(label("复制", 10.0, pal.text_secondary)),
                )
        }
        MdBlockKind::Callout { kind } => block_card_row(pal)
            .child(Div::new().width(3.0).height(20.0).radius(2.0).bg(pal.status_warning))
            .child(Text::new(kind).size(10.5).semibold().color(pal.status_warning))
            .child(Text::new(&block.display_text).size(13.0).color(pal.text_primary).ellipsis()),
        MdBlockKind::Blockquote => row()
            .flex_grow(1.0)
            .min_width(0.0)
            .height(30.0)
            .padding_xy(8.0, 0.0)
            .gap(8.0)
            .align(Align::Center)
            .child(Div::new().width(3.0).height(20.0).radius(2.0).bg(pal.accent_muted))
            .child(Text::new(&block.display_text).size(13.0).color(pal.text_secondary).ellipsis()),
        MdBlockKind::ListItem { checked } => {
            let (mark, col_c) = match checked {
                Some(true) => ("✓", pal.accent_primary),
                Some(false) => ("☐", pal.text_muted),
                None => ("•", pal.accent_primary),
            };
            row()
                .flex_grow(1.0)
                .min_width(0.0)
                .gap(8.0)
                .align(Align::Center)
                .child(Text::new(mark).size(13.0).semibold().color(col_c))
                .child(Text::new(&block.display_text).size(14.0).color(pal.text_primary).ellipsis())
        }
        MdBlockKind::MathBlock => block_card_row(pal)
            .bg(pal.accent_subtle)
            .border(1.0, pal.accent_muted)
            .child(Text::new("∑ MATH").size(10.0).mono().color(pal.accent_primary))
            .child(Text::new(&block.display_text).size(13.0).mono().color(pal.text_primary).ellipsis()),
        MdBlockKind::TableRow => block_card_row(pal)
            .height(30.0)
            .border(1.0, pal.border_subtle)
            .child(Text::new("TBL").size(10.0).mono().color(pal.text_muted))
            .child(Text::new(&block.display_text).size(12.5).mono().color(pal.text_primary).ellipsis()),
        MdBlockKind::Paragraph | MdBlockKind::BlankLine | MdBlockKind::ThematicBreak => row()
            .flex_grow(1.0)
            .min_width(0.0)
            .align(Align::Center)
            .child(Text::new(&block.display_text).size(14.0).color(pal.text_primary).ellipsis()),
    };

    row()
        .height(READER_ROW_HEIGHT)
        .padding_xy(24.0, 0.0)
        .gap(12.0)
        .align(Align::Center)
        .bg(base_bg)
        .on_click(click_id, click_tag)
        .child(
            Text::new(format!("{:>3}", block.line_number))
                .size(10.5)
                .mono()
                .color(if is_active { pal.accent_primary } else { pal.text_muted }),
        )
        .child(inner)
        .into()
}

fn build_quick_edit_bar(tab: &DocTab, ctx: &mut UiContext, pal: &ThemePalette) -> Div {
    row()
        .padding_xy(10.0, 6.0)
        .gap(8.0)
        .align(Align::Center)
        .apply(&BoxStyle::card(pal).padding_xy(10.0, 6.0))
        .child(label(format!("L{}", tab.active_line), 12.0, pal.accent_primary))
        .child(themed_input(WIDGET_LINE_EDIT_INPUT, "快速修订当前行或段落内容...", 32.0, pal))
        .child(button(
            ctx,
            WidgetId::from_label("btn_apply_line_edit"),
            ACT_APPLY_LINE_EDIT,
            "应用修订",
            None,
            ButtonVariant::Primary,
            false,
        ))
        .child(button(
            ctx,
            WidgetId::from_label("btn_quick_save"),
            ACT_SAVE_TAB,
            "保存",
            None,
            if tab.is_dirty { ButtonVariant::Secondary } else { ButtonVariant::Subtle },
            false,
        ))
}

fn header_chip(text: &str, active: bool, pal: &ThemePalette, tag: u32, id: u64) -> Div {
    Div::row()
        .height(24.0)
        .padding_xy(8.0, 0.0)
        .radius(6.0)
        .align(Align::Center)
        .bg(if active { pal.accent_subtle } else { pal.bg_subtle })
        .border(1.0, if active { pal.accent_primary } else { pal.border_subtle })
        .on_click(WidgetId::raw(id), tag)
        .child(label(text, 11.5, if active { pal.accent_primary } else { pal.text_secondary }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heading_sizes_descend_monotonically() {
        assert!(heading_font_size(1) > heading_font_size(2));
        assert!(heading_font_size(2) > heading_font_size(3));
        assert!(heading_font_size(3) > heading_font_size(4));
    }

    #[test]
    fn block_renderer_handles_all_markdown_kinds() {
        let pal = ThemePalette::ink_night();
        let kinds = [
            MdBlockKind::Heading { level: 1, anchor: "h1".into() },
            MdBlockKind::CodeFence { lang: "rust".into() },
            MdBlockKind::Callout { kind: "NOTE".into() },
            MdBlockKind::Blockquote,
            MdBlockKind::ListItem { checked: Some(true) },
            MdBlockKind::MathBlock,
            MdBlockKind::TableRow,
            MdBlockKind::ThematicBreak,
            MdBlockKind::Paragraph,
        ];
        for (i, kind) in kinds.into_iter().enumerate() {
            let b = MdBlock {
                id: i,
                line_number: i + 1,
                kind,
                raw_text: "raw".into(),
                display_text: "disp".into(),
            };
            let _el = render_reader_block_row(i, &b, i == 0, false, &pal);
        }
    }
}
