//! DirectWrite 逐字形排版缓存、`Segoe UI Emoji` 彩色字形拆解、光标命中与兼容离屏光栅管线

use crate::atlas::{AtlasEntry, GlyphTextureAtlas, ATLAS_SIZE};
use crate::stage1_contract::{
    sanitize_bitmap_atlas_key, AtlasSamplingMode, GlyphCacheKey, PositionedGlyph,
};
use prism_math::{Color, LogicalPx, PhysicalPx, Point, ScaleFactor, Size};
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use windows::core::{Interface, BOOL, PCWSTR};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1DeviceContext4, ID2D1Factory,
    ID2D1SolidColorBrush, ID2D1SvgGlyphStyle, D2D1_COLOR_BITMAP_GLYPH_SNAP_OPTION_DEFAULT,
    D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_DEFAULT,
    D2D1_RENDER_TARGET_USAGE_NONE, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::Direct3D11::ID3D11DeviceContext;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ,
};
use windows_core::{implement, AsImpl, IUnknown, Ref};
use windows_numerics::Vector2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FontRole {
    UiRegular,
    UiSemibold,
    Mono,
}

struct OffscreenDib {
    hdc: HDC,
    hbmp: HBITMAP,
    old_obj: HGDIOBJ,
    bits: *mut u8,
    width: u32,
    height: u32,
}

impl Drop for OffscreenDib {
    fn drop(&mut self) {
        unsafe {
            if !self.hdc.is_invalid() {
                if !self.old_obj.is_invalid() {
                    let _ = SelectObject(self.hdc, self.old_obj);
                }
                if !self.hbmp.is_invalid() {
                    let _ = DeleteObject(self.hbmp.into());
                }
                let _ = DeleteDC(self.hdc);
            }
        }
    }
}

