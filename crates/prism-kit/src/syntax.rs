//! 零依赖 5 色轻量语法高亮词法器（输出 `Vec<TextSpan>`，支持 Rust / Python / TOML / JSON / JS/TS / Plain）

use crate::theme::SyntaxTokens;
use prism_core::{SpanStyle, TextSpan};
use prism_math::Color;

/// 词法高亮支持的语言枚举
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CodeLang {
    Rust,
    Python,
    Toml,
    Json,
    JsTs,
    Plain,
}

impl CodeLang {
    /// 根据文件名、扩展名或 Markdown 代码块语言标签推断语言
    pub fn from_hint(hint: &str) -> Self {
        let low = hint.trim().to_ascii_lowercase();
        if low.ends_with(".rs") || low == "rs" || low == "rust" {
            Self::Rust
        } else if low.ends_with(".py") || low == "py" || low == "python" {
            Self::Python
        } else if low.ends_with(".toml") || low == "toml" {
            Self::Toml
        } else if low.ends_with(".json") || low.ends_with(".jsonc") || low == "json" || low == "jsonc"
        {
            Self::Json
        } else if low.ends_with(".js")
            || low.ends_with(".jsx")
            || low.ends_with(".ts")
            || low.ends_with(".tsx")
            || low.ends_with(".mjs")
            || matches!(
                low.as_str(),
                "js" | "jsx" | "ts" | "tsx" | "javascript" | "typescript"
            )
        {
            Self::JsTs
        } else {
            Self::Plain
        }
    }
}

/// 高亮单行代码并返回合并后的 `Vec<TextSpan>`（零 unwrap，严格保留 UTF-8 字符边界）
pub fn highlight_code_line(line: &str, lang: CodeLang, syn: &SyntaxTokens) -> Vec<TextSpan> {
    let mut out = Vec::with_capacity(line.len() / 6 + 4);
    highlight_line_into(line, lang, syn, &mut out);
    out
}

/// 高亮多行代码块并返回 `Vec<TextSpan>`
pub fn highlight_code_block(code: &str, lang: CodeLang, syn: &SyntaxTokens) -> Vec<TextSpan> {
    let mut out = Vec::with_capacity(code.len() / 6 + 8);
    let lines: Vec<&str> = code.split('\n').collect();
    for (idx, line) in lines.iter().enumerate() {
        highlight_line_into(line, lang, syn, &mut out);
        if idx + 1 < lines.len() {
            push_span(&mut out, "\n", syn.code_fg);
        }
    }
    out
}

/// 按语言字符串或文件名提示高亮多行代码块
pub fn highlight_code_block_by_hint(
    code: &str,
    lang_hint: &str,
    syn: &SyntaxTokens,
) -> Vec<TextSpan> {
    highlight_code_block(code, CodeLang::from_hint(lang_hint), syn)
}

