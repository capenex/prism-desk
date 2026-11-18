//! RPC 请求挂起表：按 `RpcId` 精确配对乱序响应并支持确定性超时清理

use crate::json_lite::JsonValue;
use crate::rpc_codec::{RpcId, RpcRequest, RpcResponse};
use std::collections::HashMap;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimedOutRpc {
    pub id: RpcId,
    pub method: String,
    pub timeout: Duration,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ResolveOutcome {
    Matched {
        method: String,
        elapsed: Duration,
        response: RpcResponse,
    },
    Unmatched(RpcResponse),
}

#[derive(Debug, Clone)]
struct PendingEntry {
    method: String,
    sent_at: Instant,
    timeout: Duration,
}

#[derive(Debug, Default)]
pub struct PendingRpcTable {
    next_id: u64,
    entries: HashMap<RpcId, PendingEntry>,
}

impl PendingRpcTable {
    pub fn new() -> Self {
        Self {
            next_id: 1,
            entries: HashMap::new(),
        }
    }

    pub fn pending_count(&self) -> usize {
        self.entries.len()
    }

    pub fn contains(&self, id: &RpcId) -> bool {
        self.entries.contains_key(id)
    }

    pub fn issue_request(
        &mut self,
        method: impl Into<String>,
        params: JsonValue,
        timeout: Duration,
    ) -> RpcRequest {
        self.issue_request_at(method, params, timeout, Instant::now())
    }

    pub fn issue_request_at(
        &mut self,
        method: impl Into<String>,
        params: JsonValue,
        timeout: Duration,
        now: Instant,
    ) -> RpcRequest {
        if self.next_id == 0 {
            self.next_id = 1;
        }
        let id = RpcId::Num(self.next_id);
        self.next_id = self.next_id.wrapping_add(1).max(1);
        let method_str = method.into();
        self.entries.insert(
            id.clone(),
            PendingEntry {
                method: method_str.clone(),
                sent_at: now,
                timeout,
            },
        );
        RpcRequest::new(id, method_str, params)
    }

    pub fn resolve(&mut self, response: RpcResponse) -> ResolveOutcome {
        self.resolve_at(response, Instant::now())
    }

    pub fn resolve_at(&mut self, response: RpcResponse, now: Instant) -> ResolveOutcome {
        match self.entries.remove(&response.id) {
            Some(entry) => ResolveOutcome::Matched {
                method: entry.method,
                elapsed: now.saturating_duration_since(entry.sent_at),
                response,
            },
            None => ResolveOutcome::Unmatched(response),
        }
    }

    pub fn sweep_timeouts(&mut self) -> Vec<TimedOutRpc> {
        self.sweep_timeouts_at(Instant::now())
    }

    pub fn sweep_timeouts_at(&mut self, now: Instant) -> Vec<TimedOutRpc> {
        let expired_ids: Vec<RpcId> = self
            .entries
            .iter()
            .filter_map(|(id, entry)| {
                if now.saturating_duration_since(entry.sent_at) >= entry.timeout {
                    Some(id.clone())
                } else {
                    None
                }
            })
            .collect();

        let mut timed_out = Vec::with_capacity(expired_ids.len());
        for id in expired_ids {
            if let Some(entry) = self.entries.remove(&id) {
                timed_out.push(TimedOutRpc {
                    id,
                    method: entry.method,
                    timeout: entry.timeout,
                });
            }
        }
        timed_out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn correlate_out_of_order_and_expire_stale_requests() {
        let t0 = Instant::now();
        let mut table = PendingRpcTable::new();
        let r1 = table.issue_request_at("op.fast", JsonValue::Null, Duration::from_millis(100), t0);
        let r2 = table.issue_request_at("op.mid", JsonValue::Null, Duration::from_millis(500), t0);
        let r3 = table.issue_request_at("op.slow", JsonValue::Null, Duration::from_millis(500), t0);
        assert_eq!(table.pending_count(), 3);

        // r3 arrives first (out-of-order)
        let out3 = table.resolve_at(
            RpcResponse::success(r3.id.clone(), JsonValue::Bool(true)),
            t0 + Duration::from_millis(40),
        );
        assert!(matches!(out3, ResolveOutcome::Matched { ref method, .. } if method == "op.slow"));
        assert!(!table.contains(&r3.id));

        // Sweep at 150ms expires r1 only
        let timed_out = table.sweep_timeouts_at(t0 + Duration::from_millis(150));
        assert_eq!(timed_out.len(), 1);
        assert_eq!(timed_out[0].id, r1.id);
        assert_eq!(table.pending_count(), 1);

        // Late r1 response is unmatched, r2 still matches
        let late1 = table.resolve_at(
            RpcResponse::success(r1.id, JsonValue::Null),
            t0 + Duration::from_millis(160),
        );
        assert!(matches!(late1, ResolveOutcome::Unmatched(_)));

        let out2 = table.resolve_at(
            RpcResponse::success(r2.id, JsonValue::Int(7)),
            t0 + Duration::from_millis(200),
        );
        assert!(matches!(out2, ResolveOutcome::Matched { ref method, .. } if method == "op.mid"));
        assert_eq!(table.pending_count(), 0);
    }
}
