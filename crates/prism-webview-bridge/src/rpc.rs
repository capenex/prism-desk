//! 主引擎 <-> 独立富文档窗口强类型双向 JSON-RPC 通道与前端 `window.PrismBridge` 脚本

use crate::json_lite::{encode_json, CodecError, JsonValue};
use crate::rpc_codec::{RpcError, RpcFrame, RpcId, RpcNotification, RpcRequest, RpcResponse};
pub use crate::rpc_pending::{PendingRpcTable, ResolveOutcome, TimedOutRpc};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub const DEFAULT_CHANNEL_CAPACITY: usize = 512;

/// 可注入逃生窗 HTML 的前端桥接脚本（对接 WebView2 `chrome.webview.postMessage`，无宿主时回退本地队列/回调）
pub const PRISM_BRIDGE_JS_SNIPPET: &str = r#"<script id="prism-bridge-runtime">
(function () {
  if (window.PrismBridge) return;
  var nextId = 1, pending = Object.create(null), reqHandlers = [], noteHandlers = [], outbox = [];
  function postRaw(line) {
    if (window.chrome && window.chrome.webview && typeof window.chrome.webview.postMessage === "function") {
      window.chrome.webview.postMessage(line);
    } else if (typeof window.__prismHostCallback === "function") {
      window.__prismHostCallback(line);
    } else {
      outbox.push(line);
    }
  }
  function handleBuiltin(method, params) {
    if (method === "prism.syncTheme" && params && params.theme) {
      document.documentElement.setAttribute("data-theme", params.theme);
    } else if (method === "prism.navigateSection" && params && params.anchor) {
      var el = document.getElementById(params.anchor);
      if (el && el.scrollIntoView) el.scrollIntoView({ behavior: "smooth" });
    } else if (method === "prism.closeWindow") {
      window.close();
    }
  }
  function receiveRaw(raw) {
    var msg = typeof raw === "string" ? JSON.parse(raw) : raw;
    if (!msg || typeof msg !== "object") return;
    if (typeof msg.method === "string") {
      if (msg.id !== undefined && msg.id !== null) {
        for (var i = 0; i < reqHandlers.length; i++) reqHandlers[i](msg);
      } else {
        handleBuiltin(msg.method, msg.params);
        for (var j = 0; j < noteHandlers.length; j++) noteHandlers[j](msg);
      }
    } else if (msg.id !== undefined && pending[msg.id]) {
      var entry = pending[msg.id];
      delete pending[msg.id];
      clearTimeout(entry.timer);
      if (msg.error) entry.reject(msg.error); else entry.resolve(msg.result);
    }
  }
  if (window.chrome && window.chrome.webview && window.chrome.webview.addEventListener) {
    window.chrome.webview.addEventListener("message", function (ev) {
      try { receiveRaw(ev.data); } catch (_) {}
    });
  }
  window.PrismBridge = {
    call: function (method, params, timeoutMs) {
      var id = nextId++, ttl = timeoutMs || 5000;
      return new Promise(function (resolve, reject) {
        var timer = setTimeout(function () {
          delete pending[id];
          reject({ code: -32000, message: "RPC timeout: " + method });
        }, ttl);
        pending[id] = { resolve: resolve, reject: reject, timer: timer };
        postRaw(JSON.stringify({ jsonrpc: "2.0", id: id, method: method, params: params === undefined ? null : params }));
      });
    },
    notify: function (method, params) {
      postRaw(JSON.stringify({ jsonrpc: "2.0", method: method, params: params === undefined ? null : params }));
    },
    reply: function (id, result, error) {
      var frame = error ? { jsonrpc: "2.0", id: id, error: error } : { jsonrpc: "2.0", id: id, result: result === undefined ? null : result };
      postRaw(JSON.stringify(frame));
    },
    onRequest: function (fn) { reqHandlers.push(fn); },
    onNotification: function (fn) { noteHandlers.push(fn); },
    drainOutbox: function () { return outbox.splice(0, outbox.length); },
    _receiveRaw: receiveRaw
  };
})();
</script>"#;

