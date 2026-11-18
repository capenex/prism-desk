//! 强类型 JSON-RPC 2.0 帧编解码契约（基于 `json_lite`，零外部依赖、零窗口反向耦合）

use crate::json_lite::{encode_json, parse_json, CodecError, JsonValue};

pub const JSONRPC_VERSION: &str = "2.0";

pub const RPC_ERR_PARSE: i32 = -32700;
pub const RPC_ERR_INVALID_REQUEST: i32 = -32600;
pub const RPC_ERR_METHOD_NOT_FOUND: i32 = -32601;
pub const RPC_ERR_INVALID_PARAMS: i32 = -32602;
pub const RPC_ERR_INTERNAL: i32 = -32603;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum RpcId {
    Num(u64),
    Str(String),
}

impl RpcId {
    pub fn to_json_value(&self) -> JsonValue {
        match self {
            Self::Num(n) => {
                if *n <= i64::MAX as u64 {
                    JsonValue::Int(*n as i64)
                } else {
                    JsonValue::Str(n.to_string())
                }
            }
            Self::Str(s) => JsonValue::Str(s.clone()),
        }
    }

    pub fn from_json_value(val: &JsonValue) -> Result<Self, CodecError> {
        match val {
            JsonValue::Int(n) if *n >= 0 => Ok(Self::Num(*n as u64)),
            JsonValue::Str(s) if !s.is_empty() => Ok(Self::Str(s.clone())),
            _ => Err(CodecError::new(
                0,
                "Invalid RPC id: expected non-negative int or non-empty string",
            )),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct RpcError {
    pub code: i32,
    pub message: String,
    pub data: Option<JsonValue>,
}

impl RpcError {
    pub fn new(code: i32, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            data: None,
        }
    }

    pub fn with_data(mut self, data: JsonValue) -> Self {
        self.data = Some(data);
        self
    }

    pub fn parse_error(msg: impl Into<String>) -> Self {
        Self::new(RPC_ERR_PARSE, msg)
    }

    pub fn invalid_request(msg: impl Into<String>) -> Self {
        Self::new(RPC_ERR_INVALID_REQUEST, msg)
    }

    pub fn method_not_found(method: &str) -> Self {
        Self::new(RPC_ERR_METHOD_NOT_FOUND, format!("Method not found: {method}"))
    }

    pub fn invalid_params(msg: impl Into<String>) -> Self {
        Self::new(RPC_ERR_INVALID_PARAMS, msg)
    }

    pub fn internal_error(msg: impl Into<String>) -> Self {
        Self::new(RPC_ERR_INTERNAL, msg)
    }

    pub fn to_json_value(&self) -> JsonValue {
        let mut fields = vec![
            ("code".to_string(), JsonValue::Int(i64::from(self.code))),
            ("message".to_string(), JsonValue::Str(self.message.clone())),
        ];
        if let Some(data) = &self.data {
            fields.push(("data".to_string(), data.clone()));
        }
        JsonValue::Object(fields)
    }

    pub fn from_json_value(val: &JsonValue) -> Result<Self, CodecError> {
        let code_i64 = val
            .get("code")
            .and_then(JsonValue::as_i64)
            .ok_or_else(|| CodecError::new(0, "RPC error missing integer 'code'"))?;
        let code = i32::try_from(code_i64)
            .map_err(|_| CodecError::new(0, "RPC error 'code' out of i32 range"))?;
        let message = val
            .get("message")
            .and_then(JsonValue::as_str)
            .ok_or_else(|| CodecError::new(0, "RPC error missing string 'message'"))?
            .to_string();
        let data = val.get("data").cloned();
        Ok(Self { code, message, data })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct RpcRequest {
    pub id: RpcId,
    pub method: String,
    pub params: JsonValue,
}

impl RpcRequest {
    pub fn new(id: RpcId, method: impl Into<String>, params: JsonValue) -> Self {
        Self {
            id,
            method: method.into(),
            params,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct RpcResponse {
    pub id: RpcId,
    pub result: Option<JsonValue>,
    pub error: Option<RpcError>,
}

impl RpcResponse {
    pub fn success(id: RpcId, result: JsonValue) -> Self {
        Self {
            id,
            result: Some(result),
            error: None,
        }
    }

    pub fn error(id: RpcId, error: RpcError) -> Self {
        Self {
            id,
            result: None,
            error: Some(error),
        }
    }

    pub fn is_ok(&self) -> bool {
        self.error.is_none()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct RpcNotification {
    pub method: String,
    pub params: JsonValue,
}

impl RpcNotification {
    pub fn new(method: impl Into<String>, params: JsonValue) -> Self {
        Self {
            method: method.into(),
            params,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum RpcFrame {
    Request(RpcRequest),
    Response(RpcResponse),
    Notification(RpcNotification),
}

impl RpcFrame {
    pub fn to_json_line(&self) -> String {
        let obj = match self {
            Self::Request(req) => JsonValue::object([
                ("jsonrpc", JsonValue::Str(JSONRPC_VERSION.to_string())),
                ("id", req.id.to_json_value()),
                ("method", JsonValue::Str(req.method.clone())),
                ("params", req.params.clone()),
            ]),
            Self::Notification(note) => JsonValue::object([
                ("jsonrpc", JsonValue::Str(JSONRPC_VERSION.to_string())),
                ("method", JsonValue::Str(note.method.clone())),
                ("params", note.params.clone()),
            ]),
            Self::Response(resp) => {
                let mut fields = vec![
                    ("jsonrpc".to_string(), JsonValue::Str(JSONRPC_VERSION.to_string())),
                    ("id".to_string(), resp.id.to_json_value()),
                ];
                if let Some(err) = &resp.error {
                    fields.push(("error".to_string(), err.to_json_value()));
                } else {
                    fields.push((
                        "result".to_string(),
                        resp.result.clone().unwrap_or(JsonValue::Null),
                    ));
                }
                JsonValue::Object(fields)
            }
        };
        encode_json(&obj)
    }

    pub fn from_json_str(raw: &str) -> Result<Self, CodecError> {
        let root = parse_json(raw)?;
        if !matches!(root, JsonValue::Object(_)) {
            return Err(CodecError::new(0, "RPC frame root must be a JSON object"));
        }
        if let Some(ver) = root.get("jsonrpc") {
            if ver.as_str() != Some(JSONRPC_VERSION) {
                return Err(CodecError::new(0, "Unsupported jsonrpc version"));
            }
        }
        if let Some(method_val) = root.get("method") {
            let method = method_val
                .as_str()
                .filter(|s| !s.is_empty())
                .ok_or_else(|| CodecError::new(0, "RPC 'method' must be a non-empty string"))?
                .to_string();
            let params = root.get("params").cloned().unwrap_or(JsonValue::Null);
            return match root.get("id") {
                Some(id_val) if !matches!(id_val, JsonValue::Null) => {
                    let id = RpcId::from_json_value(id_val)?;
                    Ok(Self::Request(RpcRequest { id, method, params }))
                }
                None => Ok(Self::Notification(RpcNotification { method, params })),
                Some(_) => Err(CodecError::new(0, "RPC request 'id' must not be null")),
            };
        }
        let id_val = root
            .get("id")
            .ok_or_else(|| CodecError::new(0, "RPC frame missing 'method' and 'id'"))?;
        let id = RpcId::from_json_value(id_val)?;
        let has_error = root.get("error").is_some_and(|v| !matches!(v, JsonValue::Null));
        if has_error {
            let err_val = root.get("error").unwrap_or(&JsonValue::Null);
            let error = RpcError::from_json_value(err_val)?;
            Ok(Self::Response(RpcResponse::error(id, error)))
        } else if let Some(res) = root.get("result") {
            Ok(Self::Response(RpcResponse::success(id, res.clone())))
        } else {
            Err(CodecError::new(0, "RPC response must contain 'result' or 'error'"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rpc_request_response_notification_roundtrip() {
        let req = RpcFrame::Request(RpcRequest::new(
            RpcId::Num(7),
            "doc.queryHeading",
            JsonValue::object([("anchor", JsonValue::Str("章节-2 🚀".to_string()))]),
        ));
        let wire_req = req.to_json_line();
        assert_eq!(RpcFrame::from_json_str(&wire_req), Ok(req));

        let resp_ok = RpcFrame::Response(RpcResponse::success(
            RpcId::Str("req-alpha".to_string()),
            JsonValue::object([("found", JsonValue::Bool(true))]),
        ));
        assert_eq!(RpcFrame::from_json_str(&resp_ok.to_json_line()), Ok(resp_ok));

        let resp_err = RpcFrame::Response(RpcResponse::error(
            RpcId::Num(99),
            RpcError::method_not_found("unknown.op").with_data(JsonValue::Str("detail".to_string())),
        ));
        assert_eq!(RpcFrame::from_json_str(&resp_err.to_json_line()), Ok(resp_err));

        let note = RpcFrame::Notification(RpcNotification::new(
            "prism.syncTheme",
            JsonValue::object([("theme", JsonValue::Str("ink-night".to_string()))]),
        ));
        assert_eq!(RpcFrame::from_json_str(&note.to_json_line()), Ok(note));
    }

    #[test]
    fn reject_invalid_rpc_envelopes_without_panic() {
        let invalid_frames = [
            "[]",
            "42",
            r#"{"jsonrpc":"1.0","method":"ping"}"#,
            r#"{"jsonrpc":"2.0","method":""}"#,
            r#"{"jsonrpc":"2.0","id":null,"method":"ping"}"#,
            r#"{"jsonrpc":"2.0","id":-5,"method":"ping"}"#,
            r#"{"jsonrpc":"2.0","id":1}"#,
            r#"{"jsonrpc":"2.0","id":1,"error":{"code":"bad","message":"x"}}"#,
        ];
        for raw in invalid_frames {
            assert!(RpcFrame::from_json_str(raw).is_err(), "should reject: {raw}");
        }
    }
}
