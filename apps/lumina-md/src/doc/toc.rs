//! Track A leaf: Outline TOC extraction from parsed Markdown blocks.

use crate::contract::{MdBlock, MdBlockKind, TocItem};

pub fn extract_toc_from_blocks(blocks: &[MdBlock]) -> Vec<TocItem> {
    let mut toc = Vec::new();
    for (idx, b) in blocks.iter().enumerate() {
        if let MdBlockKind::Heading { level, anchor } = &b.kind {
            toc.push(TocItem {
                block_idx: idx,
                line_number: b.line_number,
                level: *level,
                title: b.display_text.clone(),
                anchor: anchor.clone(),
            });
        }
    }
    toc
}
