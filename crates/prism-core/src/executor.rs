//! 极轻后台任务池与跨线程唤醒主消息泵通道（严禁引入重型异步运行时）

use prism_platform_win32::WakeHandle;
use std::sync::mpsc::{self, Receiver, Sender};

pub struct BackgroundExecutor<T: Send + 'static> {
    tx: Sender<T>,
    rx: Receiver<T>,
    wake: Option<WakeHandle>,
}

impl<T: Send + 'static> Default for BackgroundExecutor<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Send + 'static> BackgroundExecutor<T> {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        Self { tx, rx, wake: None }
    }

    pub fn bind_wake_handle(&mut self, wake: WakeHandle) {
        self.wake = Some(wake);
    }

    /// 将磁盘/网络/重计算任务投递至独立系统后台线程，完成后零轮询唤醒主窗口消息循环
    pub fn spawn<F>(&self, job: F)
    where
        F: FnOnce() -> T + Send + 'static,
    {
        let tx = self.tx.clone();
        let wake = self.wake;
        std::thread::spawn(move || {
            let res = job();
            let _ = tx.send(res);
            if let Some(w) = wake {
                w.wake();
            }
        });
    }

    pub fn poll_results(&self) -> Vec<T> {
        let mut out = Vec::new();
        while let Ok(item) = self.rx.try_recv() {
            out.push(item);
        }
        out
    }
}
