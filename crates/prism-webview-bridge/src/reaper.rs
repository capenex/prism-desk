//! 用完即焚进程回收器（Reaper）：独立窗关闭或主进程退出时彻底销毁子进程与临时目录，归零百兆内存

use crate::detached_window::DetachedRichWindow;

#[derive(Default)]
pub struct EphemeralWindowReaper {
    windows: Vec<DetachedRichWindow>,
    total_reaped: u32,
}

impl EphemeralWindowReaper {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn track(&mut self, win: DetachedRichWindow) {
        self.poll_cleanup();
        self.windows.push(win);
    }

    pub fn active_count(&mut self) -> usize {
        self.poll_cleanup();
        self.windows.len()
    }

    pub fn total_reaped(&self) -> u32 {
        self.total_reaped
    }

    /// 非阻塞巡检已由用户手动关闭的独立富内容窗口，立即清理其临时缓存目录
    pub fn poll_cleanup(&mut self) {
        let mut i = 0;
        while i < self.windows.len() {
            let exited = match self.windows[i].child.as_mut() {
                Some(child) => matches!(child.try_wait(), Ok(Some(_)) | Err(_)),
                None => true,
            };
            if exited {
                let finished = self.windows.swap_remove(i);
                let _ = std::fs::remove_dir_all(&finished.temp_dir);
                self.total_reaped = self.total_reaped.saturating_add(1);
            } else {
                i += 1;
            }
        }
    }

    /// 立即强制回收所有打开的富排版子进程与磁盘缓存
    pub fn reap_all(&mut self) {
        for mut w in self.windows.drain(..) {
            if let Some(mut child) = w.child.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
            let _ = std::fs::remove_dir_all(&w.temp_dir);
            self.total_reaped = self.total_reaped.saturating_add(1);
        }
    }
}

impl Drop for EphemeralWindowReaper {
    fn drop(&mut self) {
        self.reap_all();
    }
}
