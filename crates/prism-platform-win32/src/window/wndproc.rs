//! 零重入 Win32 窗口过程（`prism_wnd_proc`）、线程局部共享状态与输入/坐标翻译。
//! 单向依赖 `dpi`、`theme`、`ime` 三个叶模块，严禁持有 `WIN_STATE` 借用期间调用可能同步触发重入的 Win32 API。

use super::{dpi, drop_files, ime, theme::{self, SystemThemeInfo}};
use crate::event::{
    CursorIcon, FrameSchedule, HitTestRegions, KeyCode, MouseButton, PlatformEvent,
};
use crate::hit_test::{
    compute_nchittest, screen_to_logical_client, sync_os_passthrough_state, unpack_screen_point,
    TIMER_ID_PASSTHROUGH_WATCH,
};
use crate::system_io::WM_PRISM_WAKE;
use crate::{drop_target, hotkey, tray};
use prism_math::{LogicalPx, PhysicalPx, Point, Rect, ScaleFactor, Size};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT,
};
use windows::Win32::UI::WindowsAndMessaging::*;

pub(crate) const TIMER_ID_CARET_BLINK: usize = 0x5052_0002;
const MAX_QUEUED_PLATFORM_EVENTS: usize = 2048;
const WM_NCMOUSELEAVE_MSG: u32 = 0x02A2;
const WM_MOUSELEAVE_MSG: u32 = 0x02A3;

/// 纯数据窗口状态：严禁在持有 `WIN_STATE` 借用期间调用可能同步触发 `prism_wnd_proc` 的 Win32 API！
pub(crate) struct WindowSharedState {
    pub(crate) scale_factor: ScaleFactor,
    pub(crate) physical_size: Size<PhysicalPx>,
    pub(crate) min_logical_size: (f32, f32),
    pub(crate) events: VecDeque<PlatformEvent>,
    pub(crate) hit_regions: HitTestRegions,
    pub(crate) current_cursor: CursorIcon,
    pub(crate) tracking_mouse_leave: bool,
    pub(crate) passthrough_active: bool,
    pub(crate) caret_timer_active: bool,
    pub(crate) ime_caret_rect: Option<Rect<LogicalPx>>,
    pub(crate) in_sizemove: bool,
    pub(crate) pending_high_surrogate: Option<u16>,
    pub(crate) last_system_theme: SystemThemeInfo,
}

impl WindowSharedState {
    /// 入队平台事件并对高频连续移动/缩放/重绘/主题事件原地合并去重，杜绝模态拖拽事件风暴
    pub(crate) fn push_event(&mut self, ev: PlatformEvent) {
        match (self.events.back_mut(), &ev) {
            (Some(last @ PlatformEvent::Resized { .. }), PlatformEvent::Resized { .. })
            | (Some(last @ PlatformEvent::DpiChanged { .. }), PlatformEvent::DpiChanged { .. })
            | (Some(last @ PlatformEvent::PointerMoved { .. }), PlatformEvent::PointerMoved { .. })
            | (Some(last @ PlatformEvent::SystemThemeChanged(_)), PlatformEvent::SystemThemeChanged(_)) => {
                *last = ev;
                return;
            }
            (Some(PlatformEvent::RedrawRequested), PlatformEvent::RedrawRequested) => return,
            _ => {}
        }
        if self.events.len() >= MAX_QUEUED_PLATFORM_EVENTS {
            let _ = self.events.pop_front();
        }
        self.events.push_back(ev);
    }
}

pub(crate) type LiveFrameRunner = Box<dyn FnMut(HWND) -> FrameSchedule>;

thread_local! {
    pub(crate) static WIN_STATE: RefCell<Option<WindowSharedState>> = const { RefCell::new(None) };
    pub(crate) static LIVE_FRAME_RUNNER: RefCell<Option<LiveFrameRunner>> = const { RefCell::new(None) };
    static TRACKING_NC_MOUSE_LEAVE: Cell<bool> = const { Cell::new(false) };
}

unsafe fn is_cursor_inside_window(hwnd: HWND) -> bool {
    let mut screen_pt = POINT::default();
    if GetCursorPos(&mut screen_pt).is_err() {
        return false;
    }
    if WindowFromPoint(screen_pt) != hwnd {
        return false;
    }
    let mut client_pt = screen_pt;
    let mut client_rc = RECT::default();
    if !ScreenToClient(hwnd, &mut client_pt).as_bool() || GetClientRect(hwnd, &mut client_rc).is_err() {
        return false;
    }
    client_pt.x >= client_rc.left
        && client_pt.y >= client_rc.top
        && client_pt.x < client_rc.right
        && client_pt.y < client_rc.bottom
}

pub(crate) fn with_state<R>(f: impl FnOnce(&WindowSharedState) -> R) -> Option<R> {
    WIN_STATE.with(|cell| cell.try_borrow().ok().and_then(|g| g.as_ref().map(f)))
}

