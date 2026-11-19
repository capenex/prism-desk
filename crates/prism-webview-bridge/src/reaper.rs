//! 用完即焚进程回收状态机（Reaper）：Idle TTL 静置超时、关窗即刻销毁与存活探测闭环（主核纯 GPU 态 0 WebView 内存）

use crate::detached_window::DetachedRichWindow;
use crate::rpc::BridgeRpcChannel;
use std::time::{Duration, Instant};

pub const DEFAULT_IDLE_TTL: Duration = Duration::from_secs(300);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReaperState {
    /// 纯 GPU 常驻态：当前活跃独立逃生窗为 0，WebView 子进程与临时缓存内存严格归零
    PureGpuZeroResident,
    /// 逃生舱按需激活态：存在 `active_windows` 个独立顶层富排版进程受控运行中
    ActiveEscapeHatch { active_windows: usize },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReapReason {
    /// 用户关闭独立窗口，后台宿主子进程自然退出
    ProcessExited,
    /// 超过配置的空闲计时器阈值（Idle TTL），由回收器主动静默销毁
    IdleTimeout,
    /// 上层显式请求关闭指定逃生窗（关窗即刻销毁）
    ExplicitClose,
    /// 主进程退出或全局强制一键清场
    ForceReapAll,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LastReapStatus {
    pub window_id: u64,
    pub title: String,
    pub reason: ReapReason,
    pub process_terminated: bool,
    pub temp_dir_cleaned: bool,
    pub lived_duration: Duration,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReaperMetrics {
    pub state: ReaperState,
    pub active_window_count: usize,
    pub total_reaped_count: u32,
    pub idle_reaped_count: u32,
    pub closed_reaped_count: u32,
    pub idle_ttl: Option<Duration>,
    pub shortest_remaining_ttl: Option<Duration>,
    pub last_reap_status: Option<LastReapStatus>,
}

impl ReaperMetrics {
    pub fn summary_badge(&self) -> String {
        let mode = match self.state {
            ReaperState::PureGpuZeroResident => "Pure GPU (0 WV2)".to_string(),
            ReaperState::ActiveEscapeHatch { active_windows } => {
                format!("EscapeHatch Active ({active_windows})")
            }
        };
        match &self.last_reap_status {
            Some(last) => format!(
                "{mode} | Reaped: {} (Last: #{}, {:?}, dir_clean={})",
                self.total_reaped_count, last.window_id, last.reason, last.temp_dir_cleaned
            ),
            None => format!("{mode} | Reaped: {}", self.total_reaped_count),
        }
    }
}

pub struct EphemeralWindowReaper {
    windows: Vec<DetachedRichWindow>,
    idle_ttl: Option<Duration>,
    total_reaped: u32,
    idle_reaped: u32,
    closed_reaped: u32,
    last_reap: Option<LastReapStatus>,
}

impl Default for EphemeralWindowReaper {
    fn default() -> Self {
        Self::new()
    }
}

impl EphemeralWindowReaper {
    pub fn new() -> Self {
        Self {
            windows: Vec::new(),
            idle_ttl: Some(DEFAULT_IDLE_TTL),
            total_reaped: 0,
            idle_reaped: 0,
            closed_reaped: 0,
            last_reap: None,
        }
    }

    pub fn with_idle_ttl(idle_ttl: Duration) -> Self {
        let mut reaper = Self::new();
        reaper.idle_ttl = Some(idle_ttl);
        reaper
    }

    pub fn set_idle_ttl(&mut self, idle_ttl: Option<Duration>) {
        self.idle_ttl = idle_ttl;
    }

    pub fn idle_ttl(&self) -> Option<Duration> {
        self.idle_ttl
    }

    pub fn track(&mut self, win: DetachedRichWindow) {
        self.poll_cleanup();
        self.windows.push(win);
    }

    pub fn track_at(&mut self, win: DetachedRichWindow, now: Instant) {
        let _ = self.poll_cleanup_at(now);
        self.windows.push(win);
    }

    pub fn active_count(&mut self) -> usize {
        self.poll_cleanup();
        self.windows.len()
    }

    pub fn total_reaped(&self) -> u32 {
        self.total_reaped
    }

    pub fn find_rpc_channel(&self, window_id: u64) -> Option<BridgeRpcChannel> {
        self.windows
            .iter()
            .find(|w| w.id == window_id)
            .map(|w| w.rpc.clone())
    }

    pub fn touch_window(&mut self, window_id: u64) -> bool {
        self.touch_window_at(window_id, Instant::now())
    }

    pub fn touch_window_at(&mut self, window_id: u64, now: Instant) -> bool {
        if let Some(win) = self.windows.iter_mut().find(|w| w.id == window_id) {
            win.touch_at(now);
            true
        } else {
            false
        }
    }

    /// 显式关闭指定逃生窗并立即释放进程与临时目录（关窗即刻销毁）
    pub fn close_window(&mut self, window_id: u64) -> bool {
        self.close_window_at(window_id, Instant::now())
    }

    pub fn close_window_at(&mut self, window_id: u64, now: Instant) -> bool {
        if let Some(pos) = self.windows.iter().position(|w| w.id == window_id) {
            let finished = self.windows.swap_remove(pos);
            self.finalize_reap(finished, ReapReason::ExplicitClose, now);
            true
        } else {
            false
        }
    }

    /// 非阻塞巡检后台子进程存活状态与 Idle TTL 静置超时，自动销毁已退或超时窗口
    pub fn poll_cleanup(&mut self) {
        let _ = self.poll_cleanup_at(Instant::now());
    }

    pub fn poll_cleanup_at(&mut self, now: Instant) -> usize {
        let mut reaped_now = 0usize;
        let mut i = 0;
        while i < self.windows.len() {
            let alive = self.windows[i].probe_is_alive();
            if !alive {
                let finished = self.windows.swap_remove(i);
                self.finalize_reap(finished, ReapReason::ProcessExited, now);
                reaped_now += 1;
                continue;
            }

            let last_active = self.windows[i].effective_last_active();
            let idle_expired = self
                .idle_ttl
                .is_some_and(|ttl| now.saturating_duration_since(last_active) >= ttl);
            if idle_expired {
                let finished = self.windows.swap_remove(i);
                self.finalize_reap(finished, ReapReason::IdleTimeout, now);
                reaped_now += 1;
            } else {
                i += 1;
            }
        }
        reaped_now
    }

    /// 立即强制回收所有打开的富排版子进程与磁盘缓存
    pub fn reap_all(&mut self) {
        self.reap_all_at(Instant::now());
    }

    pub fn reap_all_at(&mut self, now: Instant) {
        let drained: Vec<DetachedRichWindow> = std::mem::take(&mut self.windows);
        for win in drained {
            self.finalize_reap(win, ReapReason::ForceReapAll, now);
        }
    }

    /// 先执行一次非阻塞巡检，再返回最新 `ReaperMetrics` 供状态栏/验收台读取
    pub fn metrics(&mut self) -> ReaperMetrics {
        self.metrics_at(Instant::now())
    }

    pub fn metrics_at(&mut self, now: Instant) -> ReaperMetrics {
        let _ = self.poll_cleanup_at(now);
        self.snapshot_metrics_at(now)
    }

    pub fn snapshot_metrics(&self) -> ReaperMetrics {
        self.snapshot_metrics_at(Instant::now())
    }

    pub fn snapshot_metrics_at(&self, now: Instant) -> ReaperMetrics {
        let active_window_count = self.windows.len();
        let state = if active_window_count == 0 {
            ReaperState::PureGpuZeroResident
        } else {
            ReaperState::ActiveEscapeHatch {
                active_windows: active_window_count,
            }
        };

        let shortest_remaining_ttl = self.idle_ttl.and_then(|ttl| {
            self.windows
                .iter()
                .map(|w| {
                    let elapsed = now.saturating_duration_since(w.effective_last_active());
                    ttl.saturating_sub(elapsed)
                })
                .min()
        });

        ReaperMetrics {
            state,
            active_window_count,
            total_reaped_count: self.total_reaped,
            idle_reaped_count: self.idle_reaped,
            closed_reaped_count: self.closed_reaped,
            idle_ttl: self.idle_ttl,
            shortest_remaining_ttl,
            last_reap_status: self.last_reap.clone(),
        }
    }

    fn finalize_reap(&mut self, mut win: DetachedRichWindow, reason: ReapReason, now: Instant) {
        let (process_terminated, temp_dir_cleaned) = win.destroy_immediately();
        let lived_duration = now.saturating_duration_since(win.spawned_at);
        self.total_reaped = self.total_reaped.saturating_add(1);
        match reason {
            ReapReason::IdleTimeout => {
                self.idle_reaped = self.idle_reaped.saturating_add(1);
            }
            ReapReason::ProcessExited | ReapReason::ExplicitClose => {
                self.closed_reaped = self.closed_reaped.saturating_add(1);
            }
            ReapReason::ForceReapAll => {}
        }
        self.last_reap = Some(LastReapStatus {
            window_id: win.id,
            title: win.title,
            reason,
            process_terminated,
            temp_dir_cleaned,
            lived_duration,
        });
    }
}

impl Drop for EphemeralWindowReaper {
    fn drop(&mut self) {
        self.reap_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json_lite::JsonValue;

    fn make_temp_session_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("prism-ut-reaper-{tag}-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join("marker.txt"), b"ephemeral");
        dir
    }

    #[test]
    fn idle_ttl_state_transitions_and_rpc_activity_refresh() {
        let t0 = Instant::now();
        let mut reaper = EphemeralWindowReaper::with_idle_ttl(Duration::from_secs(30));
        assert_eq!(reaper.metrics_at(t0).state, ReaperState::PureGpuZeroResident);

        let dir1 = make_temp_session_dir("idle1");
        let win1 = DetachedRichWindow::new_simulated("Doc-A", dir1.clone(), t0);
        let id1 = win1.id;
        reaper.track_at(win1, t0);

        let m1 = reaper.metrics_at(t0 + Duration::from_secs(10));
        assert_eq!(m1.state, ReaperState::ActiveEscapeHatch { active_windows: 1 });
        assert_eq!(m1.shortest_remaining_ttl, Some(Duration::from_secs(20)));

        // RPC inbound activity at t0 + 20s extends Idle TTL deadline to t0 + 50s
        if let Some(ch) = reaper.find_rpc_channel(id1) {
            let _ = ch.guest_push_inbound_at(
                r#"{"jsonrpc":"2.0","method":"doc.scroll","params":{"y":120}}"#,
                t0 + Duration::from_secs(20),
            );
        }
        assert_eq!(reaper.poll_cleanup_at(t0 + Duration::from_secs(35)), 0);
        assert_eq!(reaper.metrics_at(t0 + Duration::from_secs(35)).active_window_count, 1);

        // At t0 + 51s (31s idle since last RPC activity), Idle TTL reaps the window
        assert_eq!(reaper.poll_cleanup_at(t0 + Duration::from_secs(51)), 1);
        let m2 = reaper.metrics_at(t0 + Duration::from_secs(51));
        assert_eq!(m2.state, ReaperState::PureGpuZeroResident);
        assert_eq!(m2.total_reaped_count, 1);
        assert_eq!(m2.idle_reaped_count, 1);
        assert!(!dir1.exists());
        assert_eq!(
            m2.last_reap_status.as_ref().map(|s| s.reason),
            Some(ReapReason::IdleTimeout)
        );
    }

    #[test]
    fn explicit_close_and_process_exit_reap_immediately() {
        let t0 = Instant::now();
        let mut reaper = EphemeralWindowReaper::with_idle_ttl(Duration::from_secs(120));

        let dir_a = make_temp_session_dir("close_a");
        let win_a = DetachedRichWindow::new_simulated("Doc-Explicit", dir_a.clone(), t0);
        let id_a = win_a.id;

        let dir_b = make_temp_session_dir("exit_b");
        let mut win_b = DetachedRichWindow::new_simulated("Doc-RemoteExit", dir_b.clone(), t0);
        win_b.simulate_remote_exit();

        reaper.track_at(win_a, t0);
        reaper.windows.push(win_b);

        // Poll detects win_b remote exit immediately
        assert_eq!(reaper.poll_cleanup_at(t0 + Duration::from_secs(2)), 1);
        assert!(!dir_b.exists());
        assert_eq!(
            reaper.snapshot_metrics_at(t0 + Duration::from_secs(2)).last_reap_status.map(|s| s.reason),
            Some(ReapReason::ProcessExited)
        );

        // Explicit close_window_at destroys win_a immediately without waiting for TTL
        assert!(reaper.close_window_at(id_a, t0 + Duration::from_secs(3)));
        assert!(!dir_a.exists());
        let final_metrics = reaper.metrics_at(t0 + Duration::from_secs(3));
        assert_eq!(final_metrics.state, ReaperState::PureGpuZeroResident);
        assert_eq!(final_metrics.total_reaped_count, 2);
        assert_eq!(final_metrics.closed_reaped_count, 2);
        assert_eq!(
            final_metrics.last_reap_status.as_ref().map(|s| (s.reason, s.temp_dir_cleaned)),
            Some((ReapReason::ExplicitClose, true))
        );
        let _ = JsonValue::Null;
    }

    #[test]
    fn real_child_process_probe_and_reap_all_cleanup() {
        #[cfg(windows)]
        use std::os::windows::process::CommandExt;

        let t0 = Instant::now();
        let mut reaper = EphemeralWindowReaper::new();
        let dir = make_temp_session_dir("real_child");

        let mut cmd = std::process::Command::new("cmd");
        cmd.args(["/C", "exit", "0"]);
        #[cfg(windows)]
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW

        if let Ok(mut child) = cmd.spawn() {
            let _ = child.wait();
            let win = DetachedRichWindow::from_spawned_child("RealChildExit", child, dir.clone(), t0);
            reaper.track_at(win, t0);
            assert_eq!(reaper.active_count(), 0);
            assert!(!dir.exists());
            let m = reaper.metrics();
            assert_eq!(m.state, ReaperState::PureGpuZeroResident);
            assert_eq!(m.total_reaped_count, 1);
            assert!(m.summary_badge().contains("Pure GPU (0 WV2)"));
        }

        let dir_force = make_temp_session_dir("force_all");
        reaper.track_at(DetachedRichWindow::new_simulated("ForceDoc", dir_force.clone(), t0), t0);
        reaper.reap_all_at(t0 + Duration::from_secs(1));
        assert!(!dir_force.exists());
        assert_eq!(
            reaper.metrics_at(t0 + Duration::from_secs(1)).last_reap_status.map(|s| s.reason),
            Some(ReapReason::ForceReapAll)
        );
    }
}
