//! Track A leaf: zero-dependency, line-oriented Markdown block parser + document statistics.
//!
//! One `MdBlock` per source line (stable `id == line index`) so the 144Hz `VirtualList`
//! can map rows to lines 1:1. Supports YAML frontmatter, ATX headings with GitHub-style
//! unique slugs, ``` / ~~~ fences with language tags, `$$` math blocks, GFM callouts,
//! blockquotes, ordered / unordered / task lists, GFM tables, thematic breaks and
//! paragraphs whose inline markup is cleaned for display.

use crate::contract::{MdBlock, MdBlockKind};
use super::md_text::{clean_inline, frontmatter_end};
use std::collections::HashMap;

/// GFM alert kinds recognised as callouts (`> [!NOTE]`).
pub const CALLOUT_KINDS: [&str; 5] = ["NOTE", "TIP", "IMPORTANT", "WARNING", "CAUTION"];
/// Language tag assigned to YAML frontmatter lines.
pub const FRONTMATTER_LANG: &str = "yaml";

/// GitHub-like slug: lowercase alphanumerics (CJK kept), whitespace / `-` / `_` collapse to `-`.
pub fn slugify_heading(title: &str) -> String {
    let mut out = String::with_capacity(title.len());
    let mut prev_dash = false;
    for ch in title.trim().chars() {
        if ch.is_alphanumeric() {
            out.extend(ch.to_lowercase());
            prev_dash = false;
        } else if (ch.is_whitespace() || ch == '-' || ch == '_') && !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() { "section".to_string() } else { out }
}

/// Parse a document into display blocks. Non-Markdown files become plain paragraphs.
pub fn parse_document_blocks(content: &str, is_markdown: bool) -> Vec<MdBlock> {
    let fm_end = if is_markdown { frontmatter_end(content) } else { None };
    let mut parser = LineParser::default();
    let mut blocks = Vec::new();
    for (idx, raw_line) in content.lines().enumerate() {
        let (kind, display_text) = match fm_end {
            Some(end) if idx <= end => frontmatter_line(idx, end, raw_line),
            _ if !is_markdown => (MdBlockKind::Paragraph, raw_line.trim_end().to_string()),
            _ => parser.classify(raw_line),
        };
        blocks.push(MdBlock { id: idx, line_number: idx + 1, kind, raw_text: raw_line.to_string(), display_text });
    }
    if blocks.is_empty() {
        blocks.push(MdBlock { id: 0, line_number: 1, kind: MdBlockKind::BlankLine, raw_text: String::new(), display_text: String::new() });
    }
    blocks
}

fn frontmatter_line(idx: usize, end: usize, raw: &str) -> (MdBlockKind, String) {
    let kind = MdBlockKind::CodeFence { lang: FRONTMATTER_LANG.to_string() };
    let display = if idx == 0 { "[frontmatter]".to_string() } else if idx == end { String::new() } else { raw.trim_end().to_string() };
    (kind, display)
}

#[derive(Default)]
enum Mode {
    #[default]
    Normal,
    Fence { marker: u8, len: usize, lang: String },
    Math,
}

#[derive(Default)]
struct LineParser {
    mode: Mode,
    callout: Option<String>,
    slug_counts: HashMap<String, usize>,
}

impl LineParser {
    fn classify(&mut self, raw: &str) -> (MdBlockKind, String) {
        let trimmed = raw.trim();
        match &self.mode {
            Mode::Fence { marker, len, lang } => {
                let kind = MdBlockKind::CodeFence { lang: lang.clone() };
                if is_fence_close(trimmed, *marker, *len) {
                    self.mode = Mode::Normal;
                    return (kind, "```".to_string());
                }
                return (kind, raw.trim_end().replace('\t', "    "));
            }
            Mode::Math => {
                if let Some(body) = trimmed.strip_suffix("$$") {
                    self.mode = Mode::Normal;
                    let body = body.trim();
                    return (MdBlockKind::MathBlock, if body.is_empty() { "$$".to_string() } else { body.to_string() });
                }
                return (MdBlockKind::MathBlock, trimmed.to_string());
            }
            Mode::Normal => {}
        }
        if !trimmed.starts_with('>') {
            self.callout = None;
        }
        if trimmed.is_empty() {
            return (MdBlockKind::BlankLine, String::new());
        }
        if let Some((marker, len, lang)) = parse_fence_open(trimmed) {
            let label = if lang.is_empty() { "code".to_string() } else { lang.clone() };
            self.mode = Mode::Fence { marker, len, lang: lang.clone() };
            return (MdBlockKind::CodeFence { lang }, format!("[{label}]"));
        }
        if let Some(rest) = trimmed.strip_prefix("$$") {
            return self.open_math(rest);
        }
        if let Some((level, title)) = parse_heading_line(trimmed) {
            let display = clean_inline(title);
            let anchor = self.unique_slug(&display);
            return (MdBlockKind::Heading { level, anchor }, display);
        }
        if trimmed.starts_with('>') {
            return self.quote_line(trimmed);
        }
        if is_thematic_break(trimmed) {
            return (MdBlockKind::ThematicBreak, "────────".to_string());
        }
        if trimmed.starts_with('|') {
            return (MdBlockKind::TableRow, format_table_row(trimmed));
        }
        if let Some((checked, text)) = parse_list_line(raw) {
            return (MdBlockKind::ListItem { checked }, text);
        }
        (MdBlockKind::Paragraph, clean_inline(trimmed))
    }

    fn open_math(&mut self, rest: &str) -> (MdBlockKind, String) {
        let rest = rest.trim();
        if rest.len() >= 2 {
            if let Some(inner) = rest.strip_suffix("$$") {
                return (MdBlockKind::MathBlock, inner.trim().to_string());
            }
        }
        self.mode = Mode::Math;
        (MdBlockKind::MathBlock, if rest.is_empty() { "$$".to_string() } else { rest.to_string() })
    }

    fn quote_line(&mut self, trimmed: &str) -> (MdBlockKind, String) {
        let body = strip_quote_markers(trimmed);
        if let Some((tag, title)) = parse_callout_header(body) {
            let display = if title.is_empty() { callout_label(&tag).to_string() } else { clean_inline(title) };
            self.callout = Some(tag.clone());
            return (MdBlockKind::Callout { kind: tag }, display);
        }
        match &self.callout {
            Some(kind) => (MdBlockKind::Callout { kind: kind.clone() }, clean_inline(body)),
            None => (MdBlockKind::Blockquote, clean_inline(body)),
        }
    }

    fn unique_slug(&mut self, title: &str) -> String {
        let base = slugify_heading(title);
        let count = self.slug_counts.entry(base.clone()).or_insert(0);
        let slug = if *count == 0 { base } else { format!("{base}-{count}") };
        *count += 1;
        slug
    }
}

/// `# Title ##` → `(1, "Title")`; requires a space / tab (or nothing) after the hashes.
pub fn parse_heading_line(trimmed: &str) -> Option<(u8, &str)> {
    let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
    if !(1..=6).contains(&hashes) {
        return None;
    }
    let rest = &trimmed[hashes..];
    if !rest.is_empty() && !rest.starts_with(' ') && !rest.starts_with('\t') {
        return None;
    }
    let title = rest.trim();
    let stripped = title.trim_end_matches('#');
    let title = if stripped.len() != title.len() && (stripped.is_empty() || stripped.ends_with(' ')) { stripped.trim_end() } else { title };
    Some((hashes as u8, title))
}

fn parse_fence_open(trimmed: &str) -> Option<(u8, usize, String)> {
    let marker = *trimmed.as_bytes().first()?;
    if marker != b'`' && marker != b'~' {
        return None;
    }
    let len = trimmed.bytes().take_while(|&b| b == marker).count();
    if len < 3 {
        return None;
    }
    let info = trimmed[len..].trim();
    if marker == b'`' && info.contains('`') {
        return None;
    }
    let lang = info.split(|c: char| c.is_whitespace() || c == '{' || c == ',').next().unwrap_or("");
    Some((marker, len, lang.to_ascii_lowercase()))
}

fn is_fence_close(trimmed: &str, marker: u8, len: usize) -> bool {
    let run = trimmed.bytes().take_while(|&b| b == marker).count();
    run >= len && trimmed[run..].trim().is_empty()
}

fn strip_quote_markers(trimmed: &str) -> &str {
    let mut body = trimmed;
    while let Some(rest) = body.strip_prefix('>') {
        body = rest.trim_start();
    }
    body
}

fn parse_callout_header(body: &str) -> Option<(String, &str)> {
    let rest = body.strip_prefix("[!")?;
    let close = rest.find(']')?;
    let tag = rest[..close].trim().to_ascii_uppercase();
    if !CALLOUT_KINDS.contains(&tag.as_str()) {
        return None;
    }
    let title = rest[close + 1..].trim_start_matches(['+', '-']).trim();
    Some((tag, title))
}

/// Human label for a callout kind (`NOTE` → `Note`).
pub fn callout_label(kind: &str) -> &'static str {
    match kind {
        "TIP" => "Tip",
        "IMPORTANT" => "Important",
        "WARNING" => "Warning",
        "CAUTION" => "Caution",
        _ => "Note",
    }
}

