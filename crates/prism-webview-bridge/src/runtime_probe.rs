//! 静默检测系统 WebView2 Runtime 与宿主浏览器路径

use prism_platform_win32::{probe_webview2_runtime, WebView2RuntimeInfo};

pub const WEBVIEW2_BOOTSTRAPPER_URL: &str = "https://go.microsoft.com/fwlink/p/?LinkId=2124703";

#[derive(Debug, Clone)]
pub enum RuntimeStatus {
    Available(WebView2RuntimeInfo),
    Missing { bootstrapper_url: &'static str },
}

impl RuntimeStatus {
    pub fn probe() -> Self {
        match probe_webview2_runtime() {
            Some(info) => Self::Available(info),
            None => Self::Missing {
                bootstrapper_url: WEBVIEW2_BOOTSTRAPPER_URL,
            },
        }
    }

    pub fn summary_label(&self) -> String {
        match self {
            Self::Available(info) => format!("WebView2 {}", info.version),
            Self::Missing { .. } => "WebView2 Missing (Bootstrapper Ready)".to_string(),
        }
    }
}
