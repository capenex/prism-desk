//! Track B leaf: Pure-Rust zero-dependency GFM HTML generator for escaped rich reading window.

use crate::bridge::themes_preset::build_all_themes_css;
use crate::contract::{LuminaThemeId, MdBlock, MdBlockKind};
use prism_webview_bridge::PRISM_BRIDGE_JS_SNIPPET;
use std::collections::HashMap;

pub fn escape_html(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 8);
    for ch in raw.chars() {
        match ch { '&' => out.push_str("&amp;"), '<' => out.push_str("&lt;"), '>' => out.push_str("&gt;"), '"' => out.push_str("&quot;"), '\'' => out.push_str("&#39;"), _ => out.push(ch) }
    }
    out
}

pub fn slugify_anchor(title: &str) -> String {
    let (mut slug, mut dash) = (String::new(), false);
    for ch in title.trim().chars() {
        if ch.is_alphanumeric() { slug.extend(ch.to_lowercase()); dash = false; }
        else if (ch.is_whitespace() || matches!(ch, '-' | '_' | '.' | '/')) && !slug.is_empty() && !dash { slug.push('-'); dash = true; }
    }
    let clean = slug.trim_end_matches('-');
    if clean.is_empty() { "section".to_string() } else { clean.to_string() }
}

fn is_safe_href(url: &str) -> bool {
    let t = url.trim();
    let lower: String = t.chars().take(16).flat_map(char::to_lowercase).collect();
    !t.is_empty() && !lower.starts_with("javascript:") && !lower.starts_with("vbscript:") && !lower.starts_with("data:")
}

fn has_leading_number(text: &str) -> bool {
    let t = text.trim_start();
    let d = t.chars().take_while(|c| c.is_ascii_digit()).count();
    d > 0 && t[d..].starts_with('.')
}

pub fn render_math_fallback(latex: &str) -> String {
    const SYM: &[(&str, &str)] = &[
        ("\\alpha", "α"), ("\\beta", "β"), ("\\gamma", "γ"), ("\\delta", "δ"), ("\\epsilon", "ε"),
        ("\\theta", "θ"), ("\\lambda", "λ"), ("\\mu", "μ"), ("\\pi", "π"), ("\\sigma", "σ"),
        ("\\omega", "ω"), ("\\Delta", "Δ"), ("\\Sigma", "∑"), ("\\sum", "∑"), ("\\int", "∫"),
        ("\\infty", "∞"), ("\\approx", "≈"), ("\\neq", "≠"), ("\\leq", "≤"), ("\\geq", "≥"),
        ("\\pm", "±"), ("\\times", "×"), ("\\cdot", "·"), ("\\rightarrow", "→"), ("\\Rightarrow", "⇒"),
    ];
    let mut s = latex.trim().to_string();
    for (cmd, sym) in SYM { s = s.replace(cmd, sym); }
    let chars: Vec<char> = s.chars().collect();
    let (mut out, mut i, mut buf) = (String::with_capacity(s.len() + 16), 0, [0u8; 4]);
    while i < chars.len() {
        if (chars[i] == '^' || chars[i] == '_') && i + 1 < chars.len() {
            let tag = if chars[i] == '^' { "sup" } else { "sub" };
            i += 1;
            let body = if chars[i] == '{' {
                i += 1;
                let start = i;
                while i < chars.len() && chars[i] != '}' { i += 1; }
                let sub: String = chars[start..i].iter().collect();
                if i < chars.len() { i += 1; }
                sub
            } else {
                i += 1;
                chars[i - 1].encode_utf8(&mut buf).to_string()
            };
            out.push_str(&format!("<{tag}>{}</{tag}>", escape_html(&body)));
        } else {
            out.push_str(&escape_html(chars[i].encode_utf8(&mut buf)));
            i += 1;
        }
    }
    out
}

fn try_wrapped<'a>(rest: &'a str, delim: &str, tag: &str) -> Option<(String, &'a str)> {
    let after = rest.strip_prefix(delim)?;
    if delim == "*" && after.starts_with(' ') { return None; }
    let end = after.find(delim).filter(|&e| e > 0)?;
    Some((format!("<{tag}>{}</{tag}>", render_inline_gfm(&after[..end])), &after[end + delim.len()..]))
}

