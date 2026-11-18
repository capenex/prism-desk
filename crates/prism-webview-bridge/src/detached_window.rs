//! 独立顶层富内容逃生舱窗口拉起器（铁律 2 & 铁律 3：严禁同窗子 HWND 镶嵌，主核 0 WebView 内存）

use crate::runtime_probe::RuntimeStatus;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

static SESSION_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone)]
pub enum RichContentSource<'a> {
    /// 优先加载磁盘上的本地 HTML 文件；若该路径不存在则自动回退至编译期内嵌 HTML 资产（保证单 exe 考走也能跑！）
    FileOrEmbedded {
        preferred_path: &'a Path,
        embedded_html: &'a str,
    },
    InlineHtml(&'a str),
}

pub struct DetachedRichWindow {
    pub id: u64,
    pub title: String,
    pub child: Option<Child>,
    pub temp_dir: PathBuf,
    pub spawned_at: Instant,
}

/// 打开独立富排版阅读窗口，并通过 `?theme=nordic-frost` / `?theme=ink-night` 同步当前主题
pub fn open_detached_rich_window(
    title: &str,
    source: RichContentSource<'_>,
    active_theme_slug: &str,
) -> Result<DetachedRichWindow, String> {
    let seq = SESSION_SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let session_dir = std::env::temp_dir().join(format!("prism-desk-rich-{pid}-{seq}"));
    std::fs::create_dir_all(&session_dir).map_err(|e| format!("Create temp dir failed: {e}"))?;

    let target_html_path = match source {
        RichContentSource::FileOrEmbedded {
            preferred_path,
            embedded_html,
        } => {
            if preferred_path.is_file() {
                preferred_path
                    .canonicalize()
                    .unwrap_or_else(|_| preferred_path.to_path_buf())
            } else {
                let fallback_file = session_dir.join("rich_doc_demo.html");
                std::fs::write(&fallback_file, embedded_html)
                    .map_err(|e| format!("Write embedded HTML failed: {e}"))?;
                fallback_file
            }
        }
        RichContentSource::InlineHtml(html) => {
            let file = session_dir.join("document.html");
            std::fs::write(&file, html).map_err(|e| format!("Write inline HTML failed: {e}"))?;
            file
        }
    };

    let raw_path_str = target_html_path.to_string_lossy();
    let stripped = raw_path_str
        .strip_prefix(r"\\?\")
        .unwrap_or(&raw_path_str)
        .replace('\\', "/");
    let file_uri = format!("file:///{stripped}?theme={active_theme_slug}");

    let profile_dir = session_dir.join("wv2_profile");
    std::fs::create_dir_all(&profile_dir).map_err(|e| format!("Create profile dir failed: {e}"))?;

    let status = RuntimeStatus::probe();
    let edge_exe = match &status {
        RuntimeStatus::Available(info) => info.edge_exe_path.clone(),
        RuntimeStatus::Missing { .. } => None,
    };

    let child = if let Some(exe) = edge_exe {
        // 使用独立临时配置目录的 App 模式拉起无地址栏独立富排版窗，与用户日常浏览器完全隔离，关窗即彻底退进程回收内存！
        let c = Command::new(exe)
            .arg(format!("--app={file_uri}"))
            .arg(format!("--user-data-dir={}", profile_dir.display()))
            .arg("--window-size=980,780")
            .arg("--no-first-run")
            .arg("--no-default-browser-check")
            .arg("--disable-extensions")
            .arg("--disable-sync")
            .spawn()
            .map_err(|e| format!("Failed to spawn isolated rich host: {e}"))?;
        Some(c)
    } else {
        // 极端环境无 Edge 时使用系统默认关联打开该文件
        Command::new("cmd")
            .args(["/C", "start", "", &file_uri])
            .spawn()
            .map_err(|e| format!("Fallback shell open failed: {e}"))?;
        None
    };

    Ok(DetachedRichWindow {
        id: seq,
        title: title.to_string(),
        child,
        temp_dir: session_dir,
        spawned_at: Instant::now(),
    })
}
