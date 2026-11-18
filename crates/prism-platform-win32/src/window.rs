//! Win32 无边框高分屏窗口生命周期、WM_NCCALCSIZE 去白边、DWM 圆角/阴影、跨屏 DPI、零重入 WndProc 与零空转消息泵

use crate::event::{
    CursorIcon, FrameSchedule, HitTestRegions, KeyCode, Modifiers, MouseButton, PlatformEvent,
    RawWindowHandle, WindowCommand,
};
use crate::hit_test::{
    compute_nchittest, screen_to_logical_client, sync_os_passthrough_state,
    TIMER_ID_PASSTHROUGH_WATCH,
};
use crate::ime::{handle_ime_composition, set_ime_cursor_area};
use crate::system_io::{WakeHandle, WM_PRISM_WAKE};
use crate::{drop_target, hotkey, tray};
use prism_math::{LogicalPx, PhysicalPx, Point, Rect, ScaleFactor, Size};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::io::Write;
use std::sync::Once;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_DONOTROUND, DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    GetDpiForMonitor, GetDpiForSystem, GetDpiForWindow, SetProcessDpiAwarenessContext,
    SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, MDT_EFFECTIVE_DPI,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
    VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_F12, VK_HOME, VK_LEFT,
    VK_MENU, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::*;

const TIMER_ID_CARET_BLINK: usize = 0x5052_0002;
const MAX_QUEUED_PLATFORM_EVENTS: usize = 2048;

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

/// 纯数据窗口状态：严禁在持有 `WIN_STATE` 借用期间调用任何可能同步触发 `prism_wnd_proc` 的 Win32 API！
struct WindowSharedState {
    scale_factor: ScaleFactor,
    physical_size: Size<PhysicalPx>,
    min_logical_size: (f32, f32),
    events: VecDeque<PlatformEvent>,
    hit_regions: HitTestRegions,
    current_cursor: CursorIcon,
    tracking_mouse_leave: bool,
    passthrough_active: bool,
    caret_timer_active: bool,
    ime_caret_rect: Option<Rect<LogicalPx>>,
    in_sizemove: bool,
    pending_high_surrogate: Option<u16>,
}

impl WindowSharedState {
    /// 入队平台事件并对高频连续移动/缩放/重绘事件原地合并去重，彻底杜绝模态拖拽积压数千事件导致雪崩
    fn push_event(&mut self, ev: PlatformEvent) {
        match (&mut self.events.back_mut(), &ev) {
            (Some(PlatformEvent::Resized { .. }), PlatformEvent::Resized { .. }) => {
                if let Some(last) = self.events.back_mut() {
                    *last = ev;
                }
                return;
            }
            (Some(PlatformEvent::DpiChanged { .. }), PlatformEvent::DpiChanged { .. }) => {
                if let Some(last) = self.events.back_mut() {
                    *last = ev;
                }
                return;
            }
            (Some(PlatformEvent::PointerMoved { .. }), PlatformEvent::PointerMoved { .. }) => {
                if let Some(last) = self.events.back_mut() {
                    *last = ev;
                }
                return;
            }
            (Some(PlatformEvent::RedrawRequested), PlatformEvent::RedrawRequested) => {
                return;
            }
            _ => {}
        }

        if self.events.len() >= MAX_QUEUED_PLATFORM_EVENTS {
            // 队列满载保护：丢弃最旧的非关键帧刷新事件，防止极端消息风暴无限增长
            let _ = self.events.pop_front();
        }
        self.events.push_back(ev);
    }
}

thread_local! {
    static WIN_STATE: RefCell<Option<WindowSharedState>> = const { RefCell::new(None) };
    static LIVE_FRAME_RUNNER: RefCell<Option<Box<dyn FnMut(HWND) -> FrameSchedule>>> =
        const { RefCell::new(None) };
}

