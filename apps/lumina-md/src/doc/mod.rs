//! Track A: Document blocks, TOC, multi-tabs, workspace file tree, and sample docs.

pub mod md_blocks;
pub mod samples;
pub mod tabs;
pub mod toc;
pub mod workspace_fs;

#[allow(unused_imports)]
pub use md_blocks::{parse_document_blocks, slugify_heading};
#[allow(unused_imports)]
pub use samples::{builtin_samples, default_sample_doc, SampleDocSpec};
#[allow(unused_imports)]
pub use tabs::{close_tab, compute_search_matches, create_sample_tab, open_file_tab, select_tab};
pub use toc::extract_toc_from_blocks;
#[allow(unused_imports)]
pub use workspace_fs::{detect_file_kind, read_text_file_safe, scan_workspace_entries, write_text_file_safe};
