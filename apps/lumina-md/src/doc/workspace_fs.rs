//! Track A leaf: workspace directory-tree scanner and safe UTF-8 text I/O
//! (BOM stripping, line-ending detection, atomic temp-file + rename saves).

use crate::contract::{FileKind, WorkspaceEntry};
use std::fs;
use std::path::{Path, PathBuf};

/// Hard cap on scanned entries so huge folders never stall the UI thread.
pub const MAX_SCAN_ENTRIES: usize = 2000;
/// Files larger than this are refused by the reader (16 MiB).
pub const MAX_READ_BYTES: u64 = 16 * 1024 * 1024;
/// Extensions shown in the sidebar tree.
pub const SUPPORTED_EXTENSIONS: [&str; 13] = ["md", "markdown", "txt", "toml", "json", "rs", "py", "js", "ts", "css", "html", "yaml", "yml"];
/// Directory names never descended into.
pub const SKIPPED_DIRS: [&str; 6] = [".git", "target", "node_modules", "dist", "build", "__pycache__"];
const UTF8_BOM: [u8; 3] = [0xEF, 0xBB, 0xBF];

/// Decoded text document plus the on-disk traits needed to save it back faithfully.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedText {
    /// Content normalised to `\n` line endings, BOM removed.
    pub content: String,
    pub encoding: String,
    pub line_ending: String,
    pub had_bom: bool,
}

pub fn detect_file_kind(path: &Path) -> FileKind {
    let ext = path.extension().and_then(|s| s.to_str()).map(|s| s.to_ascii_lowercase()).unwrap_or_default();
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

/// Whether the sidebar should list this file.
pub fn is_supported_file(path: &Path) -> bool {
    path.extension()
        .and_then(|s| s.to_str())
        .map(|e| e.to_ascii_lowercase())
        .is_some_and(|e| SUPPORTED_EXTENSIONS.contains(&e.as_str()))
}

fn is_skipped_dir(name: &str) -> bool {
    name.starts_with('.') || SKIPPED_DIRS.contains(&name)
}

/// Read a text file, strip a UTF-8 BOM and normalise CRLF → LF (lossy on invalid UTF-8).
pub fn load_text_document(path: &Path) -> Result<LoadedText, String> {
    let meta = fs::metadata(path).map_err(|e| format!("读取失败 ({}): {e}", path.display()))?;
    if meta.len() > MAX_READ_BYTES {
        return Err(format!("文件过大 ({} MB)：{}", meta.len() / (1024 * 1024), path.display()));
    }
    let bytes = fs::read(path).map_err(|e| format!("读取失败 ({}): {e}", path.display()))?;
    Ok(decode_text_bytes(&bytes))
}

/// Decode raw bytes into a `LoadedText` (exposed for drag-drop / clipboard payloads).
pub fn decode_text_bytes(bytes: &[u8]) -> LoadedText {
    let had_bom = bytes.starts_with(&UTF8_BOM);
    let body = if had_bom { &bytes[UTF8_BOM.len()..] } else { bytes };
    let (text, encoding) = match std::str::from_utf8(body) {
        Ok(s) => (s.to_string(), "UTF-8"),
        Err(_) => (String::from_utf8_lossy(body).into_owned(), "UTF-8 (lossy)"),
    };
    let line_ending = if text.contains("\r\n") { "CRLF" } else { "LF" };
    let encoding = if had_bom { format!("{encoding} BOM") } else { encoding.to_string() };
    LoadedText { content: text.replace("\r\n", "\n"), encoding, line_ending: line_ending.to_string(), had_bom }
}

pub fn read_text_file_safe(path: &Path) -> Result<String, String> {
    load_text_document(path).map(|d| d.content)
}

/// Atomically write `content` (LF) as UTF-8 with the requested line ending.
pub fn save_text_document(path: &Path, content: &str, line_ending: &str, with_bom: bool) -> Result<(), String> {
    let normalized = content.replace("\r\n", "\n");
    let body = if line_ending.eq_ignore_ascii_case("CRLF") { normalized.replace('\n', "\r\n") } else { normalized };
    let mut bytes = Vec::with_capacity(body.len() + 3);
    if with_bom {
        bytes.extend_from_slice(&UTF8_BOM);
    }
    bytes.extend_from_slice(body.as_bytes());
    write_atomic(path, &bytes)
}

pub fn write_text_file_safe(path: &Path, content: &str) -> Result<(), String> {
    write_atomic(path, content.as_bytes())
}

fn temp_sibling(path: &Path) -> PathBuf {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "untitled".to_string());
    path.with_file_name(format!(".{name}.lumina-{}.tmp", std::process::id()))
}