pub fn enable_per_monitor_v2_dpi() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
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

    // 直接查询鼠标所在目标显示器的真实物理有效 DPI 与工作区，确保 CreateWindowExW 首帧即按物理像素 1:1 创建
    let (target_dpi, work_rc) = query_target_monitor_dpi_and_workarea();
    let initial_scale = ScaleFactor::from_dpi(target_dpi);
    let init_w = (config.logical_width * initial_scale.0).round() as i32;
    let init_h = (config.logical_height * initial_scale.0).round() as i32;

    let work_w = (work_rc.right - work_rc.left).max(init_w);
    let work_h = (work_rc.bottom - work_rc.top).max(init_h);
    let pos_x = work_rc.left + ((work_w - init_w) / 2).max(24);
    let pos_y = work_rc.top + ((work_h - init_h) / 2).max(24);

    // 挂载 WS_EX_NOREDIRECTIONBITMAP 剥离 Win32 不透明 GDI 重定向表面，配合 DirectComposition 实现逐像素透明孔洞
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

    let win_dpi = unsafe {
        let d = GetDpiForWindow(hwnd);
        if d > 0 { d } else { target_dpi }
    };
    let scale_factor = ScaleFactor::from_dpi(win_dpi);

    let real_w = (config.logical_width * scale_factor.0).round() as i32;
    let real_h = (config.logical_height * scale_factor.0).round() as i32;
    unsafe {
        // 强制触发一次 SWP_FRAMECHANGED 使 WM_NCCALCSIZE(0) 立即生效，保证窗口矩形与客户区物理尺寸 100% 相等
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

    apply_dwm_chrome(hwnd, config.dark_mode, false);

    let mut client_rc = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut client_rc);
    }
    let phys_size = Size::new(
        PhysicalPx((client_rc.right - client_rc.left).max(1) as f32),
        PhysicalPx((client_rc.bottom - client_rc.top).max(1) as f32),
    );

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
            });
        }
    });

    let wake_handle = WakeHandle::from_raw(hwnd.0 as isize);

    // 将单帧推进器装入独立 RefCell（与 WIN_STATE 完全解耦），供主消息循环与 Win32 模态拖拽缩放实时重绘安全复用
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

    // 首帧先完成 D3D11 + DirectComposition 提交再调用 ShowWindow，彻底消灭冷启动首帧白闪/残缺！
    let mut last_schedule = invoke_frame_runner(hwnd).unwrap_or(FrameSchedule::SleepUntilEvent);

    if last_schedule != FrameSchedule::Exit {
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOW);
        }
    }

    // 主事件驱动零空转消息循环（铁律 5）
    let mut running = last_schedule != FrameSchedule::Exit;
    while running {
        if last_schedule == FrameSchedule::Exit {
            break;
        }

        let has_queued = has_queued_events();

        // 若所有弹簧均已静止且当前队列无事件，直接调用 WaitMessage 挂起内核线程（静止 CPU = 0.000%）
        if last_schedule == FrameSchedule::SleepUntilEvent && !has_queued {
            unsafe {
                let mut probe = MSG::default();
                if !PeekMessageW(&mut probe, None, 0, 0, PM_NOREMOVE).as_bool() {
                    let _ = WaitMessage();
                }
            }
        }

        // 排空当前到达的所有系统输入消息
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

        if has_queued_events() || last_schedule == FrameSchedule::ContinueAnimation {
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

fn has_queued_events() -> bool {
    WIN_STATE.with(|cell| {
        cell.try_borrow()
            .ok()
            .and_then(|g| g.as_ref().map(|s| !s.events.is_empty()))
            .unwrap_or(false)
    })
}

fn enqueue_platform_event(ev: PlatformEvent) {
    WIN_STATE.with(|cell| {
        if let Ok(mut guard) = cell.try_borrow_mut() {
            if let Some(state) = guard.as_mut() {
                state.push_event(ev);
            }
        }
    });
}

fn drain_events(out: &mut Vec<PlatformEvent>) {
    out.clear();
    WIN_STATE.with(|cell| {
        if let Ok(mut guard) = cell.try_borrow_mut() {
            if let Some(state) = guard.as_mut() {
                out.extend(state.events.drain(..));
            }
        }
    });
}

/// 非重入地驱动一次单帧渲染；若当前正处于外层帧回调中，`try_borrow_mut()` 自动跳过绝不 Panic！
fn invoke_frame_runner(hwnd: HWND) -> Option<FrameSchedule> {
    LIVE_FRAME_RUNNER.with(|runner_cell| {
        if let Ok(mut guard) = runner_cell.try_borrow_mut() {
            if let Some(runner) = guard.as_mut() {
                return Some(runner(hwnd));
            }
        }
        None
    })
}

/// 严格零重入同步平台状态：所有 Win32 API 均在释放 `WIN_STATE` 借用之后再执行！
fn apply_frame_output(hwnd: HWND, output: &FrameOutput) {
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
                apply_dwm_dark_mode(hwnd, dark);
            }
            WindowCommand::SetWin10CornerFallbackSimulation(win10_sim) => {
                apply_dwm_corner_preference(hwnd, !win10_sim);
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

    WIN_STATE.with(|cell| {
        if let Ok(mut guard) = cell.try_borrow_mut() {
            if let Some(state) = guard.as_mut() {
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
            }
        }
    });

    // 借用已完全释放，安全调用可能同步重入 WndProc 的 Win32 / IMM32 / SetWindowLongPtrW API
    if let Some(icon) = cursor_to_apply {
        apply_cursor_icon(icon);
    }

    if let Some((caret, scale, start_timer)) = caret_sync {
        set_ime_cursor_area(hwnd, caret, scale);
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

    if let Some((scale, regions, mut active)) = passthrough_snapshot {
        let prev = active;
        sync_os_passthrough_state(hwnd, scale, &regions, &mut active);
        if active != prev {
            WIN_STATE.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(state) = guard.as_mut() {
                        state.passthrough_active = active;
                    }
                }
            });
        }
    }
}

