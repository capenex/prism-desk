//! 底部状态栏（GPU DrawCall / Atlas / WebView2 JSON-RPC 往返数 / Idle TTL 回收指标）

use crate::state::WorkbenchState;
use prism_core::{row, Align, Div, EngineFrameMetrics, Justify, Text, ThemePalette};
use prism_webview_bridge::ReaperState;

pub fn build_status_bar(
    state: &WorkbenchState,
    pal: &ThemePalette,
    metrics: &EngineFrameMetrics,
) -> Div {
    let rm = &state.reaper_metrics_cache;
    let ttl_label = match rm.state {
        ReaperState::PureGpuZeroResident => format!(
            "{} (0 WV2 · Reaped: {})",
            state.wv2_status_label, rm.total_reaped_count
        ),
        ReaperState::ActiveEscapeHatch { active_windows } => {
            let rem = rm
                .shortest_remaining_ttl
                .map(|d| format!("{}s", d.as_secs()))
                .unwrap_or_else(|| "-".to_string());
            format!(
                "WV2 Active: {active_windows} (TTL {rem} · Reaped: {})",
                rm.total_reaped_count
            )
        }
    };

    let left_metrics = row()
        .align(Align::Center)
        .gap(14.0)
        .child(
            Text::new(format!("DrawCalls: {} (<=4 SLA)", metrics.draw_calls))
                .size(11.5)
                .mono()
                .color(pal.status_success),
        )
        .child(
            Text::new(format!(
                "Atlas: {:>4.2}% ({})",
                metrics.atlas_occupancy_pct, metrics.atlas_entries
            ))
            .size(11.5)
            .mono()
            .color(pal.accent_primary),
        )
        .child(
            Text::new(format!("Build: {:>4.2} ms", metrics.frame_build_ms))
                .size(11.5)
                .mono()
                .color(pal.text_secondary),
        )
        .child(
            Text::new(format!(
                "Scale: {:.2}x ({} DPI)",
                metrics.scale_factor.0,
                metrics.scale_factor.dpi()
            ))
            .size(11.5)
            .mono()
            .color(pal.text_secondary),
        );

    let right_metrics = row()
        .align(Align::Center)
        .gap(14.0)
        .child(
            Text::new(format!("RPC: {}", state.rpc_roundtrip_count))
                .size(11.5)
                .mono()
                .color(pal.accent_primary),
        )
        .child(Text::new(ttl_label).size(11.3).mono().color(pal.text_muted))
        .child(
            Text::new(format!("Backend: {}", metrics.backend_label))
                .size(11.5)
                .mono()
                .color(pal.accent_primary),
        );

    row()
        .height(30.0)
        .align(Align::Center)
        .justify(Justify::SpaceBetween)
        .padding_xy(18.0, 0.0)
        .bg(pal.bg_card)
        .border(1.0, pal.border_subtle)
        .child(left_metrics)
        .child(right_metrics)
}
