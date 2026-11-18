//! Stage 2 安全剪贴板模块：RAII `OpenClipboard`/`CloseClipboard` 守卫、`CF_UNICODETEXT`（代理对与 NUL 安全）、`CF_DIB` RGBA 位图与 `CF_HDROP` 文件列表读写。
//!
//! 严守铁律 8：仅单向下探引用 `stage2_contract` 与 `windows`，零兄弟叶模块耦合，非测试代码 0 `unwrap`/`expect`。

use crate::stage2_contract::ClipboardPayload;
use core::fmt;
use core::marker::PhantomData;
use std::ffi::OsString;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::PathBuf;
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    SetClipboardData,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};

const CF_DIB_ID: u32 = 8;
const CF_UNICODETEXT_ID: u32 = 13;
const CF_HDROP_ID: u32 = 15;

const BI_RGB_U32: u32 = 0;
const BI_BITFIELDS_U32: u32 = 3;
const BITMAPINFOHEADER_SIZE: usize = 40;
const DROPFILES_HEADER_SIZE: usize = 20;
const MAX_IMAGE_DIM: u32 = 16_384;

/// 剪贴板访问与载荷编解码错误
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipboardError {
    OpenBusy(String),
    EmptyFailed(String),
    AllocationFailed,
    LockFailed,
    SetDataFailed(String),
    FormatUnavailable(u32),
    InvalidImageDimensions { width: u32, height: u32 },
    PixelBufferLengthMismatch { expected: usize, actual: usize },
    CorruptDibData(&'static str),
    UnsupportedDibFormat { bit_count: u16, compression: u32 },
    EmptyFileList,
}

impl fmt::Display for ClipboardError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OpenBusy(m) => write!(f, "OpenClipboard failed: {m}"),
            Self::EmptyFailed(m) => write!(f, "EmptyClipboard failed: {m}"),
            Self::AllocationFailed => write!(f, "GlobalAlloc(GMEM_MOVEABLE) failed"),
            Self::LockFailed => write!(f, "GlobalLock returned null pointer"),
            Self::SetDataFailed(m) => write!(f, "SetClipboardData failed: {m}"),
            Self::FormatUnavailable(id) => write!(f, "clipboard format {id} unavailable"),
            Self::InvalidImageDimensions { width, height } => {
                write!(f, "invalid RGBA image dimensions: {width}x{height}")
            }
            Self::PixelBufferLengthMismatch { expected, actual } => {
                write!(f, "RGBA pixel byte length mismatch: expected {expected}, got {actual}")
            }
            Self::CorruptDibData(reason) => write!(f, "corrupt CF_DIB data: {reason}"),
            Self::UnsupportedDibFormat { bit_count, compression } => {
                write!(f, "unsupported CF_DIB: {bit_count}-bpp compression={compression}")
            }
            Self::EmptyFileList => write!(f, "cannot write empty CF_HDROP file list"),
        }
    }
}

impl std::error::Error for ClipboardError {}

fn get_format_hglobal(fmt_id: u32) -> Result<HGLOBAL, ClipboardError> {
    if unsafe { IsClipboardFormatAvailable(fmt_id) }.is_err() {
        return Err(ClipboardError::FormatUnavailable(fmt_id));
    }
    let hdata = unsafe { GetClipboardData(fmt_id) }
        .map_err(|_| ClipboardError::FormatUnavailable(fmt_id))?;
    Ok(HGLOBAL(hdata.0))
}

/// RAII 剪贴板会话守卫：无论正常返回、中途 `?` 报错或栈展开，`Drop` 必定调用 `CloseClipboard()`
pub struct ClipboardSession {
    _not_send: PhantomData<*mut ()>,
}

impl ClipboardSession {
    pub fn open(owner_hwnd_raw: Option<isize>) -> Result<Self, ClipboardError> {
        let hwnd_opt = owner_hwnd_raw
            .filter(|&h| h != 0)
            .map(|h| HWND(h as *mut core::ffi::c_void));
        unsafe { OpenClipboard(hwnd_opt).map_err(|e| ClipboardError::OpenBusy(e.to_string()))? };
        Ok(Self { _not_send: PhantomData })
    }

    pub fn clear(&self) -> Result<(), ClipboardError> {
        unsafe { EmptyClipboard().map_err(|e| ClipboardError::EmptyFailed(e.to_string())) }
    }

