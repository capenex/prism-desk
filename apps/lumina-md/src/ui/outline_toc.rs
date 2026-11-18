//! Track C leaf: Right-side collapsible outline TOC panel with word/line/reading-time stats card.

use crate::contract::{LuminaState, TocItem, ACT_TOC_ITEM_BASE, WIDGET_TOC_LIST};
use prism_core::{
    col, label, row, Align, Div, Justify, Text, ThemePalette, VirtualList, WidgetId,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DocStats {
    pub chars_or_words: usize,
    pub lines: usize,
    pub read_minutes: usize,
}

pub fn compute_doc_stats(content: &str) -> DocStats {
    if content.is_empty() {
        return DocStats { chars_or_words: 0, lines: 0, read_minutes: 1 };
    }
    let lines = content.lines().count().max(1);
    let mut cjk_count = 0usize;
    let mut ascii_words = 0usize;
    let mut in_ascii_word = false;

    for ch in content.chars() {
        if ('\u{4E00}'..='\u{9FFF}').contains(&ch) || ('\u{3400}'..='\u{4DBF}').contains(&ch) {
            cjk_count += 1;
            in_ascii_word = false;
        } else if ch.is_ascii_alphanumeric() || ch == '_' {
            if !in_ascii_word {
                ascii_words += 1;
                in_ascii_word = true;
            }
        } else {
            in_ascii_word = false;
        }
    }

    let chars_or_words = cjk_count + ascii_words;
    let read_minutes = chars_or_words.div_ceil(300).max(1);
    DocStats { chars_or_words, lines, read_minutes }
}

pub fn active_toc_index(toc: &[TocItem], active_line: usize) -> Option<usize> {
    toc.iter()
        .rposition(|item| item.line_number <= active_line)
        .or_else(|| (!toc.is_empty()).then_some(0))
}

pub fn build_toc_panel(state: &LuminaState, pal: &ThemePalette) -> Div {
    let (toc, active_line, content) = state
        .active_tab()
        .map(|t| (t.toc.clone(), t.active_line, t.content.as_str()))
        .unwrap_or_else(|| (Vec::new(), 1, ""));

    let stats = compute_doc_stats(content);
    let total = toc.len();
    let active_idx = active_toc_index(&toc, active_line);
    let p = *pal;

    let stats_card = row()
        .padding_xy(10.0, 8.0)
        .radius(8.0)
        .bg(pal.bg_card)
        .border(1.0, pal.border_subtle)
        .justify(Justify::SpaceBetween)
        .align(Align::Center)
        .child(stat_cell("字数", format!("{}", stats.chars_or_words), pal))
        .child(stat_cell("行数", format!("{}", stats.lines), pal))
        .child(stat_cell("阅读", format!("{} 分钟", stats.read_minutes), pal));

    let list = VirtualList::new(
        WidgetId::from_label(WIDGET_TOC_LIST),
        total,
        28.0,
        move |idx| {
            let Some(item) = toc.get(idx) else {
                return Div::new().height(28.0).into();
            };
            let level = item.level.clamp(1, 4);
            let indent = (level.saturating_sub(1) as f32) * 12.0 + 8.0;
            let active = active_idx == Some(idx);

            let title = if level <= 2 {
                Text::new(&item.title)
                    .size(12.0)
                    .semibold()
                    .color(if active { p.accent_primary } else { p.text_primary })
                    .ellipsis()
            } else {
                Text::new(&item.title)
                    .size(11.5)
                    .color(if active { p.accent_primary } else { p.text_secondary })
                    .ellipsis()
            };

            row()
                .height(28.0)
                .padding_xy(indent, 0.0)
                .gap(6.0)
                .align(Align::Center)
                .bg(if active { p.accent_subtle } else { p.bg_card })
                .on_click(
                    WidgetId::raw(0x70C0_0000 + idx as u64),
                    ACT_TOC_ITEM_BASE + (idx.min(99) as u32),
                )
                .child(
                    Text::new(format!("H{level}"))
                        .size(9.5)
                        .mono()
                        .color(if active { p.accent_primary } else { p.text_muted }),
                )
                .child(title)
                .into()
        },
    )
    .flex_grow(1.0)
    .chrome(pal.bg_card, pal.border_subtle, 8.0, pal.bg_subtle, pal.border_strong);

    col()
        .width(232.0)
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
                .child(Text::new("文档大纲").size(12.0).semibold().color(pal.text_secondary))
                .child(label(format!("{total} 节"), 11.0, pal.text_muted)),
        )
        .child(stats_card)
        .child(list)
}

fn stat_cell(caption: &str, value: String, pal: &ThemePalette) -> Div {
    col()
        .align(Align::Center)
        .gap(2.0)
        .child(Text::new(value).size(12.5).semibold().color(pal.text_primary))
        .child(label(caption, 10.5, pal.text_muted))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stats_counts_cjk_and_ascii_words() {
        let s = compute_doc_stats("# 标题\nHello world 测试文本");
        assert_eq!(s.lines, 2);
        assert_eq!(s.chars_or_words, 8);
        assert_eq!(s.read_minutes, 1);
    }

    #[test]
    fn active_toc_tracks_preceding_heading() {
        let toc = vec![
            TocItem { block_idx: 0, line_number: 1, level: 1, title: "A".into(), anchor: "a".into() },
            TocItem { block_idx: 4, line_number: 12, level: 2, title: "B".into(), anchor: "b".into() },
        ];
        assert_eq!(active_toc_index(&toc, 8), Some(0));
        assert_eq!(active_toc_index(&toc, 15), Some(1));
    }
}
