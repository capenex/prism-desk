//! Track A: document blocks, inline text stats, TOC, multi-tabs, workspace file tree and samples.
//! Dependency order (acyclic): md_text → md_blocks → toc → tabs; workspace_fs and samples are leaves.
#![allow(dead_code, unused_imports)]

pub mod md_blocks;
pub mod md_text;
pub mod samples;
pub mod tabs;
pub mod toc;
pub mod workspace_fs;

pub use md_blocks::{callout_label, parse_document_blocks, parse_heading_line, slugify_heading, CALLOUT_KINDS};
pub use md_text::{clean_inline, compute_doc_stats, frontmatter_end, is_cjk, DocStats};
pub use samples::{builtin_samples, default_sample_doc, find_sample, sample_by_index, SampleDocSpec};
pub use tabs::{
    apply_content_edit, build_blocks, close_tab, close_tab_guarded, compute_search_matches, create_sample_tab,
    detect_line_ending, find_tab_by_path, find_tab_by_sample, mark_saved, new_draft_tab, open_file_tab,
    open_or_activate, refresh_search, replace_line, search_counter, select_tab, sort_pinned_first, step_search,
    tab_label, TabMeta, TabMetaStore, MAX_TABS,
};
pub use toc::{active_toc_index, active_toc_path, extract_toc_from_blocks, filter_toc, find_toc_by_anchor, toc_indent, TOC_MAX_LEVEL};
pub use workspace_fs::{
    decode_text_bytes, detect_file_kind, is_supported_file, load_text_document, read_text_file_safe,
    save_text_document, scan_workspace_entries, toggle_dir_expanded, visible_entry_indices, write_text_file_safe,
    LoadedText, MAX_SCAN_ENTRIES,
};