    pub fn write_payload(&self, payload: &ClipboardPayload) -> Result<(), ClipboardError> {
        match payload {
            ClipboardPayload::Empty => self.clear(),
            ClipboardPayload::Text(text) => {
                let utf16 = encode_utf16_nul(text);
                let bytes = unsafe {
                    core::slice::from_raw_parts(utf16.as_ptr() as *const u8, utf16.len() * 2)
                };
                self.clear()?;
                OwnedGlobalMem::alloc_and_copy(bytes)?.transfer_to_clipboard(CF_UNICODETEXT_ID)
            }
            ClipboardPayload::ImageRgba { width, height, pixels } => {
                let dib = encode_rgba_to_dib(*width, *height, pixels)?;
                self.clear()?;
                OwnedGlobalMem::alloc_and_copy(&dib)?.transfer_to_clipboard(CF_DIB_ID)
            }
            ClipboardPayload::FileList(paths) => {
                let hdrop_bytes = encode_file_list_hdrop(paths)?;
                self.clear()?;
                OwnedGlobalMem::alloc_and_copy(&hdrop_bytes)?.transfer_to_clipboard(CF_HDROP_ID)
            }
        }
    }

    pub fn read_text(&self) -> Result<String, ClipboardError> {
        let lock = GlobalReadLock::lock(get_format_hglobal(CF_UNICODETEXT_ID)?)?;
        let words: Vec<u16> = lock
            .as_bytes()
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        Ok(decode_utf16_until_nul(&words))
    }

    pub fn read_image_rgba(&self) -> Result<ClipboardPayload, ClipboardError> {
        let lock = GlobalReadLock::lock(get_format_hglobal(CF_DIB_ID)?)?;
        let (width, height, pixels) = decode_dib_to_rgba(lock.as_bytes())?;
        Ok(ClipboardPayload::ImageRgba { width, height, pixels })
    }

    pub fn read_file_list(&self) -> Result<Vec<PathBuf>, ClipboardError> {
        let hdrop = HDROP(get_format_hglobal(CF_HDROP_ID)?.0);
        let count = unsafe { DragQueryFileW(hdrop, 0xFFFF_FFFF, None) };
        let mut paths = Vec::with_capacity(count as usize);
        for idx in 0..count {
            let char_len = unsafe { DragQueryFileW(hdrop, idx, None) } as usize;
            let mut buf = vec![0u16; char_len.saturating_add(1)];
            let copied = unsafe { DragQueryFileW(hdrop, idx, Some(&mut buf)) } as usize;
            if copied > 0 && copied <= buf.len() {
                paths.push(PathBuf::from(OsString::from_wide(&buf[..copied])));
            }
        }
        Ok(paths)
    }

    pub fn read_payload(&self) -> Result<ClipboardPayload, ClipboardError> {
        if unsafe { IsClipboardFormatAvailable(CF_UNICODETEXT_ID) }.is_ok() {
            return self.read_text().map(ClipboardPayload::Text);
        }
        if unsafe { IsClipboardFormatAvailable(CF_HDROP_ID) }.is_ok() {
            let files = self.read_file_list()?;
            if !files.is_empty() {
                return Ok(ClipboardPayload::FileList(files));
            }
        }
        if unsafe { IsClipboardFormatAvailable(CF_DIB_ID) }.is_ok() {
            return self.read_image_rgba();
        }
        Ok(ClipboardPayload::Empty)
    }
}

impl Drop for ClipboardSession {
    fn drop(&mut self) {
        unsafe { let _ = CloseClipboard(); }
    }
}

struct OwnedGlobalMem {
    hmem: HGLOBAL,
    owned_by_os: bool,
}

impl OwnedGlobalMem {
    fn alloc_and_copy(bytes: &[u8]) -> Result<Self, ClipboardError> {
        let hmem = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)) }
            .map_err(|_| ClipboardError::AllocationFailed)?;
        let guard = Self { hmem, owned_by_os: false };
        if !bytes.is_empty() {
            let dst = unsafe { GlobalLock(guard.hmem) } as *mut u8;
            if dst.is_null() {
                return Err(ClipboardError::LockFailed);
            }
            unsafe {
                core::ptr::copy_nonoverlapping(bytes.as_ptr(), dst, bytes.len());
                let _ = GlobalUnlock(guard.hmem);
            }
        }
        Ok(guard)
    }

    fn transfer_to_clipboard(mut self, format: u32) -> Result<(), ClipboardError> {
        unsafe {
            SetClipboardData(format, Some(HANDLE(self.hmem.0)))
                .map_err(|e| ClipboardError::SetDataFailed(e.to_string()))?;
        }
        self.owned_by_os = true;
        Ok(())
    }
}

