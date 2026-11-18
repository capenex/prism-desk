//! Track A leaf: multi-tab state machine (dedup open, drafts, neighbour-aware close,
//! pinning, dirty tracking, per-tab scroll / search memory) and full-text search jumps.

use super::md_blocks::parse_document_blocks;
use super::toc::extract_toc_from_blocks;
use crate::contract::{DocTab, DocViewMode, FileKind, MdBlock, SearchOverlayState, TocItem};
use std::path::{Path, PathBuf};

/// Hard cap matching the `ACT_SELECT_TAB_BASE` / `ACT_CLOSE_TAB_BASE` action windows (40 slots).
pub const MAX_TABS: usize = 40;

/// Per-tab UI memory that the frozen `DocTab` contract does not carry.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TabMeta {
    pub tab_id: u64,
    pub pinned: bool,
    pub scroll_line: usize,
    pub search_query: String,
}

/// Side table of `TabMeta` keyed by `DocTab::id`.
#[derive(Debug, Clone, Default)]
pub struct TabMetaStore {
    entries: Vec<TabMeta>,
}

impl TabMetaStore {
    pub fn get(&self, tab_id: u64) -> Option<&TabMeta> {
        self.entries.iter().find(|m| m.tab_id == tab_id)
    }
    pub fn entry(&mut self, tab_id: u64) -> &mut TabMeta {
        let pos = match self.entries.iter().position(|m| m.tab_id == tab_id) {
            Some(p) => p,
            None => {
                self.entries.push(TabMeta { tab_id, ..TabMeta::default() });
                self.entries.len() - 1
            }
        };
        &mut self.entries[pos]
    }
    pub fn is_pinned(&self, tab_id: u64) -> bool {
        self.get(tab_id).is_some_and(|m| m.pinned)
    }
    pub fn toggle_pin(&mut self, tab_id: u64) -> bool {
        let meta = self.entry(tab_id);
        meta.pinned = !meta.pinned;
        meta.pinned
    }
    pub fn remember_scroll(&mut self, tab_id: u64, line: usize) {
        self.entry(tab_id).scroll_line = line;
    }
    pub fn scroll_line(&self, tab_id: u64) -> usize {
        self.get(tab_id).map_or(0, |m| m.scroll_line)
    }
    pub fn remember_search(&mut self, tab_id: u64, query: &str) {
        self.entry(tab_id).search_query = query.to_string();
    }
    pub fn search_query(&self, tab_id: u64) -> &str {
        self.get(tab_id).map_or("", |m| m.search_query.as_str())
    }
    pub fn forget(&mut self, tab_id: u64) {
        self.entries.retain(|m| m.tab_id != tab_id);
    }
}

fn base_tab(id: u64, title: String, file_kind: FileKind, content: String) -> DocTab {
    let line_ending = detect_line_ending(&content).to_string();
    let (blocks, toc) = build_blocks(&content, file_kind);
    DocTab {
        id,
        title,
        path: None,
        sample_id: None,
        file_kind,
        saved_content: content.clone(),
        content,
        encoding: "UTF-8".to_string(),
        line_ending,
        view_mode: DocViewMode::Reading,
        is_dirty: false,
        blocks,
        toc,
        active_line: 1,
        active_col: 1,
    }
}

/// Parse blocks + outline for a content snapshot.
pub fn build_blocks(content: &str, file_kind: FileKind) -> (Vec<MdBlock>, Vec<TocItem>) {
    let blocks = parse_document_blocks(content, file_kind.is_markdown());
    let toc = extract_toc_from_blocks(&blocks);
    (blocks, toc)
}

/// `"CRLF"` when the first line break is `\r\n`, otherwise `"LF"`.
pub fn detect_line_ending(content: &str) -> &'static str {
    match content.find('\n') {
        Some(pos) if pos > 0 && content.as_bytes()[pos - 1] == b'\r' => "CRLF",
        _ => "LF",
    }
}

pub fn create_sample_tab(id: u64, sample_id: &str, title: &str, content: &str, blocks: Vec<MdBlock>, toc: Vec<TocItem>) -> DocTab {
    let mut tab = base_tab(id, title.to_string(), FileKind::Markdown, String::new());
    tab.sample_id = Some(sample_id.to_string());
    tab.content = content.to_string();
    tab.saved_content = content.to_string();
    tab.line_ending = detect_line_ending(content).to_string();
    tab.blocks = blocks;
    tab.toc = toc;
    tab
}

