//! 系统 I/O 隔离封装：原生剪贴板、跨线程唤醒句柄、WebView2 Runtime 注册表探测与进程探测

use std::path::PathBuf;
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{HANDLE, HGLOBAL, HWND, LPARAM, WPARAM};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Registry::{
    RegGetValueW, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ,
};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

pub const WM_PRISM_WAKE: u32 = WM_APP + 42;
const CF_UNICODETEXT_ID: u32 = 13;

/// 跨线程唤醒主消息泵（零轮询唤醒 WaitMessage）
#[derive(Debug, Clone, Copy)]
pub struct WakeHandle {
    hwnd_raw: isize,
}

unsafe impl Send for WakeHandle {}
unsafe impl Sync for WakeHandle {}

impl WakeHandle {
    pub const fn from_raw(hwnd_raw: isize) -> Self {
        Self { hwnd_raw }
    }

    pub fn wake(&self) {
        if self.hwnd_raw != 0 {
            let hwnd = HWND(self.hwnd_raw as *mut core::ffi::c_void);
            unsafe {
                let _ = PostMessageW(Some(hwnd), WM_PRISM_WAKE, WPARAM(0), LPARAM(0));
            }
        }
    }
}

/// 读取系统 Unicode 剪贴板文本
pub fn get_clipboard_text() -> Option<String> {
    unsafe {
        if OpenClipboard(None).is_err() {
            return None;
        }
        let result = (|| {
            let hdata: HANDLE = GetClipboardData(CF_UNICODETEXT_ID).ok()?;
            let hglobal = HGLOBAL(hdata.0);
            let ptr = GlobalLock(hglobal) as *const u16;
            if ptr.is_null() {
                return None;
            }
            let mut len = 0usize;
            while *ptr.add(len) != 0 && len < 1_048_576 {
                len += 1;
            }
            let slice = core::slice::from_raw_parts(ptr, len);
            let text = String::from_utf16_lossy(slice);
            let _ = GlobalUnlock(hglobal);
            Some(text)
        })();
        let _ = CloseClipboard();
        result
    }
}

/// 写入系统 Unicode 剪贴板文本
pub fn set_clipboard_text(text: &str) -> bool {
    unsafe {
        if OpenClipboard(None).is_err() {
            return false;
        }
        let _ = EmptyClipboard();
        let utf16: Vec<u16> = text.encode_utf16().chain(core::iter::once(0)).collect();
        let byte_size = utf16.len() * 2;
        let ok = if let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, byte_size) {
            let dst = GlobalLock(hmem) as *mut u16;
            if !dst.is_null() {
                core::ptr::copy_nonoverlapping(utf16.as_ptr(), dst, utf16.len());
                let _ = GlobalUnlock(hmem);
                SetClipboardData(CF_UNICODETEXT_ID, Some(HANDLE(hmem.0))).is_ok()
            } else {
                false
            }
        } else {
            false
        };
        let _ = CloseClipboard();
        ok
    }
}

#[derive(Debug, Clone)]
pub struct WebView2RuntimeInfo {
    pub version: String,
    pub runtime_dir: Option<PathBuf>,
    pub edge_exe_path: Option<PathBuf>,
}

/// 静默探测系统已安装的 WebView2 Runtime 版本与宿主路径（供 prism-webview-bridge 使用）
pub fn probe_webview2_runtime() -> Option<WebView2RuntimeInfo> {
    let subkeys = [
        (
            HKEY_LOCAL_MACHINE,
            "SOFTWARE\\WOW6432Node\\Microsoft\\EdgeUpdate\\Clients\\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
        ),
        (
            HKEY_LOCAL_MACHINE,
            "SOFTWARE\\Microsoft\\EdgeUpdate\\Clients\\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
        ),
        (
            HKEY_CURRENT_USER,
            "Software\\Microsoft\\EdgeUpdate\\Clients\\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
        ),
    ];

    let mut found_version: Option<String> = None;
    let mut found_location: Option<PathBuf> = None;

    for (root, subkey) in subkeys {
        if let Some(pv) = read_reg_sz(root, subkey, "pv") {
            if !pv.is_empty() && pv != "0.0.0.0" {
                found_location = read_reg_sz(root, subkey, "location").map(PathBuf::from);
                found_version = Some(pv);
                break;
            }
        }
    }

    let edge_candidates = [
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
    ];
    let edge_exe_path = edge_candidates
        .iter()
        .map(PathBuf::from)
        .find(|p| p.is_file());

    if let Some(version) = found_version {
        Some(WebView2RuntimeInfo {
            version,
            runtime_dir: found_location,
            edge_exe_path,
        })
    } else {
        edge_exe_path.map(|edge| WebView2RuntimeInfo {
            version: "system-edge".to_string(),
            runtime_dir: None,
            edge_exe_path: Some(edge),
        })
    }
}

fn read_reg_sz(
    root: windows::Win32::System::Registry::HKEY,
    subkey: &str,
    value_name: &str,
) -> Option<String> {
    let subkey_w: Vec<u16> = subkey.encode_utf16().chain(core::iter::once(0)).collect();
    let val_w: Vec<u16> = value_name
        .encode_utf16()
        .chain(core::iter::once(0))
        .collect();
    let mut buf = [0u16; 512];
    let mut byte_len = (buf.len() * 2) as u32;
    let status = unsafe {
        RegGetValueW(
            root,
            PCWSTR(subkey_w.as_ptr()),
            PCWSTR(val_w.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr() as *mut core::ffi::c_void),
            Some(&mut byte_len),
        )
    };
    if status.is_ok() && byte_len >= 2 {
        let u16_len = (byte_len as usize / 2).saturating_sub(1);
        let s = String::from_utf16_lossy(&buf[..u16_len])
            .trim_end_matches('\0')
            .to_string();
        let _ = PWSTR::null();
        Some(s)
    } else {
        None
    }
}