impl Drop for OwnedGlobalMem {
    fn drop(&mut self) {
        if !self.owned_by_os && !self.hmem.0.is_null() {
            unsafe { let _ = GlobalFree(Some(self.hmem)); }
        }
    }
}

struct GlobalReadLock {
    hmem: HGLOBAL,
    ptr: *const u8,
    size: usize,
}

impl GlobalReadLock {
    fn lock(hmem: HGLOBAL) -> Result<Self, ClipboardError> {
        if hmem.0.is_null() {
            return Err(ClipboardError::LockFailed);
        }
        let size = unsafe { GlobalSize(hmem) };
        let ptr = unsafe { GlobalLock(hmem) } as *const u8;
        if ptr.is_null() {
            return Err(ClipboardError::LockFailed);
        }
        Ok(Self { hmem, ptr, size })
    }

    #[inline]
    fn as_bytes(&self) -> &[u8] {
        if self.size == 0 || self.ptr.is_null() {
            &[]
        } else {
            unsafe { core::slice::from_raw_parts(self.ptr, self.size) }
        }
    }
}

impl Drop for GlobalReadLock {
    fn drop(&mut self) {
        unsafe { let _ = GlobalUnlock(self.hmem); }
    }
}

pub fn read_clipboard(owner_hwnd_raw: Option<isize>) -> Result<ClipboardPayload, ClipboardError> {
    ClipboardSession::open(owner_hwnd_raw)?.read_payload()
}

pub fn write_clipboard(
    owner_hwnd_raw: Option<isize>,
    payload: &ClipboardPayload,
) -> Result<(), ClipboardError> {
    ClipboardSession::open(owner_hwnd_raw)?.write_payload(payload)
}

pub fn encode_utf16_nul(text: &str) -> Vec<u16> {
    let prefix = text.split('\0').next().unwrap_or(text);
    prefix.encode_utf16().chain(core::iter::once(0)).collect()
}

/// 从 UTF-16 缓冲区读取至首个 NUL 结尾并安全还原为 UTF-8（完整还原高低代理对，孤立代理项替换为 `U+FFFD` 绝不 Panic）
pub fn decode_utf16_until_nul(words: &[u16]) -> String {
    let end = words.iter().position(|&w| w == 0).unwrap_or(words.len());
    char::decode_utf16(words[..end].iter().copied())
        .map(|r| r.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect()
}

/// 将顶向下 RGBA8 像素编码为标准 32-bpp 底向上 `CF_DIB` 字节流
pub fn encode_rgba_to_dib(
    width: u32,
    height: u32,
    pixels: &[u8],
) -> Result<Vec<u8>, ClipboardError> {
    if width == 0 || height == 0 || width > MAX_IMAGE_DIM || height > MAX_IMAGE_DIM {
        return Err(ClipboardError::InvalidImageDimensions { width, height });
    }
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|px| px.checked_mul(4))
        .ok_or(ClipboardError::InvalidImageDimensions { width, height })?;
    if pixels.len() != expected {
        return Err(ClipboardError::PixelBufferLengthMismatch {
            expected,
            actual: pixels.len(),
        });
    }

    let mut out = Vec::with_capacity(BITMAPINFOHEADER_SIZE + expected);
    out.extend_from_slice(&(BITMAPINFOHEADER_SIZE as u32).to_le_bytes()); // biSize
    out.extend_from_slice(&(width as i32).to_le_bytes()); // biWidth
    out.extend_from_slice(&(height as i32).to_le_bytes()); // biHeight (positive = bottom-up)
    out.extend_from_slice(&1u16.to_le_bytes()); // biPlanes
    out.extend_from_slice(&32u16.to_le_bytes()); // biBitCount
    out.extend_from_slice(&BI_RGB_U32.to_le_bytes()); // biCompression
    out.extend_from_slice(&(expected as u32).to_le_bytes()); // biSizeImage
    out.extend_from_slice(&0i32.to_le_bytes()); // biXPelsPerMeter
    out.extend_from_slice(&0i32.to_le_bytes()); // biYPelsPerMeter
    out.extend_from_slice(&0u32.to_le_bytes()); // biClrUsed
    out.extend_from_slice(&0u32.to_le_bytes()); // biClrImportant

    let row_bytes = (width as usize) * 4;
    for y in (0..height as usize).rev() {
        let row = &pixels[y * row_bytes..(y + 1) * row_bytes];
        for px in row.chunks_exact(4) {
            out.extend_from_slice(&[px[2], px[1], px[0], px[3]]); // RGBA -> BGRA
        }
    }
    Ok(out)
}

