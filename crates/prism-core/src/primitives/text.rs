//! 原语 2：Text（纯文本单/多行排版与省略号截断，绝不碰富文本流式混排）

use crate::primitives::Element;
use prism_math::{Color, LogicalPx};
use prism_renderer_d3d11::FontRole;

#[derive(Debug, Clone)]
pub struct Text {
    pub content: String,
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

    pub fn semibold(mut self) -> Self {
        self.font_role = FontRole::UiSemibold;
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
