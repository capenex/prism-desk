//! Track B leaf: Ephemeral WebView2 detached rich-window manager & RPC sync bridge.

use crate::contract::{LuminaThemeId, RichSessionSnapshot};
use prism_webview_bridge::{
    open_detached_rich_window, EphemeralWindowReaper, RichContentSource, RichWindowRpcMessage,
    RuntimeStatus, DEFAULT_IDLE_TTL,
};
use std::time::Instant;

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
        let webview_available = matches!(RuntimeStatus::probe(), RuntimeStatus::Available(_));
        Self {
            reaper: EphemeralWindowReaper::with_idle_ttl(DEFAULT_IDLE_TTL),
            tracked_ids: Vec::new(),
            webview_available,
            last_sync_theme: LuminaThemeId::InkNight.slug().to_string(),
            last_anchor: None,
        }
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
        let id = win.id;
        self.last_sync_theme = theme_id.slug().to_string();
        self.reaper.track(win);
        self.tracked_ids.push(id);
        Ok(id)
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
        self.last_anchor = Some(anchor.to_string());
        let msg = RichWindowRpcMessage::NavigateSection {
            anchor: anchor.to_string(),
        };
        self.broadcast(&msg);
    }

    fn broadcast(&self, msg: &RichWindowRpcMessage) {
        for &id in &self.tracked_ids {
            if let Some(ch) = self.reaper.find_rpc_channel(id) {
                let _ = ch.host_send_message(msg);
            }
        }
    }

    pub fn tick_reap(&mut self) -> usize {
        let reaped = self.reaper.poll_cleanup_at(Instant::now());
        if reaped > 0 {
            self.tracked_ids
                .retain(|id| self.reaper.find_rpc_channel(*id).is_some());
        }
        reaped
    }

    pub fn reap_all(&mut self) -> usize {
        let before = self.reaper.active_count();
        self.reaper.reap_all();
        self.tracked_ids.clear();
        before
    }

    pub fn snapshot(&self) -> RichSessionSnapshot {
        let metrics = self.reaper.snapshot_metrics();
        RichSessionSnapshot {
            active_window_count: metrics.active_window_count,
            reaper_badge: metrics.summary_badge(),
            last_sync_theme: self.last_sync_theme.clone(),
            last_anchor: self.last_anchor.clone(),
            webview_available: self.webview_available,
        }
    }
}
