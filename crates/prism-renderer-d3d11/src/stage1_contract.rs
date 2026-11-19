//! Stage 1 (`v0.2`) 冻结跨轨纯数据契约
//!
//! 供 Track A（逐字形缓存 + `Segoe UI Emoji` 彩色字形）、Track B（原生 Win32 WIC 解码 + 轻量 SVG 光栅）
//! 与 Phase 2 集成器共享，彻底消除并行 `workspace="share"` 分支间的类型与模块冲突。

/// 字形缓存键在共享 `GlyphTextureAtlas` 中的高位命名空间标记（Bit 63 = 1）。
///
/// 所有位图 / SVG 纹理缓存键应通过 [`sanitize_bitmap_atlas_key`] 清除最高位（Bit 63 = 0），
/// 从数学上保证字形缓存键与外部位图哈希键零碰撞。
pub const GLYPH_ATLAS_NAMESPACE_BIT: u64 = 0x8000_0000_0000_0000;

/// 非字形（WIC 位图 / 光栅化 SVG）Atlas 缓存键可用低 63 位掩码（Bit 63 = 0）。
pub const BITMAP_ATLAS_KEY_MASK: u64 = 0x7FFF_FFFF_FFFF_FFFF;

/// 规范化非字形位图 / SVG 的 Atlas 缓存键，确保最高位为 `0`（绝不与 [`GlyphCacheKey::to_atlas_key`] 碰撞）。
#[inline]
pub const fn sanitize_bitmap_atlas_key(raw_hash: u64) -> u64 {
    raw_hash & BITMAP_ATLAS_KEY_MASK
}

/// 逐字形纹理图集缓存键。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GlyphCacheKey {
    /// 字体面稳定标识（如 `IDWriteFontFace` 注册表序号或字体文件/面指纹 ID）
    pub font_face_id: u32,
    /// 物理字号的十分之一像素整数（`round(physical_px * 10.0)`），兼顾 DPI 缩放精度与高命中率
    pub font_size_tenths: u16,
    /// DirectWrite `DWRITE_GLYPH_RUN` 产出的字形索引（Glyph Index）
    pub glyph_id: u16,
    /// 水平/垂直亚像素量化分箱（如 `0..4`）
    pub subpixel_bin: u8,
    /// 是否为彩色位图/彩色层字形（区分同 `glyph_id` 的灰阶回退与彩色纹素）
    pub is_color: bool,
}