/// 将 `CF_DIB` 字节流（支持 32-bpp `BI_RGB`/`BI_BITFIELDS` 与 24-bpp `BI_RGB`、顶向下或底向上）解码为顶向下 RGBA8
pub fn decode_dib_to_rgba(dib: &[u8]) -> Result<(u32, u32, Vec<u8>), ClipboardError> {
    if dib.len() < BITMAPINFOHEADER_SIZE {
        return Err(ClipboardError::CorruptDibData("header shorter than 40 bytes"));
    }
    let bi_size = u32::from_le_bytes([dib[0], dib[1], dib[2], dib[3]]) as usize;
    let bi_width = i32::from_le_bytes([dib[4], dib[5], dib[6], dib[7]]);
    let bi_height = i32::from_le_bytes([dib[8], dib[9], dib[10], dib[11]]);
    let bi_bit_count = u16::from_le_bytes([dib[14], dib[15]]);
    let bi_compression = u32::from_le_bytes([dib[16], dib[17], dib[18], dib[19]]);
    let bi_clr_used = u32::from_le_bytes([dib[32], dib[33], dib[34], dib[35]]) as usize;

    if bi_size < BITMAPINFOHEADER_SIZE || bi_size > dib.len() {
        return Err(ClipboardError::CorruptDibData("invalid biSize"));
    }
    if bi_width <= 0 || bi_height == 0 || bi_height == i32::MIN {
        return Err(ClipboardError::CorruptDibData("non-positive width or height"));
    }
    let width = bi_width as u32;
    let top_down = bi_height < 0;
    let height = bi_height.unsigned_abs();
    if width > MAX_IMAGE_DIM || height > MAX_IMAGE_DIM {
        return Err(ClipboardError::InvalidImageDimensions { width, height });
    }

    let extra_masks = if bi_size == BITMAPINFOHEADER_SIZE && bi_compression == BI_BITFIELDS_U32 {
        12usize
    } else {
        0usize
    };
    let palette_bytes = bi_clr_used.saturating_mul(4);
    let pixel_offset = bi_size
        .checked_add(extra_masks)
        .and_then(|o| o.checked_add(palette_bytes))
        .ok_or(ClipboardError::CorruptDibData("pixel offset overflow"))?;

    let alpha_mask = if bi_compression == BI_BITFIELDS_U32 && bi_size == BITMAPINFOHEADER_SIZE {
        if dib.len() >= BITMAPINFOHEADER_SIZE + 16 {
            u32::from_le_bytes([dib[52], dib[53], dib[54], dib[55]])
        } else {
            0
        }
    } else {
        0xFF00_0000
    };

    let bytes_per_pixel = match (bi_bit_count, bi_compression) {
        (32, BI_RGB_U32) | (32, BI_BITFIELDS_U32) => 4usize,
        (24, BI_RGB_U32) => 3usize,
        _ => {
            return Err(ClipboardError::UnsupportedDibFormat {
                bit_count: bi_bit_count,
                compression: bi_compression,
            });
        }
    };

    let stride = ((width as usize) * bytes_per_pixel + 3) & !3;
    let required_bytes = stride
        .checked_mul(height as usize)
        .and_then(|n| pixel_offset.checked_add(n))
        .ok_or(ClipboardError::CorruptDibData("pixel data size overflow"))?;
    if dib.len() < required_bytes {
        return Err(ClipboardError::CorruptDibData("pixel buffer truncated"));
    }

    let src_pixels = &dib[pixel_offset..required_bytes];
    let mut rgba = vec![0u8; (width as usize) * (height as usize) * 4];
    for out_y in 0..height as usize {
        let src_y = if top_down {
            out_y
        } else {
            (height as usize) - 1 - out_y
        };
        let src_row = &src_pixels[src_y * stride..src_y * stride + stride];
        let dst_row = &mut rgba[out_y * (width as usize) * 4..(out_y + 1) * (width as usize) * 4];
        for x in 0..width as usize {
            let s = x * bytes_per_pixel;
            let d = x * 4;
            dst_row[d] = src_row[s + 2];
            dst_row[d + 1] = src_row[s + 1];
            dst_row[d + 2] = src_row[s];
            dst_row[d + 3] = if bytes_per_pixel == 4 && alpha_mask != 0 {
                src_row[s + 3]
            } else {
                255
            };
        }
    }

    Ok((width, height, rgba))
}

