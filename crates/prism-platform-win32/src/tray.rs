//! Stage 2 系统托盘模块：封装 `Shell_NotifyIconW` (`NIM_ADD`/`NIM_MODIFY`/`NIM_DELETE` + `Drop` 自动清理残余图标)
//! 与自定义回调消息 -> 纯数据 `TrayEvent`（附带屏幕物理/逻辑双坐标供上层无边框 GPU 弹出菜单锚定）。
//!
//! 严守铁律 8：仅单向下探引用 `stage2_contract`、`prism_math` 与 `windows`，零兄弟叶模块耦合，非测试代码 0 `unwrap`/`expect`。

use crate::stage2_contract::{TrayEvent, TrayIconSpec, TrayMenuItem};
use core::fmt;
use prism_math::{LogicalPx, PhysicalPx, Point, ScaleFactor};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateBitmap, CreateDIBSection, DeleteObject, MonitorFromPoint, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, DIB_RGB_COLORS, HGDIOBJ, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconIndirect, CreatePopupMenu, DestroyIcon, DestroyMenu, GetCursorPos,
    LoadIconW, PostMessageW, SetForegroundWindow, TrackPopupMenu, HICON, ICONINFO, IDI_APPLICATION,
    MF_CHECKED, MF_GRAYED, MF_SEPARATOR, MF_STRING, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_NONOTIFY,
    TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_APP, WM_CONTEXTMENU, WM_LBUTTONDBLCLK, WM_LBUTTONUP,
    WM_NULL, WM_RBUTTONUP,
};
use windows_core::BOOL;

/// 托盘自定义窗口回调消息号（与 `WM_PRISM_WAKE = WM_APP + 42` 严格错位）
pub const WM_PRISM_TRAY: u32 = WM_APP + 43;

const NIN_SELECT_MSG: u32 = 0x0400;
const NIN_KEYSELECT_MSG: u32 = 0x0401;
const DEFAULT_DPI: u32 = 96;
const MAX_ICON_DIM: u32 = 256;

/// 托盘生命周期与图标光栅错误
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrayError {
    InvalidWindowHandle,
    InvalidIconRgba {
        width: u32,
        height: u32,
        actual_len: usize,
    },
    IconCreationFailed(String),
    ShellNotifyFailed(&'static str),
}

impl fmt::Display for TrayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidWindowHandle => write!(f, "tray owner HWND is null"),
            Self::InvalidIconRgba {
                width,
                height,
                actual_len,
            } => write!(
                f,
                "invalid tray RGBA icon buffer: {width}x{height} with {actual_len} bytes"
            ),
            Self::IconCreationFailed(msg) => write!(f, "failed to create Win32 HICON: {msg}"),
            Self::ShellNotifyFailed(op) => write!(f, "Shell_NotifyIconW({op}) returned FALSE"),
        }
    }
}

impl std::error::Error for TrayError {}

/// 托盘交互数据包：包含纯契约 `TrayEvent` 以及触发瞬间的鼠标屏幕物理/逻辑坐标，供上层 GPU 弹出菜单精准定位
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrayInteraction {
    pub event: TrayEvent,
    pub screen_physical: Point<PhysicalPx>,
    pub screen_logical: Point<LogicalPx>,
    pub scale_factor: ScaleFactor,
}

/// 系统托盘图标宿主：RAII 管理 `Shell_NotifyIconW` 生命周期与自定义 RGBA `HICON` 句柄，`Drop` 必清理残余图标
pub struct TrayIconHost {
    hwnd_raw: isize,
    uid: u32,
    callback_message: u32,
    is_added: bool,
    owned_hicon: Option<isize>,
    spec: TrayIconSpec,
}

impl TrayIconHost {
    /// 创建绑定到指定窗口句柄的托盘宿主（尚未向系统任务栏注册图标，调用 `apply_spec` 生效）
    pub fn new(hwnd_raw: isize, uid: u32) -> Result<Self, TrayError> {
        if hwnd_raw == 0 {
            return Err(TrayError::InvalidWindowHandle);
        }
        Ok(Self {
            hwnd_raw,
            uid,
            callback_message: WM_PRISM_TRAY,
            is_added: false,
            owned_hicon: None,
            spec: TrayIconSpec::default(),
        })
    }

    /// 创建并立即应用初始 `TrayIconSpec`
    pub fn with_spec(hwnd_raw: isize, uid: u32, spec: TrayIconSpec) -> Result<Self, TrayError> {
        let mut host = Self::new(hwnd_raw, uid)?;
        host.apply_spec(spec)?;
        Ok(host)
    }

    #[inline]
    pub fn is_active(&self) -> bool {
        self.is_added
    }