impl OffscreenDib {
    fn create(width: u32, height: u32) -> Result<Self, String> {
        let width = width.max(64);
        let height = height.max(64);
        unsafe {
            let hdc = CreateCompatibleDC(None);
            if hdc.is_invalid() {
                return Err("CreateCompatibleDC failed".to_string());
            }
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: core::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width as i32,
                    biHeight: -(height as i32), // Top-down DIB
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut core::ffi::c_void = core::ptr::null_mut();
            let hbmp = CreateDIBSection(Some(hdc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
                .map_err(|e| format!("CreateDIBSection failed: {e}"))?;
            if hbmp.is_invalid() || bits.is_null() {
                let _ = DeleteDC(hdc);
                return Err("CreateDIBSection returned null".to_string());
            }
            let old_obj = SelectObject(hdc, hbmp.into());
            Ok(Self {
                hdc,
                hbmp,
                old_obj,
                bits: bits as *mut u8,
                width,
                height,
            })
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct CachedGlyphPlacement {
    offset_left_px: i16,
    offset_top_px: i16,
    width_px: u16,
    height_px: u16,
    sampling_mode: AtlasSamplingMode,
}

struct ScopedGlyphRun {
    raw: DWRITE_GLYPH_RUN,
}

impl ScopedGlyphRun {
    fn new(
        font_face: IDWriteFontFace,
        font_em_size: f32,
        indices: &[u16],
        advances: &[f32],
        offsets: &[DWRITE_GLYPH_OFFSET],
        is_sideways: BOOL,
        bidi_level: u32,
    ) -> Self {
        Self {
            raw: DWRITE_GLYPH_RUN {
                fontFace: core::mem::ManuallyDrop::new(Some(font_face)),
                fontEmSize: font_em_size,
                glyphCount: indices.len() as u32,
                glyphIndices: indices.as_ptr(),
                glyphAdvances: advances.as_ptr(),
                glyphOffsets: offsets.as_ptr(),
                isSideways: is_sideways,
                bidiLevel: bidi_level,
            },
        }
    }
}

impl Drop for ScopedGlyphRun {
    fn drop(&mut self) {
        unsafe {
            let _ = core::mem::ManuallyDrop::take(&mut self.raw.fontFace);
        }
    }
}

struct CollectedGlyphRun {
    baseline_x: f32,
    baseline_y: f32,
    measuring_mode: DWRITE_MEASURING_MODE,
    font_face: IDWriteFontFace,
    font_em_size: f32,
    glyph_indices: Vec<u16>,
    glyph_advances: Vec<f32>,
    glyph_offsets: Vec<DWRITE_GLYPH_OFFSET>,
    is_sideways: BOOL,
    bidi_level: u32,
}

#[implement(IDWriteTextRenderer)]
struct GlyphRunCollector {
    runs: RefCell<Vec<CollectedGlyphRun>>,
}

impl IDWritePixelSnapping_Impl for GlyphRunCollector_Impl {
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

impl IDWriteTextRenderer_Impl for GlyphRunCollector_Impl {
    fn DrawGlyphRun(
        &self,
        _clientdrawingcontext: *const core::ffi::c_void,
        baselineoriginx: f32,
        baselineoriginy: f32,
        measuringmode: DWRITE_MEASURING_MODE,
        glyphrun: *const DWRITE_GLYPH_RUN,
        _glyphrundescription: *const DWRITE_GLYPH_RUN_DESCRIPTION,
        _clientdrawingeffect: Ref<IUnknown>,
    ) -> windows_core::Result<()> {
        if glyphrun.is_null() {
            return Ok(());
        }
        let run = unsafe { &*glyphrun };
        let count = run.glyphCount as usize;
        if count == 0 || run.glyphIndices.is_null() {
            return Ok(());
        }
        let Some(font_face) = (*run.fontFace).clone() else {
            return Ok(());
        };

        let glyph_indices = unsafe { core::slice::from_raw_parts(run.glyphIndices, count) }.to_vec();
        let glyph_advances = if run.glyphAdvances.is_null() {
            vec![0.0; count]
        } else {
            unsafe { core::slice::from_raw_parts(run.glyphAdvances, count) }.to_vec()
        };
        let glyph_offsets = if run.glyphOffsets.is_null() {
            vec![DWRITE_GLYPH_OFFSET::default(); count]
        } else {
            unsafe { core::slice::from_raw_parts(run.glyphOffsets, count) }.to_vec()
        };

        if let Ok(mut guard) = self.runs.try_borrow_mut() {
            guard.push(CollectedGlyphRun {
                baseline_x: baselineoriginx,
                baseline_y: baselineoriginy,
                measuring_mode: measuringmode,
                font_face,
                font_em_size: run.fontEmSize,
                glyph_indices,
                glyph_advances,
                glyph_offsets,
                is_sideways: run.isSideways,
                bidi_level: run.bidiLevel,
            });
        }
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
        clientdrawingcontext: *const core::ffi::c_void,
        originx: f32,
        originy: f32,
        inlineobject: Ref<IDWriteInlineObject>,
        issideways: BOOL,
        isrighttoleft: BOOL,
        clientdrawingeffect: Ref<IUnknown>,
    ) -> windows_core::Result<()> {
        if !clientdrawingcontext.is_null() {
            if let Some(inline_obj) = inlineobject.as_ref() {
                let renderer_ref = unsafe { &*(clientdrawingcontext as *const IDWriteTextRenderer) };
                let _ = unsafe {
                    inline_obj.Draw(
                        Some(clientdrawingcontext),
                        renderer_ref,
                        originx,
                        originy,
                        issideways.as_bool(),
                        isrighttoleft.as_bool(),
                        clientdrawingeffect.as_ref(),
                    )
                };
            }
        }
        Ok(())
    }
}

struct GlyphImageDataGuard<'a> {
    face4: &'a IDWriteFontFace4,
    ctx: *mut core::ffi::c_void,
}

impl Drop for GlyphImageDataGuard<'_> {
    fn drop(&mut self) {
        if !self.ctx.is_null() {
            unsafe {
                self.face4.ReleaseGlyphImageData(self.ctx);
            }
        }
    }
}

pub struct DirectWriteTextEngine {
    dwrite_factory: IDWriteFactory,
    dwrite_factory2: Option<IDWriteFactory2>,
    dwrite_factory4: Option<IDWriteFactory4>,
    _d2d_factory: ID2D1Factory,
    dc_target: ID2D1DCRenderTarget,
    d2d_dc4: Option<ID2D1DeviceContext4>,
    white_brush: ID2D1SolidColorBrush,
    dib: OffscreenDib,
    scratch_rgba: Vec<u8>,
    scratch_alpha: Vec<u8>,

    pub ui_latin_family: String,
    pub ui_cjk_family: String,
    pub mono_family: String,
    pub emoji_family: String,
    ui_cjk_family_w: Vec<u16>,
    emoji_family_w: Vec<u16>,

    format_cache: HashMap<(FontRole, u32), IDWriteTextFormat>,
    measure_cache: HashMap<u64, Size<PhysicalPx>>,

    font_face_ptr_ids: HashMap<usize, (IDWriteFontFace, u32)>,
    font_fingerprint_ids: HashMap<u64, u32>,
    next_font_face_id: u32,
    glyph_placements: HashMap<u64, CachedGlyphPlacement>,
}

impl DirectWriteTextEngine {
    pub fn new() -> Result<Self, String> {
        let dwrite_factory: IDWriteFactory = unsafe {
            DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)
                .map_err(|e| format!("DWriteCreateFactory failed: {e}"))?
        };
        let dwrite_factory2 = dwrite_factory.cast::<IDWriteFactory2>().ok();
        let dwrite_factory4 = dwrite_factory.cast::<IDWriteFactory4>().ok();

        let d2d_factory: ID2D1Factory = unsafe {
            D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)
                .map_err(|e| format!("D2D1CreateFactory failed: {e}"))?
        };

        let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            usage: D2D1_RENDER_TARGET_USAGE_NONE,
            minLevel: Default::default(),
        };

        let dc_target = unsafe {
            d2d_factory
                .CreateDCRenderTarget(&rt_props)
                .map_err(|e| format!("CreateDCRenderTarget failed: {e}"))?
        };
        let d2d_dc4 = dc_target.cast::<ID2D1DeviceContext4>().ok();

        let white = D2D1_COLOR_F {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 1.0,
        };
        let white_brush = unsafe {
            dc_target
                .CreateSolidColorBrush(&white, None)
                .map_err(|e| format!("CreateSolidColorBrush failed: {e}"))?
        };

        let dib = OffscreenDib::create(1024, 192)?;

        // 严格遵循 ui-aesthetic-baseline 解析最佳已安装字体栈
        let ui_latin_family = resolve_first_installed_font(
            &dwrite_factory,
            &[
                "Atkinson Hyperlegible Next",
                "Atkinson Hyperlegible",
                "Segoe UI",
                "Arial",
            ],
            "Segoe UI",
        );
        let ui_cjk_family = resolve_first_installed_font(
            &dwrite_factory,
            &[
                "Noto Sans SC",
                "HarmonyOS Sans SC",
                "MiSans",
                "Source Han Sans SC",
                "PingFang SC",
                "Microsoft YaHei UI",
            ],
            "Microsoft YaHei UI",
        );
        let mono_family = resolve_first_installed_font(
            &dwrite_factory,
            &[
                "Atkinson Hyperlegible Mono",
                "JetBrains Mono",
                "Cascadia Mono",
                "Consolas",
            ],
            "Consolas",
        );
        let emoji_family = resolve_first_installed_font(
            &dwrite_factory,
            &["Segoe UI Emoji"],
            "",
        );

        let ui_cjk_family_w = ui_cjk_family
            .encode_utf16()
            .chain(core::iter::once(0))
            .collect();
        let emoji_family_w = if emoji_family.is_empty() {
            Vec::new()
        } else {
            emoji_family
                .encode_utf16()
                .chain(core::iter::once(0))
                .collect()
        };

        Ok(Self {
            dwrite_factory,
            dwrite_factory2,
            dwrite_factory4,
            _d2d_factory: d2d_factory,
            dc_target,
            d2d_dc4,
            white_brush,
            dib,
            scratch_rgba: Vec::with_capacity(64 * 1024),
            scratch_alpha: Vec::with_capacity(16 * 1024),
            ui_latin_family,
            ui_cjk_family,
            mono_family,
            emoji_family,
            ui_cjk_family_w,
            emoji_family_w,
            format_cache: HashMap::with_capacity(32),
            measure_cache: HashMap::with_capacity(2048),
            font_face_ptr_ids: HashMap::with_capacity(16),
            font_fingerprint_ids: HashMap::with_capacity(16),
            next_font_face_id: 1,
            glyph_placements: HashMap::with_capacity(4096),
        })
    }

    pub fn resolved_font_summary(&self) -> String {
        format!(
            "{} + {} / {}",
            self.ui_latin_family, self.ui_cjk_family, self.mono_family
        )
    }

    /// 测量纯文本在逻辑坐标系下的尺寸（内部基于当前物理 DPI 精确排版后转回逻辑尺寸）
    pub fn measure_text(
        &mut self,
        text: &str,
        role: FontRole,
        logical_font_size: LogicalPx,
        scale: ScaleFactor,
        max_logical_width: Option<LogicalPx>,
    ) -> Size<LogicalPx> {
        if text.is_empty() {
            return Size::new(LogicalPx(0.0), LogicalPx((logical_font_size.0 * 1.35).ceil()));
        }

        let phys_font_tenths = ((logical_font_size.0 * scale.0 * 10.0).round() as u32).max(60);
        let max_phys_w = max_logical_width
            .map(|w| (w.0 * scale.0).round().max(1.0))
            .unwrap_or(8192.0);
        let key = compute_text_cache_key(text, role, phys_font_tenths, max_phys_w as u32, false);

        if let Some(&phys_sz) = self.measure_cache.get(&key) {
            return phys_sz.to_logical(scale);
        }

        let Ok(layout) = self.build_layout(text, role, phys_font_tenths, max_phys_w, false) else {
            return Size::new(
                LogicalPx(text.chars().count() as f32 * logical_font_size.0 * 0.55),
                LogicalPx(logical_font_size.0 * 1.4),
            );
        };

        let mut metrics = DWRITE_TEXT_METRICS::default();
        if unsafe { layout.GetMetrics(&mut metrics).is_ok() } {
            let sz = Size::new(
                PhysicalPx(metrics.widthIncludingTrailingWhitespace.ceil() + 2.0),
                PhysicalPx(metrics.height.ceil()),
            );
            if self.measure_cache.len() > 8192 {
                self.measure_cache.clear();
            }
            self.measure_cache.insert(key, sz);
            sz.to_logical(scale)
        } else {
            Size::new(LogicalPx(0.0), LogicalPx(logical_font_size.0 * 1.4))
        }
    }

    /// 计算单行文本中指定字符索引处的精确逻辑光标 X 偏移（供 TextInput 光标与 IME 候选框定位）
    pub fn caret_x_at_char(
        &mut self,
        text: &str,
        char_index: usize,
        role: FontRole,
        logical_font_size: LogicalPx,
        scale: ScaleFactor,
    ) -> LogicalPx {
        if text.is_empty() || char_index == 0 {
            return LogicalPx(0.0);
        }
        let phys_font_tenths = ((logical_font_size.0 * scale.0 * 10.0).round() as u32).max(60);
        let Ok(layout) = self.build_layout(text, role, phys_font_tenths, 16384.0, false) else {
            return LogicalPx(0.0);
        };

        let utf16_pos: u32 = text
            .chars()
            .take(char_index)
            .map(|c| c.len_utf16() as u32)
            .sum();

        let mut px = 0.0f32;
        let mut py = 0.0f32;
        let mut hit = DWRITE_HIT_TEST_METRICS::default();
        if unsafe {
            layout
                .HitTestTextPosition(utf16_pos, false, &mut px, &mut py, &mut hit)
                .is_ok()
        } {
            PhysicalPx(px).to_logical(scale)
        } else {
            LogicalPx(0.0)
        }
    }

    /// 点击位置反查单行文本中的字符索引（支持中英文混排半字对齐）
    pub fn char_index_at_x(
        &mut self,
        text: &str,
        local_x: LogicalPx,
        role: FontRole,
        logical_font_size: LogicalPx,
        scale: ScaleFactor,
    ) -> usize {
        if text.is_empty() || local_x.0 <= 0.0 {
            return 0;
        }
        let phys_font_tenths = ((logical_font_size.0 * scale.0 * 10.0).round() as u32).max(60);
        let Ok(layout) = self.build_layout(text, role, phys_font_tenths, 16384.0, false) else {
            return text.chars().count();
        };

        let phys_x = local_x.0 * scale.0;
        let mut is_trailing = BOOL(0);
        let mut is_inside = BOOL(0);
        let mut hit = DWRITE_HIT_TEST_METRICS::default();
        if unsafe {
            layout
                .HitTestPoint(phys_x, 2.0, &mut is_trailing, &mut is_inside, &mut hit)
                .is_ok()
        } {
            let target_u16 = hit.textPosition + if is_trailing.as_bool() { hit.length } else { 0 };
            let mut acc_u16 = 0u32;
            for (char_idx, ch) in text.chars().enumerate() {
                if acc_u16 >= target_u16 {
                    return char_idx;
                }
                acc_u16 += ch.len_utf16() as u32;
            }
        }
        text.chars().count()
    }

    /// 光栅化或命中缓存，返回该文本块在动态图集中的 AtlasEntry
    pub fn rasterize_or_get(
        &mut self,
        d3d_context: &ID3D11DeviceContext,
        atlas: &mut GlyphTextureAtlas,
        frame_id: u64,
        text: &str,
        role: FontRole,
        logical_font_size: LogicalPx,
        scale: ScaleFactor,
        max_logical_width: Option<LogicalPx>,
        ellipsis: bool,
    ) -> Option<AtlasEntry> {
        if text.is_empty() {
            return None;
        }

        let phys_font_tenths = ((logical_font_size.0 * scale.0 * 10.0).round() as u32).max(60);
        let max_phys_w = max_logical_width
            .map(|w| (w.0 * scale.0).round().max(4.0))
            .unwrap_or((ATLAS_SIZE - 16) as f32)
            .min((ATLAS_SIZE - 16) as f32);

        let key = compute_text_cache_key(text, role, phys_font_tenths, max_phys_w as u32, ellipsis);
        if let Some(hit) = atlas.get(key, frame_id) {
            return Some(hit);
        }

        let layout = self
            .build_layout(text, role, phys_font_tenths, max_phys_w, ellipsis)
            .ok()?;

        let mut metrics = DWRITE_TEXT_METRICS::default();
        unsafe {
            layout.GetMetrics(&mut metrics).ok()?;
        }

        let bmp_w = ((metrics.widthIncludingTrailingWhitespace.ceil() as u32) + 3)
            .min(max_phys_w.ceil() as u32 + 3)
            .min(ATLAS_SIZE - 12);
        let bmp_h = ((metrics.height.ceil() as u32) + 2).min(512);
        if bmp_w == 0 || bmp_h == 0 {
            return None;
        }

        self.ensure_dib_size(bmp_w, bmp_h).ok()?;

        let bind_rc = RECT {
            left: 0,
            top: 0,
            right: bmp_w as i32,
            bottom: bmp_h as i32,
        };
        let clear_zero = D2D1_COLOR_F {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.0,
        };

        unsafe {
            self.dc_target.BindDC(self.dib.hdc, &bind_rc).ok()?;
            self.dc_target.BeginDraw();
            self.dc_target
                .SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            self.dc_target.Clear(Some(&clear_zero));
            self.dc_target.DrawTextLayout(
                Vector2 { X: 1.0, Y: 1.0 },
                &layout,
                &self.white_brush,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
            );
            let _ = self.dc_target.EndDraw(None, None);
        }

        // 从 DIBSection 提取灰阶覆盖率 Alpha 到紧凑 RGBA8 缓冲
        let pixel_count = (bmp_w * bmp_h) as usize;
        self.scratch_rgba.resize(pixel_count * 4, 0);
        let src_stride = (self.dib.width * 4) as usize;
        unsafe {
            for y in 0..(bmp_h as usize) {
                let src_row = self.dib.bits.add(y * src_stride);
                let dst_row = &mut self.scratch_rgba[y * (bmp_w as usize) * 4..(y + 1) * (bmp_w as usize) * 4];
                for x in 0..(bmp_w as usize) {
                    // BGRA 预乘白字在黑透底上的 G / A 通道即精准灰阶覆盖率
                    let b = *src_row.add(x * 4);
                    let g = *src_row.add(x * 4 + 1);
                    let r = *src_row.add(x * 4 + 2);
                    let a = *src_row.add(x * 4 + 3);
                    let cov = a.max(g).max(r).max(b);
                    dst_row[x * 4] = 255;
                    dst_row[x * 4 + 1] = 255;
                    dst_row[x * 4 + 2] = 255;
                    dst_row[x * 4 + 3] = cov;
                }
            }
        }

        atlas.insert_rgba8(
            d3d_context,
            key,
            bmp_w,
            bmp_h,
            &self.scratch_rgba,
            false,
            frame_id,
        )
    }

    /// Stage 1 逐字形排版、彩色 Emoji 层拆解与共享图集紧凑缓存入口（返回可直接合批的 `PositionedGlyph` 序列）。
    #[allow(clippy::too_many_arguments)]
    pub fn shape_and_cache_glyphs(
        &mut self,
        d3d_context: &ID3D11DeviceContext,
        atlas: &mut GlyphTextureAtlas,
        frame_id: u64,
        text: &str,
        role: FontRole,
        logical_font_size: LogicalPx,
        scale: ScaleFactor,
        origin: Point<PhysicalPx>,
        max_logical_width: Option<LogicalPx>,
        ellipsis: bool,
    ) -> Result<Vec<PositionedGlyph>, String> {
        let mut out = Vec::with_capacity(text.len().min(256));
        self.shape_and_cache_glyphs_into(
            d3d_context,
            atlas,
            frame_id,
            text,
            role,
            logical_font_size,
            scale,
            origin,
            max_logical_width,
            ellipsis,
            &mut out,
        )?;
        Ok(out)
    }

    /// 零额外 Vec 分配版本：将排版并缓存后的单字形 / 彩色层追加至 `out_glyphs`（供每帧热路径复用缓冲）。
    #[allow(clippy::too_many_arguments)]
    pub fn shape_and_cache_glyphs_into(
        &mut self,
        d3d_context: &ID3D11DeviceContext,
        atlas: &mut GlyphTextureAtlas,
        frame_id: u64,
        text: &str,
        role: FontRole,
        logical_font_size: LogicalPx,
        scale: ScaleFactor,
        origin: Point<PhysicalPx>,
        max_logical_width: Option<LogicalPx>,
        ellipsis: bool,
        out_glyphs: &mut Vec<PositionedGlyph>,
    ) -> Result<(), String> {
        if text.is_empty() {
            return Ok(());
        }

        let phys_font_tenths =
            ((logical_font_size.0 * scale.0 * 10.0).round() as u32).clamp(60, u16::MAX as u32);
        let max_phys_w = max_logical_width
            .map(|w| (w.0 * scale.0).round().max(4.0))
            .unwrap_or(65_536.0);

        let layout = self.build_layout(text, role, phys_font_tenths, max_phys_w, ellipsis)?;

        let collector = GlyphRunCollector {
            runs: RefCell::new(Vec::with_capacity(8)),
        };
        let renderer: IDWriteTextRenderer = collector.into();

        let snapped_origin_x = origin.x.0.round();
        let snapped_origin_y = origin.y.0.round();
        let ctx_ptr = (&renderer as *const IDWriteTextRenderer) as *const core::ffi::c_void;

        unsafe {
            layout
                .Draw(Some(ctx_ptr), &renderer, snapped_origin_x, snapped_origin_y)
                .map_err(|e| format!("IDWriteTextLayout::Draw failed: {e}"))?;
        }

        // 从自定义渲染器安全取回收集到的全部字形运行
        let collected_runs: Vec<CollectedGlyphRun> = unsafe {
            let impl_ref: &GlyphRunCollector = renderer.as_impl();
            match impl_ref.runs.try_borrow_mut() {
                Ok(mut guard) => core::mem::take(&mut *guard),
                Err(_) => Vec::new(),
            }
        };

        if self.glyph_placements.len() > 65_536 {
            self.glyph_placements.clear();
        }

        for run in &collected_runs {
            self.emit_collected_run(d3d_context, atlas, frame_id, run, out_glyphs);
        }

        Ok(())
    }

    fn emit_collected_run(
        &mut self,
        d3d_context: &ID3D11DeviceContext,
        atlas: &mut GlyphTextureAtlas,
        frame_id: u64,
        run: &CollectedGlyphRun,
        out_glyphs: &mut Vec<PositionedGlyph>,
    ) {
        let scoped = ScopedGlyphRun::new(
            run.font_face.clone(),
            run.font_em_size,
            &run.glyph_indices,
            &run.glyph_advances,
            &run.glyph_offsets,
            run.is_sideways,
            run.bidi_level,
        );

        // 1. 优先通过 IDWriteFactory4::TranslateColorGlyphRun 拆解 COLR/CPAL 矢量层与 RGBA/PNG/SVG 位图层
        if let Some(f4) = self.dwrite_factory4.clone() {
            let desired_formats = DWRITE_GLYPH_IMAGE_FORMATS(
                DWRITE_GLYPH_IMAGE_FORMATS_TRUETYPE.0
                    | DWRITE_GLYPH_IMAGE_FORMATS_CFF.0
                    | DWRITE_GLYPH_IMAGE_FORMATS_COLR.0
                    | DWRITE_GLYPH_IMAGE_FORMATS_PNG.0
                    | DWRITE_GLYPH_IMAGE_FORMATS_PREMULTIPLIED_B8G8R8A8.0
                    | DWRITE_GLYPH_IMAGE_FORMATS_SVG.0,
            );
            let translated = unsafe {
                f4.TranslateColorGlyphRun(
                    Vector2 {
                        X: run.baseline_x,
                        Y: run.baseline_y,
                    },
                    &scoped.raw,
                    None,
                    desired_formats,
                    run.measuring_mode,
                    None,
                    0,
                )
            };

            if let Ok(enum1) = translated {
                while unsafe { enum1.MoveNext() }
                    .map(|b| b.as_bool())
                    .unwrap_or(false)
                {
                    let Ok(run_ptr) = (unsafe { enum1.GetCurrentRun() }) else {
                        break;
                    };
                    if run_ptr.is_null() {
                        continue;
                    }
                    let color_run = unsafe { &*run_ptr };
                    let fmt = color_run.glyphImageFormat;
                    let base = &color_run.Base;

                    let bitmap_mask = DWRITE_GLYPH_IMAGE_FORMATS_PNG.0
                        | DWRITE_GLYPH_IMAGE_FORMATS_PREMULTIPLIED_B8G8R8A8.0
                        | DWRITE_GLYPH_IMAGE_FORMATS_SVG.0
                        | DWRITE_GLYPH_IMAGE_FORMATS_JPEG.0
                        | DWRITE_GLYPH_IMAGE_FORMATS_TIFF.0
                        | DWRITE_GLYPH_IMAGE_FORMATS_COLR_PAINT_TREE.0;

                    if fmt == DWRITE_GLYPH_IMAGE_FORMATS_NONE {
                        self.emit_raw_glyph_subrun_grayscale(
                            d3d_context,
                            atlas,
                            frame_id,
                            &base.glyphRun,
                            base.baselineOriginX,
                            base.baselineOriginY,
                            None,
                            out_glyphs,
                        );
                    } else if (fmt.0 & bitmap_mask) != 0 {
                        self.emit_raw_glyph_subrun_color_bitmap(
                            d3d_context,
                            atlas,
                            frame_id,
                            &base.glyphRun,
                            base.baselineOriginX,
                            base.baselineOriginY,
                            fmt,
                            color_run.measuringMode,
                            out_glyphs,
                        );
                    } else {
                        let color_override_pm = if base.paletteIndex == 0xFFFF {
                            None
                        } else {
                            let c = base.runColor;
                            Some(Color::rgba(c.r, c.g, c.b, c.a).to_premultiplied_linear_array())
                        };
                        self.emit_raw_glyph_subrun_grayscale(
                            d3d_context,
                            atlas,
                            frame_id,
                            &base.glyphRun,
                            base.baselineOriginX,
                            base.baselineOriginY,
                            color_override_pm,
                            out_glyphs,
                        );
                    }
                }
                return;
            }
        } else if let Some(f2) = self.dwrite_factory2.clone() {
            // 回退 IDWriteFactory2::TranslateColorGlyphRun（纯 COLR/CPAL 多层矢量枚举）
            let translated = unsafe {
                f2.TranslateColorGlyphRun(
                    run.baseline_x,
                    run.baseline_y,
                    &scoped.raw,
                    None,
                    run.measuring_mode,
                    None,
                    0,
                )
            };
            if let Ok(enum0) = translated {
                while unsafe { enum0.MoveNext() }
                    .map(|b| b.as_bool())
                    .unwrap_or(false)
                {
                    let Ok(run_ptr) = (unsafe { enum0.GetCurrentRun() }) else {
                        break;
                    };
                    if run_ptr.is_null() {
                        continue;
                    }
                    let color_run = unsafe { &*run_ptr };
                    let color_override_pm = if color_run.paletteIndex == 0xFFFF {
                        None
                    } else {
                        let c = color_run.runColor;
                        Some(Color::rgba(c.r, c.g, c.b, c.a).to_premultiplied_linear_array())
                    };
                    self.emit_raw_glyph_subrun_grayscale(
                        d3d_context,
                        atlas,
                        frame_id,
                        &color_run.glyphRun,
                        color_run.baselineOriginX,
                        color_run.baselineOriginY,
                        color_override_pm,
                        out_glyphs,
                    );
                }
                return;
            }
        }

        // 2. 常规单色字形运行（DWRITE_E_NOCOLOR）
        self.emit_raw_glyph_subrun_grayscale(
            d3d_context,
            atlas,
            frame_id,
            &scoped.raw,
            run.baseline_x,
            run.baseline_y,
            None,
            out_glyphs,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_raw_glyph_subrun_grayscale(
        &mut self,
        d3d_context: &ID3D11DeviceContext,
        atlas: &mut GlyphTextureAtlas,
        frame_id: u64,
        raw_run: &DWRITE_GLYPH_RUN,
        baseline_x: f32,
        baseline_y: f32,
        color_override_pm: Option<[f32; 4]>,
        out_glyphs: &mut Vec<PositionedGlyph>,
    ) {
        let count = raw_run.glyphCount as usize;
        if count == 0 || raw_run.glyphIndices.is_null() {
            return;
        }
        let Some(font_face) = (*raw_run.fontFace).clone() else {
            return;
        };
        let font_face_id = self.register_font_face_id(&font_face);
        let font_size_tenths =
            (raw_run.fontEmSize * 10.0).round().clamp(10.0, u16::MAX as f32) as u16;
        let is_rtl = (raw_run.bidiLevel & 1) != 0;

        let indices = unsafe { core::slice::from_raw_parts(raw_run.glyphIndices, count) };
        let advances = if raw_run.glyphAdvances.is_null() {
            None
        } else {
            Some(unsafe { core::slice::from_raw_parts(raw_run.glyphAdvances, count) })
        };
        let offsets = if raw_run.glyphOffsets.is_null() {
            None
        } else {
            Some(unsafe { core::slice::from_raw_parts(raw_run.glyphOffsets, count) })
        };

        let mut pen_x = baseline_x;
        for i in 0..count {
            let adv = advances.map_or(0.0, |a| a[i]);
            let off = offsets.map_or(
                DWRITE_GLYPH_OFFSET {
                    advanceOffset: 0.0,
                    ascenderOffset: 0.0,
                },
                |o| o[i],
            );

            let (glyph_x, glyph_y) = if is_rtl {
                pen_x -= adv;
                (pen_x - off.advanceOffset, baseline_y - off.ascenderOffset)
            } else {
                let gx = pen_x + off.advanceOffset;
                pen_x += adv;
                (gx, baseline_y - off.ascenderOffset)
            };

            let glyph_id = indices[i];
            let cache_key = GlyphCacheKey {
                font_face_id,
                font_size_tenths,
                glyph_id,
                subpixel_bin: 0,
                is_color: false,
            };

            if let Some((entry, placement)) = self.get_or_rasterize_grayscale_glyph(
                d3d_context,
                atlas,
                frame_id,
                cache_key,
                &font_face,
                raw_run.fontEmSize,
                raw_run.isSideways,
            ) {
                let snapped_x = glyph_x.round();
                let snapped_y = glyph_y.round();
                let left = snapped_x + (placement.offset_left_px as f32);
                let top = snapped_y + (placement.offset_top_px as f32);
                let right = left + (placement.width_px as f32);
                let bottom = top + (placement.height_px as f32);

                out_glyphs.push(PositionedGlyph {
                    cache_key,
                    dst_ltrb: [left, top, right, bottom],
                    uv_ltrb: entry.uv_ltrb,
                    color_override_pm,
                    sampling_mode: placement.sampling_mode,
                });
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_raw_glyph_subrun_color_bitmap(
        &mut self,
        d3d_context: &ID3D11DeviceContext,
        atlas: &mut GlyphTextureAtlas,
        frame_id: u64,
        raw_run: &DWRITE_GLYPH_RUN,
        baseline_x: f32,
        baseline_y: f32,
        image_format: DWRITE_GLYPH_IMAGE_FORMATS,
        measuring_mode: DWRITE_MEASURING_MODE,
        out_glyphs: &mut Vec<PositionedGlyph>,
    ) {
        let count = raw_run.glyphCount as usize;
        if count == 0 || raw_run.glyphIndices.is_null() {
            return;
        }
        let Some(font_face) = (*raw_run.fontFace).clone() else {
            return;
        };
        let font_face_id = self.register_font_face_id(&font_face);
        let font_size_tenths =
            (raw_run.fontEmSize * 10.0).round().clamp(10.0, u16::MAX as f32) as u16;
        let is_rtl = (raw_run.bidiLevel & 1) != 0;

        let indices = unsafe { core::slice::from_raw_parts(raw_run.glyphIndices, count) };
        let advances = if raw_run.glyphAdvances.is_null() {
            None
        } else {
            Some(unsafe { core::slice::from_raw_parts(raw_run.glyphAdvances, count) })
        };
        let offsets = if raw_run.glyphOffsets.is_null() {
            None
        } else {
            Some(unsafe { core::slice::from_raw_parts(raw_run.glyphOffsets, count) })
        };

        let mut pen_x = baseline_x;
        for i in 0..count {
            let adv = advances.map_or(0.0, |a| a[i]);
            let off = offsets.map_or(
                DWRITE_GLYPH_OFFSET {
                    advanceOffset: 0.0,
                    ascenderOffset: 0.0,
                },
                |o| o[i],
            );

            let (glyph_x, glyph_y) = if is_rtl {
                pen_x -= adv;
                (pen_x - off.advanceOffset, baseline_y - off.ascenderOffset)
            } else {
                let gx = pen_x + off.advanceOffset;
                pen_x += adv;
                (gx, baseline_y - off.ascenderOffset)
            };

            let glyph_id = indices[i];
            let cache_key = GlyphCacheKey {
                font_face_id,
                font_size_tenths,
                glyph_id,
                subpixel_bin: 0,
                is_color: true,
            };

            if let Some((entry, placement)) = self.get_or_rasterize_color_bitmap_glyph(
                d3d_context,
                atlas,
                frame_id,
                cache_key,
                &font_face,
                raw_run.fontEmSize,
                raw_run.isSideways,
                image_format,
                measuring_mode,
            ) {
                let snapped_x = glyph_x.round();
                let snapped_y = glyph_y.round();
                let left = snapped_x + (placement.offset_left_px as f32);
                let top = snapped_y + (placement.offset_top_px as f32);
                let right = left + (placement.width_px as f32);
                let bottom = top + (placement.height_px as f32);

                out_glyphs.push(PositionedGlyph {
                    cache_key,
                    dst_ltrb: [left, top, right, bottom],
                    uv_ltrb: entry.uv_ltrb,
                    color_override_pm: None,
                    sampling_mode: placement.sampling_mode,
                });
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn get_or_rasterize_grayscale_glyph(
        &mut self,
        d3d_context: &ID3D11DeviceContext,
        atlas: &mut GlyphTextureAtlas,
        frame_id: u64,
        cache_key: GlyphCacheKey,
        font_face: &IDWriteFontFace,
        font_em_size: f32,
        is_sideways: BOOL,
    ) -> Option<(AtlasEntry, CachedGlyphPlacement)> {
        let atlas_key = cache_key.to_atlas_key();
        if let Some(&placement) = self.glyph_placements.get(&atlas_key) {
            if placement.width_px == 0 || placement.height_px == 0 {
                return None;
            }
            if let Some(hit) = atlas.get(atlas_key, frame_id) {
                return Some((hit, placement));
            }
        }

        let single_idx = [cache_key.glyph_id];
        let single_adv = [0.0f32];
        let single_off = [DWRITE_GLYPH_OFFSET {
            advanceOffset: 0.0,
            ascenderOffset: 0.0,
        }];
        let single_run = ScopedGlyphRun::new(
            font_face.clone(),
            font_em_size,
            &single_idx,
            &single_adv,
            &single_off,
            is_sideways,
            0,
        );

        let rendering_mode = if font_em_size >= 20.0 {
            DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC
        } else {
            DWRITE_RENDERING_MODE_NATURAL
        };

        let analysis = unsafe {
            if let Some(f2) = &self.dwrite_factory2 {
                f2.CreateGlyphRunAnalysis(
                    &single_run.raw,
                    None,
                    rendering_mode,
                    DWRITE_MEASURING_MODE_NATURAL,
                    DWRITE_GRID_FIT_MODE_ENABLED,
                    DWRITE_TEXT_ANTIALIAS_MODE_CLEARTYPE,
                    0.0,
                    0.0,
                )
            } else {
                self.dwrite_factory.CreateGlyphRunAnalysis(
                    &single_run.raw,
                    1.0,
                    None,
                    rendering_mode,
                    DWRITE_MEASURING_MODE_NATURAL,
                    0.0,
                    0.0,
                )
            }
        }
        .ok()?;

        // 优先提取 CLEARTYPE_3x1 并以对称零相位核 [1, 2, 1]/4 融合为高锐度单通道覆盖率纹素；若字体仅支持单通道则无缝回退 ALIASED_1x1
        let mut use_cleartype = true;
        let mut bounds = unsafe { analysis.GetAlphaTextureBounds(DWRITE_TEXTURE_CLEARTYPE_3x1) }
            .unwrap_or(RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            });

        if bounds.right <= bounds.left || bounds.bottom <= bounds.top {
            if let Ok(aliased_rc) =
                unsafe { analysis.GetAlphaTextureBounds(DWRITE_TEXTURE_ALIASED_1x1) }
            {
                if aliased_rc.right > aliased_rc.left && aliased_rc.bottom > aliased_rc.top {
                    bounds = aliased_rc;
                    use_cleartype = false;
                }
            }
        }

        let w_i32 = bounds.right - bounds.left;
        let h_i32 = bounds.bottom - bounds.top;
        if w_i32 <= 0 || h_i32 <= 0 {
            self.glyph_placements.insert(
                atlas_key,
                CachedGlyphPlacement {
                    offset_left_px: 0,
                    offset_top_px: 0,
                    width_px: 0,
                    height_px: 0,
                    sampling_mode: AtlasSamplingMode::GrayscaleMask,
                },
            );
            return None;
        }

        let w = (w_i32 as u32).min(ATLAS_SIZE - 16);
        let h = (h_i32 as u32).min(ATLAS_SIZE - 16);
        let clamped_bounds = RECT {
            left: bounds.left,
            top: bounds.top,
            right: bounds.left + (w as i32),
            bottom: bounds.top + (h as i32),
        };
        let pixel_count = (w as usize) * (h as usize);

        if use_cleartype {
            let ct_len = pixel_count * 3;
            self.scratch_alpha.resize(ct_len, 0);
            if unsafe {
                analysis.CreateAlphaTexture(
                    DWRITE_TEXTURE_CLEARTYPE_3x1,
                    &clamped_bounds,
                    &mut self.scratch_alpha[..ct_len],
                )
            }
            .is_err()
            {
                return None;
            }
            self.scratch_rgba.resize(pixel_count * 4, 0);
            for p in 0..pixel_count {
                let r = self.scratch_alpha[p * 3] as u32;
                let g = self.scratch_alpha[p * 3 + 1] as u32;
                let b = self.scratch_alpha[p * 3 + 2] as u32;
                let cov = ((r + g * 2 + b + 2) >> 2) as u8;
                self.scratch_rgba[p * 4] = 255;
                self.scratch_rgba[p * 4 + 1] = 255;
                self.scratch_rgba[p * 4 + 2] = 255;
                self.scratch_rgba[p * 4 + 3] = cov;
            }
        } else {
            self.scratch_alpha.resize(pixel_count, 0);
            if unsafe {
                analysis.CreateAlphaTexture(
                    DWRITE_TEXTURE_ALIASED_1x1,
                    &clamped_bounds,
                    &mut self.scratch_alpha[..pixel_count],
                )
            }
            .is_err()
            {
                return None;
            }
            self.scratch_rgba.resize(pixel_count * 4, 0);
            for p in 0..pixel_count {
                let cov = self.scratch_alpha[p];
                self.scratch_rgba[p * 4] = 255;
                self.scratch_rgba[p * 4 + 1] = 255;
                self.scratch_rgba[p * 4 + 2] = 255;
                self.scratch_rgba[p * 4 + 3] = cov;
            }
        }

        let placement = CachedGlyphPlacement {
            offset_left_px: clamped_bounds.left.clamp(i16::MIN as i32, i16::MAX as i32) as i16,
            offset_top_px: clamped_bounds.top.clamp(i16::MIN as i32, i16::MAX as i32) as i16,
            width_px: w.min(u16::MAX as u32) as u16,
            height_px: h.min(u16::MAX as u32) as u16,
            sampling_mode: AtlasSamplingMode::GrayscaleMask,
        };

        let entry = atlas.insert_rgba8(
            d3d_context,
            atlas_key,
            w,
            h,
            &self.scratch_rgba[..pixel_count * 4],
            false,
            frame_id,
        )?;
        self.glyph_placements.insert(atlas_key, placement);
        Some((entry, placement))
    }

    #[allow(clippy::too_many_arguments)]
    fn get_or_rasterize_color_bitmap_glyph(
        &mut self,
        d3d_context: &ID3D11DeviceContext,
        atlas: &mut GlyphTextureAtlas,
        frame_id: u64,
        cache_key: GlyphCacheKey,
        font_face: &IDWriteFontFace,
        font_em_size: f32,
        is_sideways: BOOL,
        image_format: DWRITE_GLYPH_IMAGE_FORMATS,
        measuring_mode: DWRITE_MEASURING_MODE,
    ) -> Option<(AtlasEntry, CachedGlyphPlacement)> {
        let atlas_key = cache_key.to_atlas_key();
        if let Some(&placement) = self.glyph_placements.get(&atlas_key) {
            if placement.width_px == 0 || placement.height_px == 0 {
                return None;
            }
            if let Some(hit) = atlas.get(atlas_key, frame_id) {
                return Some((hit, placement));
            }
        }

        // 路径 A：优先通过 IDWriteFontFace4::GetGlyphImageData 直接读取嵌入的 Premultiplied BGRA8 或 PNG 彩色位图
        if let Some((off_x, off_y, w, h, premul_rgba)) =
            extract_fontface4_color_bitmap(font_face, cache_key.glyph_id, font_em_size, image_format)
        {
            if w == 0 || h == 0 {
                self.glyph_placements.insert(
                    atlas_key,
                    CachedGlyphPlacement {
                        offset_left_px: 0,
                        offset_top_px: 0,
                        width_px: 0,
                        height_px: 0,
                        sampling_mode: AtlasSamplingMode::PremultipliedRgba,
                    },
                );
                return None;
            }
            let placement = CachedGlyphPlacement {
                offset_left_px: off_x,
                offset_top_px: off_y,
                width_px: w as u16,
                height_px: h as u16,
                sampling_mode: AtlasSamplingMode::PremultipliedRgba,
            };
            let entry = atlas.insert_rgba8(
                d3d_context,
                atlas_key,
                w,
                h,
                &premul_rgba,
                true,
                frame_id,
            )?;
            self.glyph_placements.insert(atlas_key, placement);
            return Some((entry, placement));
        }

        // 路径 B：通用离屏 Direct2D Premultiplied BGRA8 彩色位图/SVG 字形光栅兜底并裁剪紧凑包围盒
        let pad = ((font_em_size.ceil() as u32) * 2).clamp(32, 192);
        let canvas_sz = pad * 2;
        self.ensure_dib_size(canvas_sz, canvas_sz).ok()?;

        let bind_rc = RECT {
            left: 0,
            top: 0,
            right: canvas_sz as i32,
            bottom: canvas_sz as i32,
        };
        let clear_zero = D2D1_COLOR_F {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.0,
        };

        let single_idx = [cache_key.glyph_id];
        let single_adv = [0.0f32];
        let single_off = [DWRITE_GLYPH_OFFSET {
            advanceOffset: 0.0,
            ascenderOffset: 0.0,
        }];
        let single_run = ScopedGlyphRun::new(
            font_face.clone(),
            font_em_size,
            &single_idx,
            &single_adv,
            &single_off,
            is_sideways,
            0,
        );
        let origin_pt = Vector2 {
            X: pad as f32,
            Y: pad as f32,
        };

        unsafe {
            self.dc_target.BindDC(self.dib.hdc, &bind_rc).ok()?;
            self.dc_target.BeginDraw();
            self.dc_target.Clear(Some(&clear_zero));
            if let Some(dc4) = &self.d2d_dc4 {
                let no_svg_style: Option<&ID2D1SvgGlyphStyle> = None;
                if (image_format.0 & DWRITE_GLYPH_IMAGE_FORMATS_SVG.0) != 0 {
                    dc4.DrawSvgGlyphRun(
                        origin_pt,
                        &single_run.raw,
                        &self.white_brush,
                        no_svg_style,
                        0,
                        measuring_mode,
                    );
                } else {
                    dc4.DrawColorBitmapGlyphRun(
                        image_format,
                        origin_pt,
                        &single_run.raw,
                        measuring_mode,
                        D2D1_COLOR_BITMAP_GLYPH_SNAP_OPTION_DEFAULT,
                    );
                }
            } else {
                self.dc_target.DrawGlyphRun(
                    origin_pt,
                    &single_run.raw,
                    &self.white_brush,
                    measuring_mode,
                );
            }
            if self.dc_target.EndDraw(None, None).is_err() {
                return None;
            }
        }

        let src_stride = (self.dib.width * 4) as usize;
        let mut min_x = canvas_sz;
        let mut min_y = canvas_sz;
        let mut max_x = 0u32;
        let mut max_y = 0u32;

        unsafe {
            for y in 0..canvas_sz {
                let row = self.dib.bits.add((y as usize) * src_stride);
                for x in 0..canvas_sz {
                    let a = *row.add((x as usize) * 4 + 3);
                    if a > 0 {
                        min_x = min_x.min(x);
                        min_y = min_y.min(y);
                        max_x = max_x.max(x);
                        max_y = max_y.max(y);
                    }
                }
            }
        }

        if min_x > max_x || min_y > max_y {
            self.glyph_placements.insert(
                atlas_key,
                CachedGlyphPlacement {
                    offset_left_px: 0,
                    offset_top_px: 0,
                    width_px: 0,
                    height_px: 0,
                    sampling_mode: AtlasSamplingMode::PremultipliedRgba,
                },
            );
            return None;
        }

        let w = (max_x - min_x + 1).min(ATLAS_SIZE - 16);
        let h = (max_y - min_y + 1).min(ATLAS_SIZE - 16);
        let pixel_count = (w as usize) * (h as usize);
        self.scratch_rgba.resize(pixel_count * 4, 0);

        unsafe {
            for y in 0..h {
                let src_row = self.dib.bits.add(((min_y + y) as usize) * src_stride);
                let dst_row =
                    &mut self.scratch_rgba[(y as usize) * (w as usize) * 4..((y + 1) as usize) * (w as usize) * 4];
                for x in 0..w {
                    let sx = (min_x + x) as usize;
                    let b_pm = *src_row.add(sx * 4);
                    let g_pm = *src_row.add(sx * 4 + 1);
                    let r_pm = *src_row.add(sx * 4 + 2);
                    let a = *src_row.add(sx * 4 + 3);
                    dst_row[(x as usize) * 4] = r_pm.min(a);
                    dst_row[(x as usize) * 4 + 1] = g_pm.min(a);
                    dst_row[(x as usize) * 4 + 2] = b_pm.min(a);
                    dst_row[(x as usize) * 4 + 3] = a;
                }
            }
        }

        let placement = CachedGlyphPlacement {
            offset_left_px: ((min_x as i32) - (pad as i32))
                .clamp(i16::MIN as i32, i16::MAX as i32) as i16,
            offset_top_px: ((min_y as i32) - (pad as i32))
                .clamp(i16::MIN as i32, i16::MAX as i32) as i16,
            width_px: w.min(u16::MAX as u32) as u16,
            height_px: h.min(u16::MAX as u32) as u16,
            sampling_mode: AtlasSamplingMode::PremultipliedRgba,
        };

        let entry = atlas.insert_rgba8(
            d3d_context,
            atlas_key,
            w,
            h,
            &self.scratch_rgba[..pixel_count * 4],
            true,
            frame_id,
        )?;
        self.glyph_placements.insert(atlas_key, placement);
        Some((entry, placement))
    }

    fn register_font_face_id(&mut self, font_face: &IDWriteFontFace) -> u32 {
        let raw_ptr = windows_core::Interface::as_raw(font_face) as usize;
        if let Some(&(_, id)) = self.font_face_ptr_ids.get(&raw_ptr) {
            return id;
        }

        let id = if let Some(fp) = unsafe { compute_font_face_fingerprint(font_face) } {
            if let Some(&existing_id) = self.font_fingerprint_ids.get(&fp) {
                existing_id
            } else {
                let fresh = self.next_font_face_id;
                self.next_font_face_id = self.next_font_face_id.saturating_add(1);
                self.font_fingerprint_ids.insert(fp, fresh);
                fresh
            }
        } else {
            let fresh = self.next_font_face_id;
            self.next_font_face_id = self.next_font_face_id.saturating_add(1);
            fresh
        };

        self.font_face_ptr_ids
            .insert(raw_ptr, (font_face.clone(), id));
        id
    }

    fn ensure_dib_size(&mut self, req_w: u32, req_h: u32) -> Result<(), String> {
        if req_w <= self.dib.width && req_h <= self.dib.height {
            return Ok(());
        }
        let nw = req_w.next_power_of_two().max(self.dib.width).min(2048);
        let nh = req_h.next_power_of_two().max(self.dib.height).min(1024);
        self.dib = OffscreenDib::create(nw, nh)?;
        Ok(())
    }

    fn get_or_create_format(
        &mut self,
        role: FontRole,
        phys_font_tenths: u32,
    ) -> Result<IDWriteTextFormat, String> {
        if let Some(fmt) = self.format_cache.get(&(role, phys_font_tenths)) {
            return Ok(fmt.clone());
        }

        let family = match role {
            FontRole::UiRegular | FontRole::UiSemibold => &self.ui_latin_family,
            FontRole::Mono => &self.mono_family,
        };
        let weight = match role {
            FontRole::UiSemibold => DWRITE_FONT_WEIGHT_SEMI_BOLD,
            _ => DWRITE_FONT_WEIGHT_REGULAR,
        };

        let family_w: Vec<u16> = family.encode_utf16().chain(core::iter::once(0)).collect();
        let locale_w: Vec<u16> = "zh-CN\0".encode_utf16().collect();
        let size_px = (phys_font_tenths as f32) / 10.0;

        let fmt = unsafe {
            self.dwrite_factory
                .CreateTextFormat(
                    PCWSTR(family_w.as_ptr()),
                    None,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size_px,
                    PCWSTR(locale_w.as_ptr()),
                )
                .map_err(|e| format!("CreateTextFormat failed: {e}"))?
        };

        self.format_cache.insert((role, phys_font_tenths), fmt.clone());
        Ok(fmt)
    }

    fn build_layout(
        &mut self,
        text: &str,
        role: FontRole,
        phys_font_tenths: u32,
        max_phys_w: f32,
        ellipsis: bool,
    ) -> Result<IDWriteTextLayout, String> {
        let fmt = self.get_or_create_format(role, phys_font_tenths)?;
        let utf16: Vec<u16> = text.encode_utf16().collect();

        let layout = unsafe {
            self.dwrite_factory
                .CreateTextLayout(&utf16, &fmt, max_phys_w, 4096.0)
                .map_err(|e| format!("CreateTextLayout failed: {e}"))?
        };

        unsafe {
            if ellipsis || max_phys_w >= 8000.0 {
                let _ = layout.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
            } else {
                let _ = layout.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP);
            }

            if ellipsis {
                if let Ok(sign) = self.dwrite_factory.CreateEllipsisTrimmingSign(&fmt) {
                    let trim = DWRITE_TRIMMING {
                        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                        delimiter: 0,
                        delimiterCount: 0,
                    };
                    let _ = layout.SetTrimming(&trim, &sign);
                }
            }

            // 针对中文/CJK 字符区间显式指定 Noto Sans SC / HarmonyOS Sans SC / MiSans，拒绝落回生硬 SimSun/YaHei！
            let mut idx = 0usize;
            while idx < utf16.len() {
                if is_cjk_code_unit(utf16[idx]) {
                    let start = idx;
                    while idx < utf16.len() && is_cjk_code_unit(utf16[idx]) {
                        idx += 1;
                    }
                    let range = DWRITE_TEXT_RANGE {
                        startPosition: start as u32,
                        length: (idx - start) as u32,
                    };
                    let _ = layout.SetFontFamilyName(PCWSTR(self.ui_cjk_family_w.as_ptr()), range);
                } else {
                    idx += 1;
                }
            }

            // 针对彩色 Emoji 码位区间显式指定 Segoe UI Emoji，确保 BMP 符号与补充平面 Emoji 稳定触发彩色字形管线
            if !self.emoji_family_w.is_empty() {
                let mut u16_pos = 0u32;
                let mut span_start: Option<u32> = None;
                let mut has_text_vs15 = false;

                for ch in text.chars() {
                    let len_u16 = ch.len_utf16() as u32;
                    if ch == '\u{FE0E}' {
                        has_text_vs15 = true;
                    }
                    if is_emoji_codepoint(ch) {
                        if span_start.is_none() {
                            span_start = Some(u16_pos);
                            has_text_vs15 = false;
                        }
                    } else if let Some(start) = span_start.take() {
                        if !has_text_vs15 && u16_pos > start {
                            let range = DWRITE_TEXT_RANGE {
                                startPosition: start,
                                length: u16_pos - start,
                            };
                            let _ = layout
                                .SetFontFamilyName(PCWSTR(self.emoji_family_w.as_ptr()), range);
                        }
                        has_text_vs15 = false;
                    }
                    u16_pos += len_u16;
                }

                if let Some(start) = span_start {
                    if !has_text_vs15 && u16_pos > start {
                        let range = DWRITE_TEXT_RANGE {
                            startPosition: start,
                            length: u16_pos - start,
                        };
                        let _ =
                            layout.SetFontFamilyName(PCWSTR(self.emoji_family_w.as_ptr()), range);
                    }
                }
            }
        }

        Ok(layout)
    }
}

#[inline]
fn is_cjk_code_unit(u: u16) -> bool {
    matches!(u, 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF)
}

#[inline]
fn is_emoji_codepoint(ch: char) -> bool {
    let u = ch as u32;
    matches!(
        u,
        0x200D
            | 0x20E3
            | 0x231A..=0x231B
            | 0x23E9..=0x23FA
            | 0x25FD..=0x25FE
            | 0x2600..=0x27BF
            | 0x2B50
            | 0x2B55
            | 0xFE0F
            | 0x1F000..=0x1FAFF
    )
}

unsafe fn compute_font_face_fingerprint(face: &IDWriteFontFace) -> Option<u64> {
    let mut num_files = 0u32;
    face.GetFiles(&mut num_files, None).ok()?;
    if num_files == 0 {
        return None;
    }
    let mut files: Vec<Option<IDWriteFontFile>> = (0..num_files).map(|_| None).collect();
    face.GetFiles(&mut num_files, Some(files.as_mut_ptr()))
        .ok()?;

    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    face.GetType().0.hash(&mut hasher);
    face.GetIndex().hash(&mut hasher);
    face.GetSimulations().0.hash(&mut hasher);

    for f in files.into_iter().flatten() {
        let mut key_ptr: *mut core::ffi::c_void = core::ptr::null_mut();
        let mut key_size = 0u32;
        if f.GetReferenceKey(&mut key_ptr, &mut key_size).is_ok()
            && !key_ptr.is_null()
            && key_size > 0
        {
            let bytes = core::slice::from_raw_parts(key_ptr as *const u8, key_size as usize);
            bytes.hash(&mut hasher);
        }
    }
    Some(hasher.finish())
}

fn extract_fontface4_color_bitmap(
    font_face: &IDWriteFontFace,
    glyph_id: u16,
    font_em_size: f32,
    image_format: DWRITE_GLYPH_IMAGE_FORMATS,
) -> Option<(i16, i16, u32, u32, Vec<u8>)> {
    let face4 = font_face.cast::<IDWriteFontFace4>().ok()?;
    let target_ppem = font_em_size.round().max(1.0) as u32;

    if (image_format.0 & DWRITE_GLYPH_IMAGE_FORMATS_PREMULTIPLIED_B8G8R8A8.0) != 0 {
        let mut data = DWRITE_GLYPH_IMAGE_DATA::default();
        let mut ctx: *mut core::ffi::c_void = core::ptr::null_mut();
        if unsafe {
            face4.GetGlyphImageData(
                glyph_id,
                target_ppem,
                DWRITE_GLYPH_IMAGE_FORMATS_PREMULTIPLIED_B8G8R8A8,
                &mut data,
                &mut ctx,
            )
        }
        .is_ok()
        {
            let _guard = GlyphImageDataGuard { face4: &face4, ctx };
            let src_w = data.pixelSize.width;
            let src_h = data.pixelSize.height;
            let needed = (src_w as usize).checked_mul(src_h as usize)?.checked_mul(4)?;
            if src_w == 0 || src_h == 0 {
                return Some((0, 0, 0, 0, Vec::new()));
            }
            if !data.imageData.is_null() && (data.imageDataSize as usize) >= needed {
                let raw = unsafe {
                    core::slice::from_raw_parts(data.imageData as *const u8, needed)
                };
                let mut rgba_pm = vec![0u8; needed];
                for p in 0..(src_w as usize * src_h as usize) {
                    let b = raw[p * 4];
                    let g = raw[p * 4 + 1];
                    let r = raw[p * 4 + 2];
                    let a = raw[p * 4 + 3];
                    rgba_pm[p * 4] = r.min(a);
                    rgba_pm[p * 4 + 1] = g.min(a);
                    rgba_pm[p * 4 + 2] = b.min(a);
                    rgba_pm[p * 4 + 3] = a;
                }
                let scale = if data.pixelsPerEm > 0 {
                    font_em_size / (data.pixelsPerEm as f32)
                } else {
                    1.0
                };
                return Some(scale_and_crop_premul_glyph(
                    &rgba_pm,
                    src_w,
                    src_h,
                    -(data.horizontalLeftOrigin.x as f32),
                    -(data.horizontalLeftOrigin.y as f32),
                    scale,
                ));
            }
        }
    }

    if (image_format.0 & DWRITE_GLYPH_IMAGE_FORMATS_PNG.0) != 0 {
        let mut data = DWRITE_GLYPH_IMAGE_DATA::default();
        let mut ctx: *mut core::ffi::c_void = core::ptr::null_mut();
        if unsafe {
            face4.GetGlyphImageData(
                glyph_id,
                target_ppem,
                DWRITE_GLYPH_IMAGE_FORMATS_PNG,
                &mut data,
                &mut ctx,
            )
        }
        .is_ok()
        {
            let _guard = GlyphImageDataGuard { face4: &face4, ctx };
            if !data.imageData.is_null() && data.imageDataSize > 0 {
                let png_slice = unsafe {
                    core::slice::from_raw_parts(
                        data.imageData as *const u8,
                        data.imageDataSize as usize,
                    )
                };
                let (src_w, src_h, rgba_pm) = decode_png_to_premul_rgba8(png_slice)?;
                if src_w == 0 || src_h == 0 {
                    return Some((0, 0, 0, 0, Vec::new()));
                }
                let scale = if data.pixelsPerEm > 0 {
                    font_em_size / (data.pixelsPerEm as f32)
                } else {
                    1.0
                };
                return Some(scale_and_crop_premul_glyph(
                    &rgba_pm,
                    src_w,
                    src_h,
                    -(data.horizontalLeftOrigin.x as f32),
                    -(data.horizontalLeftOrigin.y as f32),
                    scale,
                ));
            }
        }
    }

    None
}

fn decode_png_to_premul_rgba8(png_bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(png_bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let buf_len = reader.output_buffer_size()?;
    let mut raw = vec![0u8; buf_len];
    let info = reader.next_frame(&mut raw).ok()?;
    let w = info.width;
    let h = info.height;
    let px_count = (w as usize).checked_mul(h as usize)?;
    let mut out = vec![0u8; px_count.checked_mul(4)?];

    match info.color_type {
        png::ColorType::Rgba => {
            let src = &raw[..px_count * 4];
            for p in 0..px_count {
                let r = src[p * 4] as u32;
                let g = src[p * 4 + 1] as u32;
                let b = src[p * 4 + 2] as u32;
                let a = src[p * 4 + 3] as u32;
                out[p * 4] = ((r * a + 127) / 255) as u8;
                out[p * 4 + 1] = ((g * a + 127) / 255) as u8;
                out[p * 4 + 2] = ((b * a + 127) / 255) as u8;
                out[p * 4 + 3] = a as u8;
            }
        }
        png::ColorType::Rgb => {
            let src = &raw[..px_count * 3];
            for p in 0..px_count {
                out[p * 4] = src[p * 3];
                out[p * 4 + 1] = src[p * 3 + 1];
                out[p * 4 + 2] = src[p * 3 + 2];
                out[p * 4 + 3] = 255;
            }
        }
        png::ColorType::GrayscaleAlpha => {
            let src = &raw[..px_count * 2];
            for p in 0..px_count {
                let l = src[p * 2] as u32;
                let a = src[p * 2 + 1] as u32;
                let pm = ((l * a + 127) / 255) as u8;
                out[p * 4] = pm;
                out[p * 4 + 1] = pm;
                out[p * 4 + 2] = pm;
                out[p * 4 + 3] = a as u8;
            }
        }
        png::ColorType::Grayscale => {
            let src = &raw[..px_count];
            for p in 0..px_count {
                let l = src[p];
                out[p * 4] = l;
                out[p * 4 + 1] = l;
                out[p * 4 + 2] = l;
                out[p * 4 + 3] = 255;
            }
        }
        png::ColorType::Indexed => return None,
    }
    Some((w, h, out))
}

fn scale_and_crop_premul_glyph(
    src_rgba_pm: &[u8],
    src_w: u32,
    src_h: u32,
    origin_left_src: f32,
    origin_top_src: f32,
    scale: f32,
) -> (i16, i16, u32, u32, Vec<u8>) {
    let dst_w = ((src_w as f32) * scale)
        .round()
        .clamp(1.0, (ATLAS_SIZE - 16) as f32) as u32;
    let dst_h = ((src_h as f32) * scale)
        .round()
        .clamp(1.0, (ATLAS_SIZE - 16) as f32) as u32;

    let scaled = if dst_w == src_w && dst_h == src_h {
        src_rgba_pm.to_vec()
    } else {
        let mut buf = vec![0u8; (dst_w * dst_h * 4) as usize];
        let inv_x = (src_w as f32) / (dst_w as f32);
        let inv_y = (src_h as f32) / (dst_h as f32);
        for dy in 0..dst_h {
            let sy = ((dy as f32 + 0.5) * inv_y - 0.5).clamp(0.0, (src_h - 1) as f32);
            let y0 = sy.floor() as u32;
            let y1 = (y0 + 1).min(src_h - 1);
            let fy = sy - (y0 as f32);
            for dx in 0..dst_w {
                let sx = ((dx as f32 + 0.5) * inv_x - 0.5).clamp(0.0, (src_w - 1) as f32);
                let x0 = sx.floor() as u32;
                let x1 = (x0 + 1).min(src_w - 1);
                let fx = sx - (x0 as f32);

                let i00 = ((y0 * src_w + x0) * 4) as usize;
                let i10 = ((y0 * src_w + x1) * 4) as usize;
                let i01 = ((y1 * src_w + x0) * 4) as usize;
                let i11 = ((y1 * src_w + x1) * 4) as usize;
                let out_i = ((dy * dst_w + dx) * 4) as usize;

                let mut c_out = [0u8; 4];
                for ch in 0..4 {
                    let top = (src_rgba_pm[i00 + ch] as f32) * (1.0 - fx)
                        + (src_rgba_pm[i10 + ch] as f32) * fx;
                    let bot = (src_rgba_pm[i01 + ch] as f32) * (1.0 - fx)
                        + (src_rgba_pm[i11 + ch] as f32) * fx;
                    c_out[ch] = (top * (1.0 - fy) + bot * fy).round().clamp(0.0, 255.0) as u8;
                }
                let a = c_out[3];
                buf[out_i] = c_out[0].min(a);
                buf[out_i + 1] = c_out[1].min(a);
                buf[out_i + 2] = c_out[2].min(a);
                buf[out_i + 3] = a;
            }
        }
        buf
    };

    let mut min_x = dst_w;
    let mut min_y = dst_h;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    for y in 0..dst_h {
        for x in 0..dst_w {
            if scaled[((y * dst_w + x) * 4 + 3) as usize] > 0 {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }

    if min_x > max_x || min_y > max_y {
        return (0, 0, 0, 0, Vec::new());
    }

    let crop_w = max_x - min_x + 1;
    let crop_h = max_y - min_y + 1;
    let mut cropped = vec![0u8; (crop_w * crop_h * 4) as usize];
    for y in 0..crop_h {
        let s_off = (((min_y + y) * dst_w + min_x) * 4) as usize;
        let d_off = ((y * crop_w) * 4) as usize;
        cropped[d_off..d_off + (crop_w as usize) * 4]
            .copy_from_slice(&scaled[s_off..s_off + (crop_w as usize) * 4]);
    }

    let base_left = (origin_left_src * scale).round() as i32 + (min_x as i32);
    let base_top = (origin_top_src * scale).round() as i32 + (min_y as i32);
    (
        base_left.clamp(i16::MIN as i32, i16::MAX as i32) as i16,
        base_top.clamp(i16::MIN as i32, i16::MAX as i32) as i16,
        crop_w,
        crop_h,
        cropped,
    )
}

fn resolve_first_installed_font(
    factory: &IDWriteFactory,
    candidates: &[&str],
    fallback: &str,
) -> String {
    unsafe {
        let mut collection: Option<IDWriteFontCollection> = None;
        if factory
            .GetSystemFontCollection(&mut collection, false)
            .is_ok()
        {
            if let Some(coll) = collection {
                for &name in candidates {
                    let name_w: Vec<u16> = name.encode_utf16().chain(core::iter::once(0)).collect();
                    let mut index = 0u32;
                    let mut exists = BOOL(0);
                    if coll
                        .FindFamilyName(PCWSTR(name_w.as_ptr()), &mut index, &mut exists)
                        .is_ok()
                        && exists.as_bool()
                    {
                        return name.to_string();
                    }
                }
            }
        }
    }
    fallback.to_string()
}

fn compute_text_cache_key(
    text: &str,
    role: FontRole,
    phys_font_tenths: u32,
    max_w: u32,
    ellipsis: bool,
) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut hasher);
    role.hash(&mut hasher);
    phys_font_tenths.hash(&mut hasher);
    max_w.hash(&mut hasher);
    ellipsis.hash(&mut hasher);
    sanitize_bitmap_atlas_key(hasher.finish())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::{GlyphInstanceGpu, GpuDeviceContext, SceneGlobalsCpu};
    use crate::stage1_contract::GLYPH_ATLAS_NAMESPACE_BIT;
    use windows::core::PCSTR;
    use windows::Win32::Graphics::Direct3D::Fxc::{D3DCompile, D3DCOMPILE_OPTIMIZATION_LEVEL3};
    use windows::Win32::Graphics::Direct3D::{
        ID3DBlob, D3D11_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP,
    };
    use windows::Win32::Graphics::Direct3D11::*;
    use windows::Win32::Graphics::Dxgi::Common::{
        DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
    };

    #[test]
    fn per_glyph_10k_mixed_cjk_latin_emoji_atlas_occupancy_under_5_percent() {
        let gpu = GpuDeviceContext::create(true).expect("WARP GPU context");
        let mut atlas = GlyphTextureAtlas::create(&gpu.device).expect("2048x2048 Atlas");
        let mut engine = DirectWriteTextEngine::new().expect("DirectWriteTextEngine");
        let scale = ScaleFactor::new(1.25);

        let cjk_corpus = [
            "Prism-Desk 零妥协原生 Direct3D 11 渲染内核：逐字形紧凑纹理图集缓存与亚毫秒级合批架构。",
            "彻底告别整行空白像素浪费，十万行长日志滚动与高频遥测面板刷新保持恒定低显存占用。",
            "支持中日英字体栈自动择优回退、线性光强空间预乘混合、圆角裁剪遮罩与设备丢失百毫秒自愈。",
            "春江潮水连海平，海上明月共潮生。滟滟随波千万里，何处春江无月明。江流宛转绕芳甸，月照花林皆似霰。",
            "空里流霜不觉飞，汀上白沙看不见。江天一色无纤尘，皎皎空中孤月轮。江畔何人初见月，江月何年初照人。",
            "编译管线状态正常：顶点布局对齐、常量缓冲映射、离屏纹理回读与着色器三态采样全部验证通过。",
        ];
        let emoji_samples = [
            "Status 🚀 Ready ✨ | Palette 🎨 | Hot 🔥 | Pass ✅ | Alert ⚡ | Build 🛠️ | Metrics 📊 | Celebrate 🎉😀💡",
            "Emoji Mix: 🌟 💎 🎯 🔔 🚀 ✨ 🔥 ✅ ⚡ 🎉",
        ];

        let mut total_chars = 0usize;
        let mut total_glyphs = 0usize;
        let mut color_layer_glyphs = 0usize;

        let mut line_idx = 0usize;
        while total_chars < 11_500 {
            let line = match line_idx % 3 {
                0 => format!(
                    "[INFO 2026-11-18T22:45:{:02}.{:03}Z] worker={} batch={} :: {}",
                    line_idx % 60,
                    (line_idx * 37) % 1000,
                    line_idx % 16,
                    line_idx,
                    cjk_corpus[line_idx % cjk_corpus.len()]
                ),
                1 => format!(
                    "[TRACE #{line_idx:05}] D3D11 DrawInstanced=2 | Frame={:.2}ms | VRAM={:.1}MB | {}",
                    0.18 + ((line_idx % 83) as f32) * 0.013,
                    12.4 + ((line_idx % 40) as f32) * 0.2,
                    emoji_samples[line_idx % emoji_samples.len()]
                ),
                _ => format!(
                    "Section {:03} · {} // Reference Key 0x{:08X}",
                    line_idx,
                    cjk_corpus[(line_idx + 2) % cjk_corpus.len()],
                    (line_idx as u32).wrapping_mul(0x9E37_79B9)
                ),
            };

            let role = match line_idx % 3 {
                0 => FontRole::UiRegular,
                1 => FontRole::Mono,
                _ => FontRole::UiSemibold,
            };

            total_chars += line.chars().count();
            let glyphs = engine
                .shape_and_cache_glyphs(
                    &gpu.context,
                    &mut atlas,
                    (line_idx as u64) + 1,
                    &line,
                    role,
                    LogicalPx(13.0),
                    scale,
                    Point::new(PhysicalPx(16.0), PhysicalPx(20.0 + (line_idx as f32) * 22.0)),
                    Some(LogicalPx(1400.0)),
                    false,
                )
                .expect("shape_and_cache_glyphs");

            for g in &glyphs {
                assert_ne!(g.cache_key.to_atlas_key() & GLYPH_ATLAS_NAMESPACE_BIT, 0);
                assert!(g.dst_ltrb[2] > g.dst_ltrb[0] && g.dst_ltrb[3] > g.dst_ltrb[1]);
                assert!(
                    g.uv_ltrb[0] >= 0.0
                        && g.uv_ltrb[1] >= 0.0
                        && g.uv_ltrb[2] <= 1.0
                        && g.uv_ltrb[3] <= 1.0
                );
                if g.color_override_pm.is_some()
                    || g.sampling_mode == AtlasSamplingMode::PremultipliedRgba
                {
                    color_layer_glyphs += 1;
                }
            }

            total_glyphs += glyphs.len();
            line_idx += 1;
        }

        let occ = atlas.occupancy_ratio();
        println!(
            "[Track A 10k Benchmark] total_chars={} total_glyph_instances={} color_layer_instances={} unique_atlas_entries={} occupancy={:.3}%",
            total_chars,
            total_glyphs,
            color_layer_glyphs,
            atlas.entry_count(),
            occ * 100.0
        );

        assert!(total_chars >= 10_000, "Must test >= 10,000 characters");
        assert!(total_glyphs > 9_000, "Must emit positioned glyphs for 10k+ text");
        if !engine.emoji_family.is_empty() {
            assert!(
                color_layer_glyphs > 0,
                "Segoe UI Emoji is installed ({}), must emit multi-layer color glyphs!",
                engine.emoji_family
            );
        }
        assert!(
            occ < 0.05,
            "10k+ characters Atlas occupancy must be < 5.0%, got {:.3}% (entries={})",
            occ * 100.0,
            atlas.entry_count()
        );
    }

    #[test]
    fn dynamic_telemetry_1000_frames_zero_new_atlas_allocations_after_warmup() {
        let gpu = GpuDeviceContext::create(true).expect("WARP GPU context");
        let mut atlas = GlyphTextureAtlas::create(&gpu.device).expect("2048x2048 Atlas");
        let mut engine = DirectWriteTextEngine::new().expect("DirectWriteTextEngine");
        let scale = ScaleFactor::new(1.5);
        let mut scratch = Vec::with_capacity(128);

        // 首轮热身（覆盖遥测固定前缀与 0..9 全部数字字符集）
        let warmup_line = "Frame: 0.12 ms | FPS: 144 | P99: 3.56 ms | Calls: 789";
        engine
            .shape_and_cache_glyphs_into(
                &gpu.context,
                &mut atlas,
                1,
                warmup_line,
                FontRole::Mono,
                LogicalPx(12.0),
                scale,
                Point::new(PhysicalPx(24.0), PhysicalPx(24.0)),
                None,
                false,
                &mut scratch,
            )
            .expect("Warmup telemetry frame");

        let warmup_entries = atlas.entry_count();
        let warmup_occ = atlas.occupancy_ratio();
        assert!(warmup_entries > 0);

        // 后续连续 999 次高频动态遥测数字跳变（0.01 ms .. 9.99 ms）
        for step in 1..1000u32 {
            scratch.clear();
            let ms = ((step % 999) + 1) as f32 * 0.01;
            let fps = 60 + (step * 7) % 181;
            let p99 = ms * 1.37;
            let calls = (step * 13) % 10_000;
            let dynamic_line =
                format!("Frame: {ms:.2} ms | FPS: {fps} | P99: {p99:.2} ms | Calls: {calls}");

            engine
                .shape_and_cache_glyphs_into(
                    &gpu.context,
                    &mut atlas,
                    (step as u64) + 1,
                    &dynamic_line,
                    FontRole::Mono,
                    LogicalPx(12.0),
                    scale,
                    Point::new(PhysicalPx(24.0), PhysicalPx(24.0)),
                    None,
                    false,
                    &mut scratch,
                )
                .expect("Dynamic telemetry frame");

            assert!(!scratch.is_empty());
        }

        let final_entries = atlas.entry_count();
        let final_occ = atlas.occupancy_ratio();
        let new_allocations = final_entries.saturating_sub(warmup_entries);

        assert_eq!(
            new_allocations, 0,
            "Expected 0 new Atlas allocations across 999 dynamic frames, got {new_allocations}"
        );
        assert!(
            (final_occ - warmup_occ).abs() < f32::EPSILON,
            "Atlas occupancy must remain strictly constant after warmup ({warmup_occ} vs {final_occ})"
        );
    }

    #[test]
    fn textured_glyph_hlsl_three_mode_compile_and_premul_no_dark_halo() {
        let hlsl_src = include_str!("../shaders/textured_glyph.hlsl");
        for (entry, profile) in [("vs_main", "vs_4_0"), ("ps_main", "ps_4_0")] {
            let src_name = b"textured_glyph.hlsl\0";
            let entry_c = format!("{entry}\0");
            let profile_c = format!("{profile}\0");
            let mut blob: Option<ID3DBlob> = None;
            let mut err: Option<ID3DBlob> = None;
            let hr = unsafe {
                D3DCompile(
                    hlsl_src.as_ptr() as *const core::ffi::c_void,
                    hlsl_src.len(),
                    PCSTR(src_name.as_ptr()),
                    None,
                    None,
                    PCSTR(entry_c.as_ptr()),
                    PCSTR(profile_c.as_ptr()),
                    D3DCOMPILE_OPTIMIZATION_LEVEL3,
                    0,
                    &mut blob,
                    Some(&mut err),
                )
            };
            assert!(
                hr.is_ok() && blob.is_some(),
                "D3DCompile({entry}, {profile}) failed: {hr:?}"
            );
        }

        // 进一步在离屏 WARP RT 上实测三态采样（特别是 Mode 2 PremultipliedRgba 半透明白叠白底绝不发黑）
        let mut gpu = GpuDeviceContext::create(true).expect("WARP GPU context");
        let mut atlas = GlyphTextureAtlas::create(&gpu.device).expect("Atlas");

        // 上传 4x4 50% 半透明预乘白 [128, 128, 128, 128]
        let premul_half_white = [128u8; 4 * 4 * 4];
        let entry_pm = atlas
            .insert_rgba8(&gpu.context, 0x1234, 4, 4, &premul_half_white, true, 1)
            .expect("Insert premul quad");

        // 收缩采样 UV 至中心纹素，避免边界插值干扰单像素断言
        let mid_u = (entry_pm.uv_ltrb[0] + entry_pm.uv_ltrb[2]) * 0.5;
        let mid_v = (entry_pm.uv_ltrb[1] + entry_pm.uv_ltrb[3]) * 0.5;

        let rt_w = 16u32;
        let rt_h = 16u32;
        let rt_desc = D3D11_TEXTURE2D_DESC {
            Width: rt_w,
            Height: rt_h,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let st_desc = D3D11_TEXTURE2D_DESC {
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            ..rt_desc
        };

        let (rt, rtv, staging) = unsafe {
            let mut rt = None;
            gpu.device
                .CreateTexture2D(&rt_desc, None, Some(&mut rt))
                .unwrap();
            let rt = rt.unwrap();
            let mut rtv = None;
            gpu.device
                .CreateRenderTargetView(&rt, None, Some(&mut rtv))
                .unwrap();
            let mut st = None;
            gpu.device
                .CreateTexture2D(&st_desc, None, Some(&mut st))
                .unwrap();
            (rt, rtv.unwrap(), st.unwrap())
        };

        let globals = SceneGlobalsCpu {
            viewport_size: [rt_w as f32, rt_h as f32],
            window_corner_radius: 0.0,
            enable_srgb_manual_encode: 1.0,
            punch_hole_ltrb: [0.0; 4],
            punch_hole_params: [0.0; 4],
        };
        gpu.upload_globals(&globals).unwrap();

        let inst = GlyphInstanceGpu {
            dst_ltrb: [0.0, 0.0, 16.0, 16.0],
            uv_ltrb: [mid_u, mid_v, mid_u, mid_v],
            clip_ltrb: [0.0, 0.0, 16.0, 16.0],
            color_pm: [1.0, 1.0, 1.0, 1.0],
            params: [AtlasSamplingMode::PremultipliedRgba.as_shader_param(), 0.0, 0.0, 0.0],
        };
        gpu.upload_glyph_instances(&[inst]).unwrap();

        unsafe {
            let ctx = &gpu.context;
            ctx.ClearRenderTargetView(&rtv, &[1.0, 1.0, 1.0, 1.0]);
            ctx.OMSetRenderTargets(Some(&[Some(rtv.clone())]), None);
            ctx.OMSetBlendState(&gpu.blend_premul, None, 0xFFFF_FFFF);
            ctx.RSSetState(&gpu.rasterizer_state);
            ctx.RSSetViewports(Some(&[D3D11_VIEWPORT {
                TopLeftX: 0.0,
                TopLeftY: 0.0,
                Width: rt_w as f32,
                Height: rt_h as f32,
                MinDepth: 0.0,
                MaxDepth: 1.0,
            }]));
            ctx.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
            ctx.VSSetConstantBuffers(0, Some(&[Some(gpu.globals_cb.clone())]));
            ctx.PSSetConstantBuffers(0, Some(&[Some(gpu.globals_cb.clone())]));
            ctx.IASetInputLayout(&gpu.glyph_layout);
            let buffers = [Some(gpu.quad_vb.clone()), Some(gpu.glyph_instance_vb.clone())];
            let strides = [
                core::mem::size_of::<[f32; 2]>() as u32,
                core::mem::size_of::<GlyphInstanceGpu>() as u32,
            ];
            let offsets = [0u32, 0u32];
            ctx.IASetVertexBuffers(
                0,
                2,
                Some(buffers.as_ptr()),
                Some(strides.as_ptr()),
                Some(offsets.as_ptr()),
            );
            ctx.VSSetShader(&gpu.glyph_vs, None);
            ctx.PSSetShader(&gpu.glyph_ps, None);
            ctx.PSSetShaderResources(0, Some(&[Some(atlas.srv.clone())]));
            ctx.PSSetSamplers(0, Some(&[Some(gpu.linear_sampler.clone())]));
            ctx.DrawInstanced(4, 1, 0, 0);

            let null_srvs: [Option<ID3D11ShaderResourceView>; 1] = [None];
            ctx.PSSetShaderResources(0, Some(&null_srvs));
            ctx.OMSetRenderTargets(None, None);

            ctx.CopyResource(&staging, &rt);
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            ctx.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                .unwrap();
            let px = core::slice::from_raw_parts(mapped.pData as *const u8, 4);
            let (b, g, r, a) = (px[0], px[1], px[2], px[3]);
            ctx.Unmap(&staging, 0);

            // 若误对预乘纹素二次乘 tex.a，白底合成结果会跌落至 ~188（明显灰黑边）；正确实现保持纯白 >= 254！
            assert!(
                r >= 254 && g >= 254 && b >= 254 && a == 255,
                "PremultipliedRgba 50% white over white RT darkened to RGBA=({r},{g},{b},{a})!"
            );
        }
    }

    #[test]
    fn ellipsis_inline_object_atlas_reset_and_png_premul_invariants() {
        let gpu = GpuDeviceContext::create(true).expect("WARP GPU context");
        let mut atlas = GlyphTextureAtlas::create(&gpu.device).expect("Atlas");
        let mut engine = DirectWriteTextEngine::new().expect("DirectWriteTextEngine");
        let scale = ScaleFactor::new(1.5);
        let origin = Point::new(PhysicalPx(12.0), PhysicalPx(16.0));
        let sample = "Prism Ellipsis Trimming & Atlas Recovery Verification — 超长文本截断与图集重装恢复测试 🚀";

        let full_glyphs = engine
            .shape_and_cache_glyphs(
                &gpu.context,
                &mut atlas,
                1,
                sample,
                FontRole::UiRegular,
                LogicalPx(13.5),
                scale,
                origin,
                None,
                false,
            )
            .expect("Full glyphs");

        let trimmed_glyphs = engine
            .shape_and_cache_glyphs(
                &gpu.context,
                &mut atlas,
                2,
                sample,
                FontRole::UiRegular,
                LogicalPx(13.5),
                scale,
                origin,
                Some(LogicalPx(96.0)),
                true,
            )
            .expect("Trimmed glyphs with ellipsis");

        assert!(
            !trimmed_glyphs.is_empty() && trimmed_glyphs.len() < full_glyphs.len(),
            "Ellipsis trimming must truncate glyph run while retaining visible prefix + ellipsis sign"
        );

        // 模拟图集满载重置（clear_all_gpu）后再次排版同一文本：几何位置 dst_ltrb 必须 100% 一致自愈恢复
        atlas.clear_all_gpu(&gpu.context);
        assert_eq!(atlas.entry_count(), 0);
        let recovered_glyphs = engine
            .shape_and_cache_glyphs(
                &gpu.context,
                &mut atlas,
                3,
                sample,
                FontRole::UiRegular,
                LogicalPx(13.5),
                scale,
                origin,
                None,
                false,
            )
            .expect("Recovered glyphs after clear_all_gpu");

        assert_eq!(recovered_glyphs.len(), full_glyphs.len());
        for (a, b) in full_glyphs.iter().zip(recovered_glyphs.iter()) {
            assert_eq!(a.dst_ltrb, b.dst_ltrb);
            assert_eq!(a.sampling_mode, b.sampling_mode);
        }

        // 验证内嵌彩色 PNG 位图字形解码与缩放严格满足 Premultiplied RGBA8 不变量
        let mut raw_png = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut raw_png, 4, 4);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let mut writer = enc.write_header().unwrap();
            let mut straight_px = [0u8; 4 * 4 * 4];
            for i in 0..16 {
                straight_px[i * 4] = 240;
                straight_px[i * 4 + 1] = 120;
                straight_px[i * 4 + 2] = 60;
                straight_px[i * 4 + 3] = if i % 4 == 0 { 0 } else { 128 };
            }
            writer.write_image_data(&straight_px).unwrap();
        }
        let (pw, ph, pm_rgba) = decode_png_to_premul_rgba8(&raw_png).expect("Decode PNG");
        let (_ox, _oy, cw, ch, cropped) =
            scale_and_crop_premul_glyph(&pm_rgba, pw, ph, -2.0, -4.0, 1.5);
        assert!(cw > 0 && ch > 0);
        for px in cropped.chunks_exact(4) {
            assert!(px[0] <= px[3] && px[1] <= px[3] && px[2] <= px[3]);
        }
    }
}
