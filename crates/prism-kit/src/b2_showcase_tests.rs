//! Milestone B2 集成验证与离屏实机渲染视觉验收（Workspace Inspector 1080×640）

use crate::{
    data_table, dropdown_overlay, dropdown_trigger, kit_icon, modal_view_themed,
    toast_stack_view_themed, tooltip_view_themed, tree_view, ColumnAlign, DropdownOption,
    DropdownState, DropdownTriggerConfig, KitIcon, ModalMotion, ModalSpec, Placement, SortOrder,
    StylePreset, TableCell, TableColumn, TableSort, TableState, ToastAnchor, ToastKind,
    ToastQueue, TooltipStyle, TreeNode, TreeNodeId, TreeViewState,
};
use prism_core::{
    col, divider, render_element_with_overlays_headless_png, row, spacer, Align, Element,
    Justify, Text, ThemeId, UiContext, WidgetId,
};
use prism_math::{LogicalPx, Rect, ScaleFactor, Size};
use std::path::PathBuf;

fn sample_workspace_tree() -> Vec<TreeNode> {
    vec![TreeNode::folder(
        1,
        "prism-desk",
        vec![
            TreeNode::folder(
                2,
                "crates",
                vec![
                    TreeNode::folder(3, "prism-core", vec![
                        TreeNode::code(4, "builder.rs"),
                        TreeNode::code(5, "virtual_list.rs"),
                        TreeNode::code(6, "layout_engine.rs"),
                    ]),
                    TreeNode::folder(7, "prism-kit", vec![
                        TreeNode::code(8, "lib.rs"),
                        TreeNode::code(9, "select.rs"),
                        TreeNode::code(10, "tree_view.rs"),
                        TreeNode::code(11, "data_table.rs"),
                        TreeNode::code(12, "modal.rs"),
                        TreeNode::code(13, "toast.rs"),
                        TreeNode::code(14, "tooltip.rs"),
                    ]),
                    TreeNode::folder(15, "prism-renderer-d3d11", vec![
                        TreeNode::code(16, "batcher.rs"),
                        TreeNode::code(17, "headless.rs"),
                    ]),
                ],
            ),
            TreeNode::file(18, "Cargo.toml"),
            TreeNode::file(19, "AGENTS.md"),
        ],
    )]
}

const SAMPLE_ROWS: &[(&str, &str, &str, &str, &str)] = &[
    ("batcher.rs", "renderer-d3d11", "4,096", "0.42 ms", "ACTIVE"),
    ("layout_engine.rs", "prism-core", "2,480", "0.31 ms", "ACTIVE"),
    ("data_table.rs", "prism-kit", "10,000", "0.18 ms", "VIRTUAL"),
    ("tree_view.rs", "prism-kit", "5,000", "0.15 ms", "VIRTUAL"),
    ("select.rs", "prism-kit", "500", "0.11 ms", "PASS"),
    ("virtual_list.rs", "prism-core", "10,000", "0.09 ms", "VIRTUAL"),
    ("modal.rs", "prism-kit", "1", "0.06 ms", "PASS"),
    ("toast.rs", "prism-kit", "3", "0.05 ms", "PASS"),
    ("tooltip.rs", "prism-kit", "1", "0.04 ms", "PASS"),
    ("icons.rs", "prism-kit", "48", "0.04 ms", "PASS"),
    ("tokens.rs", "prism-kit", "52", "0.02 ms", "PASS"),
    ("builder.rs", "prism-core", "6", "0.02 ms", "PASS"),
];