    #[inline]
    pub fn spec(&self) -> &TrayIconSpec {
        &self.spec
    }

    #[inline]
    pub fn callback_message(&self) -> u32 {
        self.callback_message
    }

    /// 声明式同步托盘状态：自动按当前驻留态分派 `NIM_ADD`、`NIM_MODIFY` 或 `NIM_DELETE`
    pub fn apply_spec(&mut self, spec: TrayIconSpec) -> Result<(), TrayError> {
        if !spec.visible {
            self.remove();
            self.spec = spec;
            return Ok(());
        }

        let (resolved_hicon, new_owned_raw) = match &spec.icon_rgba {
            Some(rgba) => {
                let custom = create_hicon_from_rgba(spec.icon_width, spec.icon_height, rgba)?;
                (custom, Some(custom.0 as isize))
            }
            None => {
                let fallback = unsafe { LoadIconW(None, IDI_APPLICATION) }
                    .map_err(|e| TrayError::IconCreationFailed(e.to_string()))?;
                (fallback, None)
            }
        };

        let nid = NOTIFYICONDATAW {
            cbSize: core::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: HWND(self.hwnd_raw as *mut core::ffi::c_void),
            uID: self.uid,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: self.callback_message,
            hIcon: resolved_hicon,
            szTip: encode_tooltip_utf16(&spec.tooltip),
            ..Default::default()
        };

        let ok = if self.is_added {
            // 若 Explorer 重启导致原驻留图标丢失，NIM_MODIFY 失败时自动回退 NIM_ADD 自愈
            unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid) }.as_bool()
                || unsafe { Shell_NotifyIconW(NIM_ADD, &nid) }.as_bool()
        } else {
            unsafe { Shell_NotifyIconW(NIM_ADD, &nid) }.as_bool()
        };

        if !ok {
            if let Some(raw) = new_owned_raw {
                unsafe { let _ = DestroyIcon(HICON(raw as *mut core::ffi::c_void)); }
            }
            let op = if self.is_added { "NIM_MODIFY" } else { "NIM_ADD" };
            return Err(TrayError::ShellNotifyFailed(op));
        }

        self.destroy_owned_icon();
        self.owned_hicon = new_owned_raw;
        self.is_added = true;
        self.spec = spec;
        Ok(())
    }

    pub fn remove(&mut self) -> bool {
        let mut removed = false;
        if self.is_added {
            let nid = NOTIFYICONDATAW {
                cbSize: core::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: HWND(self.hwnd_raw as *mut core::ffi::c_void),
                uID: self.uid,
                ..Default::default()
            };
            removed = unsafe { Shell_NotifyIconW(NIM_DELETE, &nid) }.as_bool();
            self.is_added = false;
        }
        self.destroy_owned_icon();
        removed
    }

    pub fn show_native_popup_menu(&self, screen_phys: Point<PhysicalPx>) -> Option<TrayEvent> {
        if self.spec.menu.is_empty() {
            return None;
        }
        let hmenu = unsafe { CreatePopupMenu() }.ok()?;
        for item in &self.spec.menu {
            match item {
                TrayMenuItem::Separator => {
                    let _ = unsafe { AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null()) };
                }
                TrayMenuItem::Action { id, label, enabled, checked } => {
                    let mut flags = MF_STRING;
                    if !*enabled { flags |= MF_GRAYED; }
                    if *checked { flags |= MF_CHECKED; }
                    let wide: Vec<u16> = label
                        .encode_utf16()
                        .filter(|&u| u != 0)
                        .chain(core::iter::once(0))
                        .collect();
                    let _ = unsafe { AppendMenuW(hmenu, flags, *id as usize, PCWSTR(wide.as_ptr())) };
                }
            }
        }

        let hwnd = HWND(self.hwnd_raw as *mut core::ffi::c_void);
        let selected_cmd = unsafe {
            let _ = SetForegroundWindow(hwnd);
            let cmd = TrackPopupMenu(
                hmenu,
                TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_LEFTALIGN | TPM_BOTTOMALIGN,
                screen_phys.x.0.round() as i32,
                screen_phys.y.0.round() as i32,
                None,
                hwnd,
                None,
            );
            let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
            let _ = DestroyMenu(hmenu);
            cmd.0 as u32
        };

        if selected_cmd != 0 {
            Some(TrayEvent::MenuSelected { id: selected_cmd })
        } else {
            None
        }
    }

    fn destroy_owned_icon(&mut self) {
        if let Some(raw) = self.owned_hicon.take() {
            if raw != 0 {
                unsafe {
                    let _ = DestroyIcon(HICON(raw as *mut core::ffi::c_void));
                }
            }
        }
    }
}

