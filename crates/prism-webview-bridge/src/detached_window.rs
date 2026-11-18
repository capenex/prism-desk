//! 独立顶层富内容逃生舱窗口拉起器（铁律 2 & 铁律 3：严禁同窗子 HWND 镶嵌，主核 0 WebView 内存）

use crate::rpc::{inject_bridge_script_into_html, BridgeRpcChannel, RichWindowRpcMessage};
use crate::runtime_probe::RuntimeStatus;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

static SESSION_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone)]
pub enum RichContentSource<'a> {
    /// 优先读取磁盘上的本地 HTML 文件；若该路径不存在则回退至编译期内嵌 HTML 资产
    FileOrEmbedded {
        preferred_path: &'a Path,
        embedded_html: &'a str,
    },
    InlineHtml(&'a str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WindowLifeline {
    ChildProcess,
    UnmonitoredFallback,
    Simulated { alive: bool },
}

pub struct DetachedRichWindow {
    pub id: u64,
    pub title: String,
    pub child: Option<Child>,
    pub temp_dir: PathBuf,
    pub spawned_at: Instant,
    pub last_active_at: Instant,
    pub rpc: BridgeRpcChannel,
    lifeline: WindowLifeline,
}

impl DetachedRichWindow {
    /// 创建无 GUI 弹窗的受控生命周期实例（专供单元验收与状态机确定性测试）
    pub fn new_simulated(title: impl Into<String>, temp_dir: PathBuf, now: Instant) -> Self {
        let id = SESSION_SEQ.fetch_add(1, Ordering::Relaxed);
        Self {
            id,
            title: title.into(),
            child: None,
            temp_dir,
            spawned_at: now,
            last_active_at: now,
            rpc: BridgeRpcChannel::with_capacity_at(64, now),
            lifeline: WindowLifeline::Simulated { alive: true },
        }
    }

    /// 模拟用户在远端手动关闭独立逃生窗（进程自然退出）
    pub fn simulate_remote_exit(&mut self) {
        if let WindowLifeline::Simulated { alive } = &mut self.lifeline {
            *alive = false;
        }
    }

    /// 挂载真实后台子进程句柄构造逃生窗实例（支持进程存活闭环探测验收）
    pub fn from_spawned_child(
        title: impl Into<String>,
        child: Child,
        temp_dir: PathBuf,
        now: Instant,
    ) -> Self {
        let id = SESSION_SEQ.fetch_add(1, Ordering::Relaxed);
        Self {
            id,
            title: title.into(),
            child: Some(child),
            temp_dir,
            spawned_at: now,
            last_active_at: now,
            rpc: BridgeRpcChannel::with_capacity_at(64, now),
            lifeline: WindowLifeline::ChildProcess,
        }
    }

    pub fn touch_at(&mut self, now: Instant) {
        if now > self.last_active_at {
            self.last_active_at = now;
        }
    }

    pub fn effective_last_active(&self) -> Instant {
        self.last_active_at.max(self.rpc.last_activity_at())
    }

    /// 非阻塞探测后台独立富排版进程是否仍然存活
    pub fn probe_is_alive(&mut self) -> bool {
        match self.lifeline {
            WindowLifeline::ChildProcess => match self.child.as_mut() {
                Some(child) => matches!(child.try_wait(), Ok(None)),
                None => false,
            },
            WindowLifeline::UnmonitoredFallback => !self.rpc.is_closed(),
            WindowLifeline::Simulated { alive } => alive,
        }
    }

    /// 立即通知关窗、终止宿主子进程并物理擦除临时配置目录，返回 `(process_terminated, temp_dir_cleaned)`
    pub fn destroy_immediately(&mut self) -> (bool, bool) {
        if !self.rpc.is_closed() {
            let _ = self.rpc.host_send_message(&RichWindowRpcMessage::CloseWindow);
            self.rpc.close();
        }

        let mut process_terminated = false;
        if let Some(mut child) = self.child.take() {
            let already_exited = matches!(child.try_wait(), Ok(Some(_)));
            if !already_exited {
                let _ = child.kill();
            }
            let _ = child.wait();
            process_terminated = true;
        } else if let WindowLifeline::Simulated { alive } = &mut self.lifeline {
            process_terminated = *alive;
            *alive = false;
        }

        if self.temp_dir.exists() {
            let _ = std::fs::remove_dir_all(&self.temp_dir);
        }
        let temp_dir_cleaned = !self.temp_dir.exists();
        (process_terminated, temp_dir_cleaned)
    }
}

