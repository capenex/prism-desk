//! 纯 Win32 原生 WIC（`IWICImagingFactory`）内存与文件图像解码器
//!
//! 原生支持 PNG / JPEG / WebP / BMP / ICO（首帧）解码、高质量缩放与 `Premultiplied RGBA8` 转换，
//! 零第三方图像解码 crate、零 C/C++ 外部 DLL，并兼容 STA / MTA 任意调用线程。

use crate::stage1_contract::{sanitize_bitmap_atlas_key, DecodedPremulImage};
use std::fmt;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use windows::Win32::Foundation::{GENERIC_READ, RPC_E_CHANGED_MODE, S_FALSE, S_OK};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, CLSID_WICImagingFactory2, GUID_WICPixelFormat32bppPBGRA,
    GUID_WICPixelFormat32bppPRGBA, IWICBitmapDecoder, IWICBitmapScaler, IWICBitmapSource,
    IWICFormatConverter, IWICImagingFactory, WICBitmapDitherTypeNone,
    WICBitmapInterpolationModeFant, WICBitmapInterpolationModeHighQualityCubic,
    WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows_core::{Interface, PCWSTR};

/// 单张位图允许的最大物理边长（与 D3D11 纹理上限对齐，防止畸形头部触发内存耗尽）。
pub const MAX_DECODE_DIMENSION_PX: u32 = 16_384;

/// 原生 WIC 图像解码错误类型。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WicDecodeError {
    /// 输入字节流为空
    EmptyInput,
    /// 文件路径为空或包含非法内部 NUL 字符
    InvalidPath(String),
    /// 原图尺寸或请求目标缩放尺寸非法（为 0 或超出上限）
    InvalidDimensions { width: u32, height: u32 },
    /// 像素缓冲区字节数溢出
    BufferOverflow { width: u32, height: u32 },
    /// 线程 COM 公寓初始化失败
    ComInitFailed(i32),
    /// 创建 `IWICImagingFactory` 失败
    FactoryCreateFailed(String),
    /// 创建内存流或打开图像解码器失败（格式不支持、数据损坏或文件不存在）
    DecodeFailed(String),
    /// `IWICBitmapScaler` 图像缩放失败
    ScaleFailed(String),
    /// `IWICFormatConverter` 预乘像素格式转换失败
    FormatConvertFailed(String),
    /// `CopyPixels` 拷贝纹素失败
    CopyPixelsFailed(String),
}

impl fmt::Display for WicDecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyInput => write!(f, "WIC decode input byte slice is empty"),
            Self::InvalidPath(msg) => write!(f, "WIC decode invalid file path: {msg}"),
            Self::InvalidDimensions { width, height } => write!(
                f,
                "WIC decode invalid image dimensions: {width}x{height} (must be within 1..={MAX_DECODE_DIMENSION_PX})"
            ),
            Self::BufferOverflow { width, height } => {
                write!(f, "WIC decode pixel buffer size overflow for {width}x{height}")
            }
            Self::ComInitFailed(hr) => {
                write!(f, "CoInitializeEx failed with HRESULT 0x{:08X}", *hr as u32)
            }
            Self::FactoryCreateFailed(msg) => {
                write!(f, "Failed to create IWICImagingFactory: {msg}")
            }
            Self::DecodeFailed(msg) => write!(f, "WIC image decode failed: {msg}"),
            Self::ScaleFailed(msg) => write!(f, "WIC bitmap scaling failed: {msg}"),
            Self::FormatConvertFailed(msg) => {
                write!(f, "WIC premultiplied format conversion failed: {msg}")
            }
            Self::CopyPixelsFailed(msg) => write!(f, "WIC CopyPixels failed: {msg}"),
        }
    }
}

impl std::error::Error for WicDecodeError {}

impl From<WicDecodeError> for String {
    fn from(err: WicDecodeError) -> Self {
        err.to_string()
    }
}

/// 作用域级 COM 公寓守卫：
/// - 若当前线程尚未初始化 COM（`S_OK`）或同为 MTA 套间重入（`S_FALSE`，引用计数 +1），退出时配对调用 `CoUninitialize()`；
/// - 若当前线程已初始化为 STA UI 线程（`RPC_E_CHANGED_MODE`），引用计数未增加，直接安全复用当前线程 COM 上下文且退出时不调用 `CoUninitialize()`。
struct ScopedComGuard {
    should_uninit: bool,
}

