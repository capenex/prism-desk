//! Unified facade crate for **Prism-Desk**, an AI-first pure-GPU Windows UI framework.
//!
//! External applications typically only need `prism-desk` in `[dependencies]` and
//! `prism-build` in `[build-dependencies]`, then import [`prelude::*`].

pub use prism_core as core;
pub use prism_kit as kit;
pub use prism_math as math;

#[cfg(feature = "typst")]
pub use prism_typst as typst;

#[cfg(feature = "webview")]
pub use prism_webview_bridge as webview;

/// Ergonomic prelude covering core layout primitives, application lifecycle,
/// math/color types, and standard Prism-Kit components.
pub mod prelude {
    pub use prism_core::{
        col, divider, label, overlay_at, render_app_headless_png, render_element_headless_png,
        render_element_with_overlays_headless_png, row, run_app, spacer, Align, AppCommandSink,
        AppEvent, Axis, BoxStyle, CanvasPainter, DispatchedAction, Div, DragEvent, DragPhase,
        Element, EngineFrameMetrics, ImageFit, ImageSource, ImageSvg, Justify, KeyCode,
        MaterialAttachment, MaterialId, Modifiers, MouseButton, PrismApplication, SceneBackdrop,
        ShaderCanvas, SpanStyle, Text, TextInput, TextInputState, TextSpan, ThemeId, ThemePalette,
        UiContext, VectorIcon, VirtualList, VirtualListState, WakeHandle, WidgetId, WindowCommand,
        WindowConfig,
    };

    pub use prism_kit::{
        button, kit_icon, spring_switch, status_badge, surface_card, theme_capsule_toggle,
        window_control_button, ButtonVariant, KitIcon, SpringValue, StylePreset, ThemeEngine,
    };

    pub use prism_math::{
        Color, Corners, Edges, LogicalPx, PhysicalPx, Point, Rect, ScaleFactor, Size, Spring,
        SpringConfig,
    };
}

#[cfg(test)]
mod tests {
    use crate::prelude::*;

    #[test]
    fn prelude_constructs_basic_tree_without_ambiguity() {
        let mut ctx = UiContext::new(ThemeId::NordicFrost);
        let pal = ctx.palette();
        let tree: Element = surface_card(&pal)
            .child(
                row()
                    .align(Align::Center)
                    .justify(Justify::SpaceBetween)
                    .child(Text::new("Prism-Desk Facade").size(16.0).bold().color(pal.text_primary))
                    .child(status_badge(
                        "OK",
                        pal.accent_primary,
                        pal.accent_subtle,
                        pal.accent_muted,
                    )),
            )
            .child(button(
                &mut ctx,
                WidgetId::from_label("facade_test_btn"),
                1,
                "Action",
                Some(VectorIcon::PrismMark),
                ButtonVariant::Primary,
                false,
            ))
            .into();

        assert!(matches!(tree, Element::Div(_)));
        assert_eq!(LogicalPx(12.0).0, 12.0);
        assert_eq!(MaterialId::DEMO_HOLO.raw(), MaterialId::from_name("demo_holo").raw());
    }
}
