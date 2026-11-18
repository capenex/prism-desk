//! WM_NCHITTEST 自定义 46px 顶栏拖拽、无边框八向缩放与局部 HTTRANSPARENT 鼠标穿透

use crate::event::HitTestRegions;
use prism_math::{LogicalPx, PhysicalPx, Point, ScaleFactor};
use windows::Win32::Foundation::{HWND, LRESULT, POINT, RECT};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::UI::WindowsAndMessaging::{
    GetClientRect, GetCursorPos, GetWindowLongPtrW, IsZoomed, KillTimer, SetTimer,
    SetWindowLongPtrW, GWL_EXSTYLE, HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT, HTCAPTION, HTCLIENT,
    HTLEFT, HTRIGHT, HTTOP, HTTOPLEFT, HTTOPRIGHT, HTTRANSPARENT, WS_EX_LAYERED, WS_EX_TRANSPARENT,
};

pub const TIMER_ID_PASSTHROUGH_WATCH: usize = 0x5052_0001;

#[inline]
pub fn unpack_screen_point(lparam_raw: isize) -> POINT {
    let x = (lparam_raw & 0xFFFF) as i16 as i32;
    let y = ((lparam_raw >> 16) & 0xFFFF) as i16 as i32;
    POINT { x, y }
}

pub fn screen_to_logical_client(hwnd: HWND, screen_pt: POINT, scale: ScaleFactor) -> Point<LogicalPx> {
    let mut pt = screen_pt;
    unsafe {
        let _ = ScreenToClient(hwnd, &mut pt);
    }
    Point::new(
        PhysicalPx(pt.x as f32).to_logical(scale),
        PhysicalPx(pt.y as f32).to_logical(scale),
    )
}

pub fn is_in_passthrough(regions: &HitTestRegions, logical_pt: Point<LogicalPx>) -> bool {
    regions
        .passthrough_rects
        .iter()
        .any(|r| r.width.0 > 0.0 && r.height.0 > 0.0 && r.contains(logical_pt))
}

/// 计算 WM_NCHITTEST 返回值
pub fn compute_nchittest(
    hwnd: HWND,
    lparam_raw: isize,
    scale: ScaleFactor,
    regions: &HitTestRegions,
) -> LRESULT {
    let screen_pt = unpack_screen_point(lparam_raw);
    let mut client_pt = screen_pt;
    let mut client_rc = RECT::default();
    let is_maximized = unsafe { IsZoomed(hwnd).as_bool() };

    unsafe {
        let _ = ScreenToClient(hwnd, &mut client_pt);
        let _ = GetClientRect(hwnd, &mut client_rc);
    }

    let width_phys = (client_rc.right - client_rc.left).max(1) as f32;
    let height_phys = (client_rc.bottom - client_rc.top).max(1) as f32;
    let x_phys = client_pt.x as f32;
    let y_phys = client_pt.y as f32;

    if x_phys < 0.0 || y_phys < 0.0 || x_phys >= width_phys || y_phys >= height_phys {
        return LRESULT(HTCLIENT as isize);
    }

    let logical_pt = Point::new(
        PhysicalPx(x_phys).to_logical(scale),
        PhysicalPx(y_phys).to_logical(scale),
    );

    // 1. 优先判定局部鼠标穿透镂空区（真实 HTTRANSPARENT）
    if is_in_passthrough(regions, logical_pt) {
        return LRESULT(HTTRANSPARENT as isize);
    }

    // 2. 非最大化状态下支持无边框窗口八向边缘缩放
    if !is_maximized {
        let border = (regions.resize_border.0.max(5.0) * scale.0).round();
        let corner = (border * 2.0).max(12.0);

        let on_left = x_phys < border;
        let on_right = x_phys >= width_phys - border;
        let on_top = y_phys < border;
        let on_bottom = y_phys >= height_phys - border;

        if on_top && x_phys < corner {
            return LRESULT(HTTOPLEFT as isize);
        }
        if on_top && x_phys >= width_phys - corner {
            return LRESULT(HTTOPRIGHT as isize);
        }
        if on_bottom && x_phys < corner {
            return LRESULT(HTBOTTOMLEFT as isize);
        }
        if on_bottom && x_phys >= width_phys - corner {
            return LRESULT(HTBOTTOMRIGHT as isize);
        }
        if on_left {
            return LRESULT(HTLEFT as isize);
        }
        if on_right {
            return LRESULT(HTRIGHT as isize);
        }
        if on_top {
            return LRESULT(HTTOP as isize);
        }
        if on_bottom {
            return LRESULT(HTBOTTOM as isize);
        }
    }

    // 3. 46px 自定义顶栏拖拽（排除顶栏内的交互按钮区）
    if logical_pt.y.0 >= 0.0 && logical_pt.y.0 < regions.caption_height.0 {
        let hit_interactive = regions
            .caption_interactive_rects
            .iter()
            .any(|r| r.contains(logical_pt));
        if !hit_interactive {
            return LRESULT(HTCAPTION as isize);
        }
    }

    LRESULT(HTCLIENT as isize)
}

