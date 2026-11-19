//! 轻量零依赖语法高亮词法器（输出 `Vec<TextSpan>` 供 DirectWrite 段内富文本渲染）

use crate::glass_themes::SyntaxColors;
use prism_core::{SpanStyle, TextSpan};
use prism_math::Color;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lang {
    Python,
    Toml,
    Rust,
    Generic,
}

fn detect_lang(hint: &str) -> Lang {
    let low = hint.trim().to_ascii_lowercase();
    if low.ends_with(".py") || low == "py" || low == "python" {
        Lang::Python
    } else if low.ends_with(".toml") || low == "toml" {
        Lang::Toml
    } else if low.ends_with(".rs") || low == "rs" || low == "rust" {
        Lang::Rust
    } else {
        Lang::Generic
    }
}

/// 将多行代码块转为带 5 色语法高亮的 `Vec<TextSpan>`（零 unwrap，严格保留 UTF-8 字符边界）
pub fn highlight_code_block(code: &str, lang_hint: &str, syn: &SyntaxColors) -> Vec<TextSpan> {
    let lang = detect_lang(lang_hint);
    let mut out = Vec::with_capacity(code.len() / 6 + 8);
    let lines: Vec<&str> = code.split('\n').collect();
    for (idx, line) in lines.iter().enumerate() {
        highlight_line(line, lang, syn, &mut out);
        if idx + 1 < lines.len() {
            push_span(&mut out, "\n", syn.code_fg);
        }
    }
    out
}

/// 将 `read_file_preview` 输出的带行号文本转为「弱化行号 + 语法高亮源码」富文本片段
pub fn highlight_numbered_preview(
    preview: &str,
    filename: Option<&str>,
    syn: &SyntaxColors,
    muted: Color,
) -> Vec<TextSpan> {
    let lang = filename.map(detect_lang).unwrap_or(Lang::Generic);
    let mut out = Vec::with_capacity(preview.len() / 5 + 16);
    let lines: Vec<&str> = preview.split('\n').collect();
    for (idx, line) in lines.iter().enumerate() {
        if line.starts_with("... (") {
            push_span(&mut out, line, muted);
        } else if let Some((num_part, rest)) = split_preview_line(line) {
            push_span(&mut out, &format!("{num_part:>2}  "), muted);
            highlight_line(rest, lang, syn, &mut out);
        } else {
            highlight_line(line, lang, syn, &mut out);
        }
        if idx + 1 < lines.len() {
            push_span(&mut out, "\n", syn.code_fg);
        }
    }
    out
}

fn split_preview_line(line: &str) -> Option<(&str, &str)> {
    let pipe = line.find(" | ")?;
    let prefix = line.get(..pipe)?.trim();
    if prefix.is_empty() || !prefix.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let rest = line.get(pipe + 3..)?;
    Some((prefix, rest))
}

fn highlight_line(line: &str, lang: Lang, syn: &SyntaxColors, out: &mut Vec<TextSpan>) {
    if line.is_empty() {
        return;
    }
    if lang == Lang::Toml {
        highlight_toml_line(line, syn, out);
        return;
    }

    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut expect_fn_name = false;

    while i < len {
        let b = bytes[i];
        // 行尾注释
        if (lang == Lang::Python && b == b'#')
            || (lang != Lang::Python && b == b'/' && i + 1 < len && bytes[i + 1] == b'/')
            || (lang == Lang::Generic && b == b'#')
        {
            if let Some(cmt) = line.get(i..) {
                push_span(out, cmt, syn.cmt);
            }
            return;
        }
        // 字符串字面量
        if b == b'"' || b == b'\'' {
            let quote = b;
            let start = i;
            i += 1;
            while i < len {
                if bytes[i] == b'\\' && i + 1 < len {
                    i += 2;
                    continue;
                }
                if bytes[i] == quote {
                    i += 1;
                    break;
                }
                i += 1;
            }
            if let Some(seg) = line.get(start..i) {
                push_span(out, seg, syn.str_lit);
            }
            expect_fn_name = false;
            continue;
        }
        // 数字字面量
        if b.is_ascii_digit() {
            let start = i;
            while i < len
                && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'.' || bytes[i] == b'_')
            {
                i += 1;
            }
            if let Some(seg) = line.get(start..i) {
                push_span(out, seg, syn.num);
            }
            expect_fn_name = false;
            continue;
        }
        // 标识符 / 关键字 / 函数名
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            if let Some(word) = line.get(start..i) {
                let col = if expect_fn_name {
                    expect_fn_name = false;
                    syn.func
                } else if is_keyword(lang, word) {
                    if matches!(word, "def" | "fn" | "class" | "struct" | "enum") {
                        expect_fn_name = true;
                    }
                    syn.kw
                } else if i < len && bytes[i] == b'(' {
                    syn.func
                } else {
                    syn.code_fg
                };
                push_span(out, word, col);
            }
            continue;
        }
        // 其他单字符（安全处理 UTF-8 多字节字符）
        let ch_len = line
            .get(i..)
            .and_then(|s| s.chars().next())
            .map(char::len_utf8)
            .unwrap_or(1);
        if let Some(seg) = line.get(i..i + ch_len) {
            push_span(out, seg, syn.code_fg);
        }
        if !b.is_ascii_whitespace() {
            expect_fn_name = false;
        }
        i += ch_len;
    }
}

