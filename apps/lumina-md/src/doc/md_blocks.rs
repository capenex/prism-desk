//! Track A leaf: Lightweight line-oriented Markdown block parser for 144Hz VirtualList.

use crate::contract::{MdBlock, MdBlockKind};

pub fn slugify_heading(title: &str) -> String {
    let mut out = String::with_capacity(title.len());
    let mut prev_dash = false;
    for ch in title.trim().chars() {
        if ch.is_alphanumeric() {
            for lc in ch.to_lowercase() {
                out.push(lc);
            }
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

pub fn parse_document_blocks(content: &str, is_markdown: bool) -> Vec<MdBlock> {
    let mut blocks = Vec::new();
    let mut in_code_fence = false;
    let mut code_lang = String::new();
    let mut in_math_block = false;

    for (idx, raw_line) in content.lines().enumerate() {
        let line_no = idx + 1;
        let trimmed = raw_line.trim();
        let (kind, display_text) = if !is_markdown {
            (MdBlockKind::Paragraph, raw_line.to_string())
        } else if trimmed.starts_with("```") {
            if in_code_fence {
                in_code_fence = false;
                let lang = std::mem::take(&mut code_lang);
                (MdBlockKind::CodeFence { lang }, "```".to_string())
            } else {
                in_code_fence = true;
                code_lang = trimmed.trim_start_matches('`').trim().to_string();
                let label = if code_lang.is_empty() { "code".to_string() } else { code_lang.clone() };
                (MdBlockKind::CodeFence { lang: code_lang.clone() }, format!("[{label}]"))
            }
        } else if in_code_fence {
            (MdBlockKind::CodeFence { lang: code_lang.clone() }, raw_line.to_string())
        } else if trimmed == "$$" {
            in_math_block = !in_math_block;
            (MdBlockKind::MathBlock, "$$".to_string())
        } else if in_math_block {
            (MdBlockKind::MathBlock, raw_line.to_string())
        } else if trimmed.is_empty() {
            (MdBlockKind::BlankLine, String::new())
        } else if let Some((level, title)) = parse_heading_line(trimmed) {
            let anchor = slugify_heading(title);
            (MdBlockKind::Heading { level, anchor }, title.to_string())
        } else if trimmed.starts_with("> [!") {
            let kind_tag = trimmed
                .trim_start_matches("> [!")
                .split(']')
                .next()
                .unwrap_or("NOTE")
                .to_string();
            (MdBlockKind::Callout { kind: kind_tag.clone() }, format!("[{kind_tag}]"))
        } else if let Some(rest) = trimmed.strip_prefix('>') {
            (MdBlockKind::Blockquote, rest.trim().to_string())
        } else if trimmed == "---" || trimmed == "***" {
            (MdBlockKind::ThematicBreak, "────────".to_string())
        } else if trimmed.starts_with('|') {
            (MdBlockKind::TableRow, raw_line.to_string())
        } else if let Some((checked, text)) = parse_list_line(trimmed) {
            (MdBlockKind::ListItem { checked }, text.to_string())
        } else {
            (MdBlockKind::Paragraph, raw_line.to_string())
        };

        blocks.push(MdBlock {
            id: idx,
            line_number: line_no,
            kind,
            raw_text: raw_line.to_string(),
            display_text,
        });
    }

    if blocks.is_empty() {
        blocks.push(MdBlock {
            id: 0,
            line_number: 1,
            kind: MdBlockKind::BlankLine,
            raw_text: String::new(),
            display_text: String::new(),
        });
    }
    blocks
}

fn parse_heading_line(trimmed: &str) -> Option<(u8, &str)> {
    let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
    if (1..=6).contains(&hashes) {
        let rest = &trimmed[hashes..];
        if rest.starts_with(' ') || rest.starts_with('\t') {
            return Some((hashes as u8, rest.trim()));
        }
    }
    None
}

fn parse_list_line(trimmed: &str) -> Option<(Option<bool>, &str)> {
    let rest = trimmed
        .strip_prefix("- ")
        .or_else(|| trimmed.strip_prefix("* "))?;
    if let Some(done) = rest.strip_prefix("[x] ").or_else(|| rest.strip_prefix("[X] ")) {
        Some((Some(true), done))
    } else if let Some(todo) = rest.strip_prefix("[ ] ") {
        Some((Some(false), todo))
    } else {
        Some((None, rest))
    }
}
