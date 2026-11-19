//! 原语 4：VirtualList（十万行级零内存抖动虚拟滚动容器，仅构建视口可见的 ~18 行）

use crate::context::WidgetId;
use crate::primitives::Element;
use prism_math::{Color, LogicalPx};
use std::rc::Rc;

#[derive(Clone)]
pub struct VirtualList {
    pub id: WidgetId,
    pub total_items: usize,
    pub row_height: LogicalPx,
    pub variable_height: bool,
    pub flex_grow: f32,
    pub height: Option<LogicalPx>,
    pub bg: Color,
    pub border_color: Color,
    pub radius: LogicalPx,
    pub scrollbar_track: Color,
    pub scrollbar_thumb: Color,
    pub row_builder: Rc<dyn Fn(usize) -> Element>,
}

impl VirtualList {
    pub fn new<F>(id: WidgetId, total_items: usize, row_height_px: f32, builder: F) -> Self
    where
        F: Fn(usize) -> Element + 'static,
    {
        Self {
            id,
            total_items,
            row_height: LogicalPx(row_height_px.max(16.0)),
            variable_height: false,
            flex_grow: 1.0,
            height: None,
            bg: Color::TRANSPARENT,
            border_color: Color::TRANSPARENT,
            radius: LogicalPx(10.0),
            scrollbar_track: Color::from_rgba8(148, 163, 184, 32),
            scrollbar_thumb: Color::from_rgba8(100, 116, 139, 140),
            row_builder: Rc::new(builder),
        }
    }

    /// 构造不定高虚拟列表（按 `estimated_row_height_px` 预估未测行高，可见行按 Taffy 实际测量高度回填并增量更新前缀和）
    pub fn new_variable<F>(
        id: WidgetId,
        total_items: usize,
        estimated_row_height_px: f32,
        builder: F,
    ) -> Self
    where
        F: Fn(usize) -> Element + 'static,
    {
        Self::new(id, total_items, estimated_row_height_px, builder).variable_height(true)
    }

    pub fn variable_height(mut self, enabled: bool) -> Self {
        self.variable_height = enabled;
        self
    }

    pub fn height(mut self, px: f32) -> Self {
        self.height = Some(LogicalPx(px));
        self
    }

    pub fn flex_grow(mut self, g: f32) -> Self {
        self.flex_grow = g;
        self
    }

    pub fn chrome(
        mut self,
        bg: Color,
        border: Color,
        radius_px: f32,
        track: Color,
        thumb: Color,
    ) -> Self {
        self.bg = bg;
        self.border_color = border;
        self.radius = LogicalPx(radius_px);
        self.scrollbar_track = track;
        self.scrollbar_thumb = thumb;
        self
    }
}

impl From<VirtualList> for Element {
    fn from(vl: VirtualList) -> Self {
        Element::VirtualList(vl)
    }
}