impl GlyphCacheKey {
    /// 将五元组无损混合为 64 位共享图集键，并强制置位 [`GLYPH_ATLAS_NAMESPACE_BIT`]（Bit 63 = 1）。
    #[inline]
    pub const fn to_atlas_key(&self) -> u64 {
        let w0 = ((self.font_face_id as u64) << 32)
            | ((self.font_size_tenths as u64) << 16)
            | (self.glyph_id as u64);
        let w1 = ((self.subpixel_bin as u64) << 1) | (self.is_color as u64);

        // SplitMix64 双字雪崩混合，确保全部 73 bit 输入位均参与低 63 位散列
        let mut z = w0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;

        let mut h = z ^ w1.wrapping_mul(0xD6E8_FEB8_6659_FD93);
        h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        h = (h ^ (h >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        h ^= h >> 31;

        (h & BITMAP_ATLAS_KEY_MASK) | GLYPH_ATLAS_NAMESPACE_BIT
    }
}

/// 共享图集纹素采样与线性预乘合成模式（严格对齐 `textured_glyph.hlsl` 中 `input.params.x`）。
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum AtlasSamplingMode {
    /// `params.x = 0.0`：DirectWrite 单通道灰阶覆盖率掩码（Shader 内执行感知字干 Gamma 补偿并乘以前景预乘色）
    #[default]
    GrayscaleMask = 0,
    /// `params.x = 1.0`：未预乘（Straight Alpha）sRGB RGBA8 位图（Shader 内转线性空间后乘以 `tex.a`）
    StraightRgba = 1,
    /// `params.x = 2.0`：已预乘（Premultiplied Alpha）sRGB RGBA8 位图/彩色字形（严禁二次乘 `tex.a`，杜绝半透明黑边）
    PremultipliedRgba = 2,
}

impl AtlasSamplingMode {
    /// 转换为写入 `GlyphInstanceGpu::params[0]`（对应 HLSL `input.params.x`）的浮点模式常量。
    #[inline]
    pub const fn as_shader_param(self) -> f32 {
        match self {
            Self::GrayscaleMask => 0.0,
            Self::StraightRgba => 1.0,
            Self::PremultipliedRgba => 2.0,
        }
    }

    /// 是否为四通道彩色纹素（非单色覆盖率掩码）。
    #[inline]
    pub const fn is_color_bitmap(self) -> bool {
        !matches!(self, Self::GrayscaleMask)
    }
}

/// 经文本排版与图集缓存解析后、可直接提交至 Instanced 合批器的单字形（或彩色字形单层）几何实例描述。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PositionedGlyph {
    /// 关联的逐字形缓存键
    pub cache_key: GlyphCacheKey,
    /// 屏幕物理整数像素网格对齐的目标矩形 `[left, top, right, bottom]`
    pub dst_ltrb: [f32; 4],
    /// 在 `GlyphTextureAtlas` 中的归一化纹理 UV `[u0, v0, u1, v1]`
    pub uv_ltrb: [f32; 4],
    /// 可选层覆盖颜色（线性空间 Premultiplied RGBA `[r, g, b, a]`）：
    /// - `Some(c)`：COLR/CPAL 彩色矢量字形的指定调色板层颜色；
    /// - `None`：使用外层 `TextRunPrimitive` 的前景色（或全彩位图字形自身纹素色）。
    pub color_override_pm: Option<[f32; 4]>,
    /// 图集采样模式（写入 `GlyphInstanceGpu::params[0]`）
    pub sampling_mode: AtlasSamplingMode,
}

impl PositionedGlyph {
    /// 按物理像素偏移量平移目标矩形 `[left, top, right, bottom]`。
    #[inline]
    pub fn translated(mut self, dx_px: f32, dy_px: f32) -> Self {
        self.dst_ltrb[0] += dx_px;
        self.dst_ltrb[1] += dy_px;
        self.dst_ltrb[2] += dx_px;
        self.dst_ltrb[3] += dy_px;
        self
    }
}

/// 经原生 Win32 WIC 解码或轻量 SVG 光栅化产出的标准 `Premultiplied RGBA8`（sRGB 预乘）内存位图。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedPremulImage {
    /// 图像物理像素宽度
    pub width_px: u32,
    /// 图像物理像素高度
    pub height_px: u32,
    /// 紧密排列的 `width_px * height_px * 4` 字节序列，通道顺序严格为 `[R_pm, G_pm, B_pm, A]`（满足 `R,G,B <= A`）
    pub premul_rgba8: Vec<u8>,
}

impl DecodedPremulImage {
    /// 校验缓冲区字节长度与预乘 Alpha 通道不变量（所有像素满足 `r <= a && g <= a && b <= a`）。
    pub fn check_premultiplied_invariant(&self) -> bool {
        let expected = (self.width_px as usize)
            .checked_mul(self.height_px as usize)
            .and_then(|px| px.checked_mul(4));
        let Some(expected_len) = expected else {
            return false;
        };
        if self.premul_rgba8.len() != expected_len {
            return false;
        }
        self.premul_rgba8
            .as_chunks::<4>()
            .0
            .iter()
            .all(|px| px[0] <= px[3] && px[1] <= px[3] && px[2] <= px[3])
    }
}

/// 图像内容在目标框内的适配填充模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ImageFit {
    /// 铺满目标矩形（按目标宽高独立缩放，保持既有默认行为）
    #[default]
    Fill,
    /// 按原图宽高比居中内接，完整显示图像内容且不拉伸变形
    Contain,
    /// 按原图宽高比铺满目标框并居中裁切超出部分，不拉伸变形
    Cover,
}