pub fn render_inline_gfm(raw: &str) -> String {
    let (mut out, mut rest, mut buf) = (String::with_capacity(raw.len() + 24), raw, [0u8; 4]);
    while !rest.is_empty() {
        if let Some((code, tail)) = rest.strip_prefix('`').and_then(|s| s.split_once('`')) {
            out.push_str(&format!("<code>{}</code>", escape_html(code)));
            rest = tail;
        } else if let Some((expr, tail)) = rest
            .strip_prefix('$')
            .filter(|a| !a.starts_with('$'))
            .and_then(|a| a.find('$').filter(|&e| e > 0).map(|e| (&a[..e], &a[e + 1..])))
        {
            out.push_str(&format!(
                "<span class=\"math-inline\" data-math-display=\"inline\" data-latex=\"{}\"><span class=\"math-fallback\">{}</span></span>",
                escape_html(expr), render_math_fallback(expr)
            ));
            rest = tail;
        } else if let Some((seg, tail)) = try_wrapped(rest, "**", "strong")
            .or_else(|| try_wrapped(rest, "~~", "del"))
            .or_else(|| try_wrapped(rest, "*", "em"))
        {
            out.push_str(&seg);
            rest = tail;
        } else if let Some((label, url, tail)) = rest
            .strip_prefix('[')
            .and_then(|s| s.split_once("]("))
            .and_then(|(l, ut)| ut.split_once(')').map(|(u, t)| (l, u, t)))
        {
            let u = url.trim();
            if is_safe_href(u) {
                out.push_str(&format!("<a href=\"{}\">{}</a>", escape_html(u), render_inline_gfm(label)));
            } else {
                out.push_str(&render_inline_gfm(label));
            }
            rest = tail;
        } else if let Some(ch) = rest.chars().next() {
            out.push_str(&escape_html(ch.encode_utf8(&mut buf)));
            rest = &rest[ch.len_utf8()..];
        }
    }
    out
}

pub fn highlight_code(code: &str, lang: &str) -> String {
    const KW: &[&str] = &[
        "fn", "pub", "let", "mut", "const", "struct", "enum", "impl", "trait", "use", "mod",
        "match", "if", "else", "for", "while", "loop", "return", "async", "await", "where",
        "type", "function", "var", "class", "import", "export", "from", "def", "true", "false",
        "null", "None", "True", "False", "SELECT", "FROM", "WHERE",
    ];
    const TY: &[&str] = &[
        "Self", "String", "Vec", "Option", "Result", "Some", "Ok", "Err", "u8", "u16", "u32",
        "u64", "usize", "i32", "i64", "f32", "f64", "bool", "str",
    ];
    let hash_cmt = matches!(lang, "py" | "python" | "toml" | "yaml" | "yml" | "sh" | "bash");
    let (mut out, mut buf) = (String::with_capacity(code.len() * 2 + 16), [0u8; 4]);
    for (li, line) in code.lines().enumerate() {
        if li > 0 { out.push('\n'); }
        let chars: Vec<char> = line.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            if (chars[i] == '/' && chars.get(i + 1) == Some(&'/')) || (hash_cmt && chars[i] == '#') {
                let cmt: String = chars[i..].iter().collect();
                out.push_str(&format!("<span class=\"tok-comment\">{}</span>", escape_html(&cmt)));
                break;
            } else if chars[i] == '"' || chars[i] == '\'' {
                let (q, start) = (chars[i], i);
                i += 1;
                while i < chars.len() {
                    if chars[i] == '\\' && i + 1 < chars.len() { i += 2; continue; }
                    i += 1;
                    if chars[i - 1] == q { break; }
                }
                let lit: String = chars[start..i].iter().collect();
                out.push_str(&format!("<span class=\"tok-string\">{}</span>", escape_html(&lit)));
            } else if chars[i].is_ascii_alphabetic() || chars[i] == '_' {
                let start = i;
                while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') { i += 1; }
                let w: String = chars[start..i].iter().collect();
                if KW.contains(&w.as_str()) { out.push_str(&format!("<span class=\"tok-keyword\">{w}</span>")); }
                else if TY.contains(&w.as_str()) { out.push_str(&format!("<span class=\"tok-type\">{w}</span>")); }
                else { out.push_str(&escape_html(&w)); }
            } else if chars[i].is_ascii_digit() {
                let start = i;
                while i < chars.len() && (chars[i].is_ascii_hexdigit() || matches!(chars[i], '.' | 'x' | '_')) { i += 1; }
                let num: String = chars[start..i].iter().collect();
                out.push_str(&format!("<span class=\"tok-number\">{}</span>", escape_html(&num)));
            } else {
                out.push_str(&escape_html(chars[i].encode_utf8(&mut buf)));
                i += 1;
            }
        }
    }
    out
}