impl Drop for TrayIconHost {
    fn drop(&mut self) {
        let _ = self.remove();
    }
}

/// 将 `TrayIconSpec::tooltip` 安全编码进 `NOTIFYICONDATAW::szTip` (`[u16; 128]`)，绝不劈裂末尾 UTF-16 代理对
pub fn encode_tooltip_utf16(tooltip: &str) -> [u16; 128] {
    let mut buf = [0u16; 128];
    let mut cursor = 0usize;
    let mut unit_buf = [0u16; 2];
    for ch in tooltip.chars() {
        if ch == '\0' {
            break;
        }
        let encoded = ch.encode_utf16(&mut unit_buf);
        if cursor + encoded.len() > 127 {
            break;
        }
        buf[cursor..cursor + encoded.len()].copy_from_slice(encoded);
        cursor += encoded.len();
    }
    buf
}

/// 将托盘回调 `lParam` 低 16 位鼠标动作码映射为纯契约 `TrayEvent`（同时兼容经典与 V4 托盘消息布局）
#[inline]
pub fn decode_tray_lparam(lparam_raw: isize) -> Option<TrayEvent> {
    let mouse_msg = ((lparam_raw as usize) & 0xFFFF) as u32;
    match mouse_msg {
        WM_LBUTTONUP | NIN_SELECT_MSG | NIN_KEYSELECT_MSG => Some(TrayEvent::LeftClick),
        WM_LBUTTONDBLCLK => Some(TrayEvent::DoubleClick),
        WM_RBUTTONUP | WM_CONTEXTMENU => Some(TrayEvent::RightClick),
        _ => None,
    }
}

/// 屏幕物理像素点结合目标显示器有效 DPI 换算为逻辑坐标（纯函数，供测试与运行时共享）
#[inline]
pub fn screen_physical_to_logical(
    phys_x: i32,
    phys_y: i32,
    dpi: u32,
) -> (Point<PhysicalPx>, Point<LogicalPx>, ScaleFactor) {
    let valid_dpi = if dpi >= 48 { dpi } else { DEFAULT_DPI };
    let sf = ScaleFactor::from_dpi(valid_dpi);
    let phys = Point::new(PhysicalPx(phys_x as f32), PhysicalPx(phys_y as f32));
    let logical = phys.to_logical(sf);
    (phys, logical, sf)
}

/// 查询当前鼠标光标的屏幕物理坐标、所在显示器 DPI 缩放比与逻辑坐标
pub fn query_cursor_screen_coords() -> (Point<PhysicalPx>, Point<LogicalPx>, ScaleFactor) {
    let mut pt = POINT::default();
    let _ = unsafe { GetCursorPos(&mut pt) };
    let mut dpi_x = DEFAULT_DPI;
    let mut dpi_y = DEFAULT_DPI;
    unsafe {
        let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        if !hmon.is_invalid() {
            let _ = GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y);
        }
    }
    screen_physical_to_logical(pt.x, pt.y, dpi_x)
}

/// 供 `WndProc` 调用的极薄托盘消息翻译入口：将 `WM_PRISM_TRAY` 转换为含屏幕物理/逻辑坐标的 `TrayInteraction`
pub fn translate_tray_message(
    msg: u32,
    _wparam_raw: usize,
    lparam_raw: isize,
) -> Option<TrayInteraction> {
    if msg != WM_PRISM_TRAY {
        return None;
    }
    let event = decode_tray_lparam(lparam_raw)?;
    let (screen_physical, screen_logical, scale_factor) = query_cursor_screen_coords();
    Some(TrayInteraction {
        event,
        screen_physical,
        screen_logical,
        scale_factor,
    })
}