#[test]
fn themed_overlays_keep_liquid_lens_zero() {
    let theme = StylePreset::InkMinimal.resolve(None);
    let modal = modal_view_themed(
        &theme, &ModalSpec::new("Confirm"), ModalMotion::from_progress(1.0, true),
        WidgetId::from_label("m_bg"), 1, Text::new("Body").into(), None,
    );
    assert_eq!(modal.liquid_lens, 0.0);
    if let Element::Div(c) = &modal.children[0] { assert_eq!(c.liquid_lens, 0.0); }

    let mut tq = ToastQueue::new(3);
    tq.push(ToastKind::Success, "Synced");
    let toasts = toast_stack_view_themed(&theme, &tq, ToastAnchor::BottomRight, WidgetId::from_label("t_base"), 2);
    assert_eq!(toasts.liquid_lens, 0.0);
    if let Element::Div(c) = &toasts.children[0] { assert_eq!(c.liquid_lens, 0.0); }

    let (_, tip) = tooltip_view_themed(
        &theme, "Hello", Rect::logical_xywh(100.0, 100.0, 80.0, 24.0),
        Size::new(LogicalPx(800.0), LogicalPx(600.0)), Placement::Top, &TooltipStyle::default(),
    );
    assert_eq!(tip.liquid_lens, 0.0);
    if let Element::Div(b) = &tip.children[0] { assert_eq!(b.liquid_lens, 0.0); }
}

