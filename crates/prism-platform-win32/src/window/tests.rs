use super::dpi::{
    enable_per_monitor_v2_dpi, get_dpi_for_monitor, get_dpi_for_system, get_dpi_for_window,
    query_window_dpi_awareness, select_valid_dpi, DEFAULT_DPI,
};
use super::ime::decode_wm_char;
use super::theme::{query_system_theme, SystemThemeInfo};
use super::wndproc::{
    drain_events, prism_wnd_proc, WindowSharedState, TIMER_ID_ANIMATION_PUMP, WIN_STATE,
};
use super::{apply_frame_output, install_crash_hook, FrameOutput};
use crate::event::{CursorIcon, FrameSchedule, HitTestRegions, PlatformEvent, WindowEvent};
use crate::hit_test::TIMER_ID_PASSTHROUGH_WATCH;
use prism_math::{LogicalPx, PhysicalPx, Rect, ScaleFactor, Size};
use std::collections::VecDeque;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTOPRIMARY};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

/// `DPI_AWARENESS_PER_MONITOR_AWARE` 枚举值（本地常量，避免静态导入 `HiDpi`）
const DPI_AWARENESS_PER_MONITOR_AWARE_VAL: i32 = 2;

#[test]
fn per_monitor_v2_manifest_and_borderless_dcomp_window_invariants() {
    let manifest_xml = include_str!("../../app.manifest");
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

        if let Some(awareness) = query_window_dpi_awareness(hwnd) {
            assert_eq!(
                awareness, DPI_AWARENESS_PER_MONITOR_AWARE_VAL,
                "Window must run under Per-Monitor DPI awareness"
            );
        }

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

        let win_dpi = get_dpi_for_window(hwnd);
        assert!(win_dpi >= 96, "get_dpi_for_window should return valid DPI");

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

        let current_theme = query_system_theme();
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
                anim_timer_active: false,
                ime_caret_rect: Some(Rect::<LogicalPx>::from_xywh(40.0, 120.0, 2.0, 20.0)),
                in_sizemove: false,
                pending_high_surrogate: None,
                last_system_theme: current_theme,
            });
        });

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
        assert!(matches!(
            drained.get(1),
            Some(PlatformEvent::CharInput('😀'))
        ));

        WIN_STATE.with(|cell| {
            *cell.borrow_mut() = None;
        });
        let _ = DestroyWindow(hwnd);
    }
}

#[test]
fn dynamic_dpi_resolution_and_fallback_chain() {
    enable_per_monitor_v2_dpi();

    let sys_dpi = get_dpi_for_system();
    assert!((72..=960).contains(&sys_dpi), "unexpected system DPI: {sys_dpi}");

    let primary_mon = unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) };
    let mon_dpi = get_dpi_for_monitor(primary_mon);
    assert!((72..=960).contains(&mon_dpi), "unexpected monitor DPI: {mon_dpi}");

    let null_hwnd_dpi = get_dpi_for_window(HWND::default());
    assert_eq!(null_hwnd_dpi, sys_dpi);

    assert_eq!(select_valid_dpi(&[None, Some(0), Some(144), Some(96)]), 144);
    assert_eq!(select_valid_dpi(&[None, Some(0)]), DEFAULT_DPI);
    assert_eq!(select_valid_dpi(&[]), DEFAULT_DPI);
}

#[test]
fn system_theme_query_change_detection_and_deduplication() {
    let actual = query_system_theme();
    let flipped = SystemThemeInfo {
        dark_mode: !actual.dark_mode,
        high_contrast: actual.high_contrast,
    };

    unsafe {
        let hinstance = GetModuleHandleW(None).expect("GetModuleHandleW");
        let cls: Vec<u16> = "PrismWin32ThemeTestClass\0".encode_utf16().collect();
        let wc = WNDCLASSEXW {
            cbSize: core::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(prism_wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: PCWSTR(cls.as_ptr()),
            ..Default::default()
        };
        let _ = RegisterClassExW(&wc);

        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            PCWSTR(cls.as_ptr()),
            PCWSTR(cls.as_ptr()),
            WS_POPUP,
            0,
            0,
            100,
            100,
            None,
            None,
            Some(hinstance.into()),
            None,
        )
        .expect("CreateWindowExW theme test window");

        WIN_STATE.with(|cell| {
            *cell.borrow_mut() = Some(WindowSharedState {
                scale_factor: ScaleFactor::new(1.0),
                physical_size: Size::new(PhysicalPx(100.0), PhysicalPx(100.0)),
                min_logical_size: (100.0, 100.0),
                events: VecDeque::new(),
                hit_regions: HitTestRegions::default(),
                current_cursor: CursorIcon::Default,
                tracking_mouse_leave: false,
                passthrough_active: false,
                caret_timer_active: false,
                anim_timer_active: false,
                ime_caret_rect: None,
                in_sizemove: false,
                pending_high_surrogate: None,
                last_system_theme: flipped,
            });
        });

        let mut drained = Vec::new();
        // First WM_SETTINGCHANGE observes flipped -> actual, must emit 1 SystemThemeChanged
        let _ = SendMessageW(hwnd, WM_SETTINGCHANGE, Some(WPARAM(0)), Some(LPARAM(0)));
        // Repeated WM_THEMECHANGED with no further change must NOT emit duplicate
        let _ = SendMessageW(hwnd, WM_THEMECHANGED, Some(WPARAM(0)), Some(LPARAM(0)));
        drain_events(&mut drained);
        assert_eq!(drained.len(), 1);
        assert!(matches!(
            drained.first(),
            Some(WindowEvent::SystemThemeChanged(info)) if *info == actual
        ));

        // Verify consecutive SystemThemeChanged events coalesce in push_event
        WIN_STATE.with(|cell| {
            if let Some(state) = cell.borrow_mut().as_mut() {
                state.push_event(PlatformEvent::SystemThemeChanged(flipped));
                state.push_event(PlatformEvent::SystemThemeChanged(actual));
            }
        });
        drain_events(&mut drained);
        assert_eq!(drained.len(), 1);
        assert!(matches!(
            drained.first(),
            Some(PlatformEvent::SystemThemeChanged(info)) if *info == actual
        ));

        WIN_STATE.with(|cell| {
            *cell.borrow_mut() = None;
        });
        let _ = DestroyWindow(hwnd);
    }
}

