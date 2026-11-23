//! Win32 无边框高分屏窗口门面：崩溃诊断钩子、窗口配置、事件驱动零空转消息循环与帧输出同步。

pub mod dpi;
mod drop_files;
mod ime;
pub mod theme;
mod wndproc;

#[cfg(test)]
mod tests;

pub use dpi::enable_per_monitor_v2_dpi;
pub use theme::{query_system_theme, SystemThemeInfo};

use crate::event::{
    CursorIcon, FrameSchedule, HitTestRegions, PlatformEvent, RawWindowHandle, WindowCommand,
};
use crate::system_io::WakeHandle;
use prism_math::{LogicalPx, PhysicalPx, Rect, ScaleFactor, Size};
use std::collections::VecDeque;
use std::io::Write;
use std::sync::Once;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::DragAcceptFiles;
use windows::Win32::UI::WindowsAndMessaging::*;
use wndproc::{
    apply_cursor_icon, drain_events, has_queued_events, invoke_frame_runner, prism_wnd_proc,
    refresh_passthrough, with_state_mut, WindowSharedState, LIVE_FRAME_RUNNER,
    TIMER_ID_CARET_BLINK, WIN_STATE,
};

/// 仅当事件队列为空且上层调度处于 `SleepUntilEvent` 时才阻塞在 `WaitMessage()`（0.000% 空闲 CPU）；
/// 动效进行中（`ContinueAnimation`）严禁阻塞在 `WaitMessage()` 或依赖 15.6ms `WM_TIMER`，
/// 直接排空输入后由 DXGI `Present(1, 0)` 锁步显示器原生 VSync（60/120/144Hz 满帧）。
#[inline]
pub(crate) fn should_wait_for_message(has_queued: bool, schedule: FrameSchedule) -> bool {
    !has_queued && schedule == FrameSchedule::SleepUntilEvent
}

/// 当存在待处理输入事件或处于 `ContinueAnimation` 时立刻驱动下一帧渲染（VSync 硬件节拍）。
#[inline]
pub(crate) fn should_drive_frame(has_queued: bool, schedule: FrameSchedule) -> bool {
    has_queued || schedule == FrameSchedule::ContinueAnimation
}

static CRASH_HOOK_INIT: Once = Once::new();

/// 安装全局 Panic/异常诊断钩子（在 `panic = "abort"` 与 `#![windows_subsystem = "windows"]` 下持久化崩溃现场）
pub fn install_crash_hook() {
    CRASH_HOOK_INIT.call_once(|| {
        std::panic::set_hook(Box::new(|info| {
            let loc = info
                .location()
                .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
                .unwrap_or_else(|| "<unknown>".to_string());
            let msg = if let Some(s) = info.payload().downcast_ref::<&str>() {
                (*s).to_string()
            } else if let Some(s) = info.payload().downcast_ref::<String>() {
                s.clone()
            } else {
                "Box<dyn Any> panic payload".to_string()
            };
            log_diagnostic_error(&format!("PANIC at {loc}: {msg}"));
        }));
    });
}

/// 将运行期严重诊断或 FFI 边界拦截到的异常追加写入本地日志，绝不二次 Panic
pub fn log_diagnostic_error(detail: &str) {
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let pid = std::process::id();
    let line = format!("[unix={ts} pid={pid}] {detail}\n");

    let mut candidate_paths = Vec::with_capacity(3);
    if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
        let dir = std::path::PathBuf::from(local_app).join("PrismDesk");
        let _ = std::fs::create_dir_all(&dir);
        candidate_paths.push(dir.join("prism-crash.log"));
    }
    candidate_paths.push(std::env::temp_dir().join("prism-mvp-crash.log"));
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            candidate_paths.push(parent.join("prism-crash.log"));
        }
    }

    for path in candidate_paths {
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
        {
            let _ = f.write_all(line.as_bytes());
            let _ = f.flush();
            break;
        }
    }
}

#[derive(Debug, Clone)]
pub struct WindowConfig {
    pub title: String,
    pub logical_width: f32,
    pub logical_height: f32,
    pub min_logical_width: f32,
    pub min_logical_height: f32,
    pub dark_mode: bool,
}

impl Default for WindowConfig {
    fn default() -> Self {
        Self {
            title: "Prism-Desk GPU Engine".to_string(),
            logical_width: 1200.0,
            logical_height: 780.0,
            min_logical_width: 860.0,
            min_logical_height: 560.0,
            dark_mode: false,
        }
    }
}

/// 每帧由上层引擎返回给平台层的状态同步包
#[derive(Debug, Clone)]
pub struct FrameOutput {
    pub schedule: FrameSchedule,
    pub cursor: CursorIcon,
    pub hit_regions: HitTestRegions,
    /// 当前激活输入框光标区域（Some 时启用 IME 坐标跟随与光标闪烁计时器；None 时零计时器 0% CPU）
    pub active_ime_caret: Option<Rect<LogicalPx>>,
    pub commands: Vec<WindowCommand>,
}