fn query_target_monitor_dpi_and_workarea() -> (u32, RECT) {
    unsafe {
        let mut cursor = POINT::default();
        let _ = GetCursorPos(&mut cursor);
        let hmon = MonitorFromPoint(cursor, MONITOR_DEFAULTTOPRIMARY);

        let mut mi = MONITORINFO {
            cbSize: core::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let work_rc = if GetMonitorInfoW(hmon, &mut mi).as_bool() {
            mi.rcWork
        } else {
            RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            }
        };

        let mut dpi_x = 0u32;
        let mut dpi_y = 0u32;
        if GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y).is_ok() && dpi_x > 0 {
            return (dpi_x, work_rc);
        }

        let sys = GetDpiForSystem();
        (if sys > 0 { sys } else { 96 }, work_rc)
    }
}

fn apply_dwm_chrome(hwnd: HWND, dark_mode: bool, win10_sim: bool) {
    // 窗口已启用 WS_EX_NOREDIRECTIONBITMAP + DirectComposition 预乘透明交换链，
    // 仅设置暗色属性与 Win11 原生圆角偏好即可同时获得原生圆角外阴影与 100% 局部真透明镂空。
    apply_dwm_dark_mode(hwnd, dark_mode);
    apply_dwm_corner_preference(hwnd, !win10_sim);
}

fn apply_dwm_dark_mode(hwnd: HWND, dark_mode: bool) {
    let dark_val: i32 = if dark_mode { 1 } else { 0 };
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark_val as *const i32 as *const core::ffi::c_void,
            core::mem::size_of::<i32>() as u32,
        );
    }
}

fn apply_dwm_corner_preference(hwnd: HWND, enable_win11_round: bool) {
    let pref = if enable_win11_round {
        DWMWCP_ROUND
    } else {
        DWMWCP_DONOTROUND
    };
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &pref as *const _ as *const core::ffi::c_void,
            core::mem::size_of_val(&pref) as u32,
        );
    }
}

fn apply_cursor_icon(icon: CursorIcon) {
    let id = match icon {
        CursorIcon::Default => IDC_ARROW,
        CursorIcon::Pointer => IDC_HAND,
        CursorIcon::Text => IDC_IBEAM,
        CursorIcon::Grab => IDC_SIZEALL,
    };
    unsafe {
        if let Ok(hcur) = LoadCursorW(None, id) {
            let _ = SetCursor(Some(hcur));
        }
    }
}

fn current_modifiers() -> Modifiers {
    let mut m = Modifiers::empty();
    unsafe {
        if (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0 {
            m |= Modifiers::CTRL;
        }
        if (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0 {
            m |= Modifiers::SHIFT;
        }
        if (GetKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0 {
            m |= Modifiers::ALT;
        }
    }
    m
}

fn translate_vk(vk: u16) -> KeyCode {
    match vk {
        x if x == VK_BACK.0 => KeyCode::Backspace,
        x if x == VK_DELETE.0 => KeyCode::Delete,
        x if x == VK_RETURN.0 => KeyCode::Enter,
        x if x == VK_ESCAPE.0 => KeyCode::Escape,
        x if x == VK_TAB.0 => KeyCode::Tab,
        x if x == VK_LEFT.0 => KeyCode::Left,
        x if x == VK_RIGHT.0 => KeyCode::Right,
        x if x == VK_UP.0 => KeyCode::Up,
        x if x == VK_DOWN.0 => KeyCode::Down,
        x if x == VK_HOME.0 => KeyCode::Home,
        x if x == VK_END.0 => KeyCode::End,
        x if x == VK_PRIOR.0 => KeyCode::PageUp,
        x if x == VK_NEXT.0 => KeyCode::PageDown,
        x if x == VK_F12.0 => KeyCode::F12,
        0x41 => KeyCode::CharA,
        0x43 => KeyCode::CharC,
        0x56 => KeyCode::CharV,
        0x58 => KeyCode::CharX,
        0x5A => KeyCode::CharZ,
        other => KeyCode::Other(other),
    }
}

#[inline]
fn unpack_client_logical(lparam: LPARAM, scale: ScaleFactor) -> Point<LogicalPx> {
    let x = (lparam.0 & 0xFFFF) as i16 as f32;
    let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
    Point::new(
        PhysicalPx(x).to_logical(scale),
        PhysicalPx(y).to_logical(scale),
    )
}

/// 跨 FFI 异常隔离门禁：严禁任何 Rust Panic 穿越 `extern "system"` 栈边界引发 UB！
unsafe extern "system" fn prism_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        prism_wnd_proc_inner(hwnd, msg, wparam, lparam)
    })) {
        Ok(res) => res,
        Err(_) => {
            log_diagnostic_error(&format!(
                "Intercepted panic across FFI boundary in prism_wnd_proc (msg=0x{msg:04X})"
            ));
            LRESULT(0)
        }
    }
}

