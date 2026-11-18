//! Track B leaf: Ephemeral WebView2 detached rich-window manager, bidirectional `BridgeRpcChannel`
//! sync (`SyncTheme` / `NavigateSection` / `CloseWindow`), and `EphemeralWindowReaper` 0-MB lifecycle.

use crate::bridge::themes_preset::theme_from_slug;
use crate::contract::{LuminaThemeId, RichSessionSnapshot};
use prism_webview_bridge::{
    open_detached_rich_window, BridgeRpcChannel, DetachedRichWindow, EphemeralWindowReaper,
    HostRpcEvent, JsonValue, ReaperMetrics, ReaperState, RichContentSource, RichWindowRpcMessage,
    RpcError, RuntimeStatus, DEFAULT_IDLE_TTL,
};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RichInboundEvent {
    ThemeChanged { window_id: u64, theme_id: LuminaThemeId },
    SectionNavigated { window_id: u64, anchor: String },
    WindowClosed { window_id: u64 },
}

pub struct RichPreviewManager {
    reaper: EphemeralWindowReaper,
    tracked_ids: Vec<u64>,
    webview_available: bool,
    last_sync_theme: String,
    last_anchor: Option<String>,
}

impl Default for RichPreviewManager {
    fn default() -> Self {
        Self::new()
    }
}

impl RichPreviewManager {
    pub fn new() -> Self {
        Self::with_idle_ttl(DEFAULT_IDLE_TTL)
    }

    pub fn with_idle_ttl(idle_ttl: Duration) -> Self {
        let webview_available = matches!(RuntimeStatus::probe(), RuntimeStatus::Available(_));
        Self {
            reaper: EphemeralWindowReaper::with_idle_ttl(idle_ttl),
            tracked_ids: Vec::new(),
            webview_available,
            last_sync_theme: LuminaThemeId::InkNight.slug().to_string(),
            last_anchor: None,
        }
    }

    #[allow(dead_code)]
    pub fn set_idle_ttl(&mut self, idle_ttl: Option<Duration>) {
        self.reaper.set_idle_ttl(idle_ttl);
    }

    pub fn open_html(
        &mut self,
        title: &str,
        html: &str,
        theme_id: LuminaThemeId,
    ) -> Result<u64, String> {
        let win = open_detached_rich_window(
            title,
            RichContentSource::InlineHtml(html),
            theme_id.slug(),
        )?;
        Ok(self.track_window_at(win, theme_id, Instant::now()))
    }

    pub fn track_window_at(
        &mut self,
        win: DetachedRichWindow,
        theme_id: LuminaThemeId,
        now: Instant,
    ) -> u64 {
        let id = win.id;
        let rpc = win.rpc.clone();
        self.last_sync_theme = theme_id.slug().to_string();
        let _ = rpc.host_send_message(&RichWindowRpcMessage::SyncTheme {
            theme_slug: self.last_sync_theme.clone(),
        });
        if let Some(anchor) = &self.last_anchor {
            let _ = rpc.host_send_message(&RichWindowRpcMessage::NavigateSection {
                anchor: anchor.clone(),
            });
        }
        self.reaper.track_at(win, now);
        self.prune_stale_ids();
        if !self.tracked_ids.contains(&id) {
            self.tracked_ids.push(id);
        }
        id
    }

    pub fn sync_theme(&mut self, theme_id: LuminaThemeId) {
        self.last_sync_theme = theme_id.slug().to_string();
        let msg = RichWindowRpcMessage::SyncTheme {
            theme_slug: self.last_sync_theme.clone(),
        };
        self.broadcast(&msg);
    }

    #[allow(dead_code)]
    pub fn navigate_anchor(&mut self, anchor: &str) {
        let clean = anchor.trim().trim_start_matches('#').to_string();
        if clean.is_empty() {
            return;
        }
        self.last_anchor = Some(clean.clone());
        let msg = RichWindowRpcMessage::NavigateSection { anchor: clean };
        self.broadcast(&msg);
    }

    #[allow(dead_code)]
    pub fn close_window(&mut self, window_id: u64) -> bool {
        self.close_window_at(window_id, Instant::now())
    }

    pub fn close_window_at(&mut self, window_id: u64, now: Instant) -> bool {
        if let Some(ch) = self.reaper.find_rpc_channel(window_id) {
            let _ = ch.host_send_message(&RichWindowRpcMessage::CloseWindow);
        }
        let closed = self.reaper.close_window_at(window_id, now);
        self.tracked_ids.retain(|&id| id != window_id);
        closed
    }

    #[allow(dead_code)]
    pub fn poll_inbound_events(&mut self) -> Vec<RichInboundEvent> {
        self.poll_inbound_events_at(Instant::now())
    }