pub fn inject_bridge_script_into_html(html: &str) -> String {
    if html.contains("window.PrismBridge") || html.contains("prism-bridge-runtime") {
        return html.to_string();
    }
    if let Some(idx) = html.rfind("</body>") {
        let mut out = String::with_capacity(html.len() + PRISM_BRIDGE_JS_SNIPPET.len() + 2);
        out.push_str(&html[..idx]);
        out.push_str(PRISM_BRIDGE_JS_SNIPPET);
        out.push('\n');
        out.push_str(&html[idx..]);
        out
    } else {
        format!("{html}\n{PRISM_BRIDGE_JS_SNIPPET}")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RichWindowRpcMessage {
    SyncTheme { theme_slug: String },
    NavigateSection { anchor: String },
    CloseWindow,
}

impl RichWindowRpcMessage {
    pub fn to_json_line(&self) -> String {
        let obj = match self {
            Self::SyncTheme { theme_slug } => JsonValue::object([
                ("type", JsonValue::Str("sync_theme".to_string())),
                ("theme", JsonValue::Str(theme_slug.clone())),
            ]),
            Self::NavigateSection { anchor } => JsonValue::object([
                ("type", JsonValue::Str("navigate".to_string())),
                ("anchor", JsonValue::Str(anchor.clone())),
            ]),
            Self::CloseWindow => JsonValue::object([("type", JsonValue::Str("close".to_string()))]),
        };
        encode_json(&obj)
    }

    pub fn to_rpc_notification(&self) -> RpcNotification {
        match self {
            Self::SyncTheme { theme_slug } => RpcNotification::new(
                "prism.syncTheme",
                JsonValue::object([("theme", JsonValue::Str(theme_slug.clone()))]),
            ),
            Self::NavigateSection { anchor } => RpcNotification::new(
                "prism.navigateSection",
                JsonValue::object([("anchor", JsonValue::Str(anchor.clone()))]),
            ),
            Self::CloseWindow => RpcNotification::new("prism.closeWindow", JsonValue::Null),
        }
    }

    pub fn from_rpc_notification(note: &RpcNotification) -> Option<Self> {
        match note.method.as_str() {
            "prism.syncTheme" => note
                .params
                .get("theme")
                .and_then(JsonValue::as_str)
                .map(|s| Self::SyncTheme { theme_slug: s.to_string() }),
            "prism.navigateSection" => note
                .params
                .get("anchor")
                .and_then(JsonValue::as_str)
                .map(|s| Self::NavigateSection { anchor: s.to_string() }),
            "prism.closeWindow" => Some(Self::CloseWindow),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BridgeRpcError {
    ChannelClosed,
    QueueFull,
    Codec(CodecError),
}

#[derive(Debug, Clone, PartialEq)]
pub enum HostRpcEvent {
    Request(RpcRequest),
    Notification(RpcNotification),
    ResponseMatched {
        method: String,
        elapsed: Duration,
        response: RpcResponse,
    },
    UnmatchedResponse(RpcResponse),
    MalformedWire {
        raw: String,
        error: CodecError,
    },
}

struct BridgeInner {
    host_to_guest: VecDeque<String>,
    guest_to_host: VecDeque<String>,
    pending: PendingRpcTable,
    capacity: usize,
    last_activity: Instant,
    malformed_count: u64,
}

#[derive(Clone)]
pub struct BridgeRpcChannel {
    closed: Arc<AtomicBool>,
    inner: Arc<Mutex<BridgeInner>>,
}

impl Default for BridgeRpcChannel {
    fn default() -> Self {
        Self::new()
    }
}

impl BridgeRpcChannel {
    pub fn new() -> Self {
        Self::with_capacity_at(DEFAULT_CHANNEL_CAPACITY, Instant::now())
    }

    pub fn with_capacity_at(capacity: usize, now: Instant) -> Self {
        Self {
            closed: Arc::new(AtomicBool::new(false)),
            inner: Arc::new(Mutex::new(BridgeInner {
                host_to_guest: VecDeque::new(),
                guest_to_host: VecDeque::new(),
                pending: PendingRpcTable::new(),
                capacity: capacity.max(8),
                last_activity: now,
                malformed_count: 0,
            })),
        }
    }

    fn lock_state(&self) -> MutexGuard<'_, BridgeInner> {
        match self.inner.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::Acquire)
    }

    pub fn close(&self) {
        self.closed.store(true, Ordering::Release);
        let mut st = self.lock_state();
        st.host_to_guest.clear();
        st.guest_to_host.clear();
    }

    pub fn last_activity_at(&self) -> Instant {
        self.lock_state().last_activity
    }

    pub fn pending_count(&self) -> usize {
        self.lock_state().pending.pending_count()
    }

    pub fn malformed_count(&self) -> u64 {
        self.lock_state().malformed_count
    }

    pub fn host_call(
        &self,
        method: &str,
        params: JsonValue,
        timeout: Duration,
    ) -> Result<RpcId, BridgeRpcError> {
        self.host_call_at(method, params, timeout, Instant::now())
    }

    pub fn host_call_at(
        &self,
        method: &str,
        params: JsonValue,
        timeout: Duration,
        now: Instant,
    ) -> Result<RpcId, BridgeRpcError> {
        if self.is_closed() {
            return Err(BridgeRpcError::ChannelClosed);
        }
        let mut st = self.lock_state();
        if st.host_to_guest.len() >= st.capacity {
            return Err(BridgeRpcError::QueueFull);
        }
        let req = st.pending.issue_request_at(method, params, timeout, now);
        let id = req.id.clone();
        st.host_to_guest.push_back(RpcFrame::Request(req).to_json_line());
        st.last_activity = now;
        Ok(id)
    }

    pub fn host_notify(&self, method: &str, params: JsonValue) -> Result<(), BridgeRpcError> {
        self.host_send_frame(&RpcFrame::Notification(RpcNotification::new(method, params)))
    }

    pub fn host_send_message(&self, msg: &RichWindowRpcMessage) -> Result<(), BridgeRpcError> {
        self.host_send_frame(&RpcFrame::Notification(msg.to_rpc_notification()))
    }

    pub fn host_reply(
        &self,
        id: RpcId,
        outcome: Result<JsonValue, RpcError>,
    ) -> Result<(), BridgeRpcError> {
        let resp = match outcome {
            Ok(val) => RpcResponse::success(id, val),
            Err(err) => RpcResponse::error(id, err),
        };
        self.host_send_frame(&RpcFrame::Response(resp))
    }

    pub fn host_send_frame(&self, frame: &RpcFrame) -> Result<(), BridgeRpcError> {
        if self.is_closed() {
            return Err(BridgeRpcError::ChannelClosed);
        }
        let mut st = self.lock_state();
        if st.host_to_guest.len() >= st.capacity {
            return Err(BridgeRpcError::QueueFull);
        }
        st.host_to_guest.push_back(frame.to_json_line());
        st.last_activity = Instant::now();
        Ok(())
    }

    pub fn host_poll_events(&self) -> Vec<HostRpcEvent> {
        self.host_poll_events_at(Instant::now())
    }

    pub fn host_poll_events_at(&self, now: Instant) -> Vec<HostRpcEvent> {
        let mut st = self.lock_state();
        let mut events = Vec::with_capacity(st.guest_to_host.len());
        while let Some(raw) = st.guest_to_host.pop_front() {
            match RpcFrame::from_json_str(&raw) {
                Ok(RpcFrame::Request(req)) => events.push(HostRpcEvent::Request(req)),
                Ok(RpcFrame::Notification(note)) => events.push(HostRpcEvent::Notification(note)),
                Ok(RpcFrame::Response(resp)) => match st.pending.resolve_at(resp, now) {
                    ResolveOutcome::Matched { method, elapsed, response } => {
                        events.push(HostRpcEvent::ResponseMatched { method, elapsed, response })
                    }
                    ResolveOutcome::Unmatched(r) => events.push(HostRpcEvent::UnmatchedResponse(r)),
                },
                Err(error) => {
                    st.malformed_count = st.malformed_count.saturating_add(1);
                    events.push(HostRpcEvent::MalformedWire { raw, error });
                }
            }
        }
        events
    }

    pub fn host_sweep_timeouts(&self) -> Vec<TimedOutRpc> {
        self.host_sweep_timeouts_at(Instant::now())
    }

    pub fn host_sweep_timeouts_at(&self, now: Instant) -> Vec<TimedOutRpc> {
        self.lock_state().pending.sweep_timeouts_at(now)
    }

    pub fn guest_drain_outbound(&self) -> Vec<String> {
        self.lock_state().host_to_guest.drain(..).collect()
    }

    pub fn guest_push_inbound(&self, raw_json_line: impl Into<String>) -> Result<(), BridgeRpcError> {
        self.guest_push_inbound_at(raw_json_line, Instant::now())
    }

    pub fn guest_push_inbound_at(
        &self,
        raw_json_line: impl Into<String>,
        now: Instant,
    ) -> Result<(), BridgeRpcError> {
        if self.is_closed() {
            return Err(BridgeRpcError::ChannelClosed);
        }
        let mut st = self.lock_state();
        if st.guest_to_host.len() >= st.capacity {
            return Err(BridgeRpcError::QueueFull);
        }
        st.guest_to_host.push_back(raw_json_line.into());
        st.last_activity = now;
        Ok(())
    }

    pub fn guest_send_frame(&self, frame: &RpcFrame) -> Result<(), BridgeRpcError> {
        self.guest_push_inbound(frame.to_json_line())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channel_routes_out_of_order_responses_and_isolates_malformed_frames() {
        let t0 = Instant::now();
        let ch = BridgeRpcChannel::with_capacity_at(16, t0);
        let id1 = ch.host_call_at("doc.first", JsonValue::Null, Duration::from_millis(200), t0);
        let id2 = ch.host_call_at("doc.second", JsonValue::Null, Duration::from_millis(800), t0);
        let id3 = ch.host_call_at("doc.third", JsonValue::Null, Duration::from_millis(800), t0);
        let id1 = id1.unwrap_or(RpcId::Num(0));
        let id2 = id2.unwrap_or(RpcId::Num(0));
        let id3 = id3.unwrap_or(RpcId::Num(0));

        let expired = ch.host_sweep_timeouts_at(t0 + Duration::from_millis(250));
        assert_eq!(expired.len(), 1);
        assert_eq!(expired[0].id, id1);

        let _ = ch.guest_send_frame(&RpcFrame::Response(RpcResponse::success(
            id3.clone(),
            JsonValue::Str("三号完成".to_string()),
        )));
        let _ = ch.guest_push_inbound("{broken_json_wire");
        let _ = ch.guest_send_frame(&RpcFrame::Response(RpcResponse::success(id1.clone(), JsonValue::Null)));
        let _ = ch.guest_send_frame(&RpcFrame::Response(RpcResponse::success(
            id2.clone(),
            JsonValue::Str("二号完成".to_string()),
        )));

        let events = ch.host_poll_events_at(t0 + Duration::from_millis(300));
        assert_eq!(events.len(), 4);
        assert!(matches!(&events[0], HostRpcEvent::ResponseMatched { method, response, .. }
            if method == "doc.third" && response.id == id3));
        assert!(matches!(&events[1], HostRpcEvent::MalformedWire { .. }));
        assert!(matches!(&events[2], HostRpcEvent::UnmatchedResponse(r) if r.id == id1));
        assert!(matches!(&events[3], HostRpcEvent::ResponseMatched { method, response, .. }
            if method == "doc.second" && response.id == id2));
        assert_eq!(ch.malformed_count(), 1);
    }

    #[test]
    fn multithreaded_roundtrip_and_idempotent_html_injection() {
        let ch = BridgeRpcChannel::new();
        let req_id = ch
            .host_call("doc.ping", JsonValue::Str("你好".to_string()), Duration::from_secs(2))
            .unwrap_or(RpcId::Num(1));

        let guest = ch.clone();
        let handle = std::thread::spawn(move || {
            for raw in guest.guest_drain_outbound() {
                if let Ok(RpcFrame::Request(req)) = RpcFrame::from_json_str(&raw) {
                    let _ = guest.guest_send_frame(&RpcFrame::Response(RpcResponse::success(
                        req.id,
                        JsonValue::Str("pong-🚀".to_string()),
                    )));
                }
            }
            let _ = guest.guest_send_frame(&RpcFrame::Notification(
                RichWindowRpcMessage::SyncTheme {
                    theme_slug: "ink-night".to_string(),
                }
                .to_rpc_notification(),
            ));
        });
        let _ = handle.join();

        let events = ch.host_poll_events();
        assert!(events.iter().any(|e| matches!(e, HostRpcEvent::ResponseMatched { response, .. }
            if response.id == req_id && response.result == Some(JsonValue::Str("pong-🚀".to_string())))));
        assert!(events.iter().any(|e| matches!(e, HostRpcEvent::Notification(n)
            if RichWindowRpcMessage::from_rpc_notification(n)
                == Some(RichWindowRpcMessage::SyncTheme { theme_slug: "ink-night".to_string() }))));

        let html = "<!DOCTYPE html><html><body><p>Hello</p></body></html>";
        let injected = inject_bridge_script_into_html(html);
        assert!(injected.contains("window.PrismBridge"));
        assert_eq!(inject_bridge_script_into_html(&injected), injected);
    }

    #[test]
    fn guest_to_host_request_reply_and_channel_backpressure() {
        let ch = BridgeRpcChannel::with_capacity_at(8, Instant::now());
        // Guest initiates request -> Host polls and replies -> Guest drains response
        let guest_req = RpcFrame::Request(RpcRequest::new(
            RpcId::Str("guest-42".to_string()),
            "host.copyText",
            JsonValue::object([("text", JsonValue::Str("剪贴板内容 ✨".to_string()))]),
        ));
        assert!(ch.guest_send_frame(&guest_req).is_ok());

        let events = ch.host_poll_events();
        assert_eq!(events.len(), 1);
        if let HostRpcEvent::Request(req) = &events[0] {
            assert_eq!(req.method, "host.copyText");
            assert!(ch.host_reply(req.id.clone(), Ok(JsonValue::Bool(true))).is_ok());
        } else {
            panic!("expected HostRpcEvent::Request");
        }

        let guest_out = ch.guest_drain_outbound();
        assert_eq!(guest_out.len(), 1);
        assert_eq!(
            RpcFrame::from_json_str(&guest_out[0]),
            Ok(RpcFrame::Response(RpcResponse::success(
                RpcId::Str("guest-42".to_string()),
                JsonValue::Bool(true),
            )))
        );

        // Queue capacity backpressure & close semantics
        for _ in 0..8 {
            assert!(ch.host_notify("noop", JsonValue::Null).is_ok());
        }
        assert_eq!(ch.host_notify("overflow", JsonValue::Null), Err(BridgeRpcError::QueueFull));
        ch.close();
        assert!(ch.is_closed());
        assert_eq!(ch.host_notify("after_close", JsonValue::Null), Err(BridgeRpcError::ChannelClosed));
    }
}