fn is_fence_delim(s: &str) -> bool {
    let t = s.trim();
    t.starts_with("```") || t.starts_with("~~~") || t == "---"
}

fn strip_code_fences(src: &str) -> String {
    let trimmed = src.trim_end_matches(&['\r', '\n'][..]);
    if is_fence_delim(trimmed) {
        let mut lines: Vec<&str> = trimmed.lines().collect();
        if !lines.is_empty() { lines.remove(0); }
        if lines.last().is_some_and(|l| is_fence_delim(l)) { lines.pop(); }
        lines.join("\n")
    } else { trimmed.to_string() }
}

fn parse_align_row(cells: &[String]) -> Option<Vec<&'static str>> {
    (!cells.is_empty()).then_some(())?;
    cells.iter().map(|c| {
        let t = c.trim();
        (t.chars().filter(|&ch| ch == '-').count() >= 2 && t.chars().all(|ch| ch == '-' || ch == ':')).then_some(
            match (t.starts_with(':'), t.ends_with(':')) {
                (true, true) => "center", (false, true) => "right", (true, false) => "left", _ => "",
            },
        )
    }).collect()
}

fn normalize_callout(kind: &str) -> (&'static str, &'static str) {
    match kind.trim().to_ascii_uppercase().as_str() {
        "TIP" => ("tip", "TIP"), "IMPORTANT" => ("important", "IMPORTANT"),
        "WARNING" => ("warning", "WARNING"), "CAUTION" => ("caution", "CAUTION"), _ => ("note", "NOTE"),
    }
}

fn parse_callout_marker(t: &str) -> Option<(&'static str, String)> {
    let rest = t.trim_start().strip_prefix('>').map_or(t.trim_start(), str::trim_start).strip_prefix("[!")?;
    let (kind, body) = rest.split_once(']')?;
    matches!(kind.to_ascii_uppercase().as_str(), "NOTE" | "TIP" | "IMPORTANT" | "WARNING" | "CAUTION")
        .then(|| (normalize_callout(kind).0, body.trim().to_string()))
}

fn render_table_cells(tag: &str, row: &[String], aligns: Option<&Vec<&'static str>>) -> String {
    row.iter().enumerate().map(|(ci, cell)| {
        let st = aligns.and_then(|a| a.get(ci)).copied().unwrap_or("");
        let attr = if st.is_empty() { String::new() } else { format!(" style=\"text-align:{st}\"") };
        format!("<{tag}{attr}>{}</{tag}>", render_inline_gfm(cell))
    }).collect()
}