impl ScopedComGuard {
    fn acquire() -> Result<Self, WicDecodeError> {
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if hr == S_OK || hr == S_FALSE {
            Ok(Self {
                should_uninit: true,
            })
        } else if hr == RPC_E_CHANGED_MODE {
            Ok(Self {
                should_uninit: false,
            })
        } else {
            Err(WicDecodeError::ComInitFailed(hr.0))
        }
    }
}

impl Drop for ScopedComGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            unsafe {
                CoUninitialize();
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PremulChannelOrder {
    /// `GUID_WICPixelFormat32bppPRGBA`：无需交换通道
    Rgba,
    /// `GUID_WICPixelFormat32bppPBGRA`：需原位交换 B 与 R 通道
    Bgra,
}

/// 为图像内容与可选缩放目标尺寸计算稳定的 63-bit 图集缓存键（高位 Bit 63 恒为 `0`，绝不与字形键碰撞）。
pub fn compute_image_atlas_key(bytes: &[u8], target_size: Option<(u32, u32)>) -> u64 {
    let mut h: u64 = 0xCBF2_9CE4_8422_2325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01B3);
    }
    let (tw, th) = target_size.unwrap_or((0, 0));
    h ^= ((tw as u64) << 32) | (th as u64);
    h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^= h >> 31;
    sanitize_bitmap_atlas_key(h)
}

/// 从内存字节流解码图像（原生支持 PNG / JPEG / WebP / BMP / ICO 首帧），返回标准 `Premultiplied RGBA8`。
///
/// 若 `target_size` 为 `Some((w, h))` 且与原图首帧尺寸不同，将通过 `IWICBitmapScaler`
/// （优先 `WICBitmapInterpolationModeHighQualityCubic`，不支持时自动回退 `Fant`）执行高质量预乘空间缩放。
pub fn decode_image_bytes(
    bytes: &[u8],
    target_size: Option<(u32, u32)>,
) -> Result<DecodedPremulImage, WicDecodeError> {
    if bytes.is_empty() {
        return Err(WicDecodeError::EmptyInput);
    }
    validate_target_size(target_size)?;

    let _com = ScopedComGuard::acquire()?;
    decode_bytes_inner(bytes, target_size)
}

/// 从磁盘文件路径解码图像（原生支持 PNG / JPEG / WebP / BMP / ICO 首帧），返回标准 `Premultiplied RGBA8`。
pub fn decode_image_file(
    path: &Path,
    target_size: Option<(u32, u32)>,
) -> Result<DecodedPremulImage, WicDecodeError> {
    let os = path.as_os_str();
    if os.is_empty() {
        return Err(WicDecodeError::InvalidPath("path is empty".to_string()));
    }
    validate_target_size(target_size)?;

    let mut wide_path: Vec<u16> = os.encode_wide().collect();
    if wide_path.contains(&0) {
        return Err(WicDecodeError::InvalidPath(
            "path contains interior NUL character".to_string(),
        ));
    }
    wide_path.push(0);

    let _com = ScopedComGuard::acquire()?;
    decode_file_inner(&wide_path, target_size)
}

fn validate_target_size(target_size: Option<(u32, u32)>) -> Result<(), WicDecodeError> {
    if let Some((width, height)) = target_size {
        if width == 0
            || height == 0
            || width > MAX_DECODE_DIMENSION_PX
            || height > MAX_DECODE_DIMENSION_PX
        {
            return Err(WicDecodeError::InvalidDimensions { width, height });
        }
    }
    Ok(())
}

fn create_wic_factory() -> Result<IWICImagingFactory, WicDecodeError> {
    unsafe {
        match CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) {
            Ok(factory) => Ok(factory),
            Err(primary_err) => {
                CoCreateInstance(&CLSID_WICImagingFactory2, None, CLSCTX_INPROC_SERVER).map_err(
                    |fallback_err| {
                        WicDecodeError::FactoryCreateFailed(format!(
                            "CLSID_WICImagingFactory ({primary_err}), CLSID_WICImagingFactory2 ({fallback_err})"
                        ))
                    },
                )
            }
        }
    }
}

