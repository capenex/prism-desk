//! `text_engine` 底层共享数据结构、COM 渲染收集器、段内颜色效果与缓存键（叶模块：无兄弟依赖）

use crate::stage1_contract::{sanitize_bitmap_atlas_key, AtlasSamplingMode};
use prism_math::Color;
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use windows::core::{Interface, BOOL};
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ,
};
use windows_core::{implement, interface, IUnknown, IUnknown_Vtbl, Ref, HRESULT};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FontRole {
    UiRegular,
    UiMedium,
    UiSemibold,
    UiBold,
    Mono,
}

/// 段内富文本样式（与 `prism-core::SpanStyle` 字段同构，零循环依赖）
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TextSpanStyle {
    pub bold: bool,
    pub italic: bool,
    pub mono: bool,
    pub color: Option<Color>,
}

/// 段内富文本片段
#[derive(Debug, Clone, PartialEq)]
pub struct RichTextSpan {
    pub text: String,
    pub style: TextSpanStyle,
}

/// 通过 DirectWrite `IDWriteTextLayout::SetDrawingEffect` 透传段内预乘线性颜色的轻量 COM 接口
#[interface("a7c3e4f1-5b8d-42e9-9a1c-7f2e3b4d5c6e")]
pub(crate) unsafe trait IPrismSpanColorEffect: IUnknown {
    fn get_color_pm(&self, out_rgba: *mut [f32; 4]) -> HRESULT;
}

#[implement(IPrismSpanColorEffect)]
pub(crate) struct SpanColorEffect {
    pub color_pm: [f32; 4],
}

impl SpanColorEffect {
    pub(crate) fn into_unknown(color: Color) -> IUnknown {
        let effect: IPrismSpanColorEffect = Self {
            color_pm: color.to_premultiplied_linear_array(),
        }
        .into();
        effect.into()
    }
}

impl IPrismSpanColorEffect_Impl for SpanColorEffect_Impl {
    unsafe fn get_color_pm(&self, out_rgba: *mut [f32; 4]) -> HRESULT {
        if !out_rgba.is_null() {
            *out_rgba = self.color_pm;
        }
        HRESULT(0)
    }
}

pub(crate) struct OffscreenDib {
    pub hdc: HDC,
    pub hbmp: HBITMAP,
    pub old_obj: HGDIOBJ,
    pub bits: *mut u8,
    pub width: u32,
    pub height: u32,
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
    pub(crate) fn create(width: u32, height: u32) -> Result<Self, String> {
        let (width, height) = (width.max(64), height.max(64));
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
            Ok(Self { hdc, hbmp, old_obj, bits: bits as *mut u8, width, height })
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct CachedGlyphPlacement {
    pub offset_left_px: i16,
    pub offset_top_px: i16,
    pub width_px: u16,
    pub height_px: u16,
    pub sampling_mode: AtlasSamplingMode,
}

pub(crate) struct ScopedGlyphRun {
    pub raw: DWRITE_GLYPH_RUN,
}

impl ScopedGlyphRun {
    pub(crate) fn new(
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

pub(crate) struct CollectedGlyphRun {
    pub baseline_x: f32,
    pub baseline_y: f32,
    pub measuring_mode: DWRITE_MEASURING_MODE,
    pub font_face: IDWriteFontFace,
    pub font_em_size: f32,
    pub glyph_indices: Vec<u16>,
    pub glyph_advances: Vec<f32>,
    pub glyph_offsets: Vec<DWRITE_GLYPH_OFFSET>,
    pub is_sideways: BOOL,
    pub bidi_level: u32,
    pub span_color_pm: Option<[f32; 4]>,
}

#[implement(IDWriteTextRenderer)]
pub(crate) struct GlyphRunCollector {
    pub runs: RefCell<Vec<CollectedGlyphRun>>,
}

impl IDWritePixelSnapping_Impl for GlyphRunCollector_Impl {
    fn IsPixelSnappingDisabled(&self, _: *const core::ffi::c_void) -> windows_core::Result<BOOL> {
        Ok(BOOL::from(false))
    }

    fn GetCurrentTransform(
        &self,
        _: *const core::ffi::c_void,
        transform: *mut DWRITE_MATRIX,
    ) -> windows_core::Result<()> {
        unsafe {
            if !transform.is_null() {
                *transform = DWRITE_MATRIX {
                    m11: 1.0, m12: 0.0, m21: 0.0, m22: 1.0, dx: 0.0, dy: 0.0,
                };
            }
        }
        Ok(())
    }

    fn GetPixelsPerDip(&self, _: *const core::ffi::c_void) -> windows_core::Result<f32> {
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
        clientdrawingeffect: Ref<IUnknown>,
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

        let span_color_pm = clientdrawingeffect.as_ref().and_then(|effect_unk| {
            let effect = effect_unk.cast::<IPrismSpanColorEffect>().ok()?;
            let mut rgba = [0.0f32; 4];
            unsafe { effect.get_color_pm(&mut rgba) }.is_ok().then_some(rgba)
        });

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
                span_color_pm,
            });
        }
        Ok(())
    }

    fn DrawUnderline(
        &self, _: *const core::ffi::c_void, _: f32, _: f32,
        _: *const DWRITE_UNDERLINE, _: Ref<IUnknown>,
    ) -> windows_core::Result<()> {
        Ok(())
    }

    fn DrawStrikethrough(
        &self, _: *const core::ffi::c_void, _: f32, _: f32,
        _: *const DWRITE_STRIKETHROUGH, _: Ref<IUnknown>,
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

pub(crate) struct GlyphImageDataGuard<'a> {
    pub face4: &'a IDWriteFontFace4,
    pub ctx: *mut core::ffi::c_void,
}

impl Drop for GlyphImageDataGuard<'_> {
    fn drop(&mut self) {
        if !self.ctx.is_null() {
            unsafe { self.face4.ReleaseGlyphImageData(self.ctx); }
        }
    }
}

/// 字体面指纹与稳定 ID 注册表（跨 `IDWriteFontFace` 实例去重）
pub(crate) struct FontFaceRegistry {
    ptr_ids: HashMap<usize, (IDWriteFontFace, u32)>,
    fingerprint_ids: HashMap<u64, u32>,
    next_id: u32,
}

impl FontFaceRegistry {
    pub(crate) fn new() -> Self {
        Self {
            ptr_ids: HashMap::with_capacity(16),
            fingerprint_ids: HashMap::with_capacity(16),
            next_id: 1,
        }
    }

