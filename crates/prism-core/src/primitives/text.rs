//! 原语 2：Text（纯文本与段内富文本 Spans 单/多行排版与省略号截断，严守铁律 2 六原语冻结）

use crate::primitives::Element;
use prism_math::{Color, LogicalPx};
use prism_renderer_d3d11::FontRole;

/// 文本片段级轻量样式（段内粗体 / 斜体 / 等宽 / 独立前景色）
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SpanStyle {
    pub bold: bool,
    pub italic: bool,
    pub mono: bool,
    pub color: Option<Color>,
}

impl SpanStyle {
    pub const fn new() -> Self {
        Self {
            bold: false,
            italic: false,
            mono: false,
            color: None,
        }
    }

    pub const fn bold(mut self) -> Self {
        self.bold = true;
        self
    }

    pub const fn italic(mut self) -> Self {
        self.italic = true;
        self
    }

    pub const fn mono(mut self) -> Self {
        self.mono = true;
        self
    }

    pub const fn color(mut self, c: Color) -> Self {
        self.color = Some(c);
        self
    }
}

/// 单个富文本片段
#[derive(Debug, Clone, PartialEq)]
pub struct TextSpan {
    pub text: String,
    pub style: SpanStyle,
}

impl TextSpan {
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            style: SpanStyle::default(),
        }
    }

    pub fn styled(text: impl Into<String>, style: SpanStyle) -> Self {
        Self {
            text: text.into(),
            style,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Text {
    pub content: String,
    pub spans: Option<Vec<TextSpan>>,
    pub font_role: FontRole,
    pub size: LogicalPx,
    pub color: Color,
    pub wrap: bool,
    pub ellipsis: bool,
    pub flex_shrink: f32,
}

impl Text {
    pub fn new(content: impl Into<String>) -> Self {
        Self {
            content: content.into(),
            spans: None,
            font_role: FontRole::UiRegular,
            size: LogicalPx(14.0),
            color: Color::WHITE,
            wrap: false,
            ellipsis: false,
            flex_shrink: 0.0,
        }
    }

    /// 以段内样式片段列表构造 Text（同步拼接纯文本至 `content`，保持 100% 向后兼容）
    pub fn spans(spans: Vec<TextSpan>) -> Self {
        let total_len: usize = spans.iter().map(|s| s.text.len()).sum();
        let mut content = String::with_capacity(total_len);
        for span in &spans {
            content.push_str(&span.text);
        }
        Self {
            content,
            spans: Some(spans),
            font_role: FontRole::UiRegular,
            size: LogicalPx(14.0),
            color: Color::WHITE,
            wrap: false,
            ellipsis: false,
            flex_shrink: 0.0,
        }
    }

    pub fn size(mut self, px: f32) -> Self {
        self.size = LogicalPx(px);
        self
    }

    pub fn color(mut self, c: Color) -> Self {
        self.color = c;
        self
    }

    pub fn medium(mut self) -> Self {
        self.font_role = FontRole::UiMedium;
        self
    }

    pub fn semibold(mut self) -> Self {
        self.font_role = FontRole::UiSemibold;
        self
    }

    pub fn bold(mut self) -> Self {
        self.font_role = FontRole::UiBold;
        self
    }

    pub fn mono(mut self) -> Self {
        self.font_role = FontRole::Mono;
        self
    }

    pub fn wrap(mut self) -> Self {
        self.wrap = true;
        self.flex_shrink = 1.0;
        self
    }

    pub fn ellipsis(mut self) -> Self {
        self.ellipsis = true;
        self.flex_shrink = 1.0;
        self
    }
}

impl From<Text> for Element {
    fn from(t: Text) -> Self {
        Element::Text(t)
    }
}