/// 独立内部函数确保所有 WIC COM 接口在 `_com: ScopedComGuard` 析构前完整释放。
fn decode_bytes_inner(
    bytes: &[u8],
    target_size: Option<(u32, u32)>,
) -> Result<DecodedPremulImage, WicDecodeError> {
    let factory = create_wic_factory()?;
    let stream = unsafe {
        factory
            .CreateStream()
            .map_err(|e| WicDecodeError::DecodeFailed(format!("CreateStream: {e}")))?
    };
    unsafe {
        stream
            .InitializeFromMemory(bytes)
            .map_err(|e| WicDecodeError::DecodeFailed(format!("InitializeFromMemory: {e}")))?;
    }
    let decoder = unsafe {
        factory
            .CreateDecoderFromStream(&stream, core::ptr::null(), WICDecodeMetadataCacheOnDemand)
            .map_err(|e| WicDecodeError::DecodeFailed(format!("CreateDecoderFromStream: {e}")))?
    };
    decode_first_frame(&factory, &decoder, target_size)
}

/// 独立内部函数确保所有 WIC COM 接口在 `_com: ScopedComGuard` 析构前完整释放。
fn decode_file_inner(
    wide_path_nul: &[u16],
    target_size: Option<(u32, u32)>,
) -> Result<DecodedPremulImage, WicDecodeError> {
    let factory = create_wic_factory()?;
    let decoder = unsafe {
        factory
            .CreateDecoderFromFilename(
                PCWSTR(wide_path_nul.as_ptr()),
                None,
                GENERIC_READ,
                WICDecodeMetadataCacheOnDemand,
            )
            .map_err(|e| WicDecodeError::DecodeFailed(format!("CreateDecoderFromFilename: {e}")))?
    };
    decode_first_frame(&factory, &decoder, target_size)
}

fn decode_first_frame(
    factory: &IWICImagingFactory,
    decoder: &IWICBitmapDecoder,
    target_size: Option<(u32, u32)>,
) -> Result<DecodedPremulImage, WicDecodeError> {
    let frame = unsafe {
        decoder
            .GetFrame(0)
            .map_err(|e| WicDecodeError::DecodeFailed(format!("GetFrame(0): {e}")))?
    };

    let mut src_w = 0u32;
    let mut src_h = 0u32;
    unsafe {
        frame
            .GetSize(&mut src_w, &mut src_h)
            .map_err(|e| WicDecodeError::DecodeFailed(format!("GetSize: {e}")))?;
    }
    if src_w == 0
        || src_h == 0
        || src_w > MAX_DECODE_DIMENSION_PX
        || src_h > MAX_DECODE_DIMENSION_PX
    {
        return Err(WicDecodeError::InvalidDimensions {
            width: src_w,
            height: src_h,
        });
    }

    let (out_w, out_h) = target_size.unwrap_or((src_w, src_h));
    let frame_source: IWICBitmapSource = frame
        .cast()
        .map_err(|e| WicDecodeError::DecodeFailed(format!("Cast IWICBitmapSource: {e}")))?;

    // 优先先转为预乘空间（消除 Straight Alpha 全透明像素中的脏 RGB 在三次插值缩放时向边缘渗透产生黑边/彩边），
    // 再按需执行高质量缩放；若特定格式下预乘后缩放不被接受，则安全回退为“先缩放后转预乘”。
    let (final_source, channel_order) = if (out_w, out_h) == (src_w, src_h) {
        let (conv, order) = convert_to_premul(factory, &frame_source)?;
        let src: IWICBitmapSource = conv
            .cast()
            .map_err(|e| WicDecodeError::FormatConvertFailed(format!("Cast converter: {e}")))?;
        (src, order)
    } else {
        match convert_to_premul(factory, &frame_source) {
            Ok((pre_conv, order)) => {
                let pre_src: IWICBitmapSource = pre_conv.cast().map_err(|e| {
                    WicDecodeError::FormatConvertFailed(format!("Cast converter: {e}"))
                })?;
                match scale_bitmap_source(factory, &pre_src, out_w, out_h) {
                    Ok(scaler) => {
                        let scaled_src: IWICBitmapSource = scaler.cast().map_err(|e| {
                            WicDecodeError::ScaleFailed(format!("Cast scaler: {e}"))
                        })?;
                        (scaled_src, order)
                    }
                    Err(_) => {
                        let scaler = scale_bitmap_source(factory, &frame_source, out_w, out_h)?;
                        let scaled_raw: IWICBitmapSource = scaler.cast().map_err(|e| {
                            WicDecodeError::ScaleFailed(format!("Cast fallback scaler: {e}"))
                        })?;
                        let (post_conv, post_order) = convert_to_premul(factory, &scaled_raw)?;
                        let final_src: IWICBitmapSource = post_conv.cast().map_err(|e| {
                            WicDecodeError::FormatConvertFailed(format!(
                                "Cast post converter: {e}"
                            ))
                        })?;
                        (final_src, post_order)
                    }
                }
            }
            Err(_) => {
                let scaler = scale_bitmap_source(factory, &frame_source, out_w, out_h)?;
                let scaled_raw: IWICBitmapSource = scaler
                    .cast()
                    .map_err(|e| WicDecodeError::ScaleFailed(format!("Cast scaler: {e}")))?;
                let (post_conv, post_order) = convert_to_premul(factory, &scaled_raw)?;
                let final_src: IWICBitmapSource = post_conv.cast().map_err(|e| {
                    WicDecodeError::FormatConvertFailed(format!("Cast converter: {e}"))
                })?;
                (final_src, post_order)
            }
        }
    };

    let stride = out_w
        .checked_mul(4)
        .ok_or(WicDecodeError::BufferOverflow {
            width: out_w,
            height: out_h,
        })?;
    let total_bytes =
        (stride as usize)
            .checked_mul(out_h as usize)
            .ok_or(WicDecodeError::BufferOverflow {
                width: out_w,
                height: out_h,
            })?;

    let mut buf = vec![0u8; total_bytes];
    unsafe {
        final_source
            .CopyPixels(core::ptr::null(), stride, &mut buf)
            .map_err(|e| WicDecodeError::CopyPixelsFailed(e.to_string()))?;
    }

    // 统一整理为紧密 [R_pm, G_pm, B_pm, A]，并钳制 HighQualityCubic 负瓣可能带来的 1 LSB 振铃过冲，
    // 数学上 100% 保证 `r <= a && g <= a && b <= a` 预乘不变量。
    match channel_order {
        PremulChannelOrder::Rgba => {
            for px in buf.as_chunks_mut::<4>().0 {
                let a = px[3];
                px[0] = px[0].min(a);
                px[1] = px[1].min(a);
                px[2] = px[2].min(a);
            }
        }
        PremulChannelOrder::Bgra => {
            for px in buf.as_chunks_mut::<4>().0 {
                let a = px[3];
                let r = px[2].min(a);
                let g = px[1].min(a);
                let b = px[0].min(a);
                px[0] = r;
                px[1] = g;
                px[2] = b;
            }
        }
    }

    Ok(DecodedPremulImage {
        width_px: out_w,
        height_px: out_h,
        premul_rgba8: buf,
    })
}