    pub fn poll_inbound_events_at(&mut self, now: Instant) -> Vec<RichInboundEvent> {
        let ids = self.tracked_ids.clone();
        let mut out = Vec::new();
        let mut pending_close = Vec::new();

        for id in ids {
            let Some(ch) = self.reaper.find_rpc_channel(id) else {
                continue;
            };
            let _ = ch.host_sweep_timeouts_at(now);
            for ev in ch.host_poll_events_at(now) {
                match ev {
                    HostRpcEvent::Notification(note) => {
                        if let Some(msg) = RichWindowRpcMessage::from_rpc_notification(&note) {
                            match msg {
                                RichWindowRpcMessage::SyncTheme { theme_slug } => {
                                    if let Some(theme_id) = theme_from_slug(&theme_slug) {
                                        let _ = self.reaper.touch_window_at(id, now);
                                        self.last_sync_theme = theme_id.slug().to_string();
                                        self.broadcast_except(
                                            id,
                                            &RichWindowRpcMessage::SyncTheme {
                                                theme_slug: self.last_sync_theme.clone(),
                                            },
                                        );
                                        out.push(RichInboundEvent::ThemeChanged {
                                            window_id: id,
                                            theme_id,
                                        });
                                    }
                                }
                                RichWindowRpcMessage::NavigateSection { anchor } => {
                                    let clean = anchor.trim().trim_start_matches('#').to_string();
                                    if !clean.is_empty() {
                                        let _ = self.reaper.touch_window_at(id, now);
                                        self.last_anchor = Some(clean.clone());
                                        out.push(RichInboundEvent::SectionNavigated {
                                            window_id: id,
                                            anchor: clean,
                                        });
                                    }
                                }
                                RichWindowRpcMessage::CloseWindow => {
                                    pending_close.push(id);
                                }
                            }
                        }
                    }
                    HostRpcEvent::Request(req) => {
                        let _ = self.reaper.touch_window_at(id, now);
                        let outcome = match req.method.as_str() {
                            "prism.ping" => Ok(JsonValue::Str("pong".to_string())),
                            "prism.getState" => Ok(JsonValue::object([
                                ("theme", JsonValue::Str(self.last_sync_theme.clone())),
                                (
                                    "anchor",
                                    self.last_anchor
                                        .as_ref()
                                        .map_or(JsonValue::Null, |a| JsonValue::Str(a.clone())),
                                ),
                            ])),
                            other => Err(RpcError::method_not_found(other)),
                        };
                        let _ = ch.host_reply(req.id, outcome);
                    }
                    _ => {}
                }
            }
        }

        for id in pending_close {
            if self.close_window_at(id, now) {
                out.push(RichInboundEvent::WindowClosed { window_id: id });
            }
        }
        out
    }

    fn broadcast(&self, msg: &RichWindowRpcMessage) {
        for &id in &self.tracked_ids {
            if let Some(ch) = self.reaper.find_rpc_channel(id) {
                let _ = ch.host_send_message(msg);
            }
        }
    }

    fn broadcast_except(&self, skip_id: u64, msg: &RichWindowRpcMessage) {
        for &id in &self.tracked_ids {
            if id != skip_id {
                if let Some(ch) = self.reaper.find_rpc_channel(id) {
                    let _ = ch.host_send_message(msg);
                }
            }
        }
    }

    fn prune_stale_ids(&mut self) {
        self.tracked_ids
            .retain(|id| self.reaper.find_rpc_channel(*id).is_some());
    }

    pub fn tick_reap(&mut self) -> usize {
        self.tick_reap_at(Instant::now())
    }

    pub fn tick_reap_at(&mut self, now: Instant) -> usize {
        let reaped = self.reaper.poll_cleanup_at(now);
        if reaped > 0 {
            self.prune_stale_ids();
        }
        reaped
    }

    pub fn reap_all(&mut self) -> usize {
        self.reap_all_at(Instant::now())
    }

    pub fn reap_all_at(&mut self, now: Instant) -> usize {
        self.broadcast(&RichWindowRpcMessage::CloseWindow);
        let before = self.reaper.snapshot_metrics_at(now).active_window_count;
        self.reaper.reap_all_at(now);
        self.tracked_ids.clear();
        before
    }

    #[allow(dead_code)]
    pub fn rpc_channel(&self, window_id: u64) -> Option<BridgeRpcChannel> {
        self.reaper.find_rpc_channel(window_id)
    }

    #[allow(dead_code)]
    pub fn reaper_metrics(&self) -> ReaperMetrics {
        self.reaper_metrics_at(Instant::now())
    }

    pub fn reaper_metrics_at(&self, now: Instant) -> ReaperMetrics {
        self.reaper.snapshot_metrics_at(now)
    }

    #[allow(dead_code)]
    pub fn status_bar_summary(&self) -> String {
        self.status_bar_summary_at(Instant::now())
    }