impl Default for FrameOutput {
    fn default() -> Self {
        Self {
            schedule: FrameSchedule::SleepUntilEvent,
            cursor: CursorIcon::Default,
            hit_regions: HitTestRegions {
                caption_height: LogicalPx(46.0),
                resize_border: LogicalPx(6.0),
                caption_interactive_rects: Vec::new(),
                passthrough_rects: Vec::new(),
            },
            active_ime_caret: None,
            commands: Vec::new(),
        }
    }
}

/// 启动原生 Win32 无边框事件驱动窗口与零空转消息循环
pub fn run_window_loop<F>(config: WindowConfig, mut on_frame: F) -> Result<(), String>
where
    F: FnMut(&[PlatformEvent], WakeHandle) -> FrameOutput + 'static,
{
    install_crash_hook();
    enable_per_monitor_v2_dpi();

    let hinstance = unsafe { GetModuleHandleW(None).map_err(|e| e.to_string())? };
    let class_name: Vec<u16> = "PrismDeskGpuWindowClass\0".encode_utf16().collect();
    let title_w: Vec<u16> = config
        .title
        .encode_utf16()
        .chain(core::iter::once(0))
        .collect();

    let wc = WNDCLASSEXW {
        cbSize: core::mem::size_of::<WNDCLASSEXW>() as u32,
        style: CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS,
        lpfnWndProc: Some(prism_wnd_proc),
        hInstance: hinstance.into(),
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() },
        hbrBackground: Default::default(),
        lpszClassName: PCWSTR(class_name.as_ptr()),
        ..Default::default()
    };

    unsafe {
        let _ = RegisterClassExW(&wc);
    }

    let (target_dpi, work_rc) = dpi::query_target_monitor_dpi_and_workarea();
    let initial_scale = ScaleFactor::from_dpi(target_dpi);
    let init_w = (config.logical_width * initial_scale.0).round() as i32;
    let init_h = (config.logical_height * initial_scale.0).round() as i32;

    let work_w = (work_rc.right - work_rc.left).max(init_w);
    let work_h = (work_rc.bottom - work_rc.top).max(init_h);
    let pos_x = work_rc.left + ((work_w - init_w) / 2).max(24);
    let pos_y = work_rc.top + ((work_h - init_h) / 2).max(24);

    let style = WS_POPUP | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_SYSMENU;
    let ex_style = WS_EX_APPWINDOW | WS_EX_NOREDIRECTIONBITMAP;

    let hwnd = unsafe {
        CreateWindowExW(
            ex_style,
            PCWSTR(class_name.as_ptr()),
            PCWSTR(title_w.as_ptr()),
            style,
            pos_x,
            pos_y,
            init_w,
            init_h,
            None,
            None,
            Some(hinstance.into()),
            None,
        )
        .map_err(|e| format!("CreateWindowExW failed: {e}"))?
    };

    let win_dpi = dpi::get_dpi_for_window(hwnd);
    let scale_factor = ScaleFactor::from_dpi(if win_dpi > 0 { win_dpi } else { target_dpi });

    let real_w = (config.logical_width * scale_factor.0).round() as i32;
    let real_h = (config.logical_height * scale_factor.0).round() as i32;
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            None,
            pos_x,
            pos_y,
            real_w,
            real_h,
            SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }

    theme::apply_dwm_chrome(hwnd, config.dark_mode, false);
    unsafe {
        DragAcceptFiles(hwnd, true);
    }

    let mut client_rc = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut client_rc);
    }
    let phys_size = Size::new(
        PhysicalPx((client_rc.right - client_rc.left).max(1) as f32),
        PhysicalPx((client_rc.bottom - client_rc.top).max(1) as f32),
    );

    let initial_theme = query_system_theme();
    let mut init_events = VecDeque::with_capacity(64);
    init_events.push_back(PlatformEvent::Created {
        raw_handle: RawWindowHandle(hwnd.0 as isize),
        physical_size: phys_size,
        scale_factor,
    });
    init_events.push_back(PlatformEvent::RedrawRequested);

    WIN_STATE.with(|cell| {
        if let Ok(mut guard) = cell.try_borrow_mut() {
            *guard = Some(WindowSharedState {
                scale_factor,
                physical_size: phys_size,
                min_logical_size: (config.min_logical_width, config.min_logical_height),
                events: init_events,
                hit_regions: HitTestRegions {
                    caption_height: LogicalPx(46.0),
                    resize_border: LogicalPx(6.0),
                    caption_interactive_rects: Vec::new(),
                    passthrough_rects: Vec::new(),
                },
                current_cursor: CursorIcon::Default,
                tracking_mouse_leave: false,
                passthrough_active: false,
                caret_timer_active: false,
                ime_caret_rect: None,
                in_sizemove: false,
                pending_high_surrogate: None,
                last_system_theme: initial_theme,
            });
        }
    });

    let wake_handle = WakeHandle::from_raw(hwnd.0 as isize);

    LIVE_FRAME_RUNNER.with(|runner_cell| {
        if let Ok(mut guard) = runner_cell.try_borrow_mut() {
            let mut frame_events = Vec::with_capacity(64);
            *guard = Some(Box::new(move |target_hwnd: HWND| -> FrameSchedule {
                drain_events(&mut frame_events);
                let out = on_frame(&frame_events, wake_handle);
                let sched = out.schedule;
                if sched != FrameSchedule::Exit {
                    apply_frame_output(target_hwnd, &out);
                }
                sched
            }));
        }
    });

    let mut last_schedule = invoke_frame_runner(hwnd).unwrap_or(FrameSchedule::SleepUntilEvent);
    if last_schedule != FrameSchedule::Exit {
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOW);
        }
    }

    let mut running = last_schedule != FrameSchedule::Exit;
    while running {
        if last_schedule == FrameSchedule::Exit {
            break;
        }

        let has_queued = has_queued_events();
        // 静止时零定时器休眠（0.000% CPU）；动效进行中不走 WM_TIMER，直走 DXGI Present(1,0) 原生 VSync 锁步！
        if should_wait_for_message(has_queued, last_schedule) {
            unsafe {
                let mut probe = MSG::default();
                if !PeekMessageW(&mut probe, None, 0, 0, PM_NOREMOVE).as_bool() {
                    let _ = WaitMessage();
                }
            }
        }

        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    running = false;
                    break;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }

        if !running {
            break;
        }

        if should_drive_frame(has_queued_events(), last_schedule) {
            if let Some(sched) = invoke_frame_runner(hwnd) {
                last_schedule = sched;
                if last_schedule == FrameSchedule::Exit {
                    break;
                }
            }
        }
    }

    LIVE_FRAME_RUNNER.with(|runner_cell| {
        if let Ok(mut guard) = runner_cell.try_borrow_mut() {
            *guard = None;
        }
    });
    WIN_STATE.with(|cell| {
        if let Ok(mut guard) = cell.try_borrow_mut() {
            *guard = None;
        }
    });
    Ok(())
}

