//! Track C leaf: Bottom status bar showing encoding, line/col, theme, rich reaper & GPU telemetry.

use crate::contract::LuminaState;
use prism_core::{label, row, spacer, Align, Div, EngineFrameMetrics, Text, ThemePalette};

pub fn build_statusbar(
    state: &LuminaState,
    pal: &ThemePalette,
    metrics: &EngineFrameMetrics,
) -> Div {
    let (file_kind, enc, pos) = state
        .active_tab()
        .map(|t| {
            (
                t.file_kind.label(),
                format!("{} · {}", t.encoding, t.line_ending),
                format!("Ln {}, Col {}", t.active_line, t.active_col),
            )
        })
        .unwrap_or(("Plain Text", "UTF-8 · LF".to_string(), "Ln 1, Col 1".to_string()));

    row()
        .height(26.0)
        .padding_xy(12.0, 0.0)
        .gap(14.0)
        .align(Align::Center)
        .bg(pal.bg_elevated)
        .border(1.0, pal.border_subtle)
        .child(label(&state.status_message, 11.5, pal.text_secondary))
        .child(spacer())
        .child(label(file_kind, 11.5, pal.text_muted))
        .child(label(enc, 11.5, pal.text_muted))
        .child(label(pos, 11.5, pal.text_muted))
        .child(
            Text::new(&state.rich_session.reaper_badge)
                .size(11.2)
                .mono()
                .color(if state.rich_session.active_window_count > 0 {
                    pal.accent_primary
                } else {
                    pal.status_success
                }),
        )
        .child(
            Text::new(format!(
                "DC {} · {:.2}ms · {:.0}%",
                metrics.draw_calls,
                metrics.frame_build_ms,
                metrics.scale_factor.0 * 100.0
            ))
            .size(11.2)
            .mono()
            .color(pal.text_muted),
        )
}
