//! 架构冻结区（铁律 2）：全引擎永久只维护以下 6 大正交原子原语！

pub mod canvas;
pub mod div;
pub mod image_svg;
pub mod text;
pub mod text_input;
pub mod virtual_list;

pub use canvas::{CanvasPainter, ShaderCanvas};
pub use div::Div;
pub use image_svg::{ImageFit, ImageSource, ImageSvg, VectorIcon};
pub use text::{SpanStyle, Text, TextSpan};
pub use text_input::TextInput;
pub use virtual_list::VirtualList;

use prism_math::{Edges, LogicalPx};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    Row,
    Column,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Justify {
    Start,
    Center,
    End,
    SpaceBetween,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Start,
    Center,
    End,
    Stretch,
}

#[derive(Debug, Clone, Copy)]
pub struct LayoutBoxStyle {
    pub direction: Axis,
    pub justify: Justify,
    pub align: Align,
    pub gap: LogicalPx,
    pub flex_grow: f32,
    pub flex_shrink: f32,
    pub width: Option<LogicalPx>,
    pub height: Option<LogicalPx>,
    pub width_percent: Option<f32>,
    pub height_percent: Option<f32>,
    pub min_width: Option<LogicalPx>,
    pub min_height: Option<LogicalPx>,
    pub padding: Edges<LogicalPx>,
}

impl Default for LayoutBoxStyle {
    fn default() -> Self {
        Self {
            direction: Axis::Column,
            justify: Justify::Start,
            align: Align::Stretch,
            gap: LogicalPx::ZERO,
            flex_grow: 0.0,
            flex_shrink: 1.0,
            width: None,
            height: None,
            width_percent: None,
            height_percent: None,
            min_width: None,
            min_height: None,
            padding: Edges::ZERO,
        }
    }
}

/// 6 大原子原语枚举（永久冻结）
#[derive(Clone)]
pub enum Element {
    Div(Div),
    Text(Text),
    TextInput(TextInput),
    VirtualList(VirtualList),
    ImageSvg(ImageSvg),
    ShaderCanvas(ShaderCanvas),
}
