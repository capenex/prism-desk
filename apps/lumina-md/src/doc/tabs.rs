//! Track A leaf: Multi-tab state machine and search matching.

use crate::contract::{DocTab, DocViewMode, FileKind, MdBlock, TocItem};
use std::path::PathBuf;

pub fn create_sample_tab(
    id: u64,
    sample_id: &str,
    title: &str,
    content: &str,
    blocks: Vec<MdBlock>,
    toc: Vec<TocItem>,
) -> DocTab {
    DocTab {
        id,
        title: title.to_string(),
        path: None,
        sample_id: Some(sample_id.to_string()),
        file_kind: FileKind::Markdown,
        content: content.to_string(),
        saved_content: content.to_string(),
        encoding: "UTF-8".to_string(),
        line_ending: "LF".to_string(),
        view_mode: DocViewMode::Reading,
        is_dirty: false,
        blocks,
        toc,
        active_line: 1,
        active_col: 1,
    }
}

#[allow(dead_code)]
pub fn open_file_tab(
    id: u64,
    path: PathBuf,
    file_kind: FileKind,
    content: String,
    blocks: Vec<MdBlock>,
    toc: Vec<TocItem>,
) -> DocTab {
    let title = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("untitled.txt")
        .to_string();
    DocTab {
        id,
        title,
        path: Some(path),
        sample_id: None,
        file_kind,
        saved_content: content.clone(),
        content,
        encoding: "UTF-8".to_string(),
        line_ending: "LF".to_string(),
        view_mode: if file_kind.is_markdown() { DocViewMode::Split } else { DocViewMode::Source },
        is_dirty: false,
        blocks,
        toc,
        active_line: 1,
        active_col: 1,
    }
}

pub fn select_tab(tabs: &[DocTab], active_idx: &mut usize, target_idx: usize) -> bool {
    if target_idx < tabs.len() {
        *active_idx = target_idx;
        true
    } else {
        false
    }
}

pub fn close_tab(tabs: &mut Vec<DocTab>, active_idx: &mut usize, target_idx: usize) -> bool {
    if tabs.len() <= 1 || target_idx >= tabs.len() {
        return false;
    }
    tabs.remove(target_idx);
    if *active_idx >= tabs.len() {
        *active_idx = tabs.len() - 1;
    }
    true
}

#[allow(dead_code)]
pub fn compute_search_matches(content: &str, query: &str, case_sensitive: bool) -> Vec<usize> {
    if query.is_empty() {
        return Vec::new();
    }
    let needle = if case_sensitive { query.to_string() } else { query.to_lowercase() };
    content
        .lines()
        .enumerate()
        .filter_map(|(idx, line)| {
            let hay = if case_sensitive { line.to_string() } else { line.to_lowercase() };
            hay.contains(&needle).then_some(idx + 1)
        })
        .collect()
}