/// Write to a hidden sibling temp file, then rename over the target (same volume ⇒ atomic).
fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let tmp = temp_sibling(path);
    let fail = |e: std::io::Error| format!("保存失败 ({}): {e}", path.display());
    fs::write(&tmp, bytes).map_err(fail)?;
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(fail(e));
    }
    Ok(())
}

/// Depth-first, dirs-first, case-insensitive sorted scan. Directories without any
/// supported file underneath are pruned; at most `MAX_SCAN_ENTRIES` entries are returned.
pub fn scan_workspace_entries(root: &Path, max_depth: u16) -> Vec<WorkspaceEntry> {
    let mut out = Vec::new();
    scan_dir_recursive(root, 0, max_depth, &mut out);
    out
}

fn scan_dir_recursive(dir: &Path, depth: u16, max_depth: u16, out: &mut Vec<WorkspaceEntry>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut items: Vec<(bool, String, PathBuf)> = rd
        .filter_map(Result::ok)
        .map(|e| {
            let is_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
            (is_dir, e.file_name().to_string_lossy().into_owned(), e.path())
        })
        .filter(|(is_dir, name, path)| if *is_dir { !is_skipped_dir(name) } else { is_supported_file(path) })
        .collect();
    items.sort_by_cached_key(|(is_dir, name, _)| (!*is_dir, name.to_lowercase()));

    for (is_dir, name, path) in items {
        if out.len() >= MAX_SCAN_ENTRIES {
            return;
        }
        if is_dir && depth >= max_depth {
            continue;
        }
        let file_kind = if is_dir { FileKind::PlainText } else { detect_file_kind(&path) };
        out.push(WorkspaceEntry { name, path: path.clone(), is_dir, depth, expanded: is_dir && depth == 0, file_kind });
        if is_dir {
            let mark = out.len();
            scan_dir_recursive(&path, depth + 1, max_depth, out);
            if out.len() == mark {
                out.pop();
            }
        }
    }
}

/// Indices of entries currently visible (every ancestor directory expanded).
pub fn visible_entry_indices(entries: &[WorkspaceEntry]) -> Vec<usize> {
    let mut visible = Vec::with_capacity(entries.len());
    let mut hidden_below: Option<u16> = None;
    for (idx, e) in entries.iter().enumerate() {
        if let Some(d) = hidden_below {
            if e.depth > d {
                continue;
            }
            hidden_below = None;
        }
        visible.push(idx);
        if e.is_dir && !e.expanded {
            hidden_below = Some(e.depth);
        }
    }
    visible
}