pub fn open_file_tab(id: u64, path: PathBuf, file_kind: FileKind, content: String, blocks: Vec<MdBlock>, toc: Vec<TocItem>) -> DocTab {
    let title = path.file_name().and_then(|s| s.to_str()).unwrap_or("untitled.txt").to_string();
    let mut tab = base_tab(id, title, file_kind, String::new());
    tab.line_ending = detect_line_ending(&content).to_string();
    tab.saved_content = content.clone();
    tab.content = content;
    tab.path = Some(path);
    tab.view_mode = if file_kind.is_markdown() { DocViewMode::Split } else { DocViewMode::Source };
    tab.blocks = blocks;
    tab.toc = toc;
    tab
}

/// Fresh empty Markdown draft titled `未命名-N.md`, opened in split mode.
pub fn new_draft_tab(id: u64, existing: &[DocTab]) -> DocTab {
    let n = (1..).find(|n| !existing.iter().any(|t| t.title == format!("未命名-{n}.md"))).unwrap_or(1);
    let mut tab = base_tab(id, format!("未命名-{n}.md"), FileKind::Markdown, String::new());
    tab.view_mode = DocViewMode::Split;
    tab
}

pub fn find_tab_by_path(tabs: &[DocTab], path: &Path) -> Option<usize> {
    tabs.iter().position(|t| t.path.as_deref() == Some(path))
}

pub fn find_tab_by_sample(tabs: &[DocTab], sample_id: &str) -> Option<usize> {
    tabs.iter().position(|t| t.sample_id.as_deref() == Some(sample_id))
}

/// Open a tab, or activate the existing one with the same path / sample id.
/// Returns `Some(index)` of the active tab, `None` when the tab cap is reached.
pub fn open_or_activate(tabs: &mut Vec<DocTab>, active_idx: &mut usize, tab: DocTab) -> Option<usize> {
    let existing = match (&tab.path, &tab.sample_id) {
        (Some(p), _) => find_tab_by_path(tabs, p),
        (None, Some(s)) => find_tab_by_sample(tabs, s),
        _ => None,
    };
    let idx = match existing {
        Some(idx) => idx,
        None if tabs.len() >= MAX_TABS => return None,
        None => {
            tabs.push(tab);
            tabs.len() - 1
        }
    };
    *active_idx = idx;
    Some(idx)
}

pub fn select_tab(tabs: &[DocTab], active_idx: &mut usize, target_idx: usize) -> bool {
    if target_idx < tabs.len() {
        *active_idx = target_idx;
        true
    } else {
        false
    }
}

/// Close a tab (the last remaining tab is kept). Activation moves to the right neighbour,
/// falling back to the left one; closing a tab left of the active one keeps focus stable.
pub fn close_tab(tabs: &mut Vec<DocTab>, active_idx: &mut usize, target_idx: usize) -> bool {
    if tabs.len() <= 1 || target_idx >= tabs.len() {
        return false;
    }
    tabs.remove(target_idx);
    if target_idx < *active_idx {
        *active_idx -= 1;
    }
    *active_idx = (*active_idx).min(tabs.len() - 1);
    true
}

/// `close_tab` that refuses pinned tabs and drops the closed tab's metadata.
pub fn close_tab_guarded(tabs: &mut Vec<DocTab>, active_idx: &mut usize, target_idx: usize, meta: &mut TabMetaStore) -> bool {
    let Some(id) = tabs.get(target_idx).map(|t| t.id) else { return false };
    if meta.is_pinned(id) || !close_tab(tabs, active_idx, target_idx) {
        return false;
    }
    meta.forget(id);
    true
}

/// Stable-reorder so pinned tabs come first while the active tab stays focused.
pub fn sort_pinned_first(tabs: &mut [DocTab], active_idx: &mut usize, meta: &TabMetaStore) {
    let active_id = tabs.get(*active_idx).map(|t| t.id);
    tabs.sort_by_key(|t| !meta.is_pinned(t.id));
    if let Some(pos) = active_id.and_then(|id| tabs.iter().position(|t| t.id == id)) {
        *active_idx = pos;
    }
}

/// Replace a tab's content, recompute dirty state and re-parse blocks / outline.
pub fn apply_content_edit(tab: &mut DocTab, new_content: String) {
    let (blocks, toc) = build_blocks(&new_content, tab.file_kind);
    tab.is_dirty = new_content != tab.saved_content;
    tab.content = new_content;
    tab.blocks = blocks;
    tab.toc = toc;
}

/// Replace one 1-based line (quick line edit). Returns `false` when out of range.
pub fn replace_line(tab: &mut DocTab, line_number: usize, text: &str) -> bool {
    let mut lines: Vec<&str> = tab.content.lines().collect();
    let Some(slot) = line_number.checked_sub(1).and_then(|i| lines.get_mut(i)) else { return false };
    *slot = text;
    let mut joined = lines.join("\n");
    if tab.content.ends_with('\n') {
        joined.push('\n');
    }
    apply_content_edit(tab, joined);
    true
}

