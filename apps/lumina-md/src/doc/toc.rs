//! Track A leaf: outline TOC extraction, keyword filtering and scroll-sync highlighting.

use crate::contract::{MdBlock, MdBlockKind, TocItem};

/// Deepest heading level shown in the outline panel.
pub const TOC_MAX_LEVEL: u8 = 4;

/// Collect `H1..H4` headings (in document order) from the parsed block stream.
pub fn extract_toc_from_blocks(blocks: &[MdBlock]) -> Vec<TocItem> {
    blocks
        .iter()
        .enumerate()
        .filter_map(|(idx, b)| match &b.kind {
            MdBlockKind::Heading { level, anchor } if *level <= TOC_MAX_LEVEL => Some(TocItem {
                block_idx: idx,
                line_number: b.line_number,
                level: *level,
                title: b.display_text.clone(),
                anchor: anchor.clone(),
            }),
            _ => None,
        })
        .collect()
}

/// Smallest heading level present (used to left-align the outline indentation).
pub fn toc_base_level(toc: &[TocItem]) -> u8 {
    toc.iter().map(|t| t.level).min().unwrap_or(1)
}

/// Visual indentation depth of an item relative to the shallowest heading.
pub fn toc_indent(toc: &[TocItem], item: &TocItem) -> u8 {
    item.level.saturating_sub(toc_base_level(toc))
}

/// Case-insensitive keyword filter over titles and anchors. Matching items keep their
/// ancestor headings so the filtered outline still reads as a tree.
pub fn filter_toc(toc: &[TocItem], query: &str) -> Vec<TocItem> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return toc.to_vec();
    }
    let mut keep = vec![false; toc.len()];
    for (idx, item) in toc.iter().enumerate() {
        if item.title.to_lowercase().contains(&needle) || item.anchor.contains(&needle) {
            keep[idx] = true;
            let mut level = item.level;
            for anc in (0..idx).rev() {
                if toc[anc].level < level {
                    keep[anc] = true;
                    level = toc[anc].level;
                }
            }
        }
    }
    toc.iter().zip(keep).filter(|(_, k)| *k).map(|(t, _)| t.clone()).collect()
}

/// Index of the section containing `line` (last heading at or above it).
pub fn active_toc_index(toc: &[TocItem], line: usize) -> Option<usize> {
    let pos = toc.partition_point(|t| t.line_number <= line);
    pos.checked_sub(1)
}

/// Breadcrumb chain (outermost first) of TOC indices leading to the active section.
pub fn active_toc_path(toc: &[TocItem], line: usize) -> Vec<usize> {
    let Some(active) = active_toc_index(toc, line) else { return Vec::new() };
    let mut path = vec![active];
    let mut level = toc[active].level;
    for idx in (0..active).rev() {
        if toc[idx].level < level {
            path.push(idx);
            level = toc[idx].level;
        }
    }
    path.reverse();
    path
}

/// Locate a TOC item by its anchor slug (for `#anchor` navigation from the rich window).
pub fn find_toc_by_anchor<'a>(toc: &'a [TocItem], anchor: &str) -> Option<&'a TocItem> {
    let anchor = anchor.trim_start_matches('#');
    toc.iter().find(|t| t.anchor == anchor)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::md_blocks::parse_document_blocks;

    const DOC: &str = "# Guide\n\nintro\n\n## Install\n\ntext\n\n### Windows 安装\n\n##### Deep\n\n## Usage\n\n#### Tips\n\nend\n";

    fn toc() -> Vec<TocItem> {
        extract_toc_from_blocks(&parse_document_blocks(DOC, true))
    }

    #[test]
    fn extracts_h1_to_h4_only() {
        let t = toc();
        let titles: Vec<&str> = t.iter().map(|i| i.title.as_str()).collect();
        assert_eq!(titles, ["Guide", "Install", "Windows 安装", "Usage", "Tips"]);
        assert_eq!(t[2].line_number, 9);
        assert_eq!(t[2].anchor, "windows-安装");
        assert_eq!(t[0].block_idx, 0);
    }

    #[test]
    fn indent_relative_to_base_level() {
        let t = toc();
        assert_eq!(toc_base_level(&t), 1);
        assert_eq!(toc_indent(&t, &t[4]), 3);
        assert_eq!(toc_base_level(&[]), 1);
    }

    #[test]
    fn filter_keeps_ancestors() {
        let t = toc();
        let f = filter_toc(&t, "WINDOWS");
        let titles: Vec<&str> = f.iter().map(|i| i.title.as_str()).collect();
        assert_eq!(titles, ["Guide", "Install", "Windows 安装"]);
        assert_eq!(filter_toc(&t, "  ").len(), t.len());
        assert!(filter_toc(&t, "zzz").is_empty());
    }

    #[test]
    fn active_section_by_line() {
        let t = toc();
        assert_eq!(active_toc_index(&t, 0), None);
        assert_eq!(active_toc_index(&t, 1), Some(0));
        assert_eq!(active_toc_index(&t, 8), Some(1));
        assert_eq!(active_toc_index(&t, 12), Some(2));
        assert_eq!(active_toc_index(&t, 999), Some(4));
    }

    #[test]
    fn breadcrumb_path() {
        let t = toc();
        assert_eq!(active_toc_path(&t, 10), vec![0, 1, 2]);
        assert_eq!(active_toc_path(&t, 16), vec![0, 3, 4]);
        assert!(active_toc_path(&t, 0).is_empty());
    }

    #[test]
    fn anchor_lookup() {
        let t = toc();
        assert_eq!(find_toc_by_anchor(&t, "#usage").map(|i| i.line_number), Some(13));
        assert!(find_toc_by_anchor(&t, "nope").is_none());
    }
}