    pub(crate) fn register(&mut self, font_face: &IDWriteFontFace) -> u32 {
        let raw_ptr = windows_core::Interface::as_raw(font_face) as usize;
        if let Some(&(_, id)) = self.ptr_ids.get(&raw_ptr) {
            return id;
        }
        let id = if let Some(fp) = unsafe { compute_font_face_fingerprint(font_face) } {
            *self.fingerprint_ids.entry(fp).or_insert_with(|| {
                let fresh = self.next_id;
                self.next_id = self.next_id.saturating_add(1);
                fresh
            })
        } else {
            let fresh = self.next_id;
            self.next_id = self.next_id.saturating_add(1);
            fresh
        };
        self.ptr_ids.insert(raw_ptr, (font_face.clone(), id));
        id
    }
}

unsafe fn compute_font_face_fingerprint(face: &IDWriteFontFace) -> Option<u64> {
    let mut num_files = 0u32;
    face.GetFiles(&mut num_files, None).ok()?;
    if num_files == 0 {
        return None;
    }
    let mut files: Vec<Option<IDWriteFontFile>> = (0..num_files).map(|_| None).collect();
    face.GetFiles(&mut num_files, Some(files.as_mut_ptr())).ok()?;

    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    face.GetType().0.hash(&mut hasher);
    face.GetIndex().hash(&mut hasher);
    face.GetSimulations().0.hash(&mut hasher);

    // 区分同一字体文件下的不同字重/字宽/字形以及可变字体（Variable Font）轴值
    if let Ok(face3) = face.cast::<IDWriteFontFace3>() {
        face3.GetWeight().0.hash(&mut hasher);
        face3.GetStyle().0.hash(&mut hasher);
        face3.GetStretch().0.hash(&mut hasher);
    }
    if let Ok(face5) = face.cast::<IDWriteFontFace5>() {
        if face5.HasVariations().as_bool() {
            let axis_count = face5.GetFontAxisValueCount() as usize;
            if axis_count > 0 {
                let mut axes = vec![DWRITE_FONT_AXIS_VALUE::default(); axis_count];
                if face5.GetFontAxisValues(&mut axes).is_ok() {
                    axis_count.hash(&mut hasher);
                    for axis in &axes {
                        axis.axisTag.0.hash(&mut hasher);
                        let norm_val = if axis.value == 0.0 { 0u32 } else { axis.value.to_bits() };
                        norm_val.hash(&mut hasher);
                    }
                }
            }
        }
    }

    for f in files.into_iter().flatten() {
        let (mut key_ptr, mut key_size) = (core::ptr::null_mut(), 0u32);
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

pub(crate) fn compute_text_cache_key(
    text: &str, role: FontRole, phys_font_tenths: u32, max_w: u32, ellipsis: bool,
) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    0x504C_4149u32.hash(&mut hasher);
    (text, role, phys_font_tenths, max_w, ellipsis).hash(&mut hasher);
    sanitize_bitmap_atlas_key(hasher.finish())
}

pub(crate) fn compute_rich_text_cache_key(
    spans: &[RichTextSpan], base_role: FontRole, phys_font_tenths: u32, max_w: u32, ellipsis: bool,
) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    0x5249_4348u32.hash(&mut hasher);
    (base_role, phys_font_tenths, max_w, ellipsis, spans.len()).hash(&mut hasher);
    for span in spans {
        (&span.text, span.style.bold, span.style.italic, span.style.mono).hash(&mut hasher);
        match span.style.color {
            Some(c) => {
                1u8.hash(&mut hasher);
                let norm = |v: f32| if v == 0.0 { 0u32 } else { v.to_bits() };
                (norm(c.r), norm(c.g), norm(c.b), norm(c.a)).hash(&mut hasher);
            }
            None => 0u8.hash(&mut hasher),
        }
    }
    sanitize_bitmap_atlas_key(hasher.finish())
}