pub(crate) fn with_state_mut<R>(f: impl FnOnce(&mut WindowSharedState) -> R) -> Option<R> {
    WIN_STATE.with(|cell| cell.try_borrow_mut().ok().and_then(|mut g| g.as_mut().map(f)))
}

pub(crate) fn has_queued_events() -> bool {
    with_state(|s| !s.events.is_empty()).unwrap_or(false)
}

pub(crate) fn enqueue_platform_event(ev: PlatformEvent) {
    let _ = with_state_mut(|state| state.push_event(ev));
}

pub(crate) fn drain_events(out: &mut Vec<PlatformEvent>) {
    out.clear();
    let _ = with_state_mut(|state| out.extend(state.events.drain(..)));
}

/// 非重入地驱动一次单帧渲染；若当前正处于外层帧回调中，`try_borrow_mut()` 自动跳过绝不 Panic！
pub(crate) fn invoke_frame_runner(hwnd: HWND) -> Option<FrameSchedule> {
    LIVE_FRAME_RUNNER.with(|cell| {
        cell.try_borrow_mut()
            .ok()
            .and_then(|mut g| g.as_mut().map(|runner| runner(hwnd)))
    })
}

pub(crate) fn apply_cursor_icon(icon: CursorIcon) {
    let id = match icon {
        CursorIcon::Default => IDC_ARROW,
        CursorIcon::Pointer => IDC_HAND,
        CursorIcon::Text => IDC_IBEAM,
        CursorIcon::Grab => IDC_SIZEALL,
        CursorIcon::ColResize => IDC_SIZEWE,
        CursorIcon::RowResize => IDC_SIZENS,
    };
    unsafe {
        if let Ok(hcur) = LoadCursorW(None, id) {
            let _ = SetCursor(Some(hcur));
        }
    }
}

pub(crate) fn refresh_passthrough(
    hwnd: HWND,
    snapshot: Option<(ScaleFactor, HitTestRegions, bool)>,
) {
    if let Some((scale, regions, mut active)) = snapshot {
        let prev = active;
        sync_os_passthrough_state(hwnd, scale, &regions, &mut active);
        if active != prev {
            let _ = with_state_mut(|state| state.passthrough_active = active);
        }
    }
}

#[inline]
fn unpack_client_logical(lparam: LPARAM, scale: ScaleFactor) -> Point<LogicalPx> {
    let x = (lparam.0 & 0xFFFF) as i16 as f32;
    let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
    Point::new(PhysicalPx(x).to_logical(scale), PhysicalPx(y).to_logical(scale))
}

unsafe fn handle_pointer_button(hwnd: HWND, msg: u32, lparam: LPARAM) {
    let (button, is_down) = match msg {
        WM_LBUTTONDOWN => (MouseButton::Left, true),
        WM_RBUTTONDOWN => (MouseButton::Right, true),
        WM_MBUTTONDOWN => (MouseButton::Middle, true),
        WM_RBUTTONUP => (MouseButton::Right, false),
        WM_MBUTTONUP => (MouseButton::Middle, false),
        _ => (MouseButton::Left, false),
    };
    if is_down {
        let _ = SetCapture(hwnd);
    } else {
        let _ = ReleaseCapture();
    }
    let modifiers = ime::current_modifiers();
    let _ = with_state_mut(|state| {
        let position = unpack_client_logical(lparam, state.scale_factor);
        let ev = if is_down {
            PlatformEvent::PointerDown { position, button, modifiers }
        } else {
            PlatformEvent::PointerUp { position, button, modifiers }
        };
        state.push_event(ev);
    });
}

fn sync_current_ime_caret(hwnd: HWND) {
    if let Some(Some((caret, scale))) =
        with_state(|s| s.ime_caret_rect.map(|c| (c, s.scale_factor)))
    {
        ime::sync_ime_caret(hwnd, caret, scale);
    }
}

/// 跨 FFI 异常隔离门禁：严禁任何 Rust Panic 穿越 `extern "system"` 栈边界引发 UB！
pub(crate) unsafe extern "system" fn prism_wnd_proc(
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
            super::log_diagnostic_error(&format!(
                "Intercepted panic across FFI boundary in prism_wnd_proc (msg=0x{msg:04X})"
            ));
            LRESULT(0)
        }
    }
}