fn highlight_toml_line(line: &str, syn: &SyntaxColors, out: &mut Vec<TextSpan>) {
    let trimmed = line.trim_start();
    let indent_len = line.len().saturating_sub(trimmed.len());
    if indent_len > 0 {
        if let Some(ws) = line.get(..indent_len) {
            push_span(out, ws, syn.code_fg);
        }
    }
    if trimmed.starts_with('#') {
        push_span(out, trimmed, syn.cmt);
        return;
    }
    if trimmed.starts_with('[') && trimmed.ends_with(']') {
        push_span(out, trimmed, syn.kw);
        return;
    }
    highlight_line(trimmed, Lang::Generic, syn, out);
}

fn is_keyword(lang: Lang, w: &str) -> bool {
    match lang {
        Lang::Python => matches!(
            w,
            "def" | "class" | "return" | "if" | "elif" | "else" | "while" | "for" | "in"
                | "not" | "and" | "or" | "import" | "from" | "as" | "with" | "try" | "except"
                | "pass" | "break" | "continue" | "True" | "False" | "None" | "async" | "await"
                | "lambda" | "yield"
        ),
        Lang::Rust => matches!(
            w,
            "fn" | "let" | "mut" | "pub" | "struct" | "enum" | "impl" | "trait" | "for" | "in"
                | "if" | "else" | "match" | "while" | "loop" | "return" | "use" | "mod" | "const"
                | "static" | "type" | "where" | "async" | "await" | "true" | "false" | "Self"
                | "self" | "crate" | "super" | "unsafe" | "as" | "ref" | "move"
        ),
        Lang::Toml | Lang::Generic => matches!(
            w,
            "true" | "false" | "null" | "return" | "if" | "else" | "for" | "while" | "fn"
                | "function" | "const" | "let" | "var" | "struct" | "float" | "float2" | "float3"
                | "float4"
        ),
    }
}

fn push_span(out: &mut Vec<TextSpan>, text: &str, color: Color) {
    if text.is_empty() {
        return;
    }
    if let Some(last) = out.last_mut() {
        if last.style.color == Some(color) && last.style.mono {
            last.text.push_str(text);
            return;
        }
    }
    out.push(TextSpan::styled(text, SpanStyle::new().mono().color(color)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glass_themes::{build_glass_tokens, GlassPalette, GlassTier};

    #[test]
    fn highlights_python_and_preserves_exact_text() {
        let tk = build_glass_tokens(GlassPalette::TwilightInk, GlassTier::Balanced, 22.0);
        let src = "def binary_search(nums, target):\n    while left <= right:  # 边界注释\n        return -1";
        let spans = highlight_code_block(src, "python", &tk.syntax);
        let joined: String = spans.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(joined, src);
        assert!(spans.iter().any(|s| s.text == "def" && s.style.color == Some(tk.syntax.kw)));
        assert!(spans.iter().any(|s| s.text == "binary_search" && s.style.color == Some(tk.syntax.func)));
        assert!(spans.iter().any(|s| s.text.contains("# 边界注释") && s.style.color == Some(tk.syntax.cmt)));
    }

    #[test]
    fn highlights_numbered_toml_preview_cleanly() {
        let tk = build_glass_tokens(GlassPalette::IceSky, GlassTier::Balanced, 22.0);
        let preview = " 1 | [workspace]\n 2 | resolver = \"2\"\n 3 | # 注释";
        let spans = highlight_numbered_preview(preview, Some("Cargo.toml"), &tk.syntax, tk.text_muted);
        assert!(spans.iter().any(|s| s.text == "[workspace]" && s.style.color == Some(tk.syntax.kw)));
        assert!(spans.iter().any(|s| s.text == "\"2\"" && s.style.color == Some(tk.syntax.str_lit)));
        assert!(spans.iter().any(|s| s.text == "# 注释" && s.style.color == Some(tk.syntax.cmt)));
    }
}
