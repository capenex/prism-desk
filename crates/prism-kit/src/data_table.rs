//! 虚拟化数据表格（DataTable）组件配方
//!
//! 吸顶可排序表头 + 发丝分割线 + `VirtualList` 虚拟表体（10,000+ 行严格 O(visible)），
//! 支持 `Fixed`/`Flex` 列宽、左/中/右精准对齐、斑马纹、悬停/选中高亮与胶囊状态徽章。

use crate::icons::{kit_icon, KitIcon};
use crate::theme::{DesignTheme, MetricsTokens};
use prism_core::{divider, row, Align, Div, Justify, Text, VirtualList, WidgetId};
use prism_math::Color;
use std::rc::Rc;

/// 默认吸顶表头高度（逻辑像素）
pub const TABLE_HEADER_HEIGHT: f32 = 34.0;
/// 默认数据行高度（逻辑像素）
pub const TABLE_ROW_HEIGHT: f32 = 34.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ColumnWidth {
    Fixed(f32),
    Flex(f32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnAlign {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TableColumn {
    pub key: String,
    pub title: String,
    pub width: ColumnWidth,
    pub align: ColumnAlign,
    pub sortable: bool,
    pub mono: bool,
}

impl TableColumn {
    pub fn fixed(key: impl Into<String>, title: impl Into<String>, width_px: f32) -> Self {
        Self {
            key: key.into(),
            title: title.into(),
            width: ColumnWidth::Fixed(width_px),
            align: ColumnAlign::Left,
            sortable: false,
            mono: false,
        }
    }

    pub fn flex(key: impl Into<String>, title: impl Into<String>, weight: f32) -> Self {
        Self {
            key: key.into(),
            title: title.into(),
            width: ColumnWidth::Flex(weight),
            align: ColumnAlign::Left,
            sortable: false,
            mono: false,
        }
    }

    pub fn align(mut self, align: ColumnAlign) -> Self { self.align = align; self }
    pub fn sortable(mut self, sortable: bool) -> Self { self.sortable = sortable; self }
    pub fn mono(mut self, mono: bool) -> Self { self.mono = mono; self }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortOrder {
    Asc,
    Desc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TableSort {
    pub column_index: usize,
    pub order: SortOrder,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TableState {
    pub sort: Option<TableSort>,
    pub selected_row: Option<usize>,
}

impl TableState {
    /// 点击列头时循环切换排序：`None -> Asc -> Desc -> None`（切列时直接 `Asc`）
    pub fn toggle_sort(&mut self, column_index: usize) {
        self.sort = match self.sort {
            Some(cur) if cur.column_index == column_index => match cur.order {
                SortOrder::Asc => Some(TableSort { column_index, order: SortOrder::Desc }),
                SortOrder::Desc => None,
            },
            _ => Some(TableSort { column_index, order: SortOrder::Asc }),
        };
    }

    pub fn select(&mut self, row_index: usize) { self.selected_row = Some(row_index); }
    pub fn clear_selection(&mut self) { self.selected_row = None; }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TableCell {
    pub text: String,
    pub color: Option<Color>,
    pub badge: bool,
}

impl TableCell {
    pub fn text(text: impl Into<String>) -> Self {
        Self { text: text.into(), color: None, badge: false }
    }

    pub fn colored(text: impl Into<String>, color: Color) -> Self {
        Self { text: text.into(), color: Some(color), badge: false }
    }

    pub fn badge(text: impl Into<String>, color: Color) -> Self {
        Self { text: text.into(), color: Some(color), badge: true }
    }
}

impl From<String> for TableCell {
    fn from(text: String) -> Self { Self::text(text) }
}

impl From<&str> for TableCell {
    fn from(text: &str) -> Self { Self::text(text) }
}

fn apply_column_box(div: Div, col: &TableColumn) -> Div {
    let justify = match col.align {
        ColumnAlign::Left => Justify::Start,
        ColumnAlign::Center => Justify::Center,
        ColumnAlign::Right => Justify::End,
    };
    let d = div.align(Align::Center).justify(justify).clip();
    match col.width {
        ColumnWidth::Fixed(px) => d.width(px.max(24.0)).flex_shrink(0.0),
        ColumnWidth::Flex(weight) => d.flex_grow(weight.max(0.1)).min_width(0.0),
    }
}

/// 构造虚拟化数据表格：吸顶可排序表头 + 发丝分割线 + `VirtualList` 虚拟表体
#[allow(clippy::too_many_arguments)]
pub fn data_table<F>(
    theme: &DesignTheme,
    hovered: Option<WidgetId>,
    columns: &[TableColumn],
    state: &TableState,
    total_rows: usize,
    list_id: WidgetId,
    header_id_base: u64,
    sort_action_base: u32,
    row_id_base: u64,
    row_action_base: u32,
    row_cells: F,
) -> Div
where
    F: Fn(usize) -> Vec<TableCell> + 'static,
{
    let (s, m, is_light) = (theme.semantic, theme.metrics, theme.is_light);
    let cell_safe_h = MetricsTokens::min_text_row_height(12.5);

    let mut header = row()
        .height(TABLE_HEADER_HEIGHT).width_full().padding_ltrb(12.0, 0.0, 12.0, 0.0)
        .gap(10.0).bg(s.topbar_bg).align(Align::Center).flex_shrink(0.0);

    for (col_idx, col) in columns.iter().enumerate() {
        let hdr_id = WidgetId::raw(header_id_base.wrapping_add(col_idx as u64));
        let is_hov = col.sortable && hovered == Some(hdr_id);
        let active_sort = state.sort.filter(|st| st.column_index == col_idx).map(|st| st.order);
        let title_color = if active_sort.is_some() || is_hov { s.text_primary } else { s.text_muted };
        let sort_icon = active_sort.map(|ord| {
            let ic = if ord == SortOrder::Asc { KitIcon::ArrowUp } else { KitIcon::ArrowDown };
            kit_icon(ic, 12.0, s.accent)
        });
        let mut title_txt = Text::new(col.title.as_str()).size(11.5).semibold().color(title_color);
        if col.align == ColumnAlign::Left {
            title_txt = title_txt.ellipsis();
        }
        let cell_box = apply_column_box(
            row()
                .height(TABLE_HEADER_HEIGHT - 8.0).gap(4.0).radius(4.0)
                .when(is_hov, |d| d.bg(s.hover_fill))
                .when(col.sortable, |d| {
                    d.focusable(true).on_click(hdr_id, sort_action_base.wrapping_add(col_idx as u32))
                })
                .child(title_txt)
                .child_opt(sort_icon),
            col,
        );
        header = header.child(cell_box);
    }

    let cols_shared: Rc<[TableColumn]> = Rc::from(columns.to_vec());
    let selected_row = state.selected_row;
    let zebra_bg = if is_light { Color::from_rgba8(15, 23, 42, 7) } else { Color::from_rgba8(255, 255, 255, 6) };

    let vl = VirtualList::new(list_id, total_rows, TABLE_ROW_HEIGHT, move |row_idx| {
        let row_id = WidgetId::raw(row_id_base.wrapping_add(row_idx as u64));
        let is_sel = selected_row == Some(row_idx);
        let is_hov = hovered == Some(row_id);
        let bg = if is_sel {
            s.accent_soft
        } else if is_hov {
            s.hover_fill
        } else if row_idx % 2 == 1 {
            zebra_bg
        } else {
            Color::TRANSPARENT
        };

        let cells = row_cells(row_idx);
        let mut line = row()
            .height(TABLE_ROW_HEIGHT).width_full().padding_ltrb(12.0, 0.0, 12.0, 0.0)
            .gap(10.0).align(Align::Center).bg(bg)
            .on_click(row_id, row_action_base.wrapping_add(row_idx as u32));

        for (col_idx, col) in cols_shared.iter().enumerate() {
            let inner = match cells.get(col_idx) {
                Some(c) if c.badge => {
                    let tone = c.color.unwrap_or(s.accent);
                    let pill_bg = tone.with_alpha(if is_light { 0.13 } else { 0.18 });
                    let pill_bd = tone.with_alpha(if is_light { 0.30 } else { 0.38 });
                    row()
                        .height(21.0).padding_xy(8.0, 0.0).align(Align::Center).justify(Justify::Center)
                        .radius(10.5).bg(pill_bg).border(1.0, pill_bd)
                        .child(Text::new(c.text.as_str()).size(11.0).semibold().color(tone).ellipsis())
                }
                Some(c) => {
                    let fg = c.color.unwrap_or(if col_idx == 0 || is_sel { s.text_primary } else { s.text_secondary });
                    let mut txt = Text::new(c.text.as_str()).size(12.5).color(fg);
                    if col.align == ColumnAlign::Left { txt = txt.ellipsis(); }
                    if col.mono { txt = txt.mono(); }
                    if is_sel && col_idx == 0 { txt = txt.semibold(); }
                    row()
                        .height(cell_safe_h)
                        .when(col.align == ColumnAlign::Left, |d| d.flex_grow(1.0).min_width(0.0))
                        .align(Align::Center).clip().child(txt)
                }
                None => Div::new().height(cell_safe_h),
            };
            line = line.child(apply_column_box(row().height(TABLE_ROW_HEIGHT).child(inner), col));
        }
        line.into()
    })
    .chrome(Color::TRANSPARENT, Color::TRANSPARENT, 0.0, Color::TRANSPARENT, s.scrollbar_thumb);

    Div::col()
        .width_full().height_full().flex_grow(1.0).min_height(0.0)
        .bg(s.surface).border(1.0, s.hairline).radius(m.radius_md).clip()
        .child(header)
        .child(divider(s.hairline, false))
        .child(vl)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::StylePreset;
    use prism_core::Element;
    use std::cell::Cell;

    #[test]
    fn table_state_cycles_sort_and_tracks_selection() {
        let mut st = TableState::default();
        st.toggle_sort(2);
        assert_eq!(st.sort, Some(TableSort { column_index: 2, order: SortOrder::Asc }));
        st.toggle_sort(2);
        assert_eq!(st.sort, Some(TableSort { column_index: 2, order: SortOrder::Desc }));
        st.toggle_sort(2);
        assert_eq!(st.sort, None);
        st.toggle_sort(0);
        st.toggle_sort(1);
        assert_eq!(st.sort, Some(TableSort { column_index: 1, order: SortOrder::Asc }));
        st.select(42);
        assert_eq!(st.selected_row, Some(42));
        st.clear_selection();
        assert_eq!(st.selected_row, None);
    }

    #[test]
    fn data_table_10000_rows_is_lazy_virtualized() {
        let theme = StylePreset::InkMinimal.resolve(None);
        let cols = vec![
            TableColumn::flex("name", "Module", 2.0).sortable(true),
            TableColumn::fixed("gpu", "GPU ms", 90.0).align(ColumnAlign::Right).mono(true).sortable(true),
            TableColumn::fixed("status", "Status", 88.0).align(ColumnAlign::Center),
        ];
        let mut st = TableState::default();
        st.toggle_sort(1);
        st.select(9_999);

        let build_calls = Rc::new(Cell::new(0usize));
        let counter = Rc::clone(&build_calls);
        let ok = theme.semantic.status_success;
        let tbl = data_table(
            &theme, None, &cols, &st, 10_000, WidgetId::from_label("tbl_10k"),
            100, 200, 10_000, 20_000,
            move |idx| {
                counter.set(counter.get() + 1);
                vec![
                    TableCell::text(format!("row_{idx}")),
                    TableCell::text(format!("{:.2}", idx as f32 * 0.01)),
                    TableCell::badge("PASS", ok),
                ]
            },
        );
        assert_eq!(build_calls.get(), 0);
        let Element::VirtualList(vl) = &tbl.children[2] else { panic!("expected VirtualList body"); };
        assert_eq!(vl.total_items, 10_000);
        let last_row = (vl.row_builder)(9_999);
        assert_eq!(build_calls.get(), 1);
        assert!(matches!(last_row, Element::Div(_)));
    }
}