fn render_blocks_to_body(blocks: &[MdBlock]) -> String {
    let (mut body, mut seen, mut i) = (String::with_capacity(blocks.len() * 96 + 64), HashMap::new(), 0);
    while i < blocks.len() {
        let b = &blocks[i];
        match &b.kind {
            MdBlockKind::Heading { level, anchor } => {
                let lvl = (*level).clamp(1, 6);
                let base = if anchor.trim().is_empty() { slugify_anchor(&b.display_text) } else { slugify_anchor(anchor) };
                let cnt = seen.entry(base.clone()).or_insert(0usize);
                let id = if *cnt == 0 { base } else { format!("{base}-{cnt}") };
                *cnt += 1;
                let num = if has_leading_number(&b.display_text) { " data-numbered=\"true\"" } else { "" };
                body.push_str(&format!(
                    "<h{lvl} id=\"{id}\"{num}><a class=\"heading-anchor\" href=\"#{id}\" aria-label=\"定位章节\">{txt}</a></h{lvl}>\n",
                    id = escape_html(&id), txt = render_inline_gfm(&b.display_text)
                ));
                i += 1;
            }
            MdBlockKind::CodeFence { lang } => {
                let l = if lang.trim().is_empty() { "text" } else { lang.trim() };
                let start = i;
                let mut lines = Vec::new();
                while let Some(MdBlock { kind: MdBlockKind::CodeFence { lang: l2 }, raw_text, display_text, .. }) = blocks.get(i) {
                    if l2 != lang { break; }
                    let src = if !raw_text.is_empty() { raw_text.as_str() } else { display_text.as_str() };
                    lines.push(src);
                    i += 1;
                    if src.contains('\n') || (i > start + 1 && is_fence_delim(src)) { break; }
                }
                let code = strip_code_fences(&lines.join("\n"));
                body.push_str(&format!("<figure class=\"code-block\" data-lang=\"{le}\"><figcaption class=\"code-header\"><span class=\"code-lang\">{le}</span></figcaption><pre><code>{}</code></pre></figure>\n", highlight_code(&code, l), le = escape_html(l)));
            }
            MdBlockKind::TableRow => {
                let mut rows = Vec::new();
                while i < blocks.len() && matches!(blocks[i].kind, MdBlockKind::TableRow) {
                    let src = if !blocks[i].raw_text.is_empty() { &blocks[i].raw_text } else { &blocks[i].display_text };
                    rows.push(src.trim().trim_start_matches('|').trim_end_matches('|').split('|').map(|c| c.trim().to_string()).collect::<Vec<_>>());
                    i += 1;
                }
                if !rows.is_empty() {
                    let aligns = rows.get(1).and_then(|r| parse_align_row(r));
                    body.push_str(&format!("<div class=\"table-wrap\"><table><thead><tr>{}</tr></thead><tbody>", render_table_cells("th", &rows[0], aligns.as_ref())));
                    for row in rows.iter().skip(if aligns.is_some() { 2 } else { 1 }) {
                        body.push_str(&format!("<tr>{}</tr>", render_table_cells("td", row, aligns.as_ref())));
                    }
                    body.push_str("</tbody></table></div>\n");
                }
            }
            MdBlockKind::ListItem { .. } => {
                let tag = if b.raw_text.trim_start().chars().next().is_some_and(|c| c.is_ascii_digit()) { "ol" } else { "ul" };
                body.push_str(&format!("<{tag} class=\"md-list\">"));
                while let Some(MdBlock { kind: MdBlockKind::ListItem { checked }, display_text, .. }) = blocks.get(i) {
                    let t = display_text.trim();
                    let clean = t.strip_prefix("[x] ").or_else(|| t.strip_prefix("[X] ")).or_else(|| t.strip_prefix("[ ] ")).unwrap_or(t);
                    match checked {
                        Some(done) => body.push_str(&format!("<li class=\"task-list-item\"><input type=\"checkbox\" disabled{} aria-label=\"任务项\"/><span>{}</span></li>", if *done { " checked" } else { "" }, render_inline_gfm(clean))),
                        None => body.push_str(&format!("<li>{}</li>", render_inline_gfm(clean))),
                    }
                    i += 1;
                }
                body.push_str(&format!("</{tag}>\n"));
            }
            MdBlockKind::Callout { kind } => {
                let (slug, badge) = normalize_callout(kind);
                let mut parts = Vec::new();
                while let Some(MdBlock { kind: MdBlockKind::Callout { kind: k2 }, display_text, .. }) = blocks.get(i) {
                    if normalize_callout(k2).0 != slug { break; }
                    let clean = parse_callout_marker(display_text).map(|(_, r)| r).unwrap_or_else(|| display_text.clone());
                    if !clean.trim().is_empty() { parts.push(render_inline_gfm(&clean)); }
                    i += 1;
                }
                body.push_str(&format!("<aside class=\"callout callout-{slug}\" data-callout=\"{slug}\" role=\"note\"><div class=\"callout-head\"><span class=\"callout-badge\">{badge}</span></div><div class=\"callout-body\">{}</div></aside>\n", parts.join("<br/>")));
            }
            MdBlockKind::Blockquote => {
                if let Some((slug, rest)) = parse_callout_marker(&b.raw_text).or_else(|| parse_callout_marker(&b.display_text)) {
                    let (_, badge) = normalize_callout(slug);
                    body.push_str(&format!("<aside class=\"callout callout-{slug}\" data-callout=\"{slug}\" role=\"note\"><div class=\"callout-head\"><span class=\"callout-badge\">{badge}</span></div><div class=\"callout-body\">{}</div></aside>\n", render_inline_gfm(&rest)));
                    i += 1;
                } else {
                    let mut lines = Vec::new();
                    while i < blocks.len() && matches!(blocks[i].kind, MdBlockKind::Blockquote) {
                        lines.push(render_inline_gfm(&blocks[i].display_text));
                        i += 1;
                    }
                    body.push_str(&format!("<blockquote><p>{}</p></blockquote>\n", lines.join("<br/>")));
                }
            }
            MdBlockKind::MathBlock => {
                let (start, mut parts) = (i, Vec::new());
                while let Some(MdBlock { kind: MdBlockKind::MathBlock, raw_text, display_text, .. }) = blocks.get(i) {
                    let src = if !raw_text.is_empty() { raw_text.as_str() } else { display_text.as_str() };
                    let t = src.trim();
                    let inner = t.trim_start_matches("$$").trim_end_matches("$$").trim();
                    if !inner.is_empty() { parts.push(inner); }
                    i += 1;
                    if src.contains('\n') || (t.starts_with("$$") && t.ends_with("$$") && t.len() > 2) || (i > start + 1 && t.ends_with("$$")) { break; }
                }
                let expr = parts.join("\n");
                body.push_str(&format!("<div class=\"math-block katex-block-wrap\" data-math-display=\"block\" data-latex=\"{}\"><span class=\"math-fallback\">{}</span></div>\n", escape_html(&expr), render_math_fallback(&expr)));
            }
            MdBlockKind::ThematicBreak => { body.push_str("<hr/>\n"); i += 1; }
            MdBlockKind::BlankLine => i += 1,
            MdBlockKind::Paragraph => { body.push_str(&format!("<p>{}</p>\n", render_inline_gfm(&b.display_text))); i += 1; }
        }
    }
    body
}