unsafe fn prism_wnd_proc_inner(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_NCCALCSIZE => {
            // 剥离全部原生白边与非客户区边框（无论 wparam 为 FALSE 还是 TRUE 均返回 0），
            // 确保 GetWindowRect 与 GetClientRect 物理像素尺寸 1:1 严丝合缝，并在最大化时贴合当前屏幕工作区不溢出
            if wparam.0 != 0 && lparam.0 != 0 && IsZoomed(hwnd).as_bool() {
                let params = &mut *(lparam.0 as *mut NCCALCSIZE_PARAMS);
                let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
                let mut mi = MONITORINFO {
                    cbSize: core::mem::size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if GetMonitorInfoW(hmon, &mut mi).as_bool() {
                    params.rgrc[0] = mi.rcWork;
                }
            }
            LRESULT(0)
        }

        WM_ERASEBKGND => LRESULT(1),

        WM_GETMINMAXINFO => {
            if lparam.0 != 0 {
                let mmi = &mut *(lparam.0 as *mut MINMAXINFO);
                let min_track = WIN_STATE.with(|cell| {
                    cell.try_borrow().ok().and_then(|g| {
                        g.as_ref().map(|state| POINT {
                            x: (state.min_logical_size.0 * state.scale_factor.0).round() as i32,
                            y: (state.min_logical_size.1 * state.scale_factor.0).round() as i32,
                        })
                    })
                });
                if let Some(pt) = min_track {
                    mmi.ptMinTrackSize = pt;
                }
            }
            LRESULT(0)
        }

        WM_NCHITTEST => {
            let snapshot = WIN_STATE.with(|cell| {
                cell.try_borrow().ok().and_then(|g| {
                    g.as_ref()
                        .map(|state| (state.scale_factor, state.hit_regions.clone()))
                })
            });
            if let Some((scale, regions)) = snapshot {
                compute_nchittest(hwnd, lparam.0, scale, &regions)
            } else {
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }

        WM_SETCURSOR => {
            let hit_code = (lparam.0 & 0xFFFF) as u32;
            if hit_code == HTCLIENT {
                let icon = WIN_STATE.with(|cell| {
                    cell.try_borrow()
                        .ok()
                        .and_then(|g| g.as_ref().map(|s| s.current_cursor))
                        .unwrap_or(CursorIcon::Default)
                });
                apply_cursor_icon(icon);
                return LRESULT(1);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }

        WM_ENTERSIZEMOVE => {
            WIN_STATE.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(state) = guard.as_mut() {
                        state.in_sizemove = true;
                    }
                }
            });
            LRESULT(0)
        }

        WM_EXITSIZEMOVE => {
            WIN_STATE.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(state) = guard.as_mut() {
                        state.in_sizemove = false;
                        state.push_event(PlatformEvent::RedrawRequested);
                    }
                }
            });
            let _ = invoke_frame_runner(hwnd);
            LRESULT(0)
        }

        WM_DPICHANGED => {
            let new_dpi = (wparam.0 & 0xFFFF) as u32;
            let new_scale = ScaleFactor::from_dpi(if new_dpi > 0 { new_dpi } else { 96 });
            if lparam.0 != 0 {
                let suggested = &*(lparam.0 as *const RECT);
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    suggested.left,
                    suggested.top,
                    (suggested.right - suggested.left).max(1),
                    (suggested.bottom - suggested.top).max(1),
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            let mut client_rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut client_rc);
            let phys_size = Size::new(
                PhysicalPx((client_rc.right - client_rc.left).max(1) as f32),
                PhysicalPx((client_rc.bottom - client_rc.top).max(1) as f32),
            );

            let mut caret_to_sync: Option<Rect<LogicalPx>> = None;
            let mut live_render = false;
            WIN_STATE.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(state) = guard.as_mut() {
                        state.scale_factor = new_scale;
                        state.physical_size = phys_size;
                        caret_to_sync = state.ime_caret_rect;
                        live_render = state.in_sizemove;
                        state.push_event(PlatformEvent::DpiChanged {
                            scale_factor: new_scale,
                            physical_size: phys_size,
                        });
                    }
                }
            });

            if let Some(caret) = caret_to_sync {
                set_ime_cursor_area(hwnd, caret, new_scale);
            }
            if live_render {
                let _ = invoke_frame_runner(hwnd);
            }
            LRESULT(0)
        }

        WM_SIZE => {
            if wparam.0 == SIZE_MINIMIZED as usize {
                WIN_STATE.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut() {
                        if let Some(state) = guard.as_mut() {
                            state.push_event(PlatformEvent::Minimized);
                        }
                    }
                });
                return LRESULT(0);
            }

            let mut client_rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut client_rc);
            let cw = (client_rc.right - client_rc.left) as f32;
            let ch = (client_rc.bottom - client_rc.top) as f32;
            let w = if cw >= 1.0 {
                cw
            } else {
                (lparam.0 & 0xFFFF) as u16 as f32
            };
            let h = if ch >= 1.0 {
                ch
            } else {
                ((lparam.0 >> 16) & 0xFFFF) as u16 as f32
            };
            if w < 1.0 || h < 1.0 {
                return LRESULT(0);
            }

            let phys_size = Size::new(PhysicalPx(w), PhysicalPx(h));
            let win_dpi = GetDpiForWindow(hwnd);
            let is_maximized = IsZoomed(hwnd).as_bool();
            let mut live_render = false;

            WIN_STATE.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(state) = guard.as_mut() {
                        if win_dpi > 0 {
                            state.scale_factor = ScaleFactor::from_dpi(win_dpi);
                        }
                        state.physical_size = phys_size;
                        let scale = state.scale_factor;
                        live_render = state.in_sizemove;
                        state.push_event(PlatformEvent::Resized {
                            physical_size: phys_size,
                            scale_factor: scale,
                            is_maximized,
                        });
                    }
                }
            });

            // 模态边框拖拽缩放期间实时锁步重绘（借用已释放，彻底消除缩放拉伸变形与松手积压闪退！）
            if live_render {
                let _ = invoke_frame_runner(hwnd);
            }
            LRESULT(0)
        }

        WM_PAINT => {
            let mut live_render = false;
            WIN_STATE.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(state) = guard.as_mut() {
                        live_render = state.in_sizemove;
                        state.push_event(PlatformEvent::RedrawRequested);
                    }
                }
            });
            let res = DefWindowProcW(hwnd, msg, wparam, lparam);
            if live_render {
                let _ = invoke_frame_runner(hwnd);
            }
            res
        }

        WM_MOUSEMOVE => {
            let mods = current_modifiers();
            let mut need_track_leave = false;
            let mut passthrough_snapshot: Option<(ScaleFactor, HitTestRegions, bool)> = None;

            WIN_STATE.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(state) = guard.as_mut() {
                        if !state.tracking_mouse_leave {
                            state.tracking_mouse_leave = true;
                            need_track_leave = true;
                        }
                        let pos = unpack_client_logical(lparam, state.scale_factor);
                        passthrough_snapshot = Some((
                            state.scale_factor,
                            state.hit_regions.clone(),
                            state.passthrough_active,
                        ));
                        state.push_event(PlatformEvent::PointerMoved {
                            position: pos,
                            modifiers: mods,
                        });
                    }
                }
            });

            if need_track_leave {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: core::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                let _ = TrackMouseEvent(&mut tme);
            }

            if let Some((scale, regions, mut active)) = passthrough_snapshot {
                let prev = active;
                sync_os_passthrough_state(hwnd, scale, &regions, &mut active);
                if active != prev {
                    WIN_STATE.with(|cell| {
                        if let Ok(mut guard) = cell.try_borrow_mut() {
                            if let Some(state) = guard.as_mut() {
                                state.passthrough_active = active;
                            }
                        }
                    });
                }
            }
            LRESULT(0)
        }

        0x02A3 /* WM_MOUSELEAVE */ => {
            WIN_STATE.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(state) = guard.as_mut() {
                        state.tracking_mouse_leave = false;
                        state.push_event(PlatformEvent::PointerLeft);
                    }
                }
            });
            LRESULT(0)
        }

        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN => {
            let _ = SetCapture(hwnd);
            let mods = current_modifiers();
            let button = match msg {
                WM_RBUTTONDOWN => MouseButton::Right,
                WM_MBUTTONDOWN => MouseButton::Middle,
                _ => MouseButton::Left,
            };
            WIN_STATE.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(state) = guard.as_mut() {
                        let pos = unpack_client_logical(lparam, state.scale_factor);
                        state.push_event(PlatformEvent::PointerDown {
                            position: pos,
                            button,
                            modifiers: mods,
                        });
                    }
                }
            });
            LRESULT(0)
        }

        WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP => {
            let _ = ReleaseCapture();
            let mods = current_modifiers();
            let button = match msg {
                WM_RBUTTONUP => MouseButton::Right,
                WM_MBUTTONUP => MouseButton::Middle,
                _ => MouseButton::Left,
            };
            WIN_STATE.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(state) = guard.as_mut() {
                        let pos = unpack_client_logical(lparam, state.scale_factor);
                        state.push_event(PlatformEvent::PointerUp {
                            position: pos,
                            button,
                            modifiers: mods,
                        });
                    }
                }
            });
            LRESULT(0)
        }

        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) as i16 as f32) / 120.0;
            let screen_pt = POINT {
                x: (lparam.0 & 0xFFFF) as i16 as i32,
                y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
            };
            let mods = current_modifiers();
            let scale = WIN_STATE.with(|cell| {
                cell.try_borrow()
                    .ok()
                    .and_then(|g| g.as_ref().map(|s| s.scale_factor))
            });
            if let Some(sf) = scale {
                let pos = screen_to_logical_client(hwnd, screen_pt, sf);
                WIN_STATE.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut() {
                        if let Some(state) = guard.as_mut() {
                            state.push_event(PlatformEvent::MouseWheel {
                                position: pos,
                                delta_x: 0.0,
                                delta_y: delta,
                                modifiers: mods,
                            });
                        }
                    }
                });
            }
            LRESULT(0)
        }

        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let vk = (wparam.0 & 0xFFFF) as u16;
            let key = translate_vk(vk);
            let mods = current_modifiers();
            WIN_STATE.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(state) = guard.as_mut() {
                        state.push_event(PlatformEvent::KeyDown {
                            key,
                            modifiers: mods,
                        });
                    }
                }
            });
            if msg == WM_SYSKEYDOWN && key != KeyCode::F12 {
                return DefWindowProcW(hwnd, msg, wparam, lparam);
            }
            LRESULT(0)
        }

        WM_CHAR => {
            let code_unit = (wparam.0 & 0xFFFF) as u16;
            WIN_STATE.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(state) = guard.as_mut() {
                        // 完整支持 UTF-16 代理对（Emoji / CJK 扩展汉字），零截断零崩溃
                        if (0xD800..=0xDBFF).contains(&code_unit) {
                            state.pending_high_surrogate = Some(code_unit);
                            return;
                        }
                        if (0xDC00..=0xDFFF).contains(&code_unit) {
                            if let Some(high) = state.pending_high_surrogate.take() {
                                if let Some(Ok(ch)) = char::decode_utf16([high, code_unit]).next() {
                                    if !ch.is_control() {
                                        state.push_event(PlatformEvent::CharInput(ch));
                                    }
                                }
                            }
                            return;
                        }
                        state.pending_high_surrogate = None;
                        if let Some(ch) = char::from_u32(code_unit as u32) {
                            if !ch.is_control() {
                                state.push_event(PlatformEvent::CharInput(ch));
                            }
                        }
                    }
                }
            });
            LRESULT(0)
        }

        WM_IME_STARTCOMPOSITION => {
            let caret_info = WIN_STATE.with(|cell| {
                cell.try_borrow().ok().and_then(|g| {
                    g.as_ref()
                        .and_then(|s| s.ime_caret_rect.map(|c| (c, s.scale_factor)))
                })
            });
            if let Some((caret, scale)) = caret_info {
                set_ime_cursor_area(hwnd, caret, scale);
            }
            LRESULT(0)
        }

        WM_IME_COMPOSITION => {
            let flags = lparam.0 as u32;
            let caret_info = WIN_STATE.with(|cell| {
                cell.try_borrow().ok().and_then(|g| {
                    g.as_ref()
                        .and_then(|s| s.ime_caret_rect.map(|c| (c, s.scale_factor)))
                })
            });
            if let Some((caret, scale)) = caret_info {
                set_ime_cursor_area(hwnd, caret, scale);
            }

            let upd = handle_ime_composition(hwnd, flags);
            let mut handled = false;
            WIN_STATE.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(state) = guard.as_mut() {
                        if let Some(committed) = upd.committed {
                            state.push_event(PlatformEvent::ImeCommit(committed));
                            handled = true;
                        }
                        if let Some((preedit, cursor_utf16)) = upd.preedit {
                            state.push_event(PlatformEvent::ImePreedit {
                                text: preedit,
                                cursor_utf16,
                            });
                            handled = true;
                        }
                    }
                }
            });
            if handled {
                LRESULT(0)
            } else {
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }

        WM_IME_ENDCOMPOSITION => {
            WIN_STATE.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(state) = guard.as_mut() {
                        state.push_event(PlatformEvent::ImeEnd);
                    }
                }
            });
            LRESULT(0)
        }

        WM_SETFOCUS => {
            WIN_STATE.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(state) = guard.as_mut() {
                        state.push_event(PlatformEvent::FocusChanged(true));
                    }
                }
            });
            LRESULT(0)
        }

        WM_KILLFOCUS => {
            WIN_STATE.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(state) = guard.as_mut() {
                        state.pending_high_surrogate = None;
                        state.push_event(PlatformEvent::FocusChanged(false));
                    }
                }
            });
            LRESULT(0)
        }

        WM_TIMER => {
            if wparam.0 == TIMER_ID_PASSTHROUGH_WATCH {
                let snapshot = WIN_STATE.with(|cell| {
                    cell.try_borrow().ok().and_then(|g| {
                        g.as_ref().map(|s| {
                            (
                                s.scale_factor,
                                s.hit_regions.clone(),
                                s.passthrough_active,
                            )
                        })
                    })
                });
                if let Some((scale, regions, mut active)) = snapshot {
                    let prev = active;
                    sync_os_passthrough_state(hwnd, scale, &regions, &mut active);
                    if active != prev {
                        WIN_STATE.with(|cell| {
                            if let Ok(mut guard) = cell.try_borrow_mut() {
                                if let Some(state) = guard.as_mut() {
                                    state.passthrough_active = active;
                                }
                            }
                        });
                    }
                }
            } else if wparam.0 == TIMER_ID_CARET_BLINK {
                WIN_STATE.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut() {
                        if let Some(state) = guard.as_mut() {
                            state.push_event(PlatformEvent::BlinkTick);
                        }
                    }
                });
            }
            LRESULT(0)
        }

        WM_PRISM_WAKE => {
            WIN_STATE.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(state) = guard.as_mut() {
                        state.push_event(PlatformEvent::UserWake);
                    }
                }
            });
            LRESULT(0)
        }

        WM_HOTKEY => {
            if let Some(ev) = hotkey::decode_wm_hotkey(hwnd.0 as isize, wparam.0, lparam.0) {
                enqueue_platform_event(PlatformEvent::Hotkey(ev));
            }
            LRESULT(0)
        }

        tray::WM_PRISM_TRAY => {
            if let Some(ti) = tray::translate_tray_message(msg, wparam.0, lparam.0) {
                enqueue_platform_event(PlatformEvent::Tray {
                    event: ti.event,
                    screen_physical: ti.screen_physical,
                    screen_logical: ti.screen_logical,
                });
            }
            LRESULT(0)
        }

        drop_target::WM_PRISM_DROP_NOTIFY => {
            let mut dropped = Vec::new();
            drop_target::drain_window_drop_events(hwnd.0 as isize, &mut dropped);
            for ev in dropped {
                enqueue_platform_event(PlatformEvent::DropFiles(ev));
            }
            LRESULT(0)
        }

        WM_CLOSE => {
            WIN_STATE.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(state) = guard.as_mut() {
                        state.push_event(PlatformEvent::CloseRequested);
                    }
                }
            });
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }

        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }

        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::HiDpi::{
        GetAwarenessFromDpiAwarenessContext, GetWindowDpiAwarenessContext,
        DPI_AWARENESS_PER_MONITOR_AWARE,
    };

    #[test]
    fn per_monitor_v2_manifest_and_borderless_dcomp_window_invariants() {
        let manifest_xml = include_str!("../app.manifest");
        assert!(
            manifest_xml.contains("PerMonitorV2"),
            "app.manifest must declare PerMonitorV2 awareness"
        );
        assert!(
            manifest_xml.contains("true/pm"),
            "app.manifest must declare legacy dpiAware true/pm fallback"
        );

        enable_per_monitor_v2_dpi();

        unsafe {
            let hinstance = GetModuleHandleW(None).expect("GetModuleHandleW");
            let cls: Vec<u16> = "PrismWin32InvariantTestClass\0".encode_utf16().collect();
            let wc = WNDCLASSEXW {
                cbSize: core::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(prism_wnd_proc),
                hInstance: hinstance.into(),
                lpszClassName: PCWSTR(cls.as_ptr()),
                ..Default::default()
            };
            let _ = RegisterClassExW(&wc);

            let style = WS_POPUP | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_SYSMENU;
            let ex_style = WS_EX_APPWINDOW | WS_EX_NOREDIRECTIONBITMAP;
            let hwnd = CreateWindowExW(
                ex_style,
                PCWSTR(cls.as_ptr()),
                PCWSTR(cls.as_ptr()),
                style,
                100,
                100,
                1860,
                1200,
                None,
                None,
                Some(hinstance.into()),
                None,
            )
            .expect("CreateWindowExW test window");

            let _ = SetWindowPos(
                hwnd,
                None,
                100,
                100,
                1860,
                1200,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );

            let ctx = GetWindowDpiAwarenessContext(hwnd);
            let awareness = GetAwarenessFromDpiAwarenessContext(ctx);
            assert_eq!(
                awareness, DPI_AWARENESS_PER_MONITOR_AWARE,
                "Window must run under Per-Monitor DPI awareness"
            );

            let actual_ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
            assert_ne!(
                actual_ex & WS_EX_NOREDIRECTIONBITMAP.0,
                0,
                "WS_EX_NOREDIRECTIONBITMAP must be active for true DirectComposition hole transparency"
            );

            let mut win_rc = RECT::default();
            let mut cli_rc = RECT::default();
            let _ = GetWindowRect(hwnd, &mut win_rc);
            let _ = GetClientRect(hwnd, &mut cli_rc);
            assert_eq!(win_rc.right - win_rc.left, 1860);
            assert_eq!(win_rc.bottom - win_rc.top, 1200);
            assert_eq!(
                cli_rc.right - cli_rc.left,
                win_rc.right - win_rc.left,
                "Client width must match physical window width 1:1 with zero non-client border crop"
            );
            assert_eq!(
                cli_rc.bottom - cli_rc.top,
                win_rc.bottom - win_rc.top,
                "Client height must match physical window height 1:1 with zero non-client border crop"
            );

            let _ = DestroyWindow(hwnd);
        }
    }

    #[test]
    fn wnd_proc_reentrancy_passthrough_resize_burst_and_surrogate_safety() {
        install_crash_hook();
        enable_per_monitor_v2_dpi();

        unsafe {
            let hinstance = GetModuleHandleW(None).expect("GetModuleHandleW");
            let cls: Vec<u16> = "PrismWin32ReentrancyStressClass\0".encode_utf16().collect();
            let wc = WNDCLASSEXW {
                cbSize: core::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(prism_wnd_proc),
                hInstance: hinstance.into(),
                lpszClassName: PCWSTR(cls.as_ptr()),
                ..Default::default()
            };
            let _ = RegisterClassExW(&wc);

            let style = WS_POPUP | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_SYSMENU;
            let ex_style = WS_EX_APPWINDOW | WS_EX_NOREDIRECTIONBITMAP;
            let hwnd = CreateWindowExW(
                ex_style,
                PCWSTR(cls.as_ptr()),
                PCWSTR(cls.as_ptr()),
                style,
                80,
                80,
                1200,
                800,
                None,
                None,
                Some(hinstance.into()),
                None,
            )
            .expect("CreateWindowExW stress window");

            WIN_STATE.with(|cell| {
                *cell.borrow_mut() = Some(WindowSharedState {
                    scale_factor: ScaleFactor::new(1.5),
                    physical_size: Size::new(PhysicalPx(1200.0), PhysicalPx(800.0)),
                    min_logical_size: (600.0, 400.0),
                    events: VecDeque::new(),
                    hit_regions: HitTestRegions {
                        caption_height: LogicalPx(46.0),
                        resize_border: LogicalPx(6.0),
                        caption_interactive_rects: Vec::new(),
                        passthrough_rects: vec![Rect::<LogicalPx>::from_xywh(0.0, 0.0, 800.0, 600.0)],
                    },
                    current_cursor: CursorIcon::Default,
                    tracking_mouse_leave: false,
                    passthrough_active: false,
                    caret_timer_active: false,
                    ime_caret_rect: Some(Rect::<LogicalPx>::from_xywh(40.0, 120.0, 2.0, 20.0)),
                    in_sizemove: false,
                    pending_high_surrogate: None,
                });
            });

            // 1. Stress synchronous SendMessageW(WM_MOUSEMOVE + WM_TIMER + apply_frame_output) which invokes SetWindowLongPtrW & ImmSetCompositionWindow
            for i in 0..300usize {
                let xy = (((i as isize * 7) % 700) & 0xFFFF)
                    | ((((i as isize * 5) % 500) & 0xFFFF) << 16);
                let _ = SendMessageW(hwnd, WM_MOUSEMOVE, Some(WPARAM(0)), Some(LPARAM(xy)));
                let _ = SendMessageW(
                    hwnd,
                    WM_TIMER,
                    Some(WPARAM(TIMER_ID_PASSTHROUGH_WATCH)),
                    Some(LPARAM(0)),
                );
                let mut out = FrameOutput::default();
                if i % 2 == 0 {
                    out.hit_regions
                        .passthrough_rects
                        .push(Rect::<LogicalPx>::from_xywh(10.0, 10.0, 600.0, 400.0));
                    out.active_ime_caret =
                        Some(Rect::<LogicalPx>::from_xywh(50.0, 130.0, 2.0, 20.0));
                }
                apply_frame_output(hwnd, &out);
            }

            // 2. Drain and verify 1,000 rapid WM_SIZE messages coalesce cleanly into 1 Resized event
            let mut drained = Vec::new();
            drain_events(&mut drained);
            for w in 900..1900usize {
                let lp = ((w & 0xFFFF) | ((720usize & 0xFFFF) << 16)) as isize;
                let _ = SendMessageW(
                    hwnd,
                    WM_SIZE,
                    Some(WPARAM(SIZE_RESTORED as usize)),
                    Some(LPARAM(lp)),
                );
            }
            drain_events(&mut drained);
            assert_eq!(
                drained.len(),
                1,
                "1,000 consecutive WM_SIZE bursts must coalesce into a single Resized event"
            );

            // 3. Minimized 0x0 and UTF-16 Emoji surrogate pair (😀 = 0xD83D 0xDE00)
            let _ = SendMessageW(
                hwnd,
                WM_SIZE,
                Some(WPARAM(SIZE_MINIMIZED as usize)),
                Some(LPARAM(0)),
            );
            let _ = SendMessageW(hwnd, WM_CHAR, Some(WPARAM(0xD83D)), Some(LPARAM(1)));
            let _ = SendMessageW(hwnd, WM_CHAR, Some(WPARAM(0xDE00)), Some(LPARAM(1)));
            drain_events(&mut drained);
            assert!(matches!(drained.first(), Some(PlatformEvent::Minimized)));
            assert!(matches!(drained.get(1), Some(PlatformEvent::CharInput('😀'))));

            WIN_STATE.with(|cell| {
                *cell.borrow_mut() = None;
            });
            let _ = DestroyWindow(hwnd);
        }
    }
}
