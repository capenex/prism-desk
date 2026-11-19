//! 原生自定义壁纸加载与动态 `comdlg32.dll` 文件选择框（零静态 `comdlg32.dll` PE 导入）

use std::collections::hash_map::DefaultHasher;
use std::ffi::c_void;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const MAX_WALLPAPER_BYTES: u64 = 32 * 1024 * 1024;
const OFN_HIDEREADONLY: u32 = 0x0000_0004;
const OFN_NOCHANGEDIR: u32 = 0x0000_0008;
const OFN_PATHMUSTEXIST: u32 = 0x0000_0800;
const OFN_FILEMUSTEXIST: u32 = 0x0000_1000;

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryW(lp_lib_file_name: *const u16) -> isize;
    fn GetProcAddress(h_module: isize, lp_proc_name: *const u8) -> *const c_void;
    fn FreeLibrary(h_lib_module: isize) -> i32;
}

#[repr(C)]
struct OpenFileNameW {
    l_struct_size: u32,
    hwnd_owner: isize,
    h_instance: isize,
    lpstr_filter: *const u16,
    lpstr_custom_filter: *mut u16,
    n_max_cust_filter: u32,
    n_filter_index: u32,
    lpstr_file: *mut u16,
    n_max_file: u32,
    lpstr_file_title: *mut u16,
    n_max_file_title: u32,
    lpstr_initial_dir: *const u16,
    lpstr_title: *const u16,
    flags: u32,
    n_file_offset: u16,
    n_file_extension: u16,
    lpstr_def_ext: *const u16,
    l_cust_data: isize,
    lpfn_hook: isize,
    lp_template_name: *const u16,
    pv_reserved: *mut c_void,
    dw_reserved: u32,
    flags_ex: u32,
}

type GetOpenFileNameWFn = unsafe extern "system" fn(*mut OpenFileNameW) -> i32;

/// 计算非零壁纸缓存键（供 `GlassBackdropCache` 跳过重复解码）
pub fn compute_wallpaper_key(bytes: &[u8]) -> u64 {
    let mut hasher = DefaultHasher::new();
    bytes.len().hash(&mut hasher);
    bytes.hash(&mut hasher);
    let h = hasher.finish();
    if h == 0 { 1 } else { h }
}

/// 从本地路径读取壁纸图片字节（支持 PNG/JPEG/WebP/BMP，限制 `<= 32MB`）
pub fn load_wallpaper_file(path: &Path) -> Result<(u64, Arc<[u8]>, String), String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("无法访问壁纸文件: {e}"))?;
    if !meta.is_file() {
        return Err("所选路径不是普通文件".to_string());
    }
    if meta.len() == 0 {
        return Err("壁纸文件为空".to_string());
    }
    if meta.len() > MAX_WALLPAPER_BYTES {
        return Err("壁纸文件超过 32MB 上限".to_string());
    }
    let raw = std::fs::read(path).map_err(|e| format!("读取壁纸失败: {e}"))?;
    let key = compute_wallpaper_key(&raw);
    let label = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("wallpaper")
        .to_string();
    Ok((key, Arc::from(raw.into_boxed_slice()), label))
}

fn encode_wide_nul(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// 通过运行时 `LoadLibraryW("comdlg32.dll")` + `GetProcAddress("GetOpenFileNameW")` 弹出原生图片选择框
/// （保证 `prism-agent.exe` 静态 PE 导入表中严格 0 个 `comdlg32.dll` 条目）
pub fn open_wallpaper_file_dialog() -> Result<Option<PathBuf>, String> {
    let dll_name = encode_wide_nul("comdlg32.dll");
    let filter: Vec<u16> = "图片文件 (*.png;*.jpg;*.jpeg;*.webp;*.bmp)\0*.png;*.jpg;*.jpeg;*.webp;*.bmp\0所有文件 (*.*)\0*.*\0\0"
        .encode_utf16()
        .collect();
    let title = encode_wide_nul("选择自定义背景壁纸");
    let mut file_buf = vec![0u16; 4096];

    // SAFETY: 全部指针指向本函数栈/堆上在调用期间保持有效的 UTF-16 缓冲区，结构体尺寸严格匹配 Win32 OPENFILENAMEW。
    unsafe {
        let hmod = LoadLibraryW(dll_name.as_ptr());
        if hmod == 0 {
            return Err("无法动态加载 comdlg32.dll".to_string());
        }
        let proc = GetProcAddress(hmod, c"GetOpenFileNameW".as_ptr().cast());
        if proc.is_null() {
            let _ = FreeLibrary(hmod);
            return Err("未找到 GetOpenFileNameW 导出入口".to_string());
        }
        let get_open_file_name: GetOpenFileNameWFn = core::mem::transmute(proc);

        let mut ofn = OpenFileNameW {
            l_struct_size: core::mem::size_of::<OpenFileNameW>() as u32,
            hwnd_owner: 0,
            h_instance: 0,
            lpstr_filter: filter.as_ptr(),
            lpstr_custom_filter: core::ptr::null_mut(),
            n_max_cust_filter: 0,
            n_filter_index: 1,
            lpstr_file: file_buf.as_mut_ptr(),
            n_max_file: file_buf.len() as u32,
            lpstr_file_title: core::ptr::null_mut(),
            n_max_file_title: 0,
            lpstr_initial_dir: core::ptr::null(),
            lpstr_title: title.as_ptr(),
            flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_HIDEREADONLY,
            n_file_offset: 0,
            n_file_extension: 0,
            lpstr_def_ext: core::ptr::null(),
            l_cust_data: 0,
            lpfn_hook: 0,
            lp_template_name: core::ptr::null(),
            pv_reserved: core::ptr::null_mut(),
            dw_reserved: 0,
            flags_ex: 0,
        };

        let ok = get_open_file_name(&mut ofn);
        let _ = FreeLibrary(hmod);

        if ok == 0 {
            return Ok(None);
        }
    }

    let nul_pos = file_buf.iter().position(|&c| c == 0).unwrap_or(file_buf.len());
    if nul_pos == 0 {
        return Ok(None);
    }
    let path_str = String::from_utf16_lossy(&file_buf[..nul_pos]);
    Ok(Some(PathBuf::from(path_str)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_file_name_w_layout_matches_win64_abi() {
        assert_eq!(core::mem::size_of::<OpenFileNameW>(), 152);
        assert_ne!(compute_wallpaper_key(b"sample-wallpaper-png"), 0);
    }
}