/// 严格零重入同步平台状态：所有 Win32 API 均在释放 `WIN_STATE` 借用之后再执行！
pub(crate) fn apply_frame_output(hwnd: HWND, output: &FrameOutput) {
    let mut should_close = false;
    for cmd in &output.commands {
        match *cmd {
            WindowCommand::Minimize => unsafe {
                let _ = ShowWindow(hwnd, SW_MINIMIZE);
            },
            WindowCommand::ToggleMaximize => unsafe {
                if IsZoomed(hwnd).as_bool() {
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                } else {
                    let _ = ShowWindow(hwnd, SW_MAXIMIZE);
                }
            },
            WindowCommand::Close => {
                should_close = true;
            }
            WindowCommand::SetDarkTitlebarHint(dark) => {
                theme::apply_dwm_dark_mode(hwnd, dark);
            }
            WindowCommand::SetWin10CornerFallbackSimulation(win10_sim) => {
                theme::apply_dwm_corner_preference(hwnd, !win10_sim);
            }
            WindowCommand::CancelIme => {
                crate::ime::cancel_ime_composition(hwnd);
            }
        }
    }

    if should_close {
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
        return;
    }
    if unsafe { !IsWindow(Some(hwnd)).as_bool() } {
        return;
    }

    let mut cursor_to_apply: Option<CursorIcon> = None;
    let mut caret_sync: Option<(Rect<LogicalPx>, ScaleFactor, bool)> = None;
    let mut kill_caret_timer = false;
    let mut passthrough_snapshot: Option<(ScaleFactor, HitTestRegions, bool)> = None;

    let _ = with_state_mut(|state| {
        state.hit_regions = output.hit_regions.clone();
        if state.current_cursor != output.cursor {
            state.current_cursor = output.cursor;
            cursor_to_apply = Some(output.cursor);
        }

        state.ime_caret_rect = output.active_ime_caret;
        if let Some(caret) = output.active_ime_caret {
            let start_timer = !state.caret_timer_active;
            state.caret_timer_active = true;
            caret_sync = Some((caret, state.scale_factor, start_timer));
        } else if state.caret_timer_active {
            state.caret_timer_active = false;
            kill_caret_timer = true;
        }

        passthrough_snapshot = Some((
            state.scale_factor,
            state.hit_regions.clone(),
            state.passthrough_active,
        ));
    });

    if let Some(icon) = cursor_to_apply {
        apply_cursor_icon(icon);
    }

    if let Some((caret, scale, start_timer)) = caret_sync {
        ime::sync_ime_caret(hwnd, caret, scale);
        if start_timer {
            unsafe {
                let _ = SetTimer(Some(hwnd), TIMER_ID_CARET_BLINK, 530, None);
            }
        }
    } else if kill_caret_timer {
        unsafe {
            let _ = KillTimer(Some(hwnd), TIMER_ID_CARET_BLINK);
        }
    }

    refresh_passthrough(hwnd, passthrough_snapshot);
}