/// Mark the current content as persisted (after a successful save).
pub fn mark_saved(tab: &mut DocTab, path: Option<PathBuf>) {
    tab.saved_content = tab.content.clone();
    tab.is_dirty = false;
    if let Some(p) = path {
        if let Some(name) = p.file_name().and_then(|s| s.to_str()) {
            tab.title = name.to_string();
        }
        tab.path = Some(p);
        tab.sample_id = None;
    }
}

/// Tab label with a `●` suffix when dirty.
pub fn tab_label(tab: &DocTab) -> String {
    if tab.is_dirty { format!("{} ●", tab.title) } else { tab.title.clone() }
}

/// 1-based line numbers containing `query`.
pub fn compute_search_matches(content: &str, query: &str, case_sensitive: bool) -> Vec<usize> {
    if query.is_empty() {
        return Vec::new();
    }
    let needle = if case_sensitive { query.to_string() } else { query.to_lowercase() };
    content
        .lines()
        .enumerate()
        .filter_map(|(idx, line)| {
            let hit = if case_sensitive { line.contains(&needle) } else { line.to_lowercase().contains(&needle) };
            hit.then_some(idx + 1)
        })
        .collect()
}

/// Refresh matches for the current query, focusing the first match at/after `from_line`.
/// Returns the line to jump to.
pub fn refresh_search(search: &mut SearchOverlayState, content: &str, from_line: usize) -> Option<usize> {
    search.match_lines = compute_search_matches(content, &search.query, search.case_sensitive);
    search.current_match = search.match_lines.iter().position(|&l| l >= from_line).unwrap_or(0);
    search.match_lines.get(search.current_match).copied()
}

/// Cycle to the next / previous match (wrapping). Returns the line to jump to.
pub fn step_search(search: &mut SearchOverlayState, forward: bool) -> Option<usize> {
    let n = search.match_lines.len();
    if n == 0 {
        return None;
    }
    let cur = search.current_match.min(n - 1);
    search.current_match = if forward { (cur + 1) % n } else { (cur + n - 1) % n };
    search.match_lines.get(search.current_match).copied()
}