fn stage_html_with_bridge(session_dir: &Path, source: RichContentSource<'_>) -> Result<PathBuf, String> {
    let raw_html: String = match source {
        RichContentSource::FileOrEmbedded {
            preferred_path,
            embedded_html,
        } => {
            if preferred_path.is_file() {
                std::fs::read_to_string(preferred_path).unwrap_or_else(|_| embedded_html.to_string())
            } else {
                embedded_html.to_string()
            }
        }
        RichContentSource::InlineHtml(html) => html.to_string(),
    };

    let staged_html = inject_bridge_script_into_html(&raw_html);
    let target_file = session_dir.join("rich_doc_staged.html");
    std::fs::write(&target_file, staged_html)
        .map_err(|e| format!("Write staged rich HTML failed: {e}"))?;
    Ok(target_file)
}

pub fn build_file_theme_uri(html_path: &Path, active_theme_slug: &str) -> String {
    let raw_path_str = html_path.to_string_lossy();
    let stripped = raw_path_str
        .strip_prefix(r"\\?\")
        .unwrap_or(&raw_path_str)
        .replace('\\', "/");
    format!("file:///{stripped}?theme={active_theme_slug}")
}

/// 打开独立顶层富排版阅读窗口（严禁同窗子 HWND 镶嵌！自动注入 `window.PrismBridge` 并挂载双向 RPC 通道）
pub fn open_detached_rich_window(
    title: &str,
    source: RichContentSource<'_>,
    active_theme_slug: &str,
) -> Result<DetachedRichWindow, String> {
    let seq = SESSION_SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let session_dir = std::env::temp_dir().join(format!("prism-desk-rich-{pid}-{seq}"));
    std::fs::create_dir_all(&session_dir).map_err(|e| format!("Create temp dir failed: {e}"))?;

    let staged_html_path = stage_html_with_bridge(&session_dir, source)?;
    let file_uri = build_file_theme_uri(&staged_html_path, active_theme_slug);

    let profile_dir = session_dir.join("wv2_profile");
    std::fs::create_dir_all(&profile_dir).map_err(|e| format!("Create profile dir failed: {e}"))?;

    let status = RuntimeStatus::probe();
    let edge_exe = match &status {
        RuntimeStatus::Available(info) => info.edge_exe_path.clone(),
        RuntimeStatus::Missing { .. } => None,
    };

    let (child, lifeline) = if let Some(exe) = edge_exe {
        // 独立临时配置目录的顶层 App 模式，与日常浏览器隔离且零主核 HWND 镶嵌，关窗即退进程
        let spawned = Command::new(exe)
            .arg(format!("--app={file_uri}"))
            .arg(format!("--user-data-dir={}", profile_dir.display()))
            .arg("--window-size=980,780")
            .arg("--no-first-run")
            .arg("--no-default-browser-check")
            .arg("--disable-extensions")
            .arg("--disable-sync")
            .spawn()
            .map_err(|e| format!("Failed to spawn isolated rich host: {e}"))?;
        (Some(spawned), WindowLifeline::ChildProcess)
    } else {
        #[cfg(windows)]
        use std::os::windows::process::CommandExt;
        let mut cmd = Command::new("cmd");
        cmd.args(["/C", "start", "", &file_uri]);
        #[cfg(windows)]
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        cmd.spawn()
            .map_err(|e| format!("Fallback shell open failed: {e}"))?;
        (None, WindowLifeline::UnmonitoredFallback)
    };

    let now = Instant::now();
    Ok(DetachedRichWindow {
        id: seq,
        title: title.to_string(),
        child,
        temp_dir: session_dir,
        spawned_at: now,
        last_active_at: now,
        rpc: BridgeRpcChannel::with_capacity_at(512, now),
        lifeline,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stage_html_injects_prism_bridge_and_cleans_up_on_destroy() {
        let now = Instant::now();
        let dir = std::env::temp_dir().join(format!("prism-ut-win-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);

        let staged = stage_html_with_bridge(
            &dir,
            RichContentSource::InlineHtml("<html><body><h1>富文档测试</h1></body></html>"),
        );
        assert!(staged.is_ok());
        if let Ok(path) = staged {
            let content = std::fs::read_to_string(&path).unwrap_or_default();
            assert!(content.contains("window.PrismBridge"));
            let uri = build_file_theme_uri(&path, "ink-night");
            assert!(uri.starts_with("file:///") && uri.ends_with("?theme=ink-night"));
        }

        let mut win = DetachedRichWindow::new_simulated("Demo", dir.clone(), now);
        assert!(win.probe_is_alive());
        let (terminated, cleaned) = win.destroy_immediately();
        assert!(terminated);
        assert!(cleaned);
        assert!(!win.probe_is_alive());
        assert!(win.rpc.is_closed());
        assert!(!dir.exists());
    }
}