#[allow(dead_code)]
pub fn render_markdown_to_rich_html(title: &str, theme_id: LuminaThemeId, markdown: &str) -> String {
    let (mut blocks, lines, mut i) = (Vec::new(), markdown.lines().collect::<Vec<_>>(), 0);
    let mut push = |ln: usize, kind: MdBlockKind, raw: &str, disp: String| {
        blocks.push(MdBlock { id: blocks.len(), line_number: ln, kind, raw_text: raw.to_string(), display_text: disp });
    };
    while i < lines.len() {
        let (line, t) = (lines[i], lines[i].trim());
        if t.is_empty() { i += 1; continue; }
        if let Some(lang) = t.strip_prefix("```") {
            let (start, mut code) = (i + 1, Vec::new());
            i += 1;
            while i < lines.len() && !lines[i].trim_start().starts_with("```") { code.push(lines[i]); i += 1; }
            if i < lines.len() { i += 1; }
            let joined = code.join("\n");
            push(start, MdBlockKind::CodeFence { lang: lang.trim().to_string() }, &joined, joined.clone());
            continue;
        }
        if t.starts_with("$$") {
            let start = i + 1;
            let expr = if t.len() > 2 && t.ends_with("$$") { i += 1; t[2..t.len() - 2].to_string() } else {
                i += 1;
                let mut inner = vec![t.trim_start_matches("$$")];
                while i < lines.len() && !lines[i].trim().ends_with("$$") { inner.push(lines[i]); i += 1; }
                if i < lines.len() { inner.push(lines[i].trim().trim_end_matches("$$")); i += 1; }
                inner.join("\n")
            };
            push(start, MdBlockKind::MathBlock, &expr, expr.clone());
            continue;
        }
        if t.starts_with('#') {
            let lvl = t.chars().take_while(|&c| c == '#').count();
            let txt = t[lvl..].trim();
            push(i + 1, MdBlockKind::Heading { level: lvl as u8, anchor: slugify_anchor(txt) }, line, txt.to_string());
        } else if t == "---" || t == "***" { push(i + 1, MdBlockKind::ThematicBreak, line, String::new()); }
        else if t.starts_with('|') { push(i + 1, MdBlockKind::TableRow, line, line.to_string()); }
        else if let Some(q) = t.strip_prefix('>') {
            match parse_callout_marker(q.trim()) {
                Some((slug, rest)) => push(i + 1, MdBlockKind::Callout { kind: slug.to_string() }, line, rest),
                None => push(i + 1, MdBlockKind::Blockquote, line, q.trim().to_string()),
            }
        } else if let Some(item) = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")) {
            let (chk, disp) = if let Some(r) = item.strip_prefix("[x] ").or_else(|| item.strip_prefix("[X] ")) { (Some(true), r) }
                else if let Some(r) = item.strip_prefix("[ ] ") { (Some(false), r) } else { (None, item) };
            push(i + 1, MdBlockKind::ListItem { checked: chk }, line, disp.to_string());
        } else { push(i + 1, MdBlockKind::Paragraph, line, t.to_string()); }
        i += 1;
    }
    render_rich_preview_html(title, theme_id, &blocks)
}

