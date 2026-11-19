//! 纯 Win32 原生 WIC（`IWICImagingFactory`）内存与文件图像解码器
//!
//! 原生支持 PNG / JPEG / WebP / BMP / ICO（首帧）解码、高质量缩放与 `Premultiplied RGBA8` 转换，
//! 零第三方图像解码 crate、零 C/C++ 外部 DLL，并兼容 STA / MTA 任意调用线程。

use crate::stage1_contract::{sanitize_bitmap_atlas_key, DecodedPremulImage, ImageFit};
use std::fmt;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use windows::Win32::Foundation::{GENERIC_READ, RPC_E_CHANGED_MODE, S_FALSE, S_OK};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, CLSID_WICImagingFactory2, GUID_WICPixelFormat32bppPBGRA,
    GUID_WICPixelFormat32bppPRGBA, IWICBitmapDecoder, IWICBitmapScaler, IWICBitmapSource,
    IWICFormatConverter, IWICImagingFactory, WICBitmapDitherTypeNone,
    WICBitmapInterpolationModeFant, WICBitmapInterpolationModeHighQualityCubic,
    WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand, WICRect,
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
    compute_image_atlas_key_with_fit(bytes, target_size, ImageFit::Fill)
}

/// 为图像内容、可选缩放目标尺寸与 [`ImageFit`] 计算稳定的 63-bit 图集缓存键（`Fill` 与 [`compute_image_atlas_key`] 完全同键）。
pub fn compute_image_atlas_key_with_fit(
    bytes: &[u8],
    target_size: Option<(u32, u32)>,
    fit: ImageFit,
) -> u64 {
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
    let fit_salt = match fit {
        ImageFit::Fill => 0u64,
        ImageFit::Contain => 0x517C_C1B7_2722_0A95,
        ImageFit::Cover => 0x9E37_79B9_7F4A_7C15,
    };
    if fit_salt != 0 {
        h ^= fit_salt;
        h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        h ^= h >> 31;
    }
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
    decode_image_bytes_with_fit(bytes, target_size, ImageFit::Fill)
}

/// 从内存字节流按指定 [`ImageFit`] 解码图像（`Contain` 等比内接缩放、`Cover` 等比覆盖后居中裁切、`Fill` 铺满缩放）。
pub fn decode_image_bytes_with_fit(
    bytes: &[u8],
    target_size: Option<(u32, u32)>,
    fit: ImageFit,
) -> Result<DecodedPremulImage, WicDecodeError> {
    if bytes.is_empty() {
        return Err(WicDecodeError::EmptyInput);
    }
    validate_target_size(target_size)?;

    let _com = ScopedComGuard::acquire()?;
    decode_bytes_inner(bytes, target_size, fit)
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
    fit: ImageFit,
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
    decode_first_frame(&factory, &decoder, target_size, fit)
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
    decode_first_frame(&factory, &decoder, target_size, ImageFit::Fill)
}

fn plan_wic_scale_and_crop(
    src_w: u32,
    src_h: u32,
    target_size: Option<(u32, u32)>,
    fit: ImageFit,
) -> ((u32, u32), Option<WICRect>, (u32, u32)) {
    let Some((tw, th)) = target_size else {
        return ((src_w, src_h), None, (src_w, src_h));
    };
    match fit {
        ImageFit::Fill => ((tw, th), None, (tw, th)),
        ImageFit::Contain => {
            let scale = (tw as f64 / src_w as f64).min(th as f64 / src_h as f64);
            let fit_w = ((src_w as f64 * scale).round() as u32).clamp(1, tw);
            let fit_h = ((src_h as f64 * scale).round() as u32).clamp(1, th);
            ((fit_w, fit_h), None, (fit_w, fit_h))
        }
        ImageFit::Cover => {
            let scale = (tw as f64 / src_w as f64).max(th as f64 / src_h as f64);
            let sw_f = (src_w as f64 * scale).round();
            let sh_f = (src_h as f64 * scale).round();
            if sw_f.is_finite()
                && sh_f.is_finite()
                && sw_f <= MAX_DECODE_DIMENSION_PX as f64
                && sh_f <= MAX_DECODE_DIMENSION_PX as f64
            {
                let scaled_w = (sw_f as u32).max(tw);
                let scaled_h = (sh_f as u32).max(th);
                let crop_x = ((scaled_w - tw) / 2) as i32;
                let crop_y = ((scaled_h - th) / 2) as i32;
                let rect = WICRect {
                    X: crop_x,
                    Y: crop_y,
                    Width: tw as i32,
                    Height: th as i32,
                };
                ((scaled_w, scaled_h), Some(rect), (tw, th))
            } else {
                // 极端长宽比安全兜底：保持原图尺寸解码，由下游图集 UV 裁切完成 Cover
                ((src_w, src_h), None, (src_w, src_h))
            }
        }
    }
}

fn decode_first_frame(
    factory: &IWICImagingFactory,
    decoder: &IWICBitmapDecoder,
    target_size: Option<(u32, u32)>,
    fit: ImageFit,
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

    let ((scale_w, scale_h), crop_rect, (out_w, out_h)) =
        plan_wic_scale_and_crop(src_w, src_h, target_size, fit);
    let frame_source: IWICBitmapSource = frame
        .cast()
        .map_err(|e| WicDecodeError::DecodeFailed(format!("Cast IWICBitmapSource: {e}")))?;

    // 优先先转为预乘空间（消除 Straight Alpha 全透明像素中的脏 RGB 在三次插值缩放时向边缘渗透产生黑边/彩边），
    // 再按需执行高质量缩放；若特定格式下预乘后缩放不被接受，则安全回退为“先缩放后转预乘”。
    let (final_source, channel_order) = if (scale_w, scale_h) == (src_w, src_h) {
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
                match scale_bitmap_source(factory, &pre_src, scale_w, scale_h) {
                    Ok(scaler) => {
                        let scaled_src: IWICBitmapSource = scaler.cast().map_err(|e| {
                            WicDecodeError::ScaleFailed(format!("Cast scaler: {e}"))
                        })?;
                        (scaled_src, order)
                    }
                    Err(_) => {
                        let scaler = scale_bitmap_source(factory, &frame_source, scale_w, scale_h)?;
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
                let scaler = scale_bitmap_source(factory, &frame_source, scale_w, scale_h)?;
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
    let crop_ptr = crop_rect
        .as_ref()
        .map_or(core::ptr::null(), |r| r as *const WICRect);
    unsafe {
        final_source
            .CopyPixels(crop_ptr, stride, &mut buf)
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
#[path = "wic_image_tests.rs"]
mod tests;
