//! 虚拟化树形视图（TreeView）组件配方
//!
//! 显式状态容器 `TreeViewState` 缓存扁平可见行 `Rc<[FlatTreeRow]>`，
//! 每帧 O(1) 共享给 `VirtualList` 实现 O(visible) 渲染（5,000+ 节点流畅滚动）。

use crate::icons::{kit_icon, KitIcon};
use crate::theme::{DesignTheme, MetricsTokens};
use prism_core::{row, Align, Div, Justify, Text, VirtualList, WidgetId};
use prism_math::Color;
use std::collections::HashSet;
use std::rc::Rc;

/// 默认树行高度（逻辑像素）
pub const TREE_ROW_HEIGHT: f32 = 28.0;
/// 每层缩进宽度（逻辑像素）
pub const TREE_INDENT_PX: f32 = 16.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TreeNodeId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TreeNodeKind {
    Folder,
    File,
    Code,
    Custom(KitIcon),
}

impl TreeNodeKind {
    #[inline]
    pub const fn icon(self) -> KitIcon {
        match self {
            Self::Folder => KitIcon::Folder,
            Self::File => KitIcon::File,
            Self::Code => KitIcon::FileCode,
            Self::Custom(ic) => ic,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeNode {
    pub id: TreeNodeId,
    pub label: String,
    pub kind: TreeNodeKind,
    pub children: Vec<TreeNode>,
}

impl TreeNode {
    pub fn folder(id: u64, label: impl Into<String>, children: Vec<TreeNode>) -> Self {
        Self { id: TreeNodeId(id), label: label.into(), kind: TreeNodeKind::Folder, children }
    }

    pub fn file(id: u64, label: impl Into<String>) -> Self {
        Self { id: TreeNodeId(id), label: label.into(), kind: TreeNodeKind::File, children: Vec::new() }
    }

    pub fn code(id: u64, label: impl Into<String>) -> Self {
        Self { id: TreeNodeId(id), label: label.into(), kind: TreeNodeKind::Code, children: Vec::new() }
    }

    pub fn custom(id: u64, label: impl Into<String>, icon: KitIcon, children: Vec<TreeNode>) -> Self {
        Self { id: TreeNodeId(id), label: label.into(), kind: TreeNodeKind::Custom(icon), children }
    }
}

/// 扁平化后的单条可见树行（面向 `VirtualList` 零拷贝共享）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlatTreeRow {
    pub id: TreeNodeId,
    pub label: Rc<str>,
    pub depth: u16,
    pub has_children: bool,
    pub is_expanded: bool,
    pub kind: TreeNodeKind,
    pub parent: Option<TreeNodeId>,
}

#[derive(Debug, Clone)]
pub struct TreeViewState {
    pub expanded: HashSet<TreeNodeId>,
    pub selected: Option<TreeNodeId>,
    flat_rows: Rc<[FlatTreeRow]>,
}

impl Default for TreeViewState {
    fn default() -> Self {
        Self::new()
    }
}

impl TreeViewState {
    pub fn new() -> Self {
        Self { expanded: HashSet::new(), selected: None, flat_rows: Rc::from(Vec::new()) }
    }

    pub fn is_expanded(&self, id: TreeNodeId) -> bool { self.expanded.contains(&id) }
    pub fn expand(&mut self, id: TreeNodeId) { self.expanded.insert(id); }
    pub fn collapse(&mut self, id: TreeNodeId) { self.expanded.remove(&id); }
    pub fn select(&mut self, id: TreeNodeId) { self.selected = Some(id); }

    pub fn toggle(&mut self, id: TreeNodeId) {
        if !self.expanded.remove(&id) {
            self.expanded.insert(id);
        }
    }

    /// 根据当前 `expanded` 重新展平可见行（仅在数据或展开态变化时调用）
    pub fn sync_visible(&mut self, roots: &[TreeNode]) {
        let mut out = Vec::with_capacity(roots.len().saturating_mul(2));
        flatten_nodes(roots, 0, None, &self.expanded, &mut out);
        self.flat_rows = Rc::from(out);
    }

    #[inline]
    pub fn visible_rows(&self) -> &[FlatTreeRow] { &self.flat_rows }
    #[inline]
    pub fn visible_count(&self) -> usize { self.flat_rows.len() }
    #[inline]
    pub fn row_at(&self, index: usize) -> Option<&FlatTreeRow> { self.flat_rows.get(index) }

    pub fn node_for_action(&self, action_tag: u32, action_base: u32) -> Option<TreeNodeId> {
        let idx = action_tag.checked_sub(action_base)? as usize;
        self.flat_rows.get(idx).map(|r| r.id)
    }

    fn selected_index(&self) -> Option<usize> {
        let sel = self.selected?;
        self.flat_rows.iter().position(|r| r.id == sel)
    }

    pub fn select_next(&mut self) -> Option<TreeNodeId> {
        if self.flat_rows.is_empty() { return None; }
        let idx = match self.selected_index() {
            Some(i) => (i + 1).min(self.flat_rows.len() - 1),
            None => 0,
        };
        let id = self.flat_rows[idx].id;
        self.selected = Some(id);
        Some(id)
    }

    pub fn select_prev(&mut self) -> Option<TreeNodeId> {
        if self.flat_rows.is_empty() { return None; }
        let idx = match self.selected_index() {
            Some(i) => i.saturating_sub(1),
            None => self.flat_rows.len() - 1,
        };
        let id = self.flat_rows[idx].id;
        self.selected = Some(id);
        Some(id)
    }

    /// 右方向键：折叠目录则展开返回 `true`（提示宿主 `sync_visible`）；已展开则选中首子节点
    pub fn handle_arrow_right(&mut self) -> bool {
        let Some(idx) = self.selected_index() else { return false; };
        let row = &self.flat_rows[idx];
        if !row.has_children { return false; }
        if !row.is_expanded {
            self.expanded.insert(row.id);
            return true;
        }
        if let Some(child) = self.flat_rows.get(idx + 1) {
            if child.parent == Some(row.id) {
                self.selected = Some(child.id);
            }
        }
        false
    }

    /// 左方向键：展开目录则折叠返回 `true`（提示宿主 `sync_visible`）；否则回跳父节点
    pub fn handle_arrow_left(&mut self) -> bool {
        let Some(idx) = self.selected_index() else { return false; };
        let row = &self.flat_rows[idx];
        if row.has_children && row.is_expanded {
            self.expanded.remove(&row.id);
            return true;
        }
        if let Some(parent_id) = row.parent {
            self.selected = Some(parent_id);
        }
        false
    }
}

fn flatten_nodes(
    nodes: &[TreeNode],
    depth: u16,
    parent: Option<TreeNodeId>,
    expanded: &HashSet<TreeNodeId>,
    out: &mut Vec<FlatTreeRow>,
) {
    for node in nodes {
        let has_children = !node.children.is_empty();
        let is_expanded = has_children && expanded.contains(&node.id);
        out.push(FlatTreeRow {
            id: node.id,
            label: Rc::from(node.label.as_str()),
            depth,
            has_children,
            is_expanded,
            kind: node.kind,
            parent,
        });
        if is_expanded {
            flatten_nodes(&node.children, depth.saturating_add(1), Some(node.id), expanded, out);
        }
    }
}

/// 构造虚拟化树形视图：行点击触发 `select_action_base + idx`，折叠箭头触发 `toggle_action_base + idx`
#[allow(clippy::too_many_arguments)]
pub fn tree_view(
    theme: &DesignTheme,
    hovered: Option<WidgetId>,
    state: &TreeViewState,
    list_id: WidgetId,
    row_id_base: u64,
    select_action_base: u32,
    toggle_action_base: u32,
) -> Div {
    let (s, m) = (theme.semantic, theme.metrics);
    let rows = Rc::clone(&state.flat_rows);
    let selected = state.selected;
    let safe_h = MetricsTokens::min_text_row_height(12.5);

    let vl = VirtualList::new(list_id, rows.len(), TREE_ROW_HEIGHT, move |idx| {
        let Some(r) = rows.get(idx) else { return Div::new().height(TREE_ROW_HEIGHT).into(); };
        let row_id = WidgetId::raw(row_id_base.wrapping_add((idx as u64).wrapping_mul(2)));
        let toggle_id = WidgetId::raw(row_id_base.wrapping_add((idx as u64).wrapping_mul(2) + 1));
        let is_sel = selected == Some(r.id);
        let is_hov = hovered == Some(row_id) || hovered == Some(toggle_id);
        let indent = 8.0 + (r.depth as f32) * TREE_INDENT_PX;

        let bg = if is_sel { s.accent_soft } else if is_hov { s.hover_fill } else { Color::TRANSPARENT };
        let icon_color = if is_sel {
            s.accent
        } else {
            match r.kind {
                TreeNodeKind::Folder => s.accent.with_alpha(0.85),
                TreeNodeKind::Code => s.tool_fg,
                TreeNodeKind::File | TreeNodeKind::Custom(_) => s.text_muted,
            }
        };

        let chevron_slot = if r.has_children {
            let ic = if r.is_expanded { KitIcon::ChevronDown } else { KitIcon::ChevronRight };
            row()
                .width(16.0).height(16.0).flex_shrink(0.0)
                .justify(Justify::Center).align(Align::Center).radius(3.0)
                .on_click(toggle_id, toggle_action_base.wrapping_add(idx as u32))
                .child(kit_icon(ic, 12.0, s.text_muted))
        } else {
            Div::new().width(16.0).height(16.0).flex_shrink(0.0)
        };

        let fg = if is_sel || is_hov { s.text_primary } else { s.text_secondary };
        let mut label_txt = Text::new(r.label.as_ref()).size(12.5).color(fg).ellipsis();
        if is_sel {
            label_txt = label_txt.semibold();
        }

        row()
            .height(TREE_ROW_HEIGHT).width_full().padding_ltrb(indent, 0.0, 8.0, 0.0).gap(5.0)
            .align(Align::Center).radius(m.radius_sm).bg(bg)
            .on_click(row_id, select_action_base.wrapping_add(idx as u32))
            .child(chevron_slot)
            .child(kit_icon(r.kind.icon(), 14.0, icon_color))
            .child(row().flex_grow(1.0).min_width(0.0).height(safe_h).align(Align::Center).clip().child(label_txt))
            .into()
    })
    .chrome(Color::TRANSPARENT, Color::TRANSPARENT, m.radius_sm, Color::TRANSPARENT, s.scrollbar_thumb);

    Div::col().width_full().height_full().flex_grow(1.0).min_height(0.0).child(vl)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::StylePreset;
    use prism_core::Element;

    fn sample_large_tree(folders: u64, files_per_folder: u64) -> Vec<TreeNode> {
        let mut next_id = 1u64;
        (0..folders).map(|f| {
            let fid = next_id;
            next_id += 1;
            let children = (0..files_per_folder).map(|k| {
                let cid = next_id;
                next_id += 1;
                TreeNode::code(cid, format!("mod_{f}_{k}.rs"))
            }).collect();
            TreeNode::folder(fid, format!("crate_{f}"), children)
        }).collect()
    }

    #[test]
    fn flatten_1200_nodes_and_toggle_visibility_counts() {
        let roots = sample_large_tree(40, 30);
        let mut st = TreeViewState::new();
        st.sync_visible(&roots);
        assert_eq!(st.visible_count(), 40);

        st.expand(roots[0].id);
        st.sync_visible(&roots);
        assert_eq!(st.visible_count(), 70);
        assert_eq!(st.row_at(1).map(|r| r.depth), Some(1));

        st.toggle(roots[0].id);
        st.sync_visible(&roots);
        assert_eq!(st.visible_count(), 40);
    }

    #[test]
    fn arrow_key_navigation_expands_descends_and_collapses() {
        let roots = vec![TreeNode::folder(
            1, "src", vec![TreeNode::code(2, "lib.rs"), TreeNode::code(3, "select.rs")],
        )];
        let mut st = TreeViewState::new();
        st.sync_visible(&roots);
        assert_eq!(st.select_next(), Some(TreeNodeId(1)));
        assert!(st.handle_arrow_right());
        st.sync_visible(&roots);
        assert_eq!(st.visible_count(), 3);
        assert!(!st.handle_arrow_right());
        assert_eq!(st.selected, Some(TreeNodeId(2)));
        assert_eq!(st.select_next(), Some(TreeNodeId(3)));
        assert_eq!(st.select_prev(), Some(TreeNodeId(2)));
        assert!(!st.handle_arrow_left());
        assert_eq!(st.selected, Some(TreeNodeId(1)));
        assert!(st.handle_arrow_left());
        st.sync_visible(&roots);
        assert_eq!(st.visible_count(), 1);
    }

    #[test]
    fn tree_view_wraps_virtual_list_for_large_tree() {
        let theme = StylePreset::InkMinimal.resolve(None);
        let roots = sample_large_tree(10, 120);
        let mut st = TreeViewState::new();
        for r in &roots { st.expand(r.id); }
        st.sync_visible(&roots);
        assert_eq!(st.visible_count(), 1210);
        let view = tree_view(&theme, None, &st, WidgetId::from_label("tree_vl"), 10_000, 20_000, 30_000);
        match &view.children[0] {
            Element::VirtualList(vl) => assert_eq!(vl.total_items, 1210),
            _ => panic!("expected VirtualList inside tree_view"),
        }
    }
}