const LUMINA_BRIDGE_CONTROLLER_JS: &str = r##"<script id="lumina-rich-controller">(function(){
function applyTheme(s,n){if(!s)return;document.documentElement.setAttribute("data-theme",s);var p=document.querySelectorAll(".theme-pill[data-theme-slug]");for(var i=0;i<p.length;i++)p[i].setAttribute("data-active",p[i].getAttribute("data-theme-slug")===s?"true":"false");if(n&&window.PrismBridge)window.PrismBridge.notify("prism.syncTheme",{theme:s});}
function scrollToAnchor(a){var el=a?document.getElementById(a.charAt(0)==="#"?a.slice(1):a):null;if(el&&el.scrollIntoView)el.scrollIntoView({behavior:"smooth",block:"start"});}
document.addEventListener("click",function(ev){var t=ev.target&&ev.target.closest?ev.target:null;if(!t)return;var b=t.closest(".theme-pill[data-theme-slug]");if(b){applyTheme(b.getAttribute("data-theme-slug"),true);return;}var l=t.closest("a.heading-anchor");if(l&&window.PrismBridge){var h=l.getAttribute("href")||"";if(h.charAt(0)==="#")window.PrismBridge.notify("prism.navigateSection",{anchor:h.slice(1)});}});
if(window.PrismBridge&&typeof window.PrismBridge.onNotification==="function"){window.PrismBridge.onNotification(function(m){if(!m||!m.params)return;if(m.method==="prism.syncTheme")applyTheme(m.params.theme,false);else if(m.method==="prism.navigateSection")scrollToAnchor(m.params.anchor);});}
function tryKatex(){if(!navigator.onLine||!document.querySelector("[data-latex]"))return;var c=document.createElement("link");c.rel="stylesheet";c.href="https://cdn.jsdelivr.net/npm/katex@0.16.11/dist/katex.min.css";document.head.appendChild(c);var j=document.createElement("script");j.async=true;j.src="https://cdn.jsdelivr.net/npm/katex@0.16.11/dist/katex.min.js";j.onload=function(){if(!window.katex)return;var ns=document.querySelectorAll("[data-latex]");for(var k=0;k<ns.length;k++){try{window.katex.render(ns[k].getAttribute("data-latex")||"",ns[k],{displayMode:ns[k].getAttribute("data-math-display")==="block",throwOnError:false});}catch(_){}}};j.onerror=function(){};document.head.appendChild(j);}
if(document.readyState==="loading")document.addEventListener("DOMContentLoaded",tryKatex);else tryKatex();})();</script>"##;