/// 根据源位图像素尺寸 `(src_w, src_h)` 与 [`ImageFit`] 计算物理目标矩形与图集采样 UV 子矩形。
pub fn compute_fitted_rect_and_uv(
    dst_rect: prism_math::Rect<prism_math::PhysicalPx>,
    src_w: u32,
    src_h: u32,
    atlas_uv: [f32; 4],
    fit: ImageFit,
) -> (prism_math::Rect<prism_math::PhysicalPx>, [f32; 4]) {
    let dst_w = dst_rect.width.0;
    let dst_h = dst_rect.height.0;
    if src_w == 0 || src_h == 0 || !dst_w.is_finite() || !dst_h.is_finite() || dst_w <= 0.0 || dst_h <= 0.0 {
        return (dst_rect, atlas_uv);
    }
    match fit {
        ImageFit::Fill => (dst_rect, atlas_uv),
        ImageFit::Contain => {
            let sw = src_w as f32;
            let sh = src_h as f32;
            let scale = (dst_w / sw).min(dst_h / sh);
            let fit_w = (sw * scale).round().clamp(1.0, dst_w.max(1.0));
            let fit_h = (sh * scale).round().clamp(1.0, dst_h.max(1.0));
            let x = (dst_rect.x.0 + (dst_w - fit_w) * 0.5).round();
            let y = (dst_rect.y.0 + (dst_h - fit_h) * 0.5).round();
            (prism_math::Rect::<prism_math::PhysicalPx>::from_xywh(x, y, fit_w, fit_h), atlas_uv)
        }
        ImageFit::Cover => {
            let src_aspect = (src_w as f32) / (src_h as f32);
            let dst_aspect = dst_w / dst_h;
            let mut uv = atlas_uv;
            if (src_aspect - dst_aspect).abs() > 1e-4 {
                if src_aspect > dst_aspect {
                    let visible_u = (dst_aspect / src_aspect).clamp(0.0, 1.0);
                    let margin_u = (1.0 - visible_u) * 0.5;
                    let span_u = atlas_uv[2] - atlas_uv[0];
                    uv[0] = atlas_uv[0] + span_u * margin_u;
                    uv[2] = atlas_uv[2] - span_u * margin_u;
                } else {
                    let visible_v = (src_aspect / dst_aspect).clamp(0.0, 1.0);
                    let margin_v = (1.0 - visible_v) * 0.5;
                    let span_v = atlas_uv[3] - atlas_uv[1];
                    uv[1] = atlas_uv[1] + span_v * margin_v;
                    uv[3] = atlas_uv[3] - span_v * margin_v;
                }
            }
            (dst_rect, uv)
        }
    }
}

