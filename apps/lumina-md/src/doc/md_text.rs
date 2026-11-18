//! Track A leaf: inline-markup cleanup, frontmatter detection and CJK-aware document statistics.

const CJK_CHARS_PER_MIN: usize = 400;
const LATIN_WORDS_PER_MIN: usize = 220;

/// Word / line / reading-time statistics for the status bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DocStats {
    /// `cjk_chars + latin_words` (each CJK ideograph / kana counts as one word).
    pub words: usize,
    pub cjk_chars: usize,
    pub latin_words: usize,
    /// Non-whitespace characters.
    pub chars: usize,
    pub lines: usize,
    pub reading_minutes: usize,
}

/// Index of the closing `---` / `...` line when the document starts with YAML frontmatter.
pub fn frontmatter_end(content: &str) -> Option<usize> {
    let mut lines = content.lines();
    if lines.next().map(str::trim_end) != Some("---") {
        return None;
    }
    lines.position(|l| matches!(l.trim_end(), "---" | "...")).map(|p| p + 1)
}

/// Strip inline Markdown markup for display: links / images keep their text, emphasis /
/// strike / code markers vanish, backslash escapes resolve, `<br>` becomes a space.
pub fn clean_inline(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        match c {
            '\\' if next.is_some_and(|n| n.is_ascii_punctuation()) => {
                out.extend(next);
                i += 2;
            }
            '!' if next == Some('[') => i += 1,
            '[' => match parse_link(&chars, i) {
                Some((label_end, end)) => {
                    out.push_str(&clean_inline(&chars[i + 1..label_end].iter().collect::<String>()));
                    i = end;
                }
                None => {
                    out.push(c);
                    i += 1;
                }
            },
            '*' | '_' | '~' if next == Some(c) => i += 2,
            '`' => i += 1,
            '*' if is_emphasis_star(i.checked_sub(1).map(|p| chars[p]), next) => i += 1,
            '<' => match chars[i..].iter().position(|&ch| ch == '>') {
                Some(off) => {
                    let tag: String = chars[i + 1..i + off].iter().collect();
                    let lower = tag.to_ascii_lowercase();
                    if lower.starts_with("http") || lower.starts_with("mailto:") {
                        out.push_str(&tag);
                    } else if matches!(lower.as_str(), "br" | "br/" | "br /") {
                        out.push(' ');
                    } else {
                        out.extend(&chars[i..=i + off]);
                    }
                    i += off + 1;
                }
                None => {
                    out.push(c);
                    i += 1;
                }
            },
            _ => {
                out.push(c);
                i += 1;
            }
        }
    }
    out.trim().to_string()
}

/// A lone `*` opens emphasis when followed by text after a boundary, or closes it before one.
fn is_emphasis_star(prev: Option<char>, next: Option<char>) -> bool {
    let boundary = |c: Option<char>| c.is_none_or(|ch| ch.is_whitespace() || ch.is_ascii_punctuation() || !ch.is_ascii());
    let solid = |c: Option<char>| c.is_some_and(|ch| !ch.is_whitespace());
    (boundary(prev) && solid(next)) || (solid(prev) && boundary(next))
}

/// `[label](url)` starting at `open` → (index of `]`, index after `)`).
fn parse_link(chars: &[char], open: usize) -> Option<(usize, usize)> {
    let mut depth = 0usize;
    let mut close = None;
    for (off, &ch) in chars[open..].iter().enumerate() {
        match ch {
            '[' => depth += 1,
            ']' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    close = Some(open + off);
                    break;
                }
            }
            _ => {}
        }
    }
    let close = close?;
    if chars.get(close + 1) != Some(&'(') {
        return None;
    }
    let mut parens = 0usize;
    let end = chars[close + 2..].iter().position(|&ch| {
        match ch {
            '(' => parens += 1,
            ')' if parens == 0 => return true,
            ')' => parens -= 1,
            _ => {}
        }
        false
    })?;
    Some((close, close + 2 + end + 1))
}

/// CJK ideographs, kana and hangul count as one word each.
pub fn is_cjk(ch: char) -> bool {
    matches!(ch as u32, 0x3040..=0x30FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0x20000..=0x2A6DF)
}

/// Mixed CJK / Latin word count, line count and estimated reading time (frontmatter excluded).
pub fn compute_doc_stats(content: &str) -> DocStats {
    let skip = frontmatter_end(content).map_or(0, |e| e + 1);
    let mut stats = DocStats { lines: content.lines().count(), ..DocStats::default() };
    for line in content.lines().skip(skip) {
        let mut in_word = false;
        for ch in line.chars() {
            if !ch.is_whitespace() {
                stats.chars += 1;
            }
            if is_cjk(ch) {
                stats.cjk_chars += 1;
                in_word = false;
            } else if ch.is_alphanumeric() || (in_word && matches!(ch, '\'' | '-')) {
                if !in_word {
                    stats.latin_words += 1;
                }
                in_word = true;
            } else {
                in_word = false;
            }
        }
    }
    stats.words = stats.cjk_chars + stats.latin_words;
    let exact = stats.cjk_chars as f64 / CJK_CHARS_PER_MIN as f64 + stats.latin_words as f64 / LATIN_WORDS_PER_MIN as f64;
    stats.reading_minutes = if stats.words == 0 { 0 } else { (exact.ceil() as usize).max(1) };
    stats
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inline_markup_is_cleaned() {
        assert_eq!(clean_inline("**bold** and __strong__ ~~gone~~ `code`"), "bold and strong gone code");
        assert_eq!(clean_inline("*em* text *中文*"), "em text 中文");
        assert_eq!(clean_inline("see [docs **v2**](http://x.y/(a)) now"), "see docs v2 now");
        assert_eq!(clean_inline("![logo](a.png) <https://a.b> x<br>y"), "logo https://a.b x y");
        assert_eq!(clean_inline(r"\*literal\* and a*b and 2 * 3"), "*literal* and a*b and 2 * 3");
        assert_eq!(clean_inline("[not a link] <span>"), "[not a link] <span>");
        assert_eq!(clean_inline("snake_case_name"), "snake_case_name");
    }

    #[test]
    fn frontmatter_detection() {
        assert_eq!(frontmatter_end("---\na: 1\n---\nbody"), Some(2));
        assert_eq!(frontmatter_end("---\na: 1\n...\n"), Some(2));
        assert_eq!(frontmatter_end("---\nno close"), None);
        assert_eq!(frontmatter_end("# title\n---\n"), None);
    }

    #[test]
    fn cjk_detection() {
        assert!(is_cjk('中') && is_cjk('か') && is_cjk('カ') && is_cjk('한'));
        assert!(!is_cjk('a') && !is_cjk('，') && !is_cjk('1'));
    }

    #[test]
    fn mixed_word_count_and_reading_time() {
        let s = compute_doc_stats("Hello, world! 你好世界\nit's a well-known fact 123\n");
        assert_eq!(s.cjk_chars, 4);
        assert_eq!(s.latin_words, 7);
        assert_eq!(s.words, 11);
        assert_eq!(s.lines, 2);
        assert_eq!(s.reading_minutes, 1);
        assert_eq!(s.chars, "Hello,world!你好世界it'sawell-knownfact123".chars().count());
    }

    #[test]
    fn stats_skip_frontmatter_and_scale() {
        let s = compute_doc_stats("---\ntitle: skipped words here\n---\n字");
        assert_eq!((s.words, s.lines), (1, 4));
        assert_eq!(compute_doc_stats(""), DocStats::default());
        let long = "中".repeat(800) + &" word".repeat(440);
        assert_eq!(compute_doc_stats(&long).reading_minutes, 4);
    }
}
