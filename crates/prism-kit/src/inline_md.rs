//! 轻量内联 Markdown 转 `Text::spans`（零外部正则依赖，线性扫描，未闭合标记安全降级为字面量）

use prism_core::{SpanStyle, Text, TextSpan, ThemePalette};
use prism_math::Color;

/// 内联 Markdown 样式配色配置
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InlineMdStyle {
    pub base_color: Color,
    pub bold_color: Option<Color>,
    pub italic_color: Option<Color>,
    pub code_color: Color,
}

impl Default for InlineMdStyle {
    fn default() -> Self {
        Self::from_palette(&ThemePalette::nordic_frost())
    }
}

impl InlineMdStyle {
    pub fn from_palette(pal: &ThemePalette) -> Self {
        Self {
            base_color: pal.text_primary,
            bold_color: None,
            italic_color: None,
            code_color: pal.accent_primary,
        }
    }
}

/// 线性状态机解析 `**bold**`、`*italic*`、`***bold+italic***`、`` `code` ``。
/// 未闭合或空标记安全按字面量输出，严禁 panic，完整保留 UTF-8 / CJK / Emoji 字符边界。
pub fn parse_inline_markdown(input: &str, style: &InlineMdStyle) -> Vec<TextSpan> {
    if input.is_empty() {
        return Vec::new();
    }

    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut spans = Vec::new();
    let mut plain_buf = String::new();
    let mut i = 0usize;

    while i < len {
        match bytes[i] {
            b'`' => {
                if let Some(rel) = input[i + 1..].find('`') {
                    if rel > 0 {
                        flush_plain(&mut spans, &mut plain_buf);
                        let code = &input[i + 1..i + 1 + rel];
                        spans.push(TextSpan::styled(
                            code,
                            SpanStyle::new().mono().color(style.code_color),
                        ));
                        i += rel + 2;
                        continue;
                    }
                }
                plain_buf.push('`');
                i += 1;
            }
            b'*' => {
                if let Some((span, consumed)) = try_parse_star_span(input, i, style) {
                    flush_plain(&mut spans, &mut plain_buf);
                    spans.push(span);
                    i += consumed;
                } else {
                    plain_buf.push('*');
                    i += 1;
                }
            }
            _ => {
                let start = i;
                while i < len && bytes[i] != b'`' && bytes[i] != b'*' {
                    i += 1;
                }
                plain_buf.push_str(&input[start..i]);
            }
        }
    }

    flush_plain(&mut spans, &mut plain_buf);
    spans
}

/// 便捷构造带内联 Markdown 样式的 `Text` 原语
pub fn inline_markdown_text(input: &str, font_size: f32, pal: &ThemePalette) -> Text {
    let style = InlineMdStyle::from_palette(pal);
    let spans = parse_inline_markdown(input, &style);
    Text::spans(spans).size(font_size).color(pal.text_primary)
}

fn flush_plain(spans: &mut Vec<TextSpan>, plain_buf: &mut String) {
    if !plain_buf.is_empty() {
        spans.push(TextSpan::plain(std::mem::take(plain_buf)));
    }
}

fn try_parse_star_span(
    input: &str,
    start: usize,
    style: &InlineMdStyle,
) -> Option<(TextSpan, usize)> {
    let rest = &input[start..];

    if let Some(after) = rest.strip_prefix("***") {
        if let Some(rel) = after.find("***") {
            if rel > 0 {
                let mut st = SpanStyle::new().bold().italic();
                if let Some(c) = style.bold_color.or(style.italic_color) {
                    st = st.color(c);
                }
                return Some((TextSpan::styled(&after[..rel], st), rel + 6));
            }
        }
    }

    if let Some(after) = rest.strip_prefix("**") {
        if let Some(rel) = after.find("**") {
            if rel > 0 {
                let mut st = SpanStyle::new().bold();
                if let Some(c) = style.bold_color {
                    st = st.color(c);
                }
                return Some((TextSpan::styled(&after[..rel], st), rel + 4));
            }
        }
    }

    if let Some(after) = rest.strip_prefix('*') {
        if let Some(rel) = after.find('*') {
            if rel > 0 {
                let mut st = SpanStyle::new().italic();
                if let Some(c) = style.italic_color {
                    st = st.color(c);
                }
                return Some((TextSpan::styled(&after[..rel], st), rel + 2));
            }
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bold_italic_bold_italic_and_inline_code() {
        let pal = ThemePalette::nordic_frost();
        let st = InlineMdStyle::from_palette(&pal);
        let spans = parse_inline_markdown(
            "普通 **加粗** 与 *斜体* 及 ***粗斜体*** 还有 `cargo test` 结束",
            &st,
        );

        assert_eq!(spans.len(), 9);
        assert_eq!(spans[0], TextSpan::plain("普通 "));
        assert_eq!(spans[1], TextSpan::styled("加粗", SpanStyle::new().bold()));
        assert_eq!(spans[2], TextSpan::plain(" 与 "));
        assert_eq!(
            spans[3],
            TextSpan::styled("斜体", SpanStyle::new().italic())
        );
        assert_eq!(spans[4], TextSpan::plain(" 及 "));
        assert_eq!(
            spans[5],
            TextSpan::styled("粗斜体", SpanStyle::new().bold().italic())
        );
        assert_eq!(spans[6], TextSpan::plain(" 还有 "));
        assert_eq!(
            spans[7],
            TextSpan::styled("cargo test", SpanStyle::new().mono().color(st.code_color))
        );
        assert_eq!(spans[8], TextSpan::plain(" 结束"));
    }

    #[test]
    fn unclosed_and_empty_markers_degrade_safely_to_literal() {
        let st = InlineMdStyle::default();

        for sample in [
            "**未闭合加粗",
            "*未闭合斜体",
            "***未闭合三连星",
            "`未闭合代码",
            "****",
            "``",
            "单独一个 * 星号与 ` 反引号",
        ] {
            let spans = parse_inline_markdown(sample, &st);
            let joined: String = spans.iter().map(|s| s.text.as_str()).collect();
            assert_eq!(joined, sample, "unclosed markers must preserve exact text");
            assert_eq!(spans.len(), 1);
            assert_eq!(spans[0].style, SpanStyle::default());
        }
    }

    #[test]
    fn inline_code_shields_asterisks_and_handles_cjk_emoji_boundaries() {
        let pal = ThemePalette::ink_night();
        let st = InlineMdStyle::from_palette(&pal);
        let src = "中文前缀 `**not_bold** *not_italic*` 🚀 **双子星✨**";
        let spans = parse_inline_markdown(src, &st);

        assert_eq!(spans.len(), 4);
        assert_eq!(spans[0], TextSpan::plain("中文前缀 "));
        assert_eq!(
            spans[1],
            TextSpan::styled(
                "**not_bold** *not_italic*",
                SpanStyle::new().mono().color(pal.accent_primary)
            )
        );
        assert_eq!(spans[2], TextSpan::plain(" 🚀 "));
        assert_eq!(
            spans[3],
            TextSpan::styled("双子星✨", SpanStyle::new().bold())
        );

        let txt = inline_markdown_text(src, 13.5, &pal);
        assert_eq!(txt.size.0, 13.5);
        assert_eq!(txt.color, pal.text_primary);
        assert_eq!(
            txt.content,
            "中文前缀 **not_bold** *not_italic* 🚀 双子星✨"
        );
        assert_eq!(txt.spans.as_ref().map(|v| v.len()), Some(4));
    }
}
