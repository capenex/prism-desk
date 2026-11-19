//! 运行期动态 DPI 解析层：通过 `GetModuleHandleW` / `LoadLibraryW` + `GetProcAddress` + `OnceLock`
//! 延迟绑定 `user32.dll` 与 `shcore.dll` 的 DPI 符号，彻底消除 PE 导入表对 Win10 1703+ 符号的硬依赖，
//! 并在 Win7 / Win8.1 / Win10 / Win11 全版本提供平滑降级链。

use core::ffi::c_void;
use core::mem::transmute;
use std::sync::OnceLock;
use windows::core::{PCSTR, PCWSTR};
use windows::Win32::Foundation::{HMODULE, HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    GetDC, GetDeviceCaps, GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, ReleaseDC,
    HMONITOR, LOGPIXELSX, MONITORINFO, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClientRect, GetCursorPos, SetWindowPos, SWP_NOACTIVATE, SWP_NOZORDER,
};
use prism_math::{PhysicalPx, Size};

pub const DEFAULT_DPI: u32 = 96;

/// `DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2` (`(DPI_AWARENESS_CONTEXT)-4`)
const DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2: isize = -4;
/// `PROCESS_PER_MONITOR_DPI_AWARE` (Win 8.1+ `shcore.dll`)
const PROCESS_PER_MONITOR_DPI_AWARE: i32 = 2;
/// `MDT_EFFECTIVE_DPI` (`MONITOR_DPI_TYPE`)
const MDT_EFFECTIVE_DPI: i32 = 0;
/// `E_ACCESSDENIED` (`HRESULT`), 表示进程 DPI 感知已由 manifest 或先前的调用锁定
const E_ACCESSDENIED_HR: i32 = 0x8007_0005u32 as i32;

type SetProcessDpiAwarenessContextFn = unsafe extern "system" fn(isize) -> i32;
type SetThreadDpiAwarenessContextFn = unsafe extern "system" fn(isize) -> isize;
type SetProcessDpiAwareFn = unsafe extern "system" fn() -> i32;
type GetDpiForWindowFn = unsafe extern "system" fn(HWND) -> u32;
type GetDpiForSystemFn = unsafe extern "system" fn() -> u32;
type SetProcessDpiAwarenessFn = unsafe extern "system" fn(i32) -> i32;
type GetDpiForMonitorFn = unsafe extern "system" fn(HMONITOR, i32, *mut u32, *mut u32) -> i32;

#[cfg(test)]
type GetWindowDpiAwarenessContextFn = unsafe extern "system" fn(HWND) -> isize;
#[cfg(test)]
type GetAwarenessFromDpiAwarenessContextFn = unsafe extern "system" fn(isize) -> i32;

struct DynamicDpiApi {
    set_process_dpi_awareness_context: Option<SetProcessDpiAwarenessContextFn>,
    set_thread_dpi_awareness_context: Option<SetThreadDpiAwarenessContextFn>,
    set_process_dpi_aware: Option<SetProcessDpiAwareFn>,
    get_dpi_for_window: Option<GetDpiForWindowFn>,
    get_dpi_for_system: Option<GetDpiForSystemFn>,
    set_process_dpi_awareness: Option<SetProcessDpiAwarenessFn>,
    get_dpi_for_monitor: Option<GetDpiForMonitorFn>,
    #[cfg(test)]
    get_window_dpi_awareness_context: Option<GetWindowDpiAwarenessContextFn>,
    #[cfg(test)]
    get_awareness_from_dpi_awareness_context: Option<GetAwarenessFromDpiAwarenessContextFn>,
}

static DPI_API: OnceLock<DynamicDpiApi> = OnceLock::new();

fn resolve_module(name_utf16_nul: &[u16]) -> Option<HMODULE> {
    let pcw = PCWSTR(name_utf16_nul.as_ptr());
    unsafe {
        if let Ok(h) = GetModuleHandleW(pcw) {
            if !h.is_invalid() {
                return Some(h);
            }
        }
        LoadLibraryW(pcw).ok().filter(|h| !h.is_invalid())
    }
}

unsafe fn resolve_raw_symbol(module: Option<HMODULE>, name_nul: &'static [u8]) -> Option<*const c_void> {
    let hmod = module?;
    let proc = GetProcAddress(hmod, PCSTR(name_nul.as_ptr()))?;
    let raw = proc as *const c_void;
    if raw.is_null() {
        None
    } else {
        Some(raw)
    }
}