#[test]
fn wm_char_surrogate_pair_and_control_filtering() {
    let mut pending = None;
    assert_eq!(decode_wm_char(b'A' as u16, &mut pending), Some('A'));
    assert_eq!(decode_wm_char(0x0008, &mut pending), None);
    assert_eq!(decode_wm_char(0xD83D, &mut pending), None);
    assert_eq!(pending, Some(0xD83D));
    assert_eq!(decode_wm_char(0xDE80, &mut pending), Some('🚀'));
    assert_eq!(pending, None);
}

#[test]
fn on_demand_animation_pump_starts_on_continue_and_kills_timer_when_idle() {
    unsafe {
        let hinstance = GetModuleHandleW(None).expect("GetModuleHandleW");
        let cls: Vec<u16> = "PrismWin32AnimPumpTestClass\0".encode_utf16().collect();
        let wc = WNDCLASSEXW {
            cbSize: core::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(prism_wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: PCWSTR(cls.as_ptr()),
            ..Default::default()
        };
        let _ = RegisterClassExW(&wc);
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            PCWSTR(cls.as_ptr()),
            PCWSTR(cls.as_ptr()),
            WS_POPUP,
            0,
            0,
            120,
            120,
            None,
            None,
            Some(hinstance.into()),
            None,
        )
        .expect("CreateWindowExW anim pump window");

        WIN_STATE.with(|cell| {
            *cell.borrow_mut() = Some(WindowSharedState {
                scale_factor: ScaleFactor::new(1.0),
                physical_size: Size::new(PhysicalPx(120.0), PhysicalPx(120.0)),
                min_logical_size: (100.0, 100.0),
                events: VecDeque::new(),
                hit_regions: HitTestRegions::default(),
                current_cursor: CursorIcon::Default,
                tracking_mouse_leave: false,
                passthrough_active: false,
                caret_timer_active: false,
                anim_timer_active: false,
                ime_caret_rect: None,
                in_sizemove: false,
                pending_high_surrogate: None,
                last_system_theme: query_system_theme(),
            });
        });

        // 1. ContinueAnimation -> 启动 ~8ms 动效泵定时器
        let anim_out = FrameOutput {
            schedule: FrameSchedule::ContinueAnimation,
            ..Default::default()
        };
        apply_frame_output(hwnd, &anim_out);
        let active_after_start =
            WIN_STATE.with(|c| c.borrow().as_ref().map(|s| s.anim_timer_active).unwrap_or(false));
        assert!(active_after_start, "ContinueAnimation must activate TIMER_ID_ANIMATION_PUMP");

        // 2. WM_TIMER(TIMER_ID_ANIMATION_PUMP) -> 精准投递 RedrawRequested
        let _ = SendMessageW(
            hwnd,
            WM_TIMER,
            Some(WPARAM(TIMER_ID_ANIMATION_PUMP)),
            Some(LPARAM(0)),
        );
        let mut drained = Vec::new();
        drain_events(&mut drained);
        assert!(
            matches!(drained.first(), Some(PlatformEvent::RedrawRequested)),
            "Animation pump timer must enqueue RedrawRequested"
        );

        // 3. SleepUntilEvent -> 立刻 KillTimer 彻底停泵，回归 0.000% 空闲 CPU
        let idle_out = FrameOutput {
            schedule: FrameSchedule::SleepUntilEvent,
            ..Default::default()
        };
        apply_frame_output(hwnd, &idle_out);
        let active_after_stop =
            WIN_STATE.with(|c| c.borrow().as_ref().map(|s| s.anim_timer_active).unwrap_or(true));
        assert!(!active_after_stop, "SleepUntilEvent must immediately KillTimer and deactivate pump");

        WIN_STATE.with(|cell| {
            *cell.borrow_mut() = None;
        });
        let _ = DestroyWindow(hwnd);
    }
}