/// 将带 `1 | ...` 行号前缀的预览文本转为「弱化行号 + 语法高亮源码」富文本片段
pub fn highlight_numbered_preview(
    preview: &str,
    filename: Option<&str>,
    syn: &SyntaxTokens,
    muted: Color,
) -> Vec<TextSpan> {
    let lang = filename.map(CodeLang::from_hint).unwrap_or(CodeLang::Plain);
    let mut out = Vec::with_capacity(preview.len() / 5 + 16);
    let lines: Vec<&str> = preview.split('\n').collect();
    for (idx, line) in lines.iter().enumerate() {
        if line.starts_with("... (") {
            push_span(&mut out, line, muted);
        } else if let Some((num_part, rest)) = split_preview_line(line) {
            push_span(&mut out, &format!("{num_part:>2}  "), muted);
            highlight_line_into(rest, lang, syn, &mut out);
        } else {
            highlight_line_into(line, lang, syn, &mut out);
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

fn highlight_line_into(line: &str, lang: CodeLang, syn: &SyntaxTokens, out: &mut Vec<TextSpan>) {
    if line.is_empty() {
        return;
    }
    if lang == CodeLang::Toml {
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
        if is_line_comment(lang, bytes, i) {
            if let Some(cmt) = line.get(i..) {
                push_span(out, cmt, syn.comment);
            }
            return;
        }
        // 单行块注释 /* ... */（Rust / JS/TS / JSONC）
        if matches!(lang, CodeLang::Rust | CodeLang::JsTs | CodeLang::Json)
            && b == b'/'
            && i + 1 < len
            && bytes[i + 1] == b'*'
        {
            let start = i;
            i += 2;
            while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = if i + 1 < len { i + 2 } else { len };
            if let Some(seg) = line.get(start..i) {
                push_span(out, seg, syn.comment);
            }
            continue;
        }
        // 字符串字面量（JS/TS 额外支持反引号模板字符串）
        let is_quote = b == b'"' || b == b'\'' || (lang == CodeLang::JsTs && b == b'`');
        if is_quote {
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
            let is_json_key = lang == CodeLang::Json && quote == b'"' && next_non_ws_is(bytes, i, b':');
            let col = if is_json_key { syn.keyword } else { syn.string };
            if let Some(seg) = line.get(start..i) {
                push_span(out, seg, col);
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
                push_span(out, seg, syn.number);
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
                    syn.function
                } else if is_keyword(lang, word) {
                    if matches!(word, "def" | "fn" | "function" | "class" | "struct" | "enum") {
                        expect_fn_name = true;
                    }
                    syn.keyword
                } else if lang != CodeLang::Json && i < len && bytes[i] == b'(' {
                    syn.function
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

fn is_line_comment(lang: CodeLang, bytes: &[u8], i: usize) -> bool {
    let b = bytes[i];
    let has_slash_slash = b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/';
    match lang {
        CodeLang::Python | CodeLang::Toml => b == b'#',
        CodeLang::Rust | CodeLang::JsTs | CodeLang::Json => has_slash_slash,
        CodeLang::Plain => b == b'#' || has_slash_slash,
    }
}

fn next_non_ws_is(bytes: &[u8], mut i: usize, target: u8) -> bool {
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    i < bytes.len() && bytes[i] == target
}

fn highlight_toml_line(line: &str, syn: &SyntaxTokens, out: &mut Vec<TextSpan>) {
    let trimmed = line.trim_start();
    let indent_len = line.len().saturating_sub(trimmed.len());
    if indent_len > 0 {
        if let Some(ws) = line.get(..indent_len) {
            push_span(out, ws, syn.code_fg);
        }
    }
    if trimmed.starts_with('#') {
        push_span(out, trimmed, syn.comment);
        return;
    }
    if trimmed.starts_with('[') && trimmed.ends_with(']') {
        push_span(out, trimmed, syn.keyword);
        return;
    }
    highlight_line_into(trimmed, CodeLang::Plain, syn, out);
}

fn is_keyword(lang: CodeLang, w: &str) -> bool {
    match lang {
        CodeLang::Python => matches!(
            w,
            "def" | "class" | "return" | "if" | "elif" | "else" | "while" | "for" | "in"
                | "not" | "and" | "or" | "import" | "from" | "as" | "with" | "try" | "except"
                | "pass" | "break" | "continue" | "True" | "False" | "None" | "async" | "await"
                | "lambda" | "yield"
        ),
        CodeLang::Rust => matches!(
            w,
            "fn" | "let" | "mut" | "pub" | "struct" | "enum" | "impl" | "trait" | "for" | "in"
                | "if" | "else" | "match" | "while" | "loop" | "return" | "use" | "mod" | "const"
                | "static" | "type" | "where" | "async" | "await" | "true" | "false" | "Self"
                | "self" | "crate" | "super" | "unsafe" | "as" | "ref" | "move"
        ),
        CodeLang::JsTs => matches!(
            w,
            "function" | "const" | "let" | "var" | "return" | "if" | "else" | "for" | "while"
                | "switch" | "case" | "break" | "continue" | "import" | "export" | "from"
                | "default" | "class" | "extends" | "new" | "async" | "await" | "try" | "catch"
                | "finally" | "throw" | "type" | "interface" | "enum" | "as" | "true" | "false"
                | "null" | "undefined" | "this"
        ),
        CodeLang::Json => matches!(w, "true" | "false" | "null"),
        CodeLang::Toml | CodeLang::Plain => matches!(
            w,
            "true" | "false" | "null" | "return" | "if" | "else" | "for" | "while" | "fn"
                | "function" | "const" | "let" | "var" | "struct"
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