macro_rules! resolve_fn {
    ($module:expr, $name:expr, $ty:ty) => {
        resolve_raw_symbol($module, $name).map(|p| transmute::<*const c_void, $ty>(p))
    };
}

fn load_dpi_api() -> DynamicDpiApi {
    const USER32_W: &[u16] = &[
        b'u' as u16, b's' as u16, b'e' as u16, b'r' as u16, b'3' as u16, b'2' as u16, b'.' as u16,
        b'd' as u16, b'l' as u16, b'l' as u16, 0,
    ];
    const SHCORE_W: &[u16] = &[
        b's' as u16, b'h' as u16, b'c' as u16, b'o' as u16, b'r' as u16, b'e' as u16, b'.' as u16,
        b'd' as u16, b'l' as u16, b'l' as u16, 0,
    ];

    let user32 = resolve_module(USER32_W);
    let shcore = resolve_module(SHCORE_W);

    unsafe {
        DynamicDpiApi {
            set_process_dpi_awareness_context: resolve_fn!(
                user32,
                b"SetProcessDpiAwarenessContext\0",
                SetProcessDpiAwarenessContextFn
            ),
            set_thread_dpi_awareness_context: resolve_fn!(
                user32,
                b"SetThreadDpiAwarenessContext\0",
                SetThreadDpiAwarenessContextFn
            ),
            set_process_dpi_aware: resolve_fn!(
                user32,
                b"SetProcessDPIAware\0",
                SetProcessDpiAwareFn
            ),
            get_dpi_for_window: resolve_fn!(user32, b"GetDpiForWindow\0", GetDpiForWindowFn),
            get_dpi_for_system: resolve_fn!(user32, b"GetDpiForSystem\0", GetDpiForSystemFn),
            set_process_dpi_awareness: resolve_fn!(
                shcore,
                b"SetProcessDpiAwareness\0",
                SetProcessDpiAwarenessFn
            ),
            get_dpi_for_monitor: resolve_fn!(shcore, b"GetDpiForMonitor\0", GetDpiForMonitorFn),
            #[cfg(test)]
            get_window_dpi_awareness_context: resolve_fn!(
                user32,
                b"GetWindowDpiAwarenessContext\0",
                GetWindowDpiAwarenessContextFn
            ),
            #[cfg(test)]
            get_awareness_from_dpi_awareness_context: resolve_fn!(
                user32,
                b"GetAwarenessFromDpiAwarenessContext\0",
                GetAwarenessFromDpiAwarenessContextFn
            ),
        }
    }
}

#[inline]
fn dpi_api() -> &'static DynamicDpiApi {
    DPI_API.get_or_init(load_dpi_api)
}

/// 纯函数降级选择：从按优先级排列的候选 DPI 中选取第一个有效正值，均无效时回退 `96`。
#[inline]
pub(crate) fn select_valid_dpi(candidates: &[Option<u32>]) -> u32 {
    for candidate in candidates {
        if let Some(dpi) = *candidate {
            if dpi > 0 {
                return dpi;
            }
        }
    }
    DEFAULT_DPI
}

/// 通过 GDI `GetDeviceCaps(LOGPIXELSX)` 查询系统基础 DPI（Win7 及更早版本终极兜底）。
fn query_gdi_system_dpi() -> Option<u32> {
    unsafe {
        let hdc = GetDC(None);
        if hdc.is_invalid() {
            return None;
        }
        let dpi = GetDeviceCaps(Some(hdc), LOGPIXELSX);
        let _ = ReleaseDC(None, hdc);
        if dpi > 0 {
            Some(dpi as u32)
        } else {
            None
        }
    }
}