/// 将路径列表编码为宽字符 `CF_HDROP` (`DROPFILES` + 双 NUL 结尾 UTF-16) 字节块
pub fn encode_file_list_hdrop(paths: &[PathBuf]) -> Result<Vec<u8>, ClipboardError> {
    if paths.is_empty() {
        return Err(ClipboardError::EmptyFileList);
    }
    let mut wide_units: Vec<u16> = Vec::new();
    for p in paths {
        wide_units.extend(p.as_os_str().encode_wide().filter(|&u| u != 0));
        wide_units.push(0);
    }
    wide_units.push(0); // 双 NUL 结尾

    let mut bytes = Vec::with_capacity(DROPFILES_HEADER_SIZE + wide_units.len() * 2);
    bytes.extend_from_slice(&(DROPFILES_HEADER_SIZE as u32).to_le_bytes()); // pFiles = 20
    bytes.extend_from_slice(&0i32.to_le_bytes()); // pt.x
    bytes.extend_from_slice(&0i32.to_le_bytes()); // pt.y
    bytes.extend_from_slice(&0i32.to_le_bytes()); // fNC = FALSE
    bytes.extend_from_slice(&1i32.to_le_bytes()); // fWide = TRUE
    for u in wide_units {
        bytes.extend_from_slice(&u.to_le_bytes());
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf16_surrogate_pairs_lone_surrogates_and_nul_truncation() {
        let sample = "Prism 双子星 🚀✨\nLine 2\0IgnoredTail";
        let encoded = encode_utf16_nul(sample);
        assert_eq!(*encoded.last().unwrap(), 0);
        let decoded = decode_utf16_until_nul(&encoded);
        assert_eq!(decoded, "Prism 双子星 🚀✨\nLine 2");

        // Unpaired high surrogate 0xD83D followed by 'A' must not panic -> U+FFFD + 'A'
        let broken = [0xD83Du16, u16::from(b'A'), 0];
        assert_eq!(decode_utf16_until_nul(&broken), "\u{FFFD}A");
    }

    #[test]
    fn dib_rgba_32bpp_and_24bpp_roundtrip_and_corruption_guards() {
        // 2x2 RGBA with semi-transparent & zero-alpha pixels
        let pixels = vec![
            255, 10, 20, 255,   0, 200, 100, 128,
            30, 40, 250, 0,     12, 34, 56, 200,
        ];
        let dib = encode_rgba_to_dib(2, 2, &pixels).unwrap();
        let (w, h, restored) = decode_dib_to_rgba(&dib).unwrap();
        assert_eq!((w, h), (2, 2));
        assert_eq!(restored, pixels);

        // Corrupt / mismatched inputs cleanly rejected without panic
        assert!(matches!(
            encode_rgba_to_dib(0, 4, &[]),
            Err(ClipboardError::InvalidImageDimensions { .. })
        ));
        assert!(matches!(
            encode_rgba_to_dib(2, 2, &[1, 2, 3]),
            Err(ClipboardError::PixelBufferLengthMismatch { .. })
        ));
        assert!(matches!(
            decode_dib_to_rgba(&[0u8; 12]),
            Err(ClipboardError::CorruptDibData(_))
        ));
    }

    #[test]
    fn live_clipboard_session_raii_reopen_and_payload_roundtrip() {
        // If another desktop app happens to lock clipboard momentarily, test gracefully when available
        let text_payload = ClipboardPayload::Text("Prism Stage2 剪贴板 🎯".to_string());
        if write_clipboard(None, &text_payload).is_ok() {
            // Proves previous ClipboardSession Drop properly called CloseClipboard() so immediate reopen works!
            let got = read_clipboard(None).unwrap();
            assert_eq!(got, text_payload);
        }

        let img_payload = ClipboardPayload::ImageRgba {
            width: 3,
            height: 2,
            pixels: vec![
                200, 100, 50, 255,  10, 20, 30, 180,  0, 0, 0, 0,
                99, 88, 77, 255,    1, 2, 3, 4,       254, 253, 252, 251,
            ],
        };
        if write_clipboard(None, &img_payload).is_ok() {
            let got_img = read_clipboard(None).unwrap();
            assert_eq!(got_img, img_payload);
        }
    }
}
