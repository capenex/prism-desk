//! Track B leaf: Pure-Rust lightweight HTML template builder for escaped rich reading window.

use crate::contract::{LuminaThemeId, MdBlock, MdBlockKind};

fn escape_html(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

pub fn render_rich_preview_html(
    title: &str,
    theme_id: LuminaThemeId,
    blocks: &[MdBlock],
) -> String {
    let (bg, card, fg, accent, border) = match theme_id {
        LuminaThemeId::InkNight => ("#16181D", "#1B1E25", "#D8DCE3", "#7AA2F7", "#262A34"),
        LuminaThemeId::NordicFrost => ("#F1F5F9", "#FFFFFF", "#0F172A", "#0284C7", "#E2E8F0"),
        LuminaThemeId::KyotoEditorial => ("#FAF7F2", "#FFFDF9", "#243447", "#D93829", "#E5DDD0"),
        LuminaThemeId::LatexAcademic => ("#FFFFFF", "#FFFFFF", "#111827", "#1D4ED8", "#E5E7EB"),
    };

    let mut body = String::new();
    for b in blocks {
        match &b.kind {
            MdBlockKind::Heading { level, anchor } => {
                let tag = format!("h{}", (*level).clamp(1, 6));
                body.push_str(&format!(
                    "<{tag} id=\"{}\">{}</{tag}>\n",
                    escape_html(anchor),
                    escape_html(&b.display_text)
                ));
            }
            MdBlockKind::CodeFence { .. } => {
                body.push_str(&format!("<pre><code>{}</code></pre>\n", escape_html(&b.raw_text)));
            }
            MdBlockKind::Blockquote | MdBlockKind::Callout { .. } => {
                body.push_str(&format!("<blockquote>{}</blockquote>\n", escape_html(&b.display_text)));
            }
            MdBlockKind::ThematicBreak => body.push_str("<hr/>\n"),
            MdBlockKind::BlankLine => {}
            _ => body.push_str(&format!("<p>{}</p>\n", escape_html(&b.display_text))),
        }
    }

    format!(
        "<!doctype html><html data-theme=\"{slug}\"><head><meta charset=\"utf-8\"/>\
<title>{title}</title><style>\
body{{margin:0;padding:32px;background:{bg};color:{fg};font:15px/1.8 'Noto Sans SC',system-ui,sans-serif;}}\
main{{max-width:860px;margin:0 auto;padding:32px 40px;background:{card};border:1px solid {border};border-radius:10px;}}\
h1,h2,h3{{color:{fg};}} a{{color:{accent};}}\
blockquote{{margin:12px 0;padding:8px 14px;border-left:3px solid {accent};}}\
pre{{padding:12px;overflow:auto;border:1px solid {border};border-radius:6px;}}\
</style></head><body><main>{body}</main></body></html>",
        slug = theme_id.slug(),
        title = escape_html(title),
    )
}
