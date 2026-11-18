//! Track C: Pure stateless declarative UI views assembled from 6 atomic primitives + prism-kit.

pub mod outline_toc;
pub mod overlays_ui;
pub mod reader_editor;
pub mod sidebar_tree;
pub mod statusbar_ui;
pub mod topbar_tabs;

use crate::contract::LuminaState;
use prism_core::{col, row, Element, EngineFrameMetrics, ThemePalette, UiContext};

pub fn build_app_view(
    state: &LuminaState,
    ctx: &mut UiContext,
    pal: &ThemePalette,
    metrics: &EngineFrameMetrics,
) -> Element {
    let top_bar = topbar_tabs::build_topbar_and_tabs(state, ctx, pal);

    let body = row()
        .flex_grow(1.0)
        .min_height(0.0)
        .child_opt(state.sidebar_open.then(|| sidebar_tree::build_sidebar(state, ctx, pal)))
        .child(reader_editor::build_reader_workspace(state, ctx, pal))
        .child_opt(state.toc_open.then(|| outline_toc::build_toc_panel(state, pal)));

    let status_bar = statusbar_ui::build_statusbar(state, pal, metrics);

    col()
        .width_full()
        .height_full()
        .bg(pal.bg_canvas)
        .border(1.0, pal.border_default)
        .child(top_bar)
        .child(body)
        .child(status_bar)
        .into()
}

pub fn build_app_overlays(
    state: &LuminaState,
    ctx: &mut UiContext,
    pal: &ThemePalette,
) -> Vec<Element> {
    overlays_ui::build_overlays(state, ctx, pal)
}