unsafe fn prism_wnd_proc_inner(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_NCCALCSIZE => {
            if wparam.0 != 0 && lparam.0 != 0 && IsZoomed(hwnd).as_bool() {
                if let Some(work) = dpi::query_window_monitor_work_area(hwnd) {
                    (*(lparam.0 as *mut NCCALCSIZE_PARAMS)).rgrc[0] = work;
                }
            }
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_GETMINMAXINFO => {
            if lparam.0 != 0 {
                if let Some(pt) = with_state(|s| POINT {
                    x: (s.min_logical_size.0 * s.scale_factor.0).round() as i32,
                    y: (s.min_logical_size.1 * s.scale_factor.0).round() as i32,
                }) {
                    (*(lparam.0 as *mut MINMAXINFO)).ptMinTrackSize = pt;
                }
            }
            LRESULT(0)
        }
        WM_NCHITTEST => with_state(|s| (s.scale_factor, s.hit_regions.clone()))
            .map(|(scale, regions)| compute_nchittest(hwnd, lparam.0, scale, &regions))
            .unwrap_or_else(|| DefWindowProcW(hwnd, msg, wparam, lparam)),
        WM_SETCURSOR => {
            if (lparam.0 & 0xFFFF) as u32 == HTCLIENT {
                apply_cursor_icon(with_state(|s| s.current_cursor).unwrap_or(CursorIcon::Default));
                return LRESULT(1);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_ENTERSIZEMOVE => {
            let _ = with_state_mut(|s| s.in_sizemove = true);
            LRESULT(0)
        }
        WM_EXITSIZEMOVE => {
            let _ = with_state_mut(|s| {
                s.in_sizemove = false;
                s.push_event(PlatformEvent::RedrawRequested);
            });
            let _ = invoke_frame_runner(hwnd);
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let new_dpi = (wparam.0 & 0xFFFF) as u32;
            let new_scale = ScaleFactor::from_dpi(if new_dpi > 0 { new_dpi } else { 96 });
            let phys_size = dpi::apply_suggested_dpi_rect_and_size(hwnd, lparam);
            if let Some((caret_opt, live_render)) = with_state_mut(|s| {
                s.scale_factor = new_scale;
                s.physical_size = phys_size;
                s.push_event(PlatformEvent::DpiChanged {
                    scale_factor: new_scale,
                    physical_size: phys_size,
                });
                (s.ime_caret_rect, s.in_sizemove)
            }) {
                if let Some(caret) = caret_opt {
                    ime::sync_ime_caret(hwnd, caret, new_scale);
                }
                if live_render {
                    let _ = invoke_frame_runner(hwnd);
                }
            }
            LRESULT(0)
        }
        WM_SIZE => {
            if wparam.0 == SIZE_MINIMIZED as usize {
                enqueue_platform_event(PlatformEvent::Minimized);
                return LRESULT(0);
            }
            let Some(phys_size) = dpi::query_effective_client_size(hwnd, lparam) else {
                return LRESULT(0);
            };
            let win_dpi = dpi::get_dpi_for_window(hwnd);
            let is_maximized = IsZoomed(hwnd).as_bool();
            let live_render = with_state_mut(|s| {
                if win_dpi > 0 {
                    s.scale_factor = ScaleFactor::from_dpi(win_dpi);
                }
                s.physical_size = phys_size;
                let scale_factor = s.scale_factor;
                s.push_event(PlatformEvent::Resized { physical_size: phys_size, scale_factor, is_maximized });
                s.in_sizemove
            })
            .unwrap_or(false);
            if live_render {
                let _ = invoke_frame_runner(hwnd);
            }
            LRESULT(0)
        }
        WM_PAINT => {
            let live_render = with_state_mut(|s| {
                s.push_event(PlatformEvent::RedrawRequested);
                s.in_sizemove
            })
            .unwrap_or(false);
            let res = DefWindowProcW(hwnd, msg, wparam, lparam);
            if live_render {
                let _ = invoke_frame_runner(hwnd);
            }
            res
        }
        WM_MOUSEMOVE => {
            let modifiers = ime::current_modifiers();
            if let Some((need_track, snap)) = with_state_mut(|s| {
                let need_track = !s.tracking_mouse_leave;
                s.tracking_mouse_leave = true;
                let position = unpack_client_logical(lparam, s.scale_factor);
                s.push_event(PlatformEvent::PointerMoved { position, modifiers });
                (need_track, (s.scale_factor, s.hit_regions.clone(), s.passthrough_active))
            }) {
                if need_track {
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: core::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    let _ = TrackMouseEvent(&mut tme);
                }
                refresh_passthrough(hwnd, Some(snap));
            }
            LRESULT(0)
        }
        WM_NCMOUSEMOVE => {
            let modifiers = ime::current_modifiers();
            let screen_pt = unpack_screen_point(lparam.0);
            if let Some(scale) = with_state(|s| s.scale_factor) {
                let position = screen_to_logical_client(hwnd, screen_pt, scale);
                if let Some(snap) = with_state_mut(|s| {
                    s.push_event(PlatformEvent::PointerMoved { position, modifiers });
                    (s.scale_factor, s.hit_regions.clone(), s.passthrough_active)
                }) {
                    let need_nc_track = TRACKING_NC_MOUSE_LEAVE.with(|flag| {
                        let need = !flag.get();
                        flag.set(true);
                        need
                    });
                    if need_nc_track {
                        let mut tme = TRACKMOUSEEVENT {
                            cbSize: core::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE | TME_NONCLIENT,
                            hwndTrack: hwnd,
                            dwHoverTime: 0,
                        };
                        let _ = TrackMouseEvent(&mut tme);
                    }
                    refresh_passthrough(hwnd, Some(snap));
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_MOUSELEAVE_MSG | WM_NCMOUSELEAVE_MSG => {
            if msg == WM_NCMOUSELEAVE_MSG {
                TRACKING_NC_MOUSE_LEAVE.with(|flag| flag.set(false));
            } else {
                let _ = with_state_mut(|s| s.tracking_mouse_leave = false);
            }
            if !is_cursor_inside_window(hwnd) {
                TRACKING_NC_MOUSE_LEAVE.with(|flag| flag.set(false));
                let _ = with_state_mut(|s| {
                    s.tracking_mouse_leave = false;
                    s.push_event(PlatformEvent::PointerLeft);
                });
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONUP
        | WM_MBUTTONUP => {
            handle_pointer_button(hwnd, msg, lparam);
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta_y = ((wparam.0 >> 16) as i16 as f32) / 120.0;
            let screen_pt = POINT {
                x: (lparam.0 & 0xFFFF) as i16 as i32,
                y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
            };
            let modifiers = ime::current_modifiers();
            if let Some(sf) = with_state(|s| s.scale_factor) {
                let position = screen_to_logical_client(hwnd, screen_pt, sf);
                enqueue_platform_event(PlatformEvent::MouseWheel { position, delta_x: 0.0, delta_y, modifiers });
            }
            LRESULT(0)
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let key = ime::translate_vk((wparam.0 & 0xFFFF) as u16);
            enqueue_platform_event(PlatformEvent::KeyDown { key, modifiers: ime::current_modifiers() });
            if msg == WM_SYSKEYDOWN && key != KeyCode::F12 {
                return DefWindowProcW(hwnd, msg, wparam, lparam);
            }
            LRESULT(0)
        }
        WM_CHAR => {
            let code_unit = (wparam.0 & 0xFFFF) as u16;
            let _ = with_state_mut(|s| {
                if let Some(ch) = ime::decode_wm_char(code_unit, &mut s.pending_high_surrogate) {
                    s.push_event(PlatformEvent::CharInput(ch));
                }
            });
            LRESULT(0)
        }
        WM_IME_STARTCOMPOSITION => {
            sync_current_ime_caret(hwnd);
            LRESULT(0)
        }
        WM_IME_COMPOSITION => {
            sync_current_ime_caret(hwnd);
            let mut ime_events = Vec::with_capacity(2);
            let handled = ime::collect_ime_composition_events(hwnd, lparam.0 as u32, &mut ime_events);
            if !ime_events.is_empty() {
                let _ = with_state_mut(|s| {
                    for ev in ime_events {
                        s.push_event(ev);
                    }
                });
            }
            if handled { LRESULT(0) } else { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_IME_ENDCOMPOSITION => {
            enqueue_platform_event(PlatformEvent::ImeEnd);
            LRESULT(0)
        }
        WM_SETFOCUS => {
            enqueue_platform_event(PlatformEvent::FocusChanged(true));
            LRESULT(0)
        }
        WM_KILLFOCUS => {
            let _ = with_state_mut(|s| {
                s.pending_high_surrogate = None;
                s.push_event(PlatformEvent::FocusChanged(false));
            });
            LRESULT(0)
        }
        WM_SETTINGCHANGE | WM_THEMECHANGED => {
            let current = theme::query_system_theme();
            let _ = with_state_mut(|s| {
                if s.last_system_theme != current {
                    s.last_system_theme = current;
                    s.push_event(PlatformEvent::SystemThemeChanged(current));
                }
            });
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_TIMER => {
            if wparam.0 == TIMER_ID_PASSTHROUGH_WATCH {
                let snap =
                    with_state(|s| (s.scale_factor, s.hit_regions.clone(), s.passthrough_active));
                refresh_passthrough(hwnd, snap);
            } else if wparam.0 == TIMER_ID_CARET_BLINK {
                enqueue_platform_event(PlatformEvent::BlinkTick);
            }
            LRESULT(0)
        }
        WM_PRISM_WAKE => {
            enqueue_platform_event(PlatformEvent::UserWake);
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
        WM_DROPFILES => {
            if let Some(ev) = drop_files::handle_wm_dropfiles(hwnd, wparam) {
                enqueue_platform_event(PlatformEvent::DropFiles(ev));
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
            enqueue_platform_event(PlatformEvent::CloseRequested);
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