/// 将任意 `IWICBitmapSource` 转换为 `32bppPRGBA`（若不支持则新建转换器实例回退 `32bppPBGRA`）。
/// 注意：WIC 规范禁止在同一 `IWICFormatConverter` 实例上重复调用 `Initialize`，因此回退分支必须重新创建实例。
fn convert_to_premul(
    factory: &IWICImagingFactory,
    source: &IWICBitmapSource,
) -> Result<(IWICFormatConverter, PremulChannelOrder), WicDecodeError> {
    let prgba_conv = unsafe {
        factory
            .CreateFormatConverter()
            .map_err(|e| WicDecodeError::FormatConvertFailed(format!("CreateFormatConverter: {e}")))?
    };
    let prgba_res = unsafe {
        prgba_conv.Initialize(
            source,
            &GUID_WICPixelFormat32bppPRGBA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )
    };
    if prgba_res.is_ok() {
        return Ok((prgba_conv, PremulChannelOrder::Rgba));
    }

    let pbgra_conv = unsafe {
        factory.CreateFormatConverter().map_err(|e| {
            WicDecodeError::FormatConvertFailed(format!("CreateFormatConverter(PBGRA): {e}"))
        })?
    };
    unsafe {
        pbgra_conv
            .Initialize(
                source,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )
            .map_err(|pbgra_err| {
                WicDecodeError::FormatConvertFailed(format!(
                    "PRGBA failed ({:?}), PBGRA fallback failed ({pbgra_err})",
                    prgba_res.err()
                ))
            })?;
    }
    Ok((pbgra_conv, PremulChannelOrder::Bgra))
}