    pub fn status_bar_summary_at(&self, now: Instant) -> String {
        let m = self.reaper.snapshot_metrics_at(now);
        match m.state {
            ReaperState::PureGpuZeroResident => {
                format!("0 MB 常驻 (Pure GPU) · 活跃 0 · 已回收 {}", m.total_reaped_count)
            }
            ReaperState::ActiveEscapeHatch { active_windows } => {
                let ttl_sec = m.shortest_remaining_ttl.map_or(0, |d| d.as_secs());
                format!(
                    "逃生舱运行中 · 活跃 {active_windows} · 静置回收 {ttl_sec}s · 已回收 {}",
                    m.total_reaped_count
                )
            }
        }
    }

    pub fn snapshot(&self) -> RichSessionSnapshot {
        self.snapshot_at(Instant::now())
    }

    pub fn snapshot_at(&self, now: Instant) -> RichSessionSnapshot {
        let metrics = self.reaper.snapshot_metrics_at(now);
        RichSessionSnapshot {
            active_window_count: metrics.active_window_count,
            reaper_badge: metrics.summary_badge(),
            last_sync_theme: self.last_sync_theme.clone(),
            last_anchor: self.last_anchor.clone(),
            webview_available: self.webview_available,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use prism_webview_bridge::ReapReason;
    use std::path::PathBuf;

    fn sim_win(label: &str, idx: usize, now: Instant) -> DetachedRichWindow {
        let dir = std::env::temp_dir().join(format!("lumina_rich_sim_{label}_{idx}"));
        DetachedRichWindow::new_simulated(label, dir, now)
    }

    #[test]
    fn test_initial_pure_gpu_zero_resident_state() {
        let t0 = Instant::now();
        let mgr = RichPreviewManager::with_idle_ttl(Duration::from_secs(60));
        let metrics = mgr.reaper_metrics_at(t0);
        assert_eq!(metrics.state, ReaperState::PureGpuZeroResident);
        assert_eq!(metrics.active_window_count, 0);
        assert_eq!(metrics.total_reaped_count, 0);
        let snap = mgr.snapshot_at(t0);
        assert!(snap.reaper_badge.contains("Pure GPU (0 WV2)"));
        assert!(mgr.status_bar_summary_at(t0).contains("0 MB 常驻"));
    }

    #[test]
    fn test_outbound_and_inbound_bidirectional_rpc_sync() {
        let t0 = Instant::now();
        let mut mgr = RichPreviewManager::with_idle_ttl(Duration::from_secs(120));
        mgr.navigate_anchor("#intro-overview");

        let w1 = sim_win("doc-a", 1, t0);
        let w2 = sim_win("doc-b", 2, t0);
        let id1 = mgr.track_window_at(w1, LuminaThemeId::InkNight, t0);
        let id2 = mgr.track_window_at(w2, LuminaThemeId::InkNight, t0);
        let ch1 = mgr.rpc_channel(id1).unwrap();
        let ch2 = mgr.rpc_channel(id2).unwrap();

        // Initial registration sends SyncTheme + last_anchor
        let init_frames = ch1.guest_drain_outbound();
        assert_eq!(init_frames.len(), 2);
        assert!(init_frames[0].contains("prism.syncTheme"));
        assert!(init_frames[1].contains("intro-overview"));
        let _ = ch2.guest_drain_outbound();

        // Host -> Guest broadcast SyncTheme & NavigateSection
        mgr.sync_theme(LuminaThemeId::KyotoEditorial);
        mgr.navigate_anchor("#architecture");
        let frames = ch1.guest_drain_outbound();
        assert_eq!(frames.len(), 2);
        assert!(frames[0].contains("kyoto-editorial"));
        assert!(frames[1].contains("architecture"));
        let _ = ch2.guest_drain_outbound();

        // Guest -> Host bidirectional SyncTheme, NavigateSection & ping request
        ch1.guest_push_inbound_at(
            r#"{"jsonrpc":"2.0","method":"prism.syncTheme","params":{"theme":"nordic-frost"}}"#,
            t0 + Duration::from_secs(5),
        )
        .unwrap();
        ch1.guest_push_inbound_at(
            r#"{"jsonrpc":"2.0","method":"prism.navigateSection","params":{"anchor":"sec-2"}}"#,
            t0 + Duration::from_secs(6),
        )
        .unwrap();
        ch1.guest_push_inbound_at(
            r#"{"jsonrpc":"2.0","id":7,"method":"prism.ping","params":null}"#,
            t0 + Duration::from_secs(7),
        )
        .unwrap();

        let events = mgr.poll_inbound_events_at(t0 + Duration::from_secs(7));
        assert_eq!(
            events,
            vec![
                RichInboundEvent::ThemeChanged {
                    window_id: id1,
                    theme_id: LuminaThemeId::NordicFrost,
                },
                RichInboundEvent::SectionNavigated {
                    window_id: id1,
                    anchor: "sec-2".to_string(),
                },
            ]
        );
        // Peer window #2 receives relayed theme change, and #1 receives pong response
        let peer_frames = ch2.guest_drain_outbound();
        assert_eq!(peer_frames.len(), 1);
        assert!(peer_frames[0].contains("nordic-frost"));
        let reply_frames = ch1.guest_drain_outbound();
        assert!(reply_frames.iter().any(|f| f.contains("\"pong\"")));

        // Guest -> Host CloseWindow reaps w1 immediately
        ch1.guest_push_inbound_at(
            r#"{"jsonrpc":"2.0","method":"prism.closeWindow","params":null}"#,
            t0 + Duration::from_secs(8),
        )
        .unwrap();
        let close_evs = mgr.poll_inbound_events_at(t0 + Duration::from_secs(8));
        assert_eq!(close_evs, vec![RichInboundEvent::WindowClosed { window_id: id1 }]);
        assert_eq!(mgr.reaper_metrics_at(t0 + Duration::from_secs(8)).active_window_count, 1);

        let _ = PathBuf::new();
    }

    #[test]
    fn test_idle_timeout_remote_exit_and_reap_all_back_to_zero_resident() {
        let t0 = Instant::now();
        let mut mgr = RichPreviewManager::with_idle_ttl(Duration::from_secs(30));

        // 1. Remote process exit reaped on tick
        let mut w_exit = sim_win("exit-doc", 10, t0);
        w_exit.simulate_remote_exit();
        let _ = mgr.track_window_at(w_exit, LuminaThemeId::NordicFrost, t0);
        assert_eq!(mgr.tick_reap_at(t0 + Duration::from_secs(1)), 1);
        let m1 = mgr.reaper_metrics_at(t0 + Duration::from_secs(1));
        assert_eq!(m1.state, ReaperState::PureGpuZeroResident);
        assert_eq!(m1.last_reap_status.unwrap().reason, ReapReason::ProcessExited);

        // 2. Idle TTL expiration reaped back to 0 WV2
        let w_idle = sim_win("idle-doc", 11, t0);
        let _ = mgr.track_window_at(w_idle, LuminaThemeId::LatexAcademic, t0);
        assert_eq!(mgr.tick_reap_at(t0 + Duration::from_secs(29)), 0);
        assert_eq!(mgr.tick_reap_at(t0 + Duration::from_secs(31)), 1);
        let m2 = mgr.reaper_metrics_at(t0 + Duration::from_secs(31));
        assert_eq!(m2.state, ReaperState::PureGpuZeroResident);
        assert_eq!(m2.idle_reaped_count, 1);

        // 3. Explicit reap_all clears multiple active windows
        let _ = mgr.track_window_at(sim_win("w-a", 12, t0), LuminaThemeId::InkNight, t0);
        let _ = mgr.track_window_at(sim_win("w-b", 13, t0), LuminaThemeId::InkNight, t0);
        assert_eq!(mgr.reap_all_at(t0 + Duration::from_secs(32)), 2);
        let m3 = mgr.reaper_metrics_at(t0 + Duration::from_secs(32));
        assert_eq!(m3.state, ReaperState::PureGpuZeroResident);
        assert_eq!(m3.active_window_count, 0);
        assert_eq!(m3.total_reaped_count, 4);
    }

    #[test]
    fn test_explicit_close_and_rpc_get_state_request() {
        let t0 = Instant::now();
        let mut mgr = RichPreviewManager::with_idle_ttl(Duration::from_secs(60));
        mgr.navigate_anchor("#sec-alpha");
        let id = mgr.track_window_at(sim_win("state-doc", 20, t0), LuminaThemeId::KyotoEditorial, t0);
        let ch = mgr.rpc_channel(id).unwrap();
        let _ = ch.guest_drain_outbound();

        ch.guest_push_inbound_at(
            r#"{"jsonrpc":"2.0","id":99,"method":"prism.getState","params":null}"#,
            t0 + Duration::from_secs(2),
        )
        .unwrap();
        let _ = mgr.poll_inbound_events_at(t0 + Duration::from_secs(2));
        let replies = ch.guest_drain_outbound();
        assert_eq!(replies.len(), 1);
        assert!(replies[0].contains("kyoto-editorial") && replies[0].contains("sec-alpha"));

        assert!(mgr.close_window_at(id, t0 + Duration::from_secs(3)));
        assert!(!mgr.close_window_at(id, t0 + Duration::from_secs(4)));
        let m = mgr.reaper_metrics_at(t0 + Duration::from_secs(4));
        assert_eq!(m.state, ReaperState::PureGpuZeroResident);
        assert_eq!(m.last_reap_status.unwrap().reason, ReapReason::ExplicitClose);
    }
}