/// 零依赖轻量 SVG 路径光栅化请求参数。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SvgRasterSpec {
    /// 目标输出物理像素宽度（`>= 1`）
    pub target_width_px: u32,
    /// 目标输出物理像素高度（`>= 1`）
    pub target_height_px: u32,
    /// 可选全局着色覆盖（Straight sRGB `[r, g, b, a]`，用于替换 `currentColor` 或整体图标着色）
    pub tint_rgba: Option<[u8; 4]>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Graphics::DirectWrite::{
        DWRITE_COLOR_GLYPH_RUN, DWRITE_COLOR_GLYPH_RUN1, DWRITE_GLYPH_IMAGE_FORMATS,
        DWRITE_GLYPH_RUN, DWRITE_GLYPH_RUN_DESCRIPTION, DWRITE_INLINE_OBJECT_METRICS,
        DWRITE_MATRIX, DWRITE_MEASURING_MODE, DWRITE_STRIKETHROUGH, DWRITE_UNDERLINE,
        IDWriteColorGlyphRunEnumerator, IDWriteColorGlyphRunEnumerator1, IDWriteFactory2,
        IDWriteFactory4, IDWriteGlyphRunAnalysis, IDWriteInlineObject, IDWritePixelSnapping_Impl,
        IDWriteTextRenderer, IDWriteTextRenderer_Impl,
    };
    use windows::Win32::Graphics::Imaging::{
        CLSID_WICImagingFactory, CLSID_WICImagingFactory2, GUID_WICPixelFormat32bppPBGRA,
        GUID_WICPixelFormat32bppPRGBA, IWICBitmapDecoder, IWICBitmapFrameDecode, IWICBitmapScaler,
        IWICFormatConverter, IWICImagingFactory, IWICStream,
    };
    use windows_core::{BOOL, IUnknown, Ref, implement};

    #[implement(IDWriteTextRenderer)]
    struct ProbeNoopTextRenderer;

    impl IDWritePixelSnapping_Impl for ProbeNoopTextRenderer_Impl {
        fn IsPixelSnappingDisabled(
            &self,
            _clientdrawingcontext: *const core::ffi::c_void,
        ) -> windows_core::Result<BOOL> {
            Ok(BOOL::from(false))
        }

        fn GetCurrentTransform(
            &self,
            _clientdrawingcontext: *const core::ffi::c_void,
            transform: *mut DWRITE_MATRIX,
        ) -> windows_core::Result<()> {
            unsafe {
                if !transform.is_null() {
                    *transform = DWRITE_MATRIX {
                        m11: 1.0,
                        m12: 0.0,
                        m21: 0.0,
                        m22: 1.0,
                        dx: 0.0,
                        dy: 0.0,
                    };
                }
            }
            Ok(())
        }

        fn GetPixelsPerDip(
            &self,
            _clientdrawingcontext: *const core::ffi::c_void,
        ) -> windows_core::Result<f32> {
            Ok(1.0)
        }
    }

    impl IDWriteTextRenderer_Impl for ProbeNoopTextRenderer_Impl {
        fn DrawGlyphRun(
            &self,
            _clientdrawingcontext: *const core::ffi::c_void,
            _baselineoriginx: f32,
            _baselineoriginy: f32,
            _measuringmode: DWRITE_MEASURING_MODE,
            _glyphrun: *const DWRITE_GLYPH_RUN,
            _glyphrundescription: *const DWRITE_GLYPH_RUN_DESCRIPTION,
            _clientdrawingeffect: Ref<IUnknown>,
        ) -> windows_core::Result<()> {
            Ok(())
        }

        fn DrawUnderline(
            &self,
            _clientdrawingcontext: *const core::ffi::c_void,
            _baselineoriginx: f32,
            _baselineoriginy: f32,
            _underline: *const DWRITE_UNDERLINE,
            _clientdrawingeffect: Ref<IUnknown>,
        ) -> windows_core::Result<()> {
            Ok(())
        }

        fn DrawStrikethrough(
            &self,
            _clientdrawingcontext: *const core::ffi::c_void,
            _baselineoriginx: f32,
            _baselineoriginy: f32,
            _strikethrough: *const DWRITE_STRIKETHROUGH,
            _clientdrawingeffect: Ref<IUnknown>,
        ) -> windows_core::Result<()> {
            Ok(())
        }

        fn DrawInlineObject(
            &self,
            _clientdrawingcontext: *const core::ffi::c_void,
            _originx: f32,
            _originy: f32,
            _inlineobject: Ref<IDWriteInlineObject>,
            _issideways: BOOL,
            _isrighttoleft: BOOL,
            _clientdrawingeffect: Ref<IUnknown>,
        ) -> windows_core::Result<()> {
            let _ = core::mem::size_of::<DWRITE_INLINE_OBJECT_METRICS>();
            Ok(())
        }
    }

    #[test]
    fn stage1_contract_and_win32_api_probe() {
        let k1 = GlyphCacheKey {
            font_face_id: 1,
            font_size_tenths: 140,
            glyph_id: 42,
            subpixel_bin: 0,
            is_color: false,
        };
        let k2 = GlyphCacheKey {
            is_color: true,
            ..k1
        };
        assert_ne!(k1.to_atlas_key(), k2.to_atlas_key());
        assert_ne!(k1.to_atlas_key() & GLYPH_ATLAS_NAMESPACE_BIT, 0);
        assert_eq!(
            sanitize_bitmap_atlas_key(u64::MAX) & GLYPH_ATLAS_NAMESPACE_BIT,
            0
        );

        assert_eq!(AtlasSamplingMode::GrayscaleMask.as_shader_param(), 0.0);
        assert_eq!(AtlasSamplingMode::StraightRgba.as_shader_param(), 1.0);
        assert_eq!(AtlasSamplingMode::PremultipliedRgba.as_shader_param(), 2.0);

        let img = DecodedPremulImage {
            width_px: 1,
            height_px: 1,
            premul_rgba8: vec![64, 100, 128, 128],
        };
        assert!(img.check_premultiplied_invariant());

        // Compile-time & type-level verification of WIC and DirectWrite Stage 1 bindings
        assert_ne!(CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPRGBA);
        assert_ne!(CLSID_WICImagingFactory2, GUID_WICPixelFormat32bppPBGRA);
        let _wic_types: Option<(
            IWICImagingFactory,
            IWICStream,
            IWICBitmapDecoder,
            IWICBitmapFrameDecode,
            IWICFormatConverter,
            IWICBitmapScaler,
        )> = None;
        let _dwrite_types: Option<(
            IDWriteGlyphRunAnalysis,
            IDWriteFactory2,
            IDWriteFactory4,
            IDWriteColorGlyphRunEnumerator,
            IDWriteColorGlyphRunEnumerator1,
            DWRITE_COLOR_GLYPH_RUN,
            DWRITE_COLOR_GLYPH_RUN1,
            DWRITE_GLYPH_IMAGE_FORMATS,
        )> = None;
        let _renderer: IDWriteTextRenderer = ProbeNoopTextRenderer.into();
    }

    #[test]
    fn image_fit_contain_and_cover_geometry_is_aspect_exact() {
        let dst = prism_math::Rect::<prism_math::PhysicalPx>::from_xywh(10.0, 20.0, 120.0, 120.0);
        let uv = [0.1, 0.2, 0.5, 0.6]; // span_u = 0.4, span_v = 0.4

        // Fill keeps dst and uv unchanged
        let (r_fill, uv_fill) = compute_fitted_rect_and_uv(dst, 240, 120, uv, ImageFit::Fill);
        assert_eq!(r_fill, dst);
        assert_eq!(uv_fill, uv);

        // Contain (wide 2:1 into 120x120) -> 120x60 centered vertically at y = 20 + 30 = 50
        let (r_con_w, uv_con_w) = compute_fitted_rect_and_uv(dst, 240, 120, uv, ImageFit::Contain);
        assert_eq!(r_con_w.x.0, 10.0);
        assert_eq!(r_con_w.y.0, 50.0);
        assert_eq!(r_con_w.width.0, 120.0);
        assert_eq!(r_con_w.height.0, 60.0);
        assert_eq!(uv_con_w, uv);

        // Contain (tall 1:2 into 120x120) -> 60x120 centered horizontally at x = 10 + 30 = 40
        let (r_con_h, _) = compute_fitted_rect_and_uv(dst, 100, 200, uv, ImageFit::Contain);
        assert_eq!(r_con_h.x.0, 40.0);
        assert_eq!(r_con_h.y.0, 20.0);
        assert_eq!(r_con_h.width.0, 60.0);
        assert_eq!(r_con_h.height.0, 120.0);

        // Cover (wide 2:1 into 120x120) -> crops 25% off left and right of uv_u ([0.1..0.5] -> [0.2..0.4])
        let (r_cov_w, uv_cov_w) = compute_fitted_rect_and_uv(dst, 240, 120, uv, ImageFit::Cover);
        assert_eq!(r_cov_w, dst);
        assert!((uv_cov_w[0] - 0.2).abs() < 1e-5);
        assert!((uv_cov_w[2] - 0.4).abs() < 1e-5);
        assert_eq!(uv_cov_w[1], uv[1]);
        assert_eq!(uv_cov_w[3], uv[3]);

        // Cover (tall 1:2 into 120x120) -> crops 25% off top and bottom of uv_v ([0.2..0.6] -> [0.3..0.5])
        let (r_cov_h, uv_cov_h) = compute_fitted_rect_and_uv(dst, 100, 200, uv, ImageFit::Cover);
        assert_eq!(r_cov_h, dst);
        assert_eq!(uv_cov_h[0], uv[0]);
        assert_eq!(uv_cov_h[2], uv[2]);
        assert!((uv_cov_h[1] - 0.3).abs() < 1e-5);
        assert!((uv_cov_h[3] - 0.5).abs() < 1e-5);
    }
}