/// 从顶向下 RGBA8 像素数组构造 32-bpp Alpha 通道原生 `HICON`（内部临时 GDI 位图创建完即销毁，零句柄泄漏）
fn create_hicon_from_rgba(width: u32, height: u32, rgba: &[u8]) -> Result<HICON, TrayError> {
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|px| px.checked_mul(4))
        .unwrap_or(0);
    if width == 0
        || height == 0
        || width > MAX_ICON_DIM
        || height > MAX_ICON_DIM
        || rgba.len() != expected
    {
        return Err(TrayError::InvalidIconRgba {
            width,
            height,
            actual_len: rgba.len(),
        });
    }

    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: core::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            biHeight: -(height as i32), // top-down DIB
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            biSizeImage: expected as u32,
            ..Default::default()
        },
        ..Default::default()
    };

    let mut bits_ptr: *mut core::ffi::c_void = core::ptr::null_mut();
    let hbm_color = unsafe { CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0) }
        .map_err(|e| TrayError::IconCreationFailed(e.to_string()))?;

    if bits_ptr.is_null() {
        unsafe {
            let _ = DeleteObject(HGDIOBJ(hbm_color.0));
        }
        return Err(TrayError::IconCreationFailed(
            "CreateDIBSection returned null bits".to_string(),
        ));
    }

    unsafe {
        let dst = core::slice::from_raw_parts_mut(bits_ptr as *mut u8, expected);
        for (src_px, dst_px) in rgba.chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
            dst_px[0] = src_px[2]; // B
            dst_px[1] = src_px[1]; // G
            dst_px[2] = src_px[0]; // R
            dst_px[3] = src_px[3]; // A
        }
    }

    let hbm_mask = unsafe { CreateBitmap(width as i32, height as i32, 1, 1, None) };
    if hbm_mask.is_invalid() {
        unsafe {
            let _ = DeleteObject(HGDIOBJ(hbm_color.0));
        }
        return Err(TrayError::IconCreationFailed(
            "CreateBitmap mask failed".to_string(),
        ));
    }

    let icon_info = ICONINFO {
        fIcon: BOOL(1),
        xHotspot: 0,
        yHotspot: 0,
        hbmMask: hbm_mask,
        hbmColor: hbm_color,
    };

    let hicon_res = unsafe { CreateIconIndirect(&icon_info) }
        .map_err(|e| TrayError::IconCreationFailed(e.to_string()));

    unsafe {
        let _ = DeleteObject(HGDIOBJ(hbm_mask.0));
        let _ = DeleteObject(HGDIOBJ(hbm_color.0));
    }

    hicon_res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_lparam_mapping_and_dpi_coordinate_conversion() {
        assert_eq!(
            decode_tray_lparam(WM_LBUTTONUP as isize),
            Some(TrayEvent::LeftClick)
        );
        assert_eq!(
            decode_tray_lparam(NIN_SELECT_MSG as isize),
            Some(TrayEvent::LeftClick)
        );
        assert_eq!(
            decode_tray_lparam(WM_LBUTTONDBLCLK as isize),
            Some(TrayEvent::DoubleClick)
        );
        assert_eq!(
            decode_tray_lparam(WM_RBUTTONUP as isize),
            Some(TrayEvent::RightClick)
        );
        assert_eq!(
            decode_tray_lparam(WM_CONTEXTMENU as isize),
            Some(TrayEvent::RightClick)
        );
        assert_eq!(decode_tray_lparam(0x0200 /* WM_MOUSEMOVE */), None);
        assert_eq!(translate_tray_message(WM_APP + 1, 1, WM_RBUTTONUP as isize), None);

        let ti = translate_tray_message(WM_PRISM_TRAY, 1, WM_RBUTTONUP as isize).unwrap();
        assert_eq!(ti.event, TrayEvent::RightClick);

        // 150% DPI (144): (1500, 900) physical -> (1000.0, 600.0) logical
        let (phys, log, sf) = screen_physical_to_logical(1500, 900, 144);
        assert_eq!(phys, Point::new(PhysicalPx(1500.0), PhysicalPx(900.0)));
        assert_eq!(log, Point::new(LogicalPx(1000.0), LogicalPx(600.0)));
        assert_eq!(sf.dpi(), 144);
    }

    #[test]
    fn tooltip_utf16_truncation_never_splits_surrogate_pair() {
        // 126 ASCII chars + 1 astral emoji (2 UTF-16 code units = 128 > max 127 content units)
        let prefix = "A".repeat(126);
        let input = format!("{prefix}🚀");
        let buf = encode_tooltip_utf16(&input);
        assert_eq!(buf[125], u16::from(b'A'));
        // Emoji must be cleanly omitted rather than leaving a dangling 0xD83D high surrogate at buf[126]!
        assert_eq!(buf[126], 0);
        assert_eq!(buf[127], 0);
        let decoded = String::from_utf16(&buf[..126]).unwrap();
        assert_eq!(decoded, prefix);
    }

    #[test]
    fn tray_null_hwnd_and_rgba_hicon_validation() {
        assert!(matches!(
            TrayIconHost::new(0, 1),
            Err(TrayError::InvalidWindowHandle)
        ));
        assert!(matches!(
            create_hicon_from_rgba(16, 16, &[0u8; 10]),
            Err(TrayError::InvalidIconRgba { .. })
        ));

        // Valid 16x16 RGBA HICON creation & clean DestroyIcon
        let rgba = vec![128u8; 16 * 16 * 4];
        let hicon = create_hicon_from_rgba(16, 16, &rgba).unwrap();
        assert!(!hicon.is_invalid());
        unsafe {
            DestroyIcon(hicon).unwrap();
        }
    }
}
