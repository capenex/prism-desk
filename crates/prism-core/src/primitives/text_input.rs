//! 原语 3：TextInput（单行与多行纯文本输入框、选区、剪贴板、Undo 栈、底层真实中文 IME 坐标实时上报）

use crate::context::{UiContext, WidgetId};
use crate::primitives::Element;
use prism_math::{Color, LogicalPx};
use prism_renderer_d3d11::FontRole;

#[derive(Debug, Clone)]
pub struct TextInput {
    pub id: WidgetId,
    pub placeholder: String,
    pub default_value: String,
    pub font_size: LogicalPx,
    pub font_role: FontRole,
    pub multiline: bool,
    pub height: LogicalPx,
    pub width: Option<LogicalPx>,
    pub flex_grow: f32,
    pub radius: LogicalPx,
    pub bg: Color,
    pub border_color: Color,
    pub border_focus_color: Color,
    pub text_color: Color,
    pub placeholder_color: Color,
    pub selection_bg: Color,
    pub caret_color: Color,
    /// 为 `true` 时彻底禁绘内框背景/描边与焦点内阴影（供外层悬浮胶囊自行实现 `:focus-within` 单层外环）
    pub borderless: bool,
}

impl TextInput {
    pub fn new(id: WidgetId) -> Self {
        Self {
            id,
            placeholder: String::new(),
            default_value: String::new(),
            font_size: LogicalPx(14.5),
            font_role: FontRole::UiRegular,
            multiline: false,
            height: LogicalPx(38.0),
            width: None,
            flex_grow: 0.0,
            radius: LogicalPx(8.0),
            bg: Color::WHITE,
            border_color: Color::from_rgba8(203, 213, 225, 255),
            border_focus_color: Color::from_rgba8(2, 132, 199, 255),
            text_color: Color::from_rgba8(15, 23, 42, 255),
            placeholder_color: Color::from_rgba8(148, 163, 184, 255),
            selection_bg: Color::rgba(0.18, 0.48, 0.98, 0.20),
            caret_color: Color::from_rgba8(2, 132, 199, 255),
            borderless: false,
        }
    }

    /// 开启/关闭多行文本框（`TextArea`）模式：支持 `\n` 硬换行、自动软折行、垂直滚动与跨行选区
    pub fn multiline(mut self, enabled: bool) -> Self {
        self.multiline = enabled;
        self
    }

    /// 指定输入框字体角色（如 `FontRole::Mono` 用于代码/日志多行编辑器）
    pub fn font_role(mut self, role: FontRole) -> Self {
        self.font_role = role;
        self
    }

    /// 快捷切换等宽字体（`FontRole::Mono`）
    pub fn mono(mut self) -> Self {
        self.font_role = FontRole::Mono;
        self
    }

    pub fn placeholder(mut self, p: impl Into<String>) -> Self {
        self.placeholder = p.into();
        self
    }

    pub fn default_value(mut self, v: impl Into<String>) -> Self {
        self.default_value = v.into();
        self
    }

    pub fn font_size(mut self, px: f32) -> Self {
        self.font_size = LogicalPx(px);
        self
    }

    pub fn height(mut self, px: f32) -> Self {
        self.height = LogicalPx(px);
        self
    }

    pub fn width(mut self, px: f32) -> Self {
        self.width = Some(LogicalPx(px));
        self
    }

    pub fn flex_grow(mut self, g: f32) -> Self {
        self.flex_grow = g;
        self
    }

    pub fn radius(mut self, px: f32) -> Self {
        self.radius = LogicalPx(px);
        self
    }

    /// 开启无边框透明模式：彻底禁绘内框背景、内描边与焦点内阴影，根治胶囊输入框“框中框”。
    pub fn borderless(mut self) -> Self {
        self.borderless = true;
        self.bg = Color::TRANSPARENT;
        self.border_color = Color::TRANSPARENT;
        self.border_focus_color = Color::TRANSPARENT;
        self
    }

    pub fn is_focused(&self, ctx: &UiContext) -> bool {
        ctx.is_focused(self.id)
    }

    /// 自定义输入框文本选区高亮底色
    pub fn selection_bg(mut self, c: Color) -> Self {
        self.selection_bg = c;
        self
    }

    pub fn style_colors(
        mut self,
        bg: Color,
        border: Color,
        border_focus: Color,
        text: Color,
        placeholder: Color,
        caret: Color,
    ) -> Self {
        self.bg = bg;
        self.border_color = border;
        self.border_focus_color = border_focus;
        self.text_color = text;
        self.placeholder_color = placeholder;
        self.caret_color = caret;
        let text_lum = 0.2126 * text.r + 0.7152 * text.g + 0.0722 * text.b;
        self.selection_bg = if text_lum > 0.55 {
            Color::rgba(0.28, 0.58, 1.0, 0.28)
        } else {
            Color::rgba(0.18, 0.48, 0.98, 0.20)
        };
        self
    }
}

impl From<TextInput> for Element {
    fn from(ti: TextInput) -> Self {
        Element::TextInput(ti)
    }
}