pub fn render_rich_preview_html(title: &str, theme_id: LuminaThemeId, blocks: &[MdBlock]) -> String {
    let (themes_css, body_html, safe_title, active_slug) = (build_all_themes_css(), render_blocks_to_body(blocks), escape_html(title), theme_id.slug());
    let pills: String = LuminaThemeId::ALL.iter().map(|&id| format!("<button type=\"button\" class=\"theme-pill\" data-theme-slug=\"{}\" data-active=\"{}\" aria-label=\"切换主题 {}\">{}</button>", id.slug(), if id == theme_id { "true" } else { "false" }, id.display_name_zh(), id.display_name_zh())).collect();
    format!("<!doctype html>\n<html lang=\"zh-CN\" data-theme=\"{active_slug}\">\n<head><meta charset=\"utf-8\"/><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"/><title>{safe_title}</title><style>\n{themes_css}</style></head>\n<body><header class=\"reader-bar\"><div class=\"reader-title\">{safe_title}</div><nav class=\"theme-pills\" aria-label=\"主题切换\">{pills}</nav></header><main class=\"doc-shell\"><article class=\"markdown-body\">\n{body_html}</article></main>\n{PRISM_BRIDGE_JS_SNIPPET}\n{LUMINA_BRIDGE_CONTROLLER_JS}\n</body></html>")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_xss_escaping_across_all_contexts() {
        let xss_md = "# <script>alert(1)</script>\n\nClick [bad](javascript:alert(2)) and `<img src=x onerror=alert(3)>`.\n\n> [!WARNING] <svg onload=alert(4)>\n\n| <b onclick=x>H</b> |\n| --- |\n| <iframe src=x> |\n";
        let html = render_markdown_to_rich_html("\"><script>xss</script>", LuminaThemeId::InkNight, xss_md);
        assert!(!html.contains("<script>alert(1)</script>"));
        assert!(!html.contains("<script>xss</script>"));
        assert!(!html.contains("javascript:alert"));
        assert!(!html.contains("<svg onload"));
        assert!(!html.contains("<iframe src=x>"));
        assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
    }

    #[test]
    fn test_four_themes_export_and_prism_bridge_rpc_script() {
        for theme in LuminaThemeId::ALL {
            let html = render_rich_preview_html("Lumina Spec", theme, &[]);
            assert!(html.contains(&format!("<html lang=\"zh-CN\" data-theme=\"{}\">", theme.slug())));
            assert!(html.contains(&format!("data-theme-slug=\"{}\" data-active=\"true\"", theme.slug())));
            assert!(html.contains("window.PrismBridge"));
            assert!(html.contains("prism.syncTheme"));
            assert!(html.contains("prism.navigateSection"));
            assert!(!html.contains(" title=\""));
        }
    }

    #[test]
    fn test_anchors_dedup_gfm_tables_tasks_callouts_code_and_latex() {
        let md = "# 架构总览 Architecture\n\n## 架构总览 Architecture\n\n## 1. 已有编号章节\n\n- [x] 完成 GPU 渲染\n- [ ] 待接入 KaTeX\n\n> [!TIP] 零驻留逃生窗提示\n\n| 模块 | 开销 |\n| :--- | ---: |\n| `prism-core` | $O(1)$ |\n\n```rust\n// Pure GPU\npub fn run() -> Result<u32, String> { Ok(42) }\n```\n\n$$\n\\sum_{i=1}^{n} \\alpha_i \\leq \\infty\n$$\n";
        let html = render_markdown_to_rich_html("Doc", LuminaThemeId::LatexAcademic, md);
        assert!(html.contains("id=\"架构总览-architecture\""));
        assert!(html.contains("id=\"架构总览-architecture-1\""));
        assert!(html.contains("data-numbered=\"true\""));
        assert!(html.contains("type=\"checkbox\" disabled checked"));
        assert!(html.contains("callout callout-tip"));
        assert!(html.contains("style=\"text-align:right\""));
        assert!(html.contains("class=\"tok-keyword\">pub</span>"));
        assert!(html.contains("class=\"tok-comment\">// Pure GPU</span>"));
        assert!(html.contains("class=\"math-inline\""));
        assert!(html.contains("class=\"math-block katex-block-wrap\""));
        assert!(html.contains("∑<sub>i=1</sub><sup>n</sup>"));
        assert!(html.contains("α<sub>i</sub> ≤ ∞"));
    }

    #[test]
    fn test_direct_md_blocks_compilation_callout_ordered_list_and_fences() {
        let blocks = vec![
            MdBlock { id: 0, line_number: 1, kind: MdBlockKind::Heading { level: 2, anchor: String::new() }, raw_text: "## 逃生舱测试".into(), display_text: "逃生舱测试".into() },
            MdBlock { id: 1, line_number: 2, kind: MdBlockKind::Blockquote, raw_text: "> [!NOTE] 内联告警".into(), display_text: "[!NOTE] 内联告警".into() },
            MdBlock { id: 2, line_number: 3, kind: MdBlockKind::ListItem { checked: None }, raw_text: "1. 第一步".into(), display_text: "第一步".into() },
            MdBlock { id: 3, line_number: 4, kind: MdBlockKind::CodeFence { lang: "python".into() }, raw_text: "```python\n# note\ndef ok(): return 'yes'\n```".into(), display_text: String::new() },
            MdBlock { id: 4, line_number: 7, kind: MdBlockKind::ThematicBreak, raw_text: "---".into(), display_text: String::new() },
            MdBlock { id: 5, line_number: 8, kind: MdBlockKind::BlankLine, raw_text: String::new(), display_text: String::new() },
        ];
        let html = render_rich_preview_html("Blocks", LuminaThemeId::KyotoEditorial, &blocks);
        assert!(html.contains("<h2 id=\"逃生舱测试\">"));
        assert!(html.contains("callout callout-note"));
        assert!(html.contains("<ol class=\"md-list\"><li>第一步</li></ol>"));
        assert!(html.contains("class=\"tok-comment\"># note</span>"));
        assert!(html.contains("class=\"tok-string\">&#39;yes&#39;</span>"));
        assert!(html.contains("<hr/>"));
    }

    #[test]
    fn test_slugify_edge_cases_and_safe_url_filtering() {
        assert_eq!(slugify_anchor("   ???   "), "section");
        assert_eq!(slugify_anchor("Prism-Desk 2.0 / Stage_3"), "prism-desk-2-0-stage-3");
        let inline = render_inline_gfm("[ok](https://example.com/a&b) [bad](data:text/html,<script>) [vb](vbscript:msgbox)");
        assert!(inline.contains("<a href=\"https://example.com/a&amp;b\">ok</a>"));
        assert!(!inline.contains("data:text/html"));
        assert!(!inline.contains("vbscript:"));
    }

    #[test]
    fn test_per_line_code_fence_and_math_block_merging() {
        let blocks = vec![
            MdBlock { id: 0, line_number: 1, kind: MdBlockKind::CodeFence { lang: "rust".into() }, raw_text: "```rust".into(), display_text: String::new() },
            MdBlock { id: 1, line_number: 2, kind: MdBlockKind::CodeFence { lang: "rust".into() }, raw_text: "let x = 7;".into(), display_text: "let x = 7;".into() },
            MdBlock { id: 2, line_number: 3, kind: MdBlockKind::CodeFence { lang: "rust".into() }, raw_text: "```".into(), display_text: String::new() },
            MdBlock { id: 3, line_number: 4, kind: MdBlockKind::MathBlock, raw_text: "$$".into(), display_text: String::new() },
            MdBlock { id: 4, line_number: 5, kind: MdBlockKind::MathBlock, raw_text: "\\Delta x \\approx 0".into(), display_text: "\\Delta x \\approx 0".into() },
            MdBlock { id: 5, line_number: 6, kind: MdBlockKind::MathBlock, raw_text: "$$".into(), display_text: String::new() },
        ];
        let html = render_rich_preview_html("PerLine", LuminaThemeId::NordicFrost, &blocks);
        assert_eq!(html.matches("<figure class=\"code-block\"").count(), 1);
        assert_eq!(html.matches("class=\"math-block katex-block-wrap\"").count(), 1);
        assert!(html.contains("Δ x ≈ 0"));
    }
}