/// 按 `SetProcessDpiAwarenessContext(V2)` -> `SetProcessDpiAwareness(PerMonitor)` -> `SetProcessDPIAware()`
/// 启用当前进程与线程的最高可用 DPI 感知级别。
pub fn enable_per_monitor_v2_dpi() {
    let api = dpi_api();

    let mut process_configured = false;
    if let Some(set_proc_ctx) = api.set_process_dpi_awareness_context {
        if unsafe { set_proc_ctx(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) } != 0 {
            process_configured = true;
        }
    }
    if let Some(set_thread_ctx) = api.set_thread_dpi_awareness_context {
        let _ = unsafe { set_thread_ctx(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    }
    if process_configured {
        return;
    }

    if let Some(set_proc_awareness) = api.set_process_dpi_awareness {
        let hr = unsafe { set_proc_awareness(PROCESS_PER_MONITOR_DPI_AWARE) };
        if hr >= 0 || hr == E_ACCESSDENIED_HR {
            return;
        }
    }

    if let Some(set_legacy_aware) = api.set_process_dpi_aware {
        let _ = unsafe { set_legacy_aware() };
    }
}

/// 查询系统全局 DPI：`GetDpiForSystem` -> `GetDeviceCaps(LOGPIXELSX)` -> `96`。
pub fn get_dpi_for_system() -> u32 {
    let api = dpi_api();
    let sys_dpi = api
        .get_dpi_for_system
        .map(|f| unsafe { f() })
        .filter(|&d| d > 0);
    if let Some(dpi) = sys_dpi {
        return dpi;
    }
    select_valid_dpi(&[query_gdi_system_dpi()])
}

/// 查询指定显示器的有效 DPI：`GetDpiForMonitor` -> `GetDpiForSystem` -> `GetDeviceCaps(LOGPIXELSX)` -> `96`。
pub fn get_dpi_for_monitor(hmon: HMONITOR) -> u32 {
    let api = dpi_api();
    if !hmon.is_invalid() {
        if let Some(f) = api.get_dpi_for_monitor {
            let mut dpi_x = 0u32;
            let mut dpi_y = 0u32;
            let hr = unsafe { f(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) };
            if hr >= 0 && dpi_x > 0 {
                return dpi_x;
            }
        }
    }
    get_dpi_for_system()
}

/// 查询指定窗口的有效 DPI：`GetDpiForWindow` -> `GetDpiForMonitor` -> `GetDpiForSystem` -> `GetDeviceCaps(LOGPIXELSX)` -> `96`。
pub fn get_dpi_for_window(hwnd: HWND) -> u32 {
    let api = dpi_api();
    if !hwnd.is_invalid() {
        if let Some(f) = api.get_dpi_for_window {
            let dpi = unsafe { f(hwnd) };
            if dpi > 0 {
                return dpi;
            }
        }
        let hmon = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
        if !hmon.is_invalid() {
            return get_dpi_for_monitor(hmon);
        }
    }
    get_dpi_for_system()
}

/// 查询鼠标当前所在目标显示器的有效 DPI 与工作区矩形，供首帧按物理像素 1:1 创建窗口。
pub(crate) fn query_target_monitor_dpi_and_workarea() -> (u32, RECT) {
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

        (get_dpi_for_monitor(hmon), work_rc)
    }
}

/// 查询指定窗口最近显示器的工作区矩形（供 `WM_NCCALCSIZE` 最大化防溢出裁剪使用）。
pub(crate) fn query_window_monitor_work_area(hwnd: HWND) -> Option<RECT> {
    unsafe {
        let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO {
            cbSize: core::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        GetMonitorInfoW(hmon, &mut mi).as_bool().then_some(mi.rcWork)
    }
}

/// 应用 `WM_DPICHANGED` 推荐矩形并返回更新后的客户区物理尺寸。
pub(crate) unsafe fn apply_suggested_dpi_rect_and_size(hwnd: HWND, lparam: LPARAM) -> Size<PhysicalPx> {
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
    Size::new(
        PhysicalPx((client_rc.right - client_rc.left).max(1) as f32),
        PhysicalPx((client_rc.bottom - client_rc.top).max(1) as f32),
    )
}

/// 读取 `WM_SIZE` 后的有效物理客户区尺寸；任一维度 `< 1` 时返回 `None`。
pub(crate) fn query_effective_client_size(hwnd: HWND, lparam: LPARAM) -> Option<Size<PhysicalPx>> {
    let mut client_rc = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut client_rc);
    }
    let cw = (client_rc.right - client_rc.left) as f32;
    let ch = (client_rc.bottom - client_rc.top) as f32;
    let w = if cw >= 1.0 { cw } else { (lparam.0 & 0xFFFF) as u16 as f32 };
    let h = if ch >= 1.0 { ch } else { ((lparam.0 >> 16) & 0xFFFF) as u16 as f32 };
    (w >= 1.0 && h >= 1.0).then_some(Size::new(PhysicalPx(w), PhysicalPx(h)))
}

/// 仅测试用：通过动态符号探测窗口当前的 `DPI_AWARENESS` 枚举值（避免测试二进制引入静态 HiDpi 绑定）。
#[cfg(test)]
pub(crate) fn query_window_dpi_awareness(hwnd: HWND) -> Option<i32> {
    let api = dpi_api();
    let get_ctx = api.get_window_dpi_awareness_context?;
    let get_awareness = api.get_awareness_from_dpi_awareness_context?;
    unsafe {
        let ctx = get_ctx(hwnd);
        Some(get_awareness(ctx))
    }
}
