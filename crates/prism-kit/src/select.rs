//! 显式下拉选择器（Dropdown / Select）组件配方
//!
//! 纯数据驱动（零隐藏状态机）；`options.len() > 8` 自动切换 `VirtualList` 保持 O(visible)；
//! 严格遵守 Overlay 防穿透红线：`liquid_lens = 0.0`（标准 `Div::bg(s.popover_bg)`）。

use crate::icons::{kit_icon, KitIcon};
use crate::theme::{DesignTheme, MetricsTokens, SemanticTokens};
use prism_core::{
    col, overlay_at, row, Align, Div, Justify, Text, UiContext, VirtualList, WidgetId,
};
use prism_math::{Color, LogicalPx, Point, Rect, Size};
use std::rc::Rc;

/// 默认单行下拉选项高度（逻辑像素）
pub const DROPDOWN_ROW_HEIGHT: f32 = 32.0;
/// 含副标题说明时的选项高度（逻辑像素）
pub const DROPDOWN_DESC_ROW_HEIGHT: f32 = 44.0;
/// 超过该条目数时自动切换 `VirtualList` 虚拟滚动
pub const DROPDOWN_MAX_VISIBLE_ROWS: usize = 8;

const DROPDOWN_PADDING: f32 = 4.0;
const DROPDOWN_GAP: f32 = 4.0;
const DROPDOWN_VIEWPORT_MARGIN: f32 = 8.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DropdownOption {
    pub value: String,
    pub label: String,
    pub description: Option<String>,
    pub disabled: bool,
}

impl DropdownOption {
    pub fn new(value: impl Into<String>, label: impl Into<String>) -> Self {
        Self { value: value.into(), label: label.into(), description: None, disabled: false }
    }

    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DropdownState {
    pub open: bool,
    pub selected: Option<usize>,
    pub highlighted: Option<usize>,
}

impl DropdownState {
    pub const fn new(selected: Option<usize>) -> Self {
        Self { open: false, selected, highlighted: selected }
    }

    pub fn open(&mut self) {
        self.open = true;
        if self.highlighted.is_none() {
            self.highlighted = self.selected;
        }
    }

    pub fn toggle(&mut self) {
        if self.open { self.close(); } else { self.open(); }
    }

    pub fn close(&mut self) {
        self.open = false;
    }

    pub fn select(&mut self, idx: usize) {
        self.selected = Some(idx);
        self.highlighted = Some(idx);
        self.open = false;
    }

    /// 按增量移动高亮索引（循环回绕，`option_count == 0` 时清空）
    pub fn move_highlight(&mut self, delta: i32, option_count: usize) {
        if option_count == 0 {
            self.highlighted = None;
            return;
        }
        let len = option_count as isize;
        let next = match self.highlighted {
            Some(cur) => (cur as isize + delta as isize).rem_euclid(len) as usize,
            None => if delta < 0 { option_count - 1 } else { 0 },
        };
        self.highlighted = Some(next);
    }

