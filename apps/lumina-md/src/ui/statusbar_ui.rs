//! Track C leaf: Compact bottom status bar with theme, encoding, stats, DrawCalls & WebView2 telemetry.

use crate::contract::{LuminaState, RichSessionSnapshot};
use prism_core::{label, row, spacer, Align, Div, EngineFrameMetrics, Text, ThemePalette};

pub fn format_escape_hatch_telemetry(rs: &RichSessionSnapshot) -> String {
    if rs.active_window_count == 0 {
        format!("WebView2 逃生舱: 0 MB 常驻 · 活跃 0 · {}", rs.reaper_badge)
    } else {
        format!(
            "WebView2 逃生舱: 活跃 {} · {}",
            rs.active_window_count, rs.reaper_badge
        )
    }
}

pub fn count_display_chars(content: &str) -> usize {
    content.chars().filter(|c| !c.is_whitespace()).count()
}

pub fn build_statusbar(
    state: &LuminaState,
    pal: &ThemePalette,
    metrics: &EngineFrameMetrics,
) -> Div {
    let (file_kind, enc, pos_chars) = state
        .active_tab()
        .map(|t| {
            let chars = count_display_chars(&t.content);
            (
                t.file_kind.label(),
                format!("{} · {}", t.encoding, t.line_ending),
                format!("Ln {}, Col {} · {} 字", t.active_line, t.active_col, chars),
            )
        })
        .unwrap_or((
            "Plain Text",
            "UTF-8 · LF".to_string(),
            "Ln 1, Col 1 · 0 字".to_string(),
        ));

    let dc_ok = metrics.draw_calls <= 4;
    let dc_color = if dc_ok { pal.status_success } else { pal.status_warning };
    let escape_text = format_escape_hatch_telemetry(&state.rich_session);

    row()
        .height(26.0)
        .padding_xy(12.0, 0.0)
        .gap(12.0)
        .align(Align::Center)
        .bg(pal.bg_elevated)
        .border(1.0, pal.border_subtle)
        .child(
            Text::new(state.theme_id.display_name_zh())
                .size(11.2)
                .semibold()
                .color(pal.accent_primary),
        )
        .child(label(&state.status_message, 11.2, pal.text_secondary))
        .child(spacer())
        .child(label(file_kind, 11.2, pal.text_muted))
        .child(label(enc, 11.2, pal.text_muted))
        .child(label(pos_chars, 11.2, pal.text_muted))
        .child(
            Text::new(escape_text)
                .size(11.0)
                .mono()
                .color(if state.rich_session.active_window_count > 0 {
                    pal.accent_primary
                } else {
                    pal.status_success
                }),
        )
        .child(
            Text::new(format!(
                "DrawCalls {}/4 · {:.2}ms · {:.0}%",
                metrics.draw_calls,
                metrics.frame_build_ms,
                metrics.scale_factor.0 * 100.0
            ))
            .size(11.0)
            .mono()
            .color(dc_color),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_hatch_reports_zero_resident_when_idle() {
        let rs = RichSessionSnapshot::default();
        let text = format_escape_hatch_telemetry(&rs);
        assert!(text.contains("0 MB 常驻"));
        assert!(text.contains("活跃 0"));
    }

    #[test]
    fn char_counter_skips_whitespace() {
        assert_eq!(count_display_chars("a b\n中文"), 4);
    }
}