#[test]
fn render_b2_workspace_inspector_visual_proof_png() {
    let theme = StylePreset::InkMinimal.resolve(None);
    let s = &theme.semantic;
    let mut ctx = UiContext::new(ThemeId::InkNight);
    let vp = Size::new(LogicalPx(1080.0), LogicalPx(640.0));

    let roots = sample_workspace_tree();
    let mut tree_state = TreeViewState::new();
    for id in [1, 2, 3, 7] { tree_state.expand(TreeNodeId(id)); }
    tree_state.select(TreeNodeId(11));
    tree_state.sync_visible(&roots);

    let options = vec![
        DropdownOption::new("all", "All Crates (Active)").with_description("12 verified workspace modules"),
        DropdownOption::new("kit", "prism-kit").with_description("L3 stateless controls & themes"),
        DropdownOption::new("core", "prism-core").with_description("Layout, VirtualList & events"),
        DropdownOption::new("gpu", "prism-renderer-d3d11").with_description("Direct3D 11 SDF & text"),
        DropdownOption::new("legacy", "Deprecated Legacy").disabled(true),
    ];
    let mut dd_state = DropdownState::new(Some(0));
    dd_state.open();
    dd_state.highlighted = Some(1);

    let columns = vec![
        TableColumn::flex("module", "Module", 2.1).sortable(true),
        TableColumn::fixed("crate", "Crate", 132.0).sortable(true),
        TableColumn::fixed("items", "Rows / Nodes", 104.0).align(ColumnAlign::Right).mono(true).sortable(true),
        TableColumn::fixed("gpu", "GPU Time", 96.0).align(ColumnAlign::Right).mono(true).sortable(true),
        TableColumn::fixed("status", "Status", 96.0).align(ColumnAlign::Center).sortable(true),
    ];
    let table_state = TableState {
        sort: Some(TableSort { column_index: 3, order: SortOrder::Desc }),
        selected_row: Some(2),
    };
    let (c_ok, c_acc, c_warn) = (s.status_success, s.accent, theme.kit_palette.status_warning);

    let topbar = row()
        .height(44.0).width_full().padding_ltrb(16.0, 0.0, 16.0, 0.0).gap(10.0)
        .align(Align::Center).bg(s.topbar_bg).flex_shrink(0.0)
        .child(kit_icon(KitIcon::Layers, 15.0, s.accent))
        .child(Text::new("Prism-Desk · Workspace Inspector").size(13.5).semibold().color(s.text_primary))
        .child(
            row().height(20.0).padding_xy(8.0, 0.0).align(Align::Center).radius(10.0).bg(s.accent_soft)
                .child(Text::new("v1.19.0 · B2").size(11.0).mono().color(s.accent)),
        )
        .child(spacer());

    let sidebar = col()
        .width(248.0).height_full().flex_shrink(0.0).bg(s.sidebar_bg)
        .padding_ltrb(8.0, 12.0, 8.0, 10.0).gap(8.0)
        .child(
            row().padding_ltrb(10.0, 0.0, 8.0, 0.0).align(Align::Center).justify(Justify::SpaceBetween)
                .child(Text::new("EXPLORER").size(11.0).semibold().color(s.text_muted))
                .child(Text::new(format!("{} visible", tree_state.visible_count())).size(11.0).mono().color(s.text_muted)),
        )
        .child(tree_view(&theme, None, &tree_state, WidgetId::from_label("b2_tree"), 10_000, 20_000, 30_000));

    let trigger = dropdown_trigger(&theme, &ctx, &dd_state, &options, DropdownTriggerConfig {
        trigger_id: WidgetId::from_label("b2_dd_trigger"),
        toggle_action: 100,
        width: 220.0,
        placeholder: "Filter workspace...",
    });

    let toolbar = row()
        .height(32.0).width_full().gap(12.0).align(Align::Center).flex_shrink(0.0)
        .child(trigger)
        .child(Text::new("12 modules · sorted by GPU Time").size(12.0).color(s.text_muted))
        .child(spacer())
        .child(
            row().width(156.0).height(26.0).padding_xy(10.0, 0.0).gap(6.0)
                .align(Align::Center).justify(Justify::Center).radius(6.0)
                .bg(s.surface_elevated).border(1.0, s.accent_border)
                .child(kit_icon(KitIcon::Cpu, 13.0, s.accent))
                .child(Text::new("VirtualList · 10k").size(11.5).mono().color(s.text_primary)),
        );

    let table = data_table(
        &theme, None, &columns, &table_state, SAMPLE_ROWS.len(),
        WidgetId::from_label("b2_table"), 40_000, 41_000, 50_000, 51_000,
        move |idx| {
            let (m, c, n, g, st) = SAMPLE_ROWS[idx];
            let tone = match st { "VIRTUAL" => c_acc, "ACTIVE" => c_warn, _ => c_ok };
            vec![TableCell::text(m), TableCell::text(c), TableCell::text(n), TableCell::text(g), TableCell::badge(st, tone)]
        },
    );

    let main_area = col()
        .flex_grow(1.0).min_width(0.0).height_full().padding_all(14.0).gap(12.0).bg(s.root_bg)
        .child(toolbar)
        .child(table);

    let root: Element = col()
        .width_full().height_full().bg(s.root_bg)
        .child(topbar)
        .child(divider(s.hairline, false))
        .child(
            row().flex_grow(1.0).min_height(0.0).width_full()
                .child(sidebar)
                .child(divider(s.hairline, true))
                .child(main_area),
        )
        .into();

    let dd_ov = dropdown_overlay(
        &theme, None, &dd_state, &options, Rect::logical_xywh(263.0, 59.0, 220.0, 32.0),
        vp, WidgetId::from_label("b2_dd_list"), 60_000, 61_000,
    ).expect("open dropdown overlay");

    let (_, tip_ov) = tooltip_view_themed(
        &theme, "O(visible) · 10k rows @ 0.18ms",
        Rect::logical_xywh(910.0, 62.0, 156.0, 26.0), vp, Placement::Top, &TooltipStyle::default(),
    );

    let mut toast_q = ToastQueue::new(3);
    toast_q.push(ToastKind::Success, "B2 Inspector synced · 12 modules verified");
    let toast_ov = toast_stack_view_themed(&theme, &toast_q, ToastAnchor::BottomRight, WidgetId::from_label("b2_toast"), 70_000);

    let overlays: Vec<Element> = vec![dd_ov.into(), tip_ov.into(), toast_ov.into()];
    let out_path = std::env::var_os("PRISM_B2_DEMO_OUT")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("prism_b2_controls_demo.png"));

    render_element_with_overlays_headless_png(
        &root, &overlays, &mut ctx, 1080, 640, ScaleFactor::new(1.0), true, &out_path,
    ).expect("render B2 workspace inspector PNG");

    assert!(std::fs::metadata(&out_path).expect("PNG metadata").len() > 8_000);
}