    /// 确认当前高亮项并关闭弹层，返回选中索引
    pub fn confirm_highlighted(&mut self) -> Option<usize> {
        let idx = self.highlighted?;
        self.select(idx);
        Some(idx)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct DropdownTriggerConfig<'a> {
    pub trigger_id: WidgetId,
    pub toggle_action: u32,
    pub width: f32,
    pub placeholder: &'a str,
}

#[inline]
pub fn dropdown_item_id(base: u64, index: usize) -> WidgetId {
    WidgetId::raw(base.wrapping_add(index as u64))
}

/// 构造下拉触发按钮（支持键盘焦点环、选中文本省略截断与方向箭头切换）
pub fn dropdown_trigger(
    theme: &DesignTheme,
    ctx: &UiContext,
    state: &DropdownState,
    options: &[DropdownOption],
    cfg: DropdownTriggerConfig<'_>,
) -> Div {
    let (m, s) = (&theme.metrics, &theme.semantic);
    let is_hov = ctx.hovered_widget == Some(cfg.trigger_id);
    let safe_h = MetricsTokens::min_text_row_height(13.0);
    let (text, text_color) = match state.selected.and_then(|i| options.get(i)) {
        Some(o) => (o.label.as_str(), s.text_primary),
        None => (cfg.placeholder, s.text_muted),
    };
    let bg = if state.open { s.surface_elevated } else if is_hov { s.hover_fill } else { s.input_bg };
    let border = if state.open { s.accent_border } else { s.input_border };
    let chevron = if state.open { KitIcon::ChevronUp } else { KitIcon::ChevronDown };

    row()
        .width(cfg.width.max(96.0)).height(m.control_md)
        .padding_ltrb(10.0, 0.0, 9.0, 0.0).gap(8.0)
        .align(Align::Center).justify(Justify::SpaceBetween)
        .bg(bg).border(1.0, border).radius(m.radius_sm)
        .focusable(true).on_click(cfg.trigger_id, cfg.toggle_action)
        .child(
            row().flex_grow(1.0).min_width(0.0).height(safe_h).align(Align::Center).clip()
                .child(Text::new(text).size(13.0).color(text_color).ellipsis()),
        )
        .child(kit_icon(chevron, 14.0, if state.open { s.accent } else { s.text_muted }))
}

/// 视口自适应锚点定位：优先向下展开，贴底时向上翻转，X 轴钳制在安全边距内
pub fn place_dropdown(
    anchor: Rect<LogicalPx>,
    popup_w: f32,
    popup_h: f32,
    viewport: Size<LogicalPx>,
) -> Point<LogicalPx> {
    let margin = DROPDOWN_VIEWPORT_MARGIN;
    let below_y = anchor.y.0 + anchor.height.0 + DROPDOWN_GAP;
    let above_y = anchor.y.0 - DROPDOWN_GAP - popup_h;
    let max_y = (viewport.height.0 - margin - popup_h).max(margin);
    let y = if below_y + popup_h <= viewport.height.0 - margin {
        below_y
    } else if above_y >= margin {
        above_y
    } else {
        let space_below = (viewport.height.0 - margin - below_y).max(0.0);
        let space_above = (anchor.y.0 - DROPDOWN_GAP - margin).max(0.0);
        if space_above > space_below { above_y } else { below_y }.clamp(margin, max_y)
    };
    let max_x = (viewport.width.0 - margin - popup_w).max(margin);
    Point::new(LogicalPx(anchor.x.0.clamp(margin, max_x)), LogicalPx(y))
}

#[allow(clippy::too_many_arguments)]
fn render_dropdown_row(
    s: SemanticTokens,
    m: MetricsTokens,
    opt: &DropdownOption,
    row_h: f32,
    item_id: WidgetId,
    action_tag: u32,
    is_selected: bool,
    is_highlighted: bool,
    is_hovered: bool,
) -> Div {
    let active_hi = !opt.disabled && (is_highlighted || is_hovered);
    let bg = if opt.disabled {
        Color::TRANSPARENT
    } else if is_selected {
        s.accent_soft
    } else if active_hi {
        s.hover_fill
    } else {
        Color::TRANSPARENT
    };
    let label_color = if opt.disabled { s.text_muted.with_alpha(0.55) } else { s.text_primary };
    let mut label_txt = Text::new(opt.label.as_str()).size(12.5).color(label_color).ellipsis();
    if is_selected && !opt.disabled {
        label_txt = label_txt.semibold();
    }

    let mut text_col = col()
        .flex_grow(1.0).min_width(0.0).justify(Justify::Center).gap(1.0).clip()
        .child(label_txt);
    if let Some(desc) = opt.description.as_deref() {
        let dc = if opt.disabled { s.text_muted.with_alpha(0.45) } else { s.text_muted };
        text_col = text_col.child(Text::new(desc).size(11.0).color(dc).ellipsis());
    }

    row()
        .height(row_h).width_full().padding_ltrb(10.0, 0.0, 10.0, 0.0).gap(8.0)
        .align(Align::Center).radius(m.radius_sm).bg(bg)
        .when(!opt.disabled, |d| d.on_click(item_id, action_tag))
        .child(text_col)
        .child_opt(is_selected.then(|| kit_icon(KitIcon::Check, 13.0, s.accent)))
}

/// 构造下拉菜单叠加层（关闭返回 `None`；>8 项自动启用 `VirtualList` O(visible)）
#[allow(clippy::too_many_arguments)]
pub fn dropdown_overlay(
    theme: &DesignTheme,
    hovered: Option<WidgetId>,
    state: &DropdownState,
    options: &[DropdownOption],
    anchor: Rect<LogicalPx>,
    viewport: Size<LogicalPx>,
    list_id: WidgetId,
    item_id_base: u64,
    select_action_base: u32,
) -> Option<Div> {
    if !state.open {
        return None;
    }
    let (s, m) = (theme.semantic, theme.metrics);
    let row_h = if options.iter().any(|o| o.description.is_some()) {
        DROPDOWN_DESC_ROW_HEIGHT
    } else {
        DROPDOWN_ROW_HEIGHT
    };
    let visible_rows = options.len().clamp(1, DROPDOWN_MAX_VISIBLE_ROWS);
    let list_h = visible_rows as f32 * row_h;
    let popup_w = anchor.width.0.max(180.0);
    let popup_h = list_h + DROPDOWN_PADDING * 2.0 + 2.0;
    let origin = place_dropdown(anchor, popup_w, popup_h, viewport);

    // 严格遵守 Overlay 防穿透红线：绝不启用 liquid_lens
    let mut card = Div::col()
        .width(popup_w).padding_all(DROPDOWN_PADDING)
        .bg(s.popover_bg).border(1.0, s.popover_border).radius(m.radius_md)
        .shadow(18.0, 8.0, s.popover_shadow).immune_to_punch_hole(true);

    if options.is_empty() {
        card = card.child(
            row().height(DROPDOWN_ROW_HEIGHT).padding_xy(10.0, 0.0).align(Align::Center)
                .child(Text::new("No options").size(12.5).color(s.text_muted)),
        );
    } else if options.len() > DROPDOWN_MAX_VISIBLE_ROWS {
        let shared: Rc<[DropdownOption]> = options.to_vec().into();
        let (sel, hi) = (state.selected, state.highlighted);
        let vl = VirtualList::new(list_id, shared.len(), row_h, move |idx| {
            let Some(opt) = shared.get(idx) else { return Div::new().height(row_h).into(); };
            let id = dropdown_item_id(item_id_base, idx);
            render_dropdown_row(
                s, m, opt, row_h, id, select_action_base.wrapping_add(idx as u32),
                sel == Some(idx), hi == Some(idx), hovered == Some(id),
            ).into()
        })
        .height(list_h).flex_grow(0.0)
        .chrome(Color::TRANSPARENT, Color::TRANSPARENT, m.radius_sm, Color::TRANSPARENT, s.scrollbar_thumb);
        card = card.child(vl);
    } else {
        for (idx, opt) in options.iter().enumerate() {
            let id = dropdown_item_id(item_id_base, idx);
            card = card.child(render_dropdown_row(
                s, m, opt, row_h, id, select_action_base.wrapping_add(idx as u32),
                state.selected == Some(idx), state.highlighted == Some(idx), hovered == Some(id),
            ));
        }
    }
    Some(overlay_at(origin, card))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::StylePreset;
    use prism_core::Element;

    #[test]
    fn dropdown_state_toggle_highlight_and_confirm() {
        let mut st = DropdownState::new(Some(1));
        assert!(!st.open);
        st.toggle();
        assert!(st.open && st.highlighted == Some(1));
        st.move_highlight(1, 4);
        assert_eq!(st.highlighted, Some(2));
        st.move_highlight(2, 4);
        assert_eq!(st.highlighted, Some(0));
        st.move_highlight(-1, 4);
        assert_eq!(st.highlighted, Some(3));
        assert_eq!(st.confirm_highlighted(), Some(3));
        assert!(st.selected == Some(3) && !st.open);
        st.move_highlight(1, 0);
        assert_eq!(st.highlighted, None);
    }

    #[test]
    fn place_dropdown_flips_above_near_bottom_and_clamps_x() {
        let vp = Size::new(LogicalPx(800.0), LogicalPx(600.0));
        let p1 = place_dropdown(Rect::logical_xywh(100.0, 80.0, 200.0, 32.0), 200.0, 160.0, vp);
        assert_eq!((p1.x.0, p1.y.0), (100.0, 116.0));
        let p2 = place_dropdown(Rect::logical_xywh(100.0, 520.0, 200.0, 32.0), 200.0, 160.0, vp);
        assert_eq!(p2.y.0, 520.0 - DROPDOWN_GAP - 160.0);
        let p3 = place_dropdown(Rect::logical_xywh(700.0, 80.0, 220.0, 32.0), 220.0, 120.0, vp);
        assert_eq!(p3.x.0, 800.0 - DROPDOWN_VIEWPORT_MARGIN - 220.0);
    }

    #[test]
    fn dropdown_overlay_uses_virtual_list_for_large_option_sets_and_keeps_liquid_lens_zero() {
        let theme = StylePreset::InkMinimal.resolve(None);
        let opts: Vec<DropdownOption> = (0..500)
            .map(|i| DropdownOption::new(format!("opt_{i}"), format!("Option {i}")))
            .collect();
        let mut st = DropdownState::new(Some(2));
        let anchor = Rect::logical_xywh(40.0, 40.0, 220.0, 32.0);
        let vp = Size::new(LogicalPx(1080.0), LogicalPx(640.0));
        let lid = WidgetId::from_label("dd_list");

        assert!(dropdown_overlay(&theme, None, &st, &opts, anchor, vp, lid, 9000, 1000).is_none());
        st.open();
        let ov = dropdown_overlay(&theme, None, &st, &opts, anchor, vp, lid, 9000, 1000)
            .expect("open dropdown should emit overlay");
        assert_eq!(ov.liquid_lens, 0.0);
        let Element::Div(card) = &ov.children[0] else { panic!("expected card Div"); };
        assert_eq!(card.liquid_lens, 0.0);
        match &card.children[0] {
            Element::VirtualList(vl) => assert_eq!(vl.total_items, 500),
            _ => panic!("expected VirtualList for > 8 options"),
        }
    }
}
