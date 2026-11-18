//! Track A leaf: Safe UTF-8 file I/O and workspace directory tree scanner.

use crate::contract::{FileKind, WorkspaceEntry};
use std::fs;
use std::path::Path;

const MAX_SCAN_ENTRIES: usize = 512;

pub fn detect_file_kind(path: &Path) -> FileKind {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "md" | "markdown" | "mdx" => FileKind::Markdown,
        "json" | "jsonc" => FileKind::Json,
        "rs" => FileKind::Rust,
        "ts" | "tsx" => FileKind::TypeScript,
        "js" | "mjs" | "cjs" | "jsx" => FileKind::JavaScript,
        "py" => FileKind::Python,
        "html" | "htm" => FileKind::Html,
        "css" | "scss" => FileKind::Css,
        "yaml" | "yml" => FileKind::Yaml,
        "sql" => FileKind::Sql,
        "xml" | "svg" => FileKind::Xml,
        "toml" => FileKind::Toml,
        _ => FileKind::PlainText,
    }
}

#[allow(dead_code)]
pub fn read_text_file_safe(path: &Path) -> Result<String, String> {
    let bytes = fs::read(path).map_err(|e| format!("读取失败 ({}): {e}", path.display()))?;
    let body = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
    Ok(String::from_utf8_lossy(body).into_owned())
}

#[allow(dead_code)]
pub fn write_text_file_safe(path: &Path, content: &str) -> Result<(), String> {
    fs::write(path, content.as_bytes()).map_err(|e| format!("保存失败 ({}): {e}", path.display()))
}

pub fn scan_workspace_entries(root: &Path, max_depth: u16) -> Vec<WorkspaceEntry> {
    let mut out = Vec::new();
    scan_dir_recursive(root, 0, max_depth, &mut out);
    out
}

fn scan_dir_recursive(dir: &Path, depth: u16, max_depth: u16, out: &mut Vec<WorkspaceEntry>) {
    if depth > max_depth || out.len() >= MAX_SCAN_ENTRIES {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else { return; };
    let mut items: Vec<_> = rd.filter_map(Result::ok).collect();
    items.sort_by_key(|e| (!e.path().is_dir(), e.file_name()));

    for entry in items {
        if out.len() >= MAX_SCAN_ENTRIES {
            break;
        }
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || name == "target" || name == "node_modules" {
            continue;
        }
        let is_dir = path.is_dir();
        let file_kind = if is_dir { FileKind::PlainText } else { detect_file_kind(&path) };
        out.push(WorkspaceEntry {
            name,
            path: path.clone(),
            is_dir,
            depth,
            expanded: depth == 0,
            file_kind,
        });
        if is_dir && depth < max_depth {
            scan_dir_recursive(&path, depth + 1, max_depth, out);
        }
    }
}