fn is_thematic_break(trimmed: &str) -> bool {
    let mut marker = None;
    let mut count = 0;
    for ch in trimmed.chars().filter(|c| !c.is_whitespace()) {
        if !matches!(ch, '-' | '*' | '_') || marker.is_some_and(|m| m != ch) {
            return false;
        }
        marker = Some(ch);
        count += 1;
    }
    count >= 3
}

fn format_table_row(trimmed: &str) -> String {
    let inner = trimmed.strip_prefix('|').unwrap_or(trimmed);
    let inner = inner.strip_suffix('|').unwrap_or(inner);
    let cells: Vec<&str> = inner.split('|').map(str::trim).collect();
    let is_separator = cells.iter().all(|c| !c.is_empty() && c.chars().all(|ch| matches!(ch, '-' | ':' | ' ')));
    if is_separator {
        return cells.iter().map(|_| "────").collect::<Vec<_>>().join("─┼─");
    }
    cells.iter().map(|c| clean_inline(c)).collect::<Vec<_>>().join(" │ ")
}

/// List detection on the raw line (indentation preserved as two spaces per level).
fn parse_list_line(raw: &str) -> Option<(Option<bool>, String)> {
    let indent_cols: usize = raw.chars().take_while(|c| c.is_whitespace()).map(|c| if c == '\t' { 4 } else { 1 }).sum();
    let trimmed = raw.trim();
    let indent = "  ".repeat(indent_cols / 2);
    let unordered = ["- ", "* ", "+ "].iter().find_map(|p| trimmed.strip_prefix(p));
    if let Some(rest) = unordered {
        let rest = rest.trim_start();
        for (prefix, state) in [("[x]", true), ("[X]", true), ("[ ]", false)] {
            if let Some(task) = rest.strip_prefix(prefix) {
                if task.is_empty() || task.starts_with(' ') {
                    return Some((Some(state), format!("{indent}{}", clean_inline(task.trim()))));
                }
            }
        }
        return Some((None, format!("{indent}{}", clean_inline(rest))));
    }
    let digits = trimmed.bytes().take_while(u8::is_ascii_digit).count();
    if (1..=9).contains(&digits) {
        let after = &trimmed[digits..];
        let delim_ok = after.starts_with(". ") || after.starts_with(") ");
        if delim_ok {
            return Some((None, format!("{indent}{}. {}", &trimmed[..digits], clean_inline(after[2..].trim()))));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(src: &str) -> Vec<MdBlockKind> {
        parse_document_blocks(src, true).into_iter().map(|b| b.kind).collect()
    }

    fn displays(src: &str) -> Vec<String> {
        parse_document_blocks(src, true).into_iter().map(|b| b.display_text).collect()
    }

    #[test]
    fn one_block_per_line_with_stable_ids() {
        let blocks = parse_document_blocks("a\n\nb\n", true);
        assert_eq!(blocks.len(), 3);
        assert!(blocks.iter().enumerate().all(|(i, b)| b.id == i && b.line_number == i + 1));
        assert_eq!(parse_document_blocks("", true).len(), 1);
    }

    #[test]
    fn headings_slugs_and_closing_hashes() {
        let src = "# Hello World ##\n## Hello World\n### **数学** 公式\n#NoSpace\n####### seven";
        let k = kinds(src);
        assert_eq!(k[0], MdBlockKind::Heading { level: 1, anchor: "hello-world".into() });
        assert_eq!(k[1], MdBlockKind::Heading { level: 2, anchor: "hello-world-1".into() });
        assert_eq!(k[2], MdBlockKind::Heading { level: 3, anchor: "数学-公式".into() });
        assert_eq!(k[3], MdBlockKind::Paragraph);
        assert_eq!(k[4], MdBlockKind::Paragraph);
        assert_eq!(displays(src)[0], "Hello World");
        assert_eq!(parse_heading_line("# C#"), Some((1, "C#")));
        assert_eq!(slugify_heading("  --  "), "section");
    }

    #[test]
    fn frontmatter_becomes_yaml_block() {
        let k = kinds("---\ntitle: x\n---\n# H");
        let yaml = MdBlockKind::CodeFence { lang: FRONTMATTER_LANG.into() };
        assert_eq!(&k[..3], &[yaml.clone(), yaml.clone(), yaml]);
        assert!(matches!(k[3], MdBlockKind::Heading { level: 1, .. }));
        // Unclosed frontmatter is not frontmatter; a later `---` is a thematic break.
        assert_eq!(kinds("---\nfoo")[0], MdBlockKind::ThematicBreak);
    }

    #[test]
    fn fences_keep_content_verbatim() {
        let src = "```Rust title=x\n# not heading\n````\n```\n~~~\n- not list\n~~~";
        let k = kinds(src);
        let rust = MdBlockKind::CodeFence { lang: "rust".into() };
        assert_eq!(&k[..4], &[rust.clone(), rust.clone(), rust.clone(), MdBlockKind::CodeFence { lang: String::new() }]);
        let d = displays(src);
        assert_eq!(d[0], "[rust]");
        assert_eq!(d[1], "# not heading");
        assert_eq!(d[3], "[code]");
        // `~~~` inside an open ``` fence is content; the second ``` (line 3) opened a new fence.
        assert_eq!(k[5], MdBlockKind::CodeFence { lang: String::new() });
    }

    #[test]
    fn math_blocks_multi_and_single_line() {
        let src = "$$\nE = mc^2\n$$\n$$ a+b $$\ntext\n$$x\ny$$\nafter";
        let k = kinds(src);
        assert!(k[..4].iter().all(|x| *x == MdBlockKind::MathBlock));
        assert_eq!(k[4], MdBlockKind::Paragraph);
        assert_eq!(&k[5..7], &[MdBlockKind::MathBlock, MdBlockKind::MathBlock]);
        assert_eq!(k[7], MdBlockKind::Paragraph);
        let d = displays(src);
        assert_eq!(d[3], "a+b");
        assert_eq!(d[5], "x");
        assert_eq!(d[6], "y");
    }

    #[test]
    fn callouts_and_quotes() {
        let src = "> [!tip] Fast path\n> body **bold**\n\n> plain quote\n>> nested\n> [!UNKNOWN] x\n> [!WARNING]";
        let k = kinds(src);
        let tip = MdBlockKind::Callout { kind: "TIP".into() };
        assert_eq!(&k[..2], &[tip.clone(), tip]);
        assert_eq!(k[2], MdBlockKind::BlankLine);
        assert_eq!(&k[3..6], &[MdBlockKind::Blockquote, MdBlockKind::Blockquote, MdBlockKind::Blockquote]);
        assert_eq!(k[6], MdBlockKind::Callout { kind: "WARNING".into() });
        let d = displays(src);
        assert_eq!(d[0], "Fast path");
        assert_eq!(d[1], "body bold");
        assert_eq!(d[4], "nested");
        assert_eq!(d[6], "Warning");
    }

    #[test]
    fn lists_ordered_unordered_tasks() {
        let src = "- [x] done\n* [ ] todo\n+ plain\n  - nested\n1. first\n12) twelfth\n-not list\n- [x]tight";
        let k = kinds(src);
        assert_eq!(k[0], MdBlockKind::ListItem { checked: Some(true) });
        assert_eq!(k[1], MdBlockKind::ListItem { checked: Some(false) });
        assert_eq!(k[2], MdBlockKind::ListItem { checked: None });
        assert_eq!(k[6], MdBlockKind::Paragraph);
        assert_eq!(k[7], MdBlockKind::ListItem { checked: None });
        let d = displays(src);
        assert_eq!(d[0], "done");
        assert_eq!(d[3], "  nested");
        assert_eq!(d[4], "1. first");
        assert_eq!(d[5], "12. twelfth");
    }

    #[test]
    fn tables_and_breaks() {
        let src = "| A | **B** |\n| :-- | --: |\n| `x` | [y](u) |\n***\n- - -\n___\n--";
        let k = kinds(src);
        assert!(k[..3].iter().all(|x| *x == MdBlockKind::TableRow));
        assert!(k[3..6].iter().all(|x| *x == MdBlockKind::ThematicBreak));
        assert_eq!(k[6], MdBlockKind::Paragraph);
        let d = displays(src);
        assert_eq!(d[0], "A │ B");
        assert_eq!(d[1], "─────┼─────");
        assert_eq!(d[2], "x │ y");
    }

    #[test]
    fn plain_text_mode_skips_markdown() {
        let blocks = parse_document_blocks("# not\n- item  ", false);
        assert!(blocks.iter().all(|b| b.kind == MdBlockKind::Paragraph));
        assert_eq!(blocks[1].display_text, "- item");
        assert_eq!(callout_label("CAUTION"), "Caution");
    }
}
