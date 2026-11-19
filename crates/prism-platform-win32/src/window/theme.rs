//! 系统主题探测（暗色模式 + 高对比度）与 DWM 窗口外观属性封装。
//! 严守零兄弟依赖：仅依赖 `core` 与 `windows`（不修改根 `Cargo.toml` 特性集）。

use core::ffi::c_void;
use windows::core::PCWSTR;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_DONOTROUND, DWMWCP_ROUND,
};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::UI::WindowsAndMessaging::{
    SystemParametersInfoW, SPI_GETHIGHCONTRAST, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
};

const HCF_HIGHCONTRASTON: u32 = 0x0000_0001;

/// 操作系统级主题与无障碍对比度状态快照
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SystemThemeInfo {
    /// Windows 应用暗色主题是否开启（`AppsUseLightTheme == 0`）
    pub dark_mode: bool,
    /// Windows 高对比度模式是否开启（`HIGHCONTRASTW.dwFlags & HCF_HIGHCONTRASTON != 0`）
    pub high_contrast: bool,
}

/// 本地定义的 Win32 `HIGHCONTRASTW` 布局，避免修改根 `Cargo.toml` 新增 Accessibility feature
#[repr(C)]
struct HighContrastW {
    cb_size: u32,
    dw_flags: u32,
    lpsz_default_scheme: *mut u16,
}

/// 读取 `HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize\AppsUseLightTheme`。
/// `DWORD == 0` 表示暗色模式；键缺失或读取失败时保守默认浅色（`false`）。
fn query_apps_use_dark_mode() -> bool {
    let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize\0"
        .encode_utf16()
        .collect();
    let value_name: Vec<u16> = "AppsUseLightTheme\0".encode_utf16().collect();

    let mut data: u32 = 1;
    let mut byte_len: u32 = core::mem::size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            PCWSTR(value_name.as_ptr()),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut data as *mut u32).cast::<c_void>()),
            Some(&mut byte_len),
        )
    };
    if status.is_ok() && byte_len as usize == core::mem::size_of::<u32>() {
        data == 0
    } else {
        false
    }
}

/// 调用 `SystemParametersInfoW(SPI_GETHIGHCONTRAST)` 探测系统高对比度状态。
fn query_high_contrast_enabled() -> bool {
    let mut hc = HighContrastW {
        cb_size: core::mem::size_of::<HighContrastW>() as u32,
        dw_flags: 0,
        lpsz_default_scheme: core::ptr::null_mut(),
    };
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            hc.cb_size,
            Some((&mut hc as *mut HighContrastW).cast::<c_void>()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_ok()
    };
    ok && (hc.dw_flags & HCF_HIGHCONTRASTON) != 0
}

/// 查询当前操作系统的暗色模式与高对比度状态。
pub fn query_system_theme() -> SystemThemeInfo {
    SystemThemeInfo {
        dark_mode: query_apps_use_dark_mode(),
        high_contrast: query_high_contrast_enabled(),
    }
}

/// 应用 DWM 暗色标题栏提示与 Win11 原生圆角偏好（兼容 Win10，不支持的属性静默忽略）。
pub(crate) fn apply_dwm_chrome(hwnd: HWND, dark_mode: bool, win10_sim: bool) {
    apply_dwm_dark_mode(hwnd, dark_mode);
    apply_dwm_corner_preference(hwnd, !win10_sim);
}

pub(crate) fn apply_dwm_dark_mode(hwnd: HWND, dark_mode: bool) {
    let dark_val: i32 = if dark_mode { 1 } else { 0 };
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&dark_val as *const i32).cast::<c_void>(),
            core::mem::size_of::<i32>() as u32,
        );
    }
}

pub(crate) fn apply_dwm_corner_preference(hwnd: HWND, enable_win11_round: bool) {
    let pref = if enable_win11_round {
        DWMWCP_ROUND
    } else {
        DWMWCP_DONOTROUND
    };
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &pref as *const _ as *const c_void,
            core::mem::size_of_val(&pref) as u32,
        );
    }
}
