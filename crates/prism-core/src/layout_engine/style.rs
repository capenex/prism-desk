//! Taffy 样式映射、叶子节点文本/尺寸测量与子树构建

use super::{LayoutPipeline, LeafMeasureCtx};
use crate::primitives::{Align, Axis, Element, Justify, LayoutBoxStyle, TextSpan};
use prism_math::{LogicalPx, ScaleFactor, Size};
use prism_renderer_d3d11::{DirectWriteTextEngine, RichTextSpan, TextSpanStyle};
use taffy::prelude::*;
use taffy::{LayoutInput, LayoutOutput};

pub(super) fn to_rich_spans(spans: &[TextSpan]) -> Vec<RichTextSpan> {
    spans
        .iter()
        .map(|s| RichTextSpan {
            text: s.text.clone(),
            style: TextSpanStyle {
                bold: s.style.bold,
                italic: s.style.italic,
                mono: s.style.mono,
                color: s.style.color,
            },
        })
        .collect()
}

impl LayoutPipeline {
    pub(super) fn build_taffy_subtree(
        &mut self,
        el: &Element,
    ) -> Result<NodeId, taffy::TaffyError> {
        match el {
            Element::Div(div) => {
                let mut child_ids = Vec::with_capacity(div.children.len());
                for c in &div.children {
                    child_ids.push(self.build_taffy_subtree(c)?);
                }
                let style = to_taffy_style(&div.layout);
                self.taffy.new_with_children(style, &child_ids)
            }
            Element::Text(txt) => {
                let style = Style {
                    flex_grow: if txt.ellipsis { 1.0 } else { 0.0 },
                    flex_shrink: txt.flex_shrink,
                    min_size: if txt.ellipsis || txt.wrap {
                        taffy::geometry::Size {
                            width: length(0.0),
                            height: auto(),
                        }
                    } else {
                        taffy::geometry::Size::auto()
                    },
                    ..Default::default()
                };
                self.taffy.new_leaf_with_context(
                    style,
                    LeafMeasureCtx::Text {
                        text: txt.content.clone(),
                        spans: txt.spans.as_deref().map(to_rich_spans),
                        role: txt.font_role,
                        size: txt.size,
                        wrap: txt.wrap,
                    },
                )
            }
            Element::TextInput(ti) => {
                let style = Style {
                    flex_grow: ti.flex_grow,
                    flex_shrink: 1.0,
                    size: taffy::geometry::Size {
                        width: ti.width.map(|w| length(w.0)).unwrap_or_else(auto),
                        height: length(ti.height.0),
                    },
                    ..Default::default()
                };
                self.taffy.new_leaf(style)
            }
            Element::VirtualList(vl) => {
                let style = Style {
                    flex_grow: vl.flex_grow,
                    flex_shrink: 1.0,
                    min_size: taffy::geometry::Size {
                        width: length(0.0),
                        height: length(60.0),
                    },
                    size: taffy::geometry::Size {
                        width: auto(),
                        height: vl.height.map(|h| length(h.0)).unwrap_or_else(auto),
                    },
                    ..Default::default()
                };
                self.taffy.new_leaf(style)
            }
            Element::ImageSvg(img) => {
                let style = Style {
                    flex_shrink: 0.0,
                    size: taffy::geometry::Size {
                        width: length(img.width.0),
                        height: length(img.height.0),
                    },
                    ..Default::default()
                };
                self.taffy.new_leaf_with_context(
                    style,
                    LeafMeasureCtx::FixedSize(Size::new(img.width, img.height)),
                )
            }
            Element::ShaderCanvas(sc) => {
                let style = Style {
                    flex_grow: sc.flex_grow,
                    flex_shrink: 1.0,
                    min_size: taffy::geometry::Size {
                        width: length(0.0),
                        height: length(80.0),
                    },
                    size: taffy::geometry::Size {
                        width: auto(),
                        height: sc.height.map(|h| length(h.0)).unwrap_or_else(auto),
                    },
                    ..Default::default()
                };
                self.taffy.new_leaf(style)
            }
        }
    }
}

pub(super) fn measure_leaf(
    inputs: LayoutInput,
    node_ctx: Option<&mut LeafMeasureCtx>,
    style: &Style,
    text_engine: &mut DirectWriteTextEngine,
    scale: ScaleFactor,
) -> LayoutOutput {
    taffy::compute_leaf_layout(
        inputs,
        style,
        |_, _| 0.0,
        |known_dims, avail_space| match node_ctx {
            None => taffy::geometry::Size::ZERO,
            Some(LeafMeasureCtx::FixedSize(sz)) => taffy::geometry::Size {
                width: known_dims.width.unwrap_or(sz.width.0),
                height: known_dims.height.unwrap_or(sz.height.0),
            },
            Some(LeafMeasureCtx::Text {
                text,
                spans,
                role,
                size,
                wrap,
            }) => {
                let max_w = if *wrap {
                    known_dims.width.or(match avail_space.width {
                        AvailableSpace::Definite(w) => Some(w),
                        _ => None,
                    })
                } else {
                    None
                };
                let measured = if let Some(rich_spans) = spans {
                    text_engine.measure_rich_text(
                        rich_spans,
                        *role,
                        *size,
                        scale,
                        max_w.map(LogicalPx),
                    )
                } else {
                    text_engine.measure_text(text, *role, *size, scale, max_w.map(LogicalPx))
                };
                taffy::geometry::Size {
                    width: known_dims.width.unwrap_or(measured.width.0),
                    height: known_dims.height.unwrap_or(measured.height.0),
                }
            }
        },
    )
}

pub(super) fn to_taffy_style(s: &LayoutBoxStyle) -> Style {
    Style {
        display: Display::Flex,
        flex_direction: match s.direction {
            Axis::Row => FlexDirection::Row,
            Axis::Column => FlexDirection::Column,
        },
        justify_content: match s.justify {
            Justify::Start => JustifyContent::FLEX_START,
            Justify::Center => JustifyContent::CENTER,
            Justify::End => JustifyContent::FLEX_END,
            Justify::SpaceBetween => JustifyContent::SPACE_BETWEEN,
        },
        align_items: match s.align {
            Align::Start => AlignItems::FLEX_START,
            Align::Center => AlignItems::CENTER,
            Align::End => AlignItems::FLEX_END,
            Align::Stretch => AlignItems::STRETCH,
        },
        gap: taffy::geometry::Size {
            width: length(s.gap.0),
            height: length(s.gap.0),
        },
        flex_grow: s.flex_grow,
        flex_shrink: s.flex_shrink,
        size: taffy::geometry::Size {
            width: if let Some(w) = s.width {
                length(w.0)
            } else if let Some(pct) = s.width_percent {
                percent(pct)
            } else {
                auto()
            },
            height: if let Some(h) = s.height {
                length(h.0)
            } else if let Some(pct) = s.height_percent {
                percent(pct)
            } else {
                auto()
            },
        },
        min_size: taffy::geometry::Size {
            width: s.min_width.map(|w| length(w.0)).unwrap_or_else(auto),
            height: s.min_height.map(|h| length(h.0)).unwrap_or_else(auto),
        },
        padding: taffy::geometry::Rect {
            left: length(s.padding.left.0),
            right: length(s.padding.right.0),
            top: length(s.padding.top.0),
            bottom: length(s.padding.bottom.0),
        },
        ..Default::default()
    }
}