/// 使用 `IWICBitmapScaler` 缩放源位图（优先 `HighQualityCubic`，失败时新建实例回退 `Fant`）。
fn scale_bitmap_source(
    factory: &IWICImagingFactory,
    source: &IWICBitmapSource,
    target_w: u32,
    target_h: u32,
) -> Result<IWICBitmapScaler, WicDecodeError> {
    let cubic_scaler = unsafe {
        factory
            .CreateBitmapScaler()
            .map_err(|e| WicDecodeError::ScaleFailed(format!("CreateBitmapScaler: {e}")))?
    };
    let cubic_res = unsafe {
        cubic_scaler.Initialize(
            source,
            target_w,
            target_h,
            WICBitmapInterpolationModeHighQualityCubic,
        )
    };
    if cubic_res.is_ok() {
        return Ok(cubic_scaler);
    }

    let fant_scaler = unsafe {
        factory
            .CreateBitmapScaler()
            .map_err(|e| WicDecodeError::ScaleFailed(format!("CreateBitmapScaler(Fant): {e}")))?
    };
    unsafe {
        fant_scaler
            .Initialize(source, target_w, target_h, WICBitmapInterpolationModeFant)
            .map_err(|fant_err| {
                WicDecodeError::ScaleFailed(format!(
                    "HighQualityCubic failed ({:?}), Fant fallback failed ({fant_err})",
                    cubic_res.err()
                ))
            })?;
    }
    Ok(fant_scaler)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stage1_contract::GLYPH_ATLAS_NAMESPACE_BIT;
    use windows::Win32::System::Com::COINIT_APARTMENTTHREADED;

    /// 构造内存合法 PNG（含全透明脏 RGB 像素、半透明彩色像素、全不透明彩色像素）
    fn build_test_rgba_png(width: u32, height: u32) -> Vec<u8> {
        let mut raw = Vec::with_capacity((width * height * 4) as usize);
        for y in 0..height {
            for x in 0..width {
                let px = match (x % 4, y % 2) {
                    // 全透明但 Straight RGB 全满（专门检测缩放与转预乘是否杜绝脏色彩渗漏）
                    (0, 0) => [255u8, 0, 255, 0],
                    // 半透明珊瑚橙 (200, 100, 50, 128) -> 预乘约 (100, 50, 25, 128)
                    (1, 0) => [200, 100, 50, 128],
                    // 半透明青蓝 (40, 180, 240, 192) -> 预乘约 (30, 136, 181, 192)
                    (2, 0) => [40, 180, 240, 192],
                    // 全不透明亮蓝
                    (3, 0) => [30, 144, 255, 255],
                    // 低透明度白 (255, 255, 255, 64)
                    (_, 1) => [255, 255, 255, 64],
                    _ => [0, 0, 0, 0],
                };
                raw.extend_from_slice(&px);
            }
        }

        let mut png_bytes = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut png_bytes, width, height);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().expect("write png header");
            writer.write_image_data(&raw).expect("write png data");
        }
        png_bytes
    }

    /// 构造内存合法 32-bit BGRA BMP（含 `BITMAPV4HEADER` Alpha 通道掩码，自顶向下负高度存储）
    fn build_test_32bpp_bmp(width: u32, height: u32) -> Vec<u8> {
        let pixel_bytes = (width * height * 4) as u32;
        let header_size = 108u32; // BITMAPV4HEADER
        let offset = 14u32 + header_size;
        let file_size = offset + pixel_bytes;

        let mut bmp = Vec::with_capacity(file_size as usize);
        // BITMAPFILEHEADER (14 bytes)
        bmp.extend_from_slice(b"BM");
        bmp.extend_from_slice(&file_size.to_le_bytes());
        bmp.extend_from_slice(&0u16.to_le_bytes());
        bmp.extend_from_slice(&0u16.to_le_bytes());
        bmp.extend_from_slice(&offset.to_le_bytes());

        // BITMAPV4HEADER (108 bytes)
        bmp.extend_from_slice(&header_size.to_le_bytes());
        bmp.extend_from_slice(&(width as i32).to_le_bytes());
        bmp.extend_from_slice(&(-(height as i32)).to_le_bytes()); // top-down DIB
        bmp.extend_from_slice(&1u16.to_le_bytes()); // planes
        bmp.extend_from_slice(&32u16.to_le_bytes()); // 32 bpp
        bmp.extend_from_slice(&3u32.to_le_bytes()); // BI_BITFIELDS
        bmp.extend_from_slice(&pixel_bytes.to_le_bytes());
        bmp.extend_from_slice(&2835u32.to_le_bytes()); // X ppm
        bmp.extend_from_slice(&2835u32.to_le_bytes()); // Y ppm
        bmp.extend_from_slice(&0u32.to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes());
        bmp.extend_from_slice(&0x00FF_0000u32.to_le_bytes()); // Red mask (BGRA in memory -> [B,G,R,A])
        bmp.extend_from_slice(&0x0000_FF00u32.to_le_bytes()); // Green mask
        bmp.extend_from_slice(&0x0000_00FFu32.to_le_bytes()); // Blue mask
        bmp.extend_from_slice(&0xFF00_0000u32.to_le_bytes()); // Alpha mask
        bmp.extend_from_slice(&0x7352_4742u32.to_le_bytes()); // LCS_sRGB ('sRGB')
        bmp.extend_from_slice(&[0u8; 48]); // Endpoints + Gamma

        for y in 0..height {
            for x in 0..width {
                let (r, g, b, a) = if (x + y) % 2 == 0 {
                    (220u8, 80u8, 40u8, 128u8)
                } else {
                    (20u8, 160u8, 90u8, 255u8)
                };
                bmp.extend_from_slice(&[b, g, r, a]);
            }
        }
        bmp
    }

    /// 构造内存合法 ICO 文件（内嵌 PNG 帧）以验证 ICO 首帧解码路径
    fn build_test_ico_from_png(png_bytes: &[u8], width: u8, height: u8) -> Vec<u8> {
        let mut ico = Vec::with_capacity(22 + png_bytes.len());
        // ICONDIR (6 bytes)
        ico.extend_from_slice(&0u16.to_le_bytes()); // reserved
        ico.extend_from_slice(&1u16.to_le_bytes()); // type = 1 (ICO)
        ico.extend_from_slice(&1u16.to_le_bytes()); // count = 1
        // ICONDIRENTRY (16 bytes)
        ico.push(width);
        ico.push(height);
        ico.push(0); // palette
        ico.push(0); // reserved
        ico.extend_from_slice(&1u16.to_le_bytes()); // planes
        ico.extend_from_slice(&32u16.to_le_bytes()); // bpp
        ico.extend_from_slice(&(png_bytes.len() as u32).to_le_bytes());
        ico.extend_from_slice(&22u32.to_le_bytes()); // offset
        ico.extend_from_slice(png_bytes);
        ico
    }

    #[test]
    fn decode_png_premultiplied_channels_and_high_quality_scaling() {
        let png = build_test_rgba_png(8, 6);
        let decoded = decode_image_bytes(&png, None).expect("decode valid RGBA PNG");
        assert_eq!(decoded.width_px, 8);
        assert_eq!(decoded.height_px, 6);
        assert!(decoded.check_premultiplied_invariant());

        // Pixel (0, 0) was [255, 0, 255, 0] -> premultiplied MUST be [0, 0, 0, 0]
        assert_eq!(&decoded.premul_rgba8[0..4], &[0, 0, 0, 0]);

        // Pixel (1, 0) was [200, 100, 50, 128] -> premultiplied ~ [100, 50, 25, 128]
        let p1 = &decoded.premul_rgba8[4..8];
        assert_eq!(p1[3], 128);
        assert!((p1[0] as i16 - 100).abs() <= 1, "unexpected R_pm: {p1:?}");
        assert!((p1[1] as i16 - 50).abs() <= 1, "unexpected G_pm: {p1:?}");
        assert!((p1[2] as i16 - 25).abs() <= 1, "unexpected B_pm: {p1:?}");

        // Pixel (3, 0) was [30, 144, 255, 255] -> exact [30, 144, 255, 255]
        assert_eq!(&decoded.premul_rgba8[12..16], &[30, 144, 255, 255]);

        // Upscale (HighQualityCubic) & Downscale verification
        let upscaled = decode_image_bytes(&png, Some((29, 21))).expect("upscale PNG");
        assert_eq!(upscaled.width_px, 29);
        assert_eq!(upscaled.height_px, 21);
        assert!(upscaled.check_premultiplied_invariant());

        let downscaled = decode_image_bytes(&png, Some((3, 2))).expect("downscale PNG");
        assert_eq!(downscaled.width_px, 3);
        assert_eq!(downscaled.height_px, 2);
        assert!(downscaled.check_premultiplied_invariant());
    }

    #[test]
    fn decode_bmp_ico_and_file_roundtrip() {
        let bmp = build_test_32bpp_bmp(6, 4);
        let decoded_bmp = decode_image_bytes(&bmp, None).expect("decode 32bpp BMP");
        assert_eq!(decoded_bmp.width_px, 6);
        assert_eq!(decoded_bmp.height_px, 4);
        assert!(decoded_bmp.check_premultiplied_invariant());

        // Pixel (0,0) Straight (220, 80, 40, 128) -> Premul ~ (110, 40, 20, 128)
        let px0 = &decoded_bmp.premul_rgba8[0..4];
        assert_eq!(px0[3], 128);
        assert!((px0[0] as i16 - 110).abs() <= 1, "BMP R_pm mismatch: {px0:?}");
        assert!((px0[1] as i16 - 40).abs() <= 1, "BMP G_pm mismatch: {px0:?}");
        assert!((px0[2] as i16 - 20).abs() <= 1, "BMP B_pm mismatch: {px0:?}");

        // ICO wrapping PNG frame + scaling
        let png = build_test_rgba_png(16, 16);
        let ico = build_test_ico_from_png(&png, 16, 16);
        let decoded_ico = decode_image_bytes(&ico, Some((24, 24))).expect("decode ICO @ 1.5x");
        assert_eq!((decoded_ico.width_px, decoded_ico.height_px), (24, 24));
        assert!(decoded_ico.check_premultiplied_invariant());

        // File-based decode test in temp_dir
        let tmp_path = std::env::temp_dir().join(format!(
            "prism_wic_test_{}_{}.png",
            std::process::id(),
            compute_image_atlas_key(&png, None)
        ));
        std::fs::write(&tmp_path, &png).expect("write temp png");
        let file_res = decode_image_file(&tmp_path, Some((12, 9)));
        let _ = std::fs::remove_file(&tmp_path);

        let file_img = file_res.expect("decode_image_file must succeed");
        assert_eq!((file_img.width_px, file_img.height_px), (12, 9));
        assert!(file_img.check_premultiplied_invariant());

        // Atlas cache key namespace bit check
        let k1 = compute_image_atlas_key(&png, Some((16, 16)));
        let k2 = compute_image_atlas_key(&png, Some((24, 24)));
        assert_ne!(k1, k2);
        assert_eq!(k1 & GLYPH_ATLAS_NAMESPACE_BIT, 0);
    }

    #[test]
    fn corrupted_inputs_and_sta_thread_never_panic() {
        assert_eq!(
            decode_image_bytes(&[], None),
            Err(WicDecodeError::EmptyInput)
        );
        assert!(decode_image_bytes(b"not an image at all", None).is_err());
        assert!(decode_image_bytes(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0x00], None).is_err());

        let valid_png = build_test_rgba_png(4, 4);
        assert!(matches!(
            decode_image_bytes(&valid_png, Some((0, 16))),
            Err(WicDecodeError::InvalidDimensions { width: 0, height: 16 })
        ));
        assert!(matches!(
            decode_image_bytes(&valid_png, Some((16, 0))),
            Err(WicDecodeError::InvalidDimensions { width: 16, height: 0 })
        ));
        assert!(matches!(
            decode_image_bytes(&valid_png, Some((MAX_DECODE_DIMENSION_PX + 1, 16))),
            Err(WicDecodeError::InvalidDimensions { .. })
        ));
        assert!(decode_image_file(Path::new(""), None).is_err());
        assert!(decode_image_file(Path::new("Z:\\__nonexistent_prism_wic_file__.png"), None).is_err());

        // Verify STA thread compatibility (simulating Win32 UI thread where STA is already active -> RPC_E_CHANGED_MODE)
        let png_for_sta = valid_png.clone();
        let sta_join = std::thread::spawn(move || {
            let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            assert!(hr == S_OK || hr == S_FALSE);
            let res = decode_image_bytes(&png_for_sta, Some((8, 8)));
            unsafe {
                CoUninitialize();
            }
            res
        })
        .join()
        .expect("STA thread must not panic");

        let sta_img = sta_join.expect("WIC decode on STA thread must succeed cleanly");
        assert_eq!((sta_img.width_px, sta_img.height_px), (8, 8));
        assert!(sta_img.check_premultiplied_invariant());
    }
}
