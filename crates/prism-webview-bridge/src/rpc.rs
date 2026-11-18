//! 主引擎与独立富排版窗口之间的强类型消息信封（RPC 契约）

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RichWindowRpcMessage {
    SyncTheme { theme_slug: String },
    NavigateSection { anchor: String },
    CloseWindow,
}

impl RichWindowRpcMessage {
    pub fn to_json_line(&self) -> String {
        match self {
            Self::SyncTheme { theme_slug } => {
                format!("{{\"type\":\"sync_theme\",\"theme\":\"{}\"}}", theme_slug)
            }
            Self::NavigateSection { anchor } => {
                format!("{{\"type\":\"navigate\",\"anchor\":\"{}\"}}", anchor)
            }
            Self::CloseWindow => "{\"type\":\"close\"}".to_string(),
        }
    }
}