/// Toggle a directory's expanded flag. Returns the new state (`None` for files / bad index).
pub fn toggle_dir_expanded(entries: &mut [WorkspaceEntry], idx: usize) -> Option<bool> {
    let e = entries.get_mut(idx).filter(|e| e.is_dir)?;
    e.expanded = !e.expanded;
    Some(e.expanded)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct TempDir(PathBuf);
    impl TempDir {
        fn new(tag: &str) -> Self {
            let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
            let dir = std::env::temp_dir().join(format!("lumina-doc-{tag}-{}-{nanos}", std::process::id()));
            fs::create_dir_all(&dir).expect("create temp dir");
            Self(dir)
        }
        fn touch(&self, rel: &str, body: &str) -> PathBuf {
            let p = self.0.join(rel);
            if let Some(parent) = p.parent() {
                fs::create_dir_all(parent).expect("mkdir");
            }
            fs::write(&p, body).expect("write");
            p
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn file_kinds_and_support() {
        assert_eq!(detect_file_kind(Path::new("A.MD")), FileKind::Markdown);
        assert_eq!(detect_file_kind(Path::new("x.tsx")), FileKind::TypeScript);
        assert_eq!(detect_file_kind(Path::new("Makefile")), FileKind::PlainText);
        assert!(is_supported_file(Path::new("notes.Markdown")) && is_supported_file(Path::new("a.toml")));
        assert!(!is_supported_file(Path::new("a.exe")) && !is_supported_file(Path::new("README")));
    }

    #[test]
    fn scan_skips_noise_prunes_empty_and_sorts() {
        let t = TempDir::new("scan");
        t.touch("b.md", "#");
        t.touch("A.txt", "");
        t.touch("image.png", "");
        t.touch(".git/config.toml", "");
        t.touch("target/x.rs", "");
        t.touch("node_modules/p/index.js", "");
        t.touch("assets/logo.png", "");
        t.touch("src/main.rs", "");
        t.touch("src/deep/inner/far.md", "");
        let entries = scan_workspace_entries(&t.0, 1);
        let names: Vec<(&str, u16)> = entries.iter().map(|e| (e.name.as_str(), e.depth)).collect();
        assert_eq!(names, [("src", 0), ("main.rs", 1), ("A.txt", 0), ("b.md", 0)]);
        assert!(entries[0].is_dir && entries[0].expanded);
        assert_eq!(entries[1].file_kind, FileKind::Rust);
        let deep = scan_workspace_entries(&t.0, 4);
        assert!(deep.iter().any(|e| e.name == "far.md" && e.depth == 3));
        assert!(scan_workspace_entries(&t.0.join("missing"), 2).is_empty());
    }

    #[test]
    fn scan_respects_entry_cap() {
        let t = TempDir::new("cap");
        for i in 0..(MAX_SCAN_ENTRIES + 25) {
            t.touch(&format!("f{i:05}.md"), "");
        }
        assert_eq!(scan_workspace_entries(&t.0, 0).len(), MAX_SCAN_ENTRIES);
    }

    #[test]
    fn visibility_follows_expansion() {
        let t = TempDir::new("vis");
        t.touch("docs/guide/intro.md", "");
        t.touch("docs/readme.md", "");
        t.touch("top.md", "");
        let mut entries = scan_workspace_entries(&t.0, 3);
        let names = |idx: Vec<usize>, e: &[WorkspaceEntry]| idx.into_iter().map(|i| e[i].name.clone()).collect::<Vec<_>>();
        assert_eq!(names(visible_entry_indices(&entries), &entries), ["docs", "guide", "readme.md", "top.md"]);
        assert_eq!(toggle_dir_expanded(&mut entries, 1), Some(true));
        assert_eq!(names(visible_entry_indices(&entries), &entries), ["docs", "guide", "intro.md", "readme.md", "top.md"]);
        assert_eq!(toggle_dir_expanded(&mut entries, 0), Some(false));
        assert_eq!(names(visible_entry_indices(&entries), &entries), ["docs", "top.md"]);
        assert_eq!(toggle_dir_expanded(&mut entries, 4), None);
        assert_eq!(toggle_dir_expanded(&mut entries, 99), None);
    }

    #[test]
    fn decode_strips_bom_and_normalises_crlf() {
        let d = decode_text_bytes(b"\xEF\xBB\xBF# T\r\n\xE4\xB8\xAD\r\n");
        assert_eq!(d.content, "# T\n中\n");
        assert_eq!((d.line_ending.as_str(), d.had_bom, d.encoding.as_str()), ("CRLF", true, "UTF-8 BOM"));
        let lossy = decode_text_bytes(b"ok\xFF\n");
        assert_eq!((lossy.encoding.as_str(), lossy.line_ending.as_str()), ("UTF-8 (lossy)", "LF"));
        assert!(lossy.content.starts_with("ok"));
    }

    #[test]
    fn atomic_save_roundtrip_preserves_traits() {
        let t = TempDir::new("io");
        let p = t.touch("doc.md", "old");
        save_text_document(&p, "a\nb\n", "CRLF", true).expect("save");
        assert_eq!(fs::read(&p).expect("read"), b"\xEF\xBB\xBFa\r\nb\r\n");
        let loaded = load_text_document(&p).expect("load");
        assert_eq!((loaded.content.as_str(), loaded.line_ending.as_str(), loaded.had_bom), ("a\nb\n", "CRLF", true));
        write_text_file_safe(&p, "plain 中文").expect("write");
        assert_eq!(read_text_file_safe(&p).expect("read"), "plain 中文");
        let leftovers = fs::read_dir(&t.0).expect("ls").filter_map(Result::ok).filter(|e| e.file_name().to_string_lossy().ends_with(".tmp")).count();
        assert_eq!(leftovers, 0);
        assert!(load_text_document(&t.0.join("missing.md")).is_err());
        assert!(save_text_document(&t.0.join("no/such/dir/x.md"), "x", "LF", false).is_err());
    }
}