/// 动态同步跨进程真穿透状态：
/// 当光标进入 `passthrough_rects` 时挂载 `WS_EX_LAYERED | WS_EX_TRANSPARENT` 使点击直达桌面底层窗口；
/// 当光标移出该局部镂空区时立即卸载 `WS_EX_TRANSPARENT` 并销毁探测定时器，保证常规静止时 0 定时器 0% CPU！
pub fn sync_os_passthrough_state(
    hwnd: HWND,
    scale: ScaleFactor,
    regions: &HitTestRegions,
    currently_transparent: &mut bool,
) {
    if regions.passthrough_rects.is_empty() {
        if *currently_transparent {
            set_ex_transparent(hwnd, false);
            *currently_transparent = false;
        }
        return;
    }

    let mut cursor_screen = POINT::default();
    let ok = unsafe { GetCursorPos(&mut cursor_screen).is_ok() };
    if !ok {
        return;
    }

    let mut client_pt = cursor_screen;
    let mut client_rc = RECT::default();
    unsafe {
        let _ = ScreenToClient(hwnd, &mut client_pt);
        let _ = GetClientRect(hwnd, &mut client_rc);
    }

    let inside_client = client_pt.x >= 0
        && client_pt.y >= 0
        && client_pt.x < (client_rc.right - client_rc.left)
        && client_pt.y < (client_rc.bottom - client_rc.top);

    let logical_pt = Point::new(
        PhysicalPx(client_pt.x as f32).to_logical(scale),
        PhysicalPx(client_pt.y as f32).to_logical(scale),
    );

    let should_pass = inside_client && is_in_passthrough(regions, logical_pt);
    if should_pass != *currently_transparent {
        set_ex_transparent(hwnd, should_pass);
        *currently_transparent = should_pass;
    }
}

fn set_ex_transparent(hwnd: HWND, enable: bool) {
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as usize;
        let layered_bits = (WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0) as usize;
        if enable {
            // DirectComposition + WS_EX_NOREDIRECTIONBITMAP 窗口仅挂载 WS_EX_LAYERED | WS_EX_TRANSPARENT 即可将点击透传至桌面底层窗口；
            // 严禁调用 SetLayeredWindowAttributes(LWA_ALPHA=255)，以免覆盖逐像素预乘 Alpha 合成！
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, (ex | layered_bits) as isize);
            let _ = SetTimer(Some(hwnd), TIMER_ID_PASSTHROUGH_WATCH, 16, None);
        } else {
            let new_ex = ex & !layered_bits;
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, new_ex as isize);
            let _ = KillTimer(Some(hwnd), TIMER_ID_PASSTHROUGH_WATCH);
        }
    }
}