/// `"3/12"` style counter for the search overlay.
pub fn search_counter(search: &SearchOverlayState) -> String {
    if search.match_lines.is_empty() { "0/0".to_string() } else { format!("{}/{}", search.current_match + 1, search.match_lines.len()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file_tab(id: u64, path: &str) -> DocTab {
        let content = format!("# {path}\n\nbody line\n");
        let (b, t) = build_blocks(&content, FileKind::Markdown);
        open_file_tab(id, PathBuf::from(path), FileKind::Markdown, content, b, t)
    }

    fn three() -> (Vec<DocTab>, usize) {
        (vec![file_tab(1, "a.md"), file_tab(2, "b.md"), file_tab(3, "c.md")], 0)
    }

    #[test]
    fn open_dedups_by_path_and_sample() {
        let (mut tabs, mut active) = three();
        assert_eq!(open_or_activate(&mut tabs, &mut active, file_tab(9, "b.md")), Some(1));
        assert_eq!((tabs.len(), active), (3, 1));
        assert_eq!(open_or_activate(&mut tabs, &mut active, file_tab(4, "d.md")), Some(3));
        let s = create_sample_tab(5, "tour", "Tour.md", "# T", Vec::new(), Vec::new());
        assert_eq!(open_or_activate(&mut tabs, &mut active, s.clone()), Some(4));
        assert_eq!(open_or_activate(&mut tabs, &mut active, s), Some(4));
        assert_eq!(tabs.len(), 5);
        assert_eq!(find_tab_by_sample(&tabs, "tour"), Some(4));
    }

    #[test]
    fn tab_cap_is_enforced() {
        let mut tabs: Vec<DocTab> = (0..MAX_TABS as u64).map(|i| file_tab(i, &format!("{i}.md"))).collect();
        let mut active = 0;
        assert_eq!(open_or_activate(&mut tabs, &mut active, file_tab(99, "new.md")), None);
        assert_eq!(open_or_activate(&mut tabs, &mut active, file_tab(99, "7.md")), Some(7));
    }

    #[test]
    fn close_switches_to_neighbour() {
        let (mut tabs, _) = three();
        let mut active = 1;
        assert!(close_tab(&mut tabs, &mut active, 1));
        assert_eq!(tabs[active].id, 3, "right neighbour takes focus");
        assert!(close_tab(&mut tabs, &mut active, 1));
        assert_eq!(tabs[active].id, 1, "falls back to the left");
        assert!(!close_tab(&mut tabs, &mut active, 0), "last tab stays");
        let (mut tabs, _) = three();
        let mut active = 2;
        assert!(close_tab(&mut tabs, &mut active, 0));
        assert_eq!(tabs[active].id, 3, "focus stable when closing on the left");
        assert!(!close_tab(&mut tabs, &mut active, 7));
        assert!(!select_tab(&tabs, &mut active, 5) && select_tab(&tabs, &mut active, 0) && active == 0);
    }

    #[test]
    fn pinned_tabs_resist_close_and_sort_first() {
        let (mut tabs, mut active) = three();
        let mut meta = TabMetaStore::default();
        assert!(meta.toggle_pin(3));
        assert!(!close_tab_guarded(&mut tabs, &mut active, 2, &mut meta));
        active = 1;
        sort_pinned_first(&mut tabs, &mut active, &meta);
        assert_eq!(tabs.iter().map(|t| t.id).collect::<Vec<_>>(), [3, 1, 2]);
        assert_eq!(tabs[active].id, 2);
        meta.remember_scroll(1, 42);
        assert!(close_tab_guarded(&mut tabs, &mut active, 1, &mut meta));
        assert_eq!(meta.scroll_line(1), 0, "metadata forgotten on close");
        assert!(!meta.toggle_pin(3) && !meta.is_pinned(3));
    }

    #[test]
    fn per_tab_scroll_and_search_memory() {
        let mut meta = TabMetaStore::default();
        meta.remember_scroll(1, 120);
        meta.remember_search(1, "Prism");
        meta.remember_search(2, "公式");
        assert_eq!((meta.scroll_line(1), meta.search_query(1)), (120, "Prism"));
        assert_eq!((meta.scroll_line(2), meta.search_query(2)), (0, "公式"));
        assert_eq!(meta.search_query(7), "");
    }

    #[test]
    fn drafts_get_unique_titles() {
        let mut tabs = vec![new_draft_tab(1, &[])];
        tabs.push(new_draft_tab(2, &tabs));
        assert_eq!(tabs[0].title, "未命名-1.md");
        assert_eq!(tabs[1].title, "未命名-2.md");
        assert!(tabs[1].path.is_none() && tabs[1].view_mode == DocViewMode::Split && !tabs[1].is_dirty);
    }

    #[test]
    fn edits_track_dirty_and_reparse() {
        let mut tab = file_tab(1, "a.md");
        assert_eq!(tab.view_mode, DocViewMode::Split);
        assert!(replace_line(&mut tab, 3, "## New Section"));
        assert!(tab.is_dirty && tab.content.ends_with('\n'));
        assert_eq!(tab.toc.len(), 2);
        assert_eq!(tab_label(&tab), "a.md ●");
        assert!(!replace_line(&mut tab, 0, "x") && !replace_line(&mut tab, 99, "x"));
        let saved = tab.saved_content.clone();
        apply_content_edit(&mut tab, saved);
        assert!(!tab.is_dirty);
        apply_content_edit(&mut tab, "changed".into());
        mark_saved(&mut tab, Some(PathBuf::from("dir/renamed.md")));
        assert!(!tab.is_dirty && tab.title == "renamed.md" && tab.saved_content == "changed");
    }

    #[test]
    fn line_endings_and_plain_files() {
        assert_eq!(detect_line_ending("a\r\nb"), "CRLF");
        assert_eq!(detect_line_ending("a\nb\r\n"), "LF");
        assert_eq!(detect_line_ending("\n"), "LF");
        let (b, t) = build_blocks("# x", FileKind::Rust);
        let tab = open_file_tab(1, PathBuf::from("m.rs"), FileKind::Rust, "# x".into(), b, t);
        assert_eq!(tab.view_mode, DocViewMode::Source);
        assert!(tab.toc.is_empty());
    }

    #[test]
    fn search_matches_and_wrapping_jumps() {
        let content = "Alpha\nbeta alpha\ngamma\nALPHA";
        assert_eq!(compute_search_matches(content, "alpha", false), vec![1, 2, 4]);
        assert_eq!(compute_search_matches(content, "alpha", true), vec![2]);
        assert!(compute_search_matches(content, "", false).is_empty());
        let mut s = SearchOverlayState { query: "alpha".into(), ..Default::default() };
        assert_eq!(refresh_search(&mut s, content, 3), Some(4));
        assert_eq!(search_counter(&s), "3/3");
        assert_eq!(step_search(&mut s, true), Some(1));
        assert_eq!(step_search(&mut s, false), Some(4));
        assert_eq!(step_search(&mut s, false), Some(2));
        s.query = "zzz".into();
        assert_eq!(refresh_search(&mut s, content, 1), None);
        assert_eq!((step_search(&mut s, true), search_counter(&s)), (None, "0/0".to_string()));
    }
}
