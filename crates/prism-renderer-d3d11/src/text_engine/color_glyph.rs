//! COLR/CPAL 矢量分层彩色字形拆解、PNG/BGRA/SVG 彩色位图提取与缩放裁切（依赖 `types` / `glyph_cache` / `raster`）

use super::glyph_cache::{for_each_glyph_in_run, GrayscaleGlyphCache};
use super::raster::OffscreenRasterizer;
use super::types::{
    CachedGlyphPlacement, CollectedGlyphRun, GlyphImageDataGuard, ScopedGlyphRun,
};
use crate::atlas::{AtlasEntry, GlyphTextureAtlas, ATLAS_SIZE};
use crate::stage1_contract::{AtlasSamplingMode, GlyphCacheKey, PositionedGlyph};
use prism_math::Color;
use windows::core::{Interface, BOOL};
use windows::Win32::Graphics::Direct3D11::ID3D11DeviceContext;
use windows::Win32::Graphics::DirectWrite::*;
use windows_numerics::Vector2;

const BITMAP_IMAGE_FORMATS_MASK: i32 = DWRITE_GLYPH_IMAGE_FORMATS_PNG.0
    | DWRITE_GLYPH_IMAGE_FORMATS_PREMULTIPLIED_B8G8R8A8.0
    | DWRITE_GLYPH_IMAGE_FORMATS_SVG.0
    | DWRITE_GLYPH_IMAGE_FORMATS_JPEG.0
    | DWRITE_GLYPH_IMAGE_FORMATS_TIFF.0
    | DWRITE_GLYPH_IMAGE_FORMATS_COLR_PAINT_TREE.0;

#[inline]
fn resolve_palette_color_pm(
    palette_index: u16,
    run_color: DWRITE_COLOR_F,
    span_color_pm: Option<[f32; 4]>,
) -> Option<[f32; 4]> {
    if palette_index == 0xFFFF {
        span_color_pm
    } else {
        Some(Color::rgba(run_color.r, run_color.g, run_color.b, run_color.a).to_premultiplied_linear_array())
    }
}

/// 拆解单条收集到的字形运行：优先使用 Factory4/Factory2 彩色字形拆解，
/// 对彩色 Emoji 保持原生色板/全彩位图，对常规灰阶字形透传段内 `span_color_pm`
#[allow(clippy::too_many_arguments)]
pub(crate) fn emit_collected_run(
    dwrite_factory4: Option<&IDWriteFactory4>,
    dwrite_factory2: Option<&IDWriteFactory2>,
    d3d_context: &ID3D11DeviceContext,
    atlas: &mut GlyphTextureAtlas,
    frame_id: u64,
    run: &CollectedGlyphRun,
    cache: &mut GrayscaleGlyphCache,
    raster: &mut OffscreenRasterizer,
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

    if let Some(f4) = dwrite_factory4 {
        let desired = DWRITE_GLYPH_IMAGE_FORMATS(
            DWRITE_GLYPH_IMAGE_FORMATS_TRUETYPE.0
                | DWRITE_GLYPH_IMAGE_FORMATS_CFF.0
                | DWRITE_GLYPH_IMAGE_FORMATS_COLR.0
                | DWRITE_GLYPH_IMAGE_FORMATS_PNG.0
                | DWRITE_GLYPH_IMAGE_FORMATS_PREMULTIPLIED_B8G8R8A8.0
                | DWRITE_GLYPH_IMAGE_FORMATS_SVG.0,
        );
        let origin = Vector2 { X: run.baseline_x, Y: run.baseline_y };
        if let Ok(enum1) = unsafe {
            f4.TranslateColorGlyphRun(origin, &scoped.raw, None, desired, run.measuring_mode, None, 0)
        } {
            while unsafe { enum1.MoveNext() }.map(|b| b.as_bool()).unwrap_or(false) {
                let Ok(run_ptr) = (unsafe { enum1.GetCurrentRun() }) else { break };
                if run_ptr.is_null() { continue; }
                let color_run = unsafe { &*run_ptr };
                let (fmt, base) = (color_run.glyphImageFormat, &color_run.Base);
                if (fmt.0 & BITMAP_IMAGE_FORMATS_MASK) != 0 {
                    emit_raw_glyph_subrun_color_bitmap(
                        d3d_context, atlas, frame_id, &base.glyphRun,
                        base.baselineOriginX, base.baselineOriginY,
                        fmt, color_run.measuringMode, cache, raster, out_glyphs,
                    );
                } else {
                    let color_pm = if fmt == DWRITE_GLYPH_IMAGE_FORMATS_NONE {
                        run.span_color_pm
                    } else {
                        resolve_palette_color_pm(base.paletteIndex, base.runColor, run.span_color_pm)
                    };
                    cache.emit_raw_glyph_subrun_grayscale(
                        d3d_context, atlas, frame_id, &base.glyphRun,
                        base.baselineOriginX, base.baselineOriginY, color_pm, out_glyphs,
                    );
                }
            }
            return;
        }
    } else if let Some(f2) = dwrite_factory2 {
        if let Ok(enum0) = unsafe {
            f2.TranslateColorGlyphRun(
                run.baseline_x, run.baseline_y, &scoped.raw, None, run.measuring_mode, None, 0,
            )
        } {
            while unsafe { enum0.MoveNext() }.map(|b| b.as_bool()).unwrap_or(false) {
                let Ok(run_ptr) = (unsafe { enum0.GetCurrentRun() }) else { break };
                if run_ptr.is_null() { continue; }
                let color_run = unsafe { &*run_ptr };
                let color_pm = resolve_palette_color_pm(
                    color_run.paletteIndex, color_run.runColor, run.span_color_pm,
                );
                cache.emit_raw_glyph_subrun_grayscale(
                    d3d_context, atlas, frame_id, &color_run.glyphRun,
                    color_run.baselineOriginX, color_run.baselineOriginY, color_pm, out_glyphs,
                );
            }
            return;
        }
    }

    // 常规单色字形运行（DWRITE_E_NOCOLOR）
    cache.emit_raw_glyph_subrun_grayscale(
        d3d_context, atlas, frame_id, &scoped.raw,
        run.baseline_x, run.baseline_y, run.span_color_pm, out_glyphs,
    );
}

#[allow(clippy::too_many_arguments)]
fn emit_raw_glyph_subrun_color_bitmap(
    d3d_context: &ID3D11DeviceContext,
    atlas: &mut GlyphTextureAtlas,
    frame_id: u64,
    raw_run: &DWRITE_GLYPH_RUN,
    baseline_x: f32,
    baseline_y: f32,
    image_format: DWRITE_GLYPH_IMAGE_FORMATS,
    measuring_mode: DWRITE_MEASURING_MODE,
    cache: &mut GrayscaleGlyphCache,
    raster: &mut OffscreenRasterizer,
    out_glyphs: &mut Vec<PositionedGlyph>,
) {
    let Some(font_face) = (*raw_run.fontFace).clone() else { return };
    let font_face_id = cache.register_font_face_id(&font_face);
    let font_size_tenths =
        (raw_run.fontEmSize * 10.0).round().clamp(10.0, u16::MAX as f32) as u16;

    for_each_glyph_in_run(raw_run, baseline_x, baseline_y, |glyph_id, glyph_x, glyph_y| {
        let cache_key = GlyphCacheKey {
            font_face_id, font_size_tenths, glyph_id, subpixel_bin: 0, is_color: true,
        };
        if let Some((entry, placement)) = get_or_rasterize_color_bitmap_glyph(
            d3d_context, atlas, frame_id, cache_key, &font_face,
            raw_run.fontEmSize, raw_run.isSideways, image_format, measuring_mode, cache, raster,
        ) {
            let left = glyph_x.round() + (placement.offset_left_px as f32);
            let top = glyph_y.round() + (placement.offset_top_px as f32);
            out_glyphs.push(PositionedGlyph {
                cache_key,
                dst_ltrb: [left, top, left + (placement.width_px as f32), top + (placement.height_px as f32)],
                uv_ltrb: entry.uv_ltrb,
                color_override_pm: None,
                sampling_mode: placement.sampling_mode,
            });
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn get_or_rasterize_color_bitmap_glyph(
    d3d_context: &ID3D11DeviceContext,
    atlas: &mut GlyphTextureAtlas,
    frame_id: u64,
    cache_key: GlyphCacheKey,
    font_face: &IDWriteFontFace,
    font_em_size: f32,
    is_sideways: BOOL,
    image_format: DWRITE_GLYPH_IMAGE_FORMATS,
    measuring_mode: DWRITE_MEASURING_MODE,
    cache: &mut GrayscaleGlyphCache,
    raster: &mut OffscreenRasterizer,
) -> Option<(AtlasEntry, CachedGlyphPlacement)> {
    let atlas_key = cache_key.to_atlas_key();
    if let Some(placement) = cache.get_placement(atlas_key) {
        if placement.width_px == 0 || placement.height_px == 0 {
            return None;
        }
        if let Some(hit) = atlas.get(atlas_key, frame_id) {
            return Some((hit, placement));
        }
    }

    let empty_placement = CachedGlyphPlacement {
        offset_left_px: 0, offset_top_px: 0, width_px: 0, height_px: 0,
        sampling_mode: AtlasSamplingMode::PremultipliedRgba,
    };

    // 路径 A：通过 IDWriteFontFace4::GetGlyphImageData 直接提取嵌入 BGRA8 / PNG 彩色位图
    if let Some((off_x, off_y, w, h, premul_rgba)) =
        extract_fontface4_color_bitmap(font_face, cache_key.glyph_id, font_em_size, image_format)
    {
        if w == 0 || h == 0 {
            cache.insert_placement(atlas_key, empty_placement);
            return None;
        }
        let placement = CachedGlyphPlacement {
            offset_left_px: off_x, offset_top_px: off_y, width_px: w as u16, height_px: h as u16,
            sampling_mode: AtlasSamplingMode::PremultipliedRgba,
        };
        let entry = atlas.insert_rgba8(d3d_context, atlas_key, w, h, &premul_rgba, true, frame_id)?;
        cache.insert_placement(atlas_key, placement);
        return Some((entry, placement));
    }

    // 路径 B：通用离屏 Direct2D 彩色位图 / SVG 字形光栅兜底
    match raster.rasterize_color_glyph_via_d2d(
        d3d_context, atlas, frame_id, atlas_key, cache_key.glyph_id,
        font_face, font_em_size, is_sideways, image_format, measuring_mode,
    ) {
        Ok(Some((entry, placement))) => {
            cache.insert_placement(atlas_key, placement);
            Some((entry, placement))
        }
        Ok(None) => {
            cache.insert_placement(atlas_key, empty_placement);
            None
        }
        Err(()) => None,
    }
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
                glyph_id, target_ppem, DWRITE_GLYPH_IMAGE_FORMATS_PREMULTIPLIED_B8G8R8A8,
                &mut data, &mut ctx,
            )
        }
        .is_ok()
        {
            let _guard = GlyphImageDataGuard { face4: &face4, ctx };
            let (src_w, src_h) = (data.pixelSize.width, data.pixelSize.height);
            let needed = (src_w as usize).checked_mul(src_h as usize)?.checked_mul(4)?;
            if src_w == 0 || src_h == 0 {
                return Some((0, 0, 0, 0, Vec::new()));
            }
            if !data.imageData.is_null() && (data.imageDataSize as usize) >= needed {
                let raw = unsafe { core::slice::from_raw_parts(data.imageData as *const u8, needed) };
                let mut rgba_pm = vec![0u8; needed];
                for (dst, src) in rgba_pm.as_chunks_mut::<4>().0.iter_mut().zip(raw.as_chunks::<4>().0) {
                    let a = src[3];
                    dst[0] = src[2].min(a);
                    dst[1] = src[1].min(a);
                    dst[2] = src[0].min(a);
                    dst[3] = a;
                }
                let scale = if data.pixelsPerEm > 0 { font_em_size / (data.pixelsPerEm as f32) } else { 1.0 };
                return Some(scale_and_crop_premul_glyph(
                    &rgba_pm, src_w, src_h,
                    -(data.horizontalLeftOrigin.x as f32), -(data.horizontalLeftOrigin.y as f32), scale,
                ));
            }
        }
    }

    if (image_format.0 & DWRITE_GLYPH_IMAGE_FORMATS_PNG.0) != 0 {
        let mut data = DWRITE_GLYPH_IMAGE_DATA::default();
        let mut ctx: *mut core::ffi::c_void = core::ptr::null_mut();
        if unsafe {
            face4.GetGlyphImageData(
                glyph_id, target_ppem, DWRITE_GLYPH_IMAGE_FORMATS_PNG, &mut data, &mut ctx,
            )
        }
        .is_ok()
        {
            let _guard = GlyphImageDataGuard { face4: &face4, ctx };
            if !data.imageData.is_null() && data.imageDataSize > 0 {
                let png_slice = unsafe {
                    core::slice::from_raw_parts(data.imageData as *const u8, data.imageDataSize as usize)
                };
                let (src_w, src_h, rgba_pm) = decode_png_to_premul_rgba8(png_slice)?;
                if src_w == 0 || src_h == 0 {
                    return Some((0, 0, 0, 0, Vec::new()));
                }
                let scale = if data.pixelsPerEm > 0 { font_em_size / (data.pixelsPerEm as f32) } else { 1.0 };
                return Some(scale_and_crop_premul_glyph(
                    &rgba_pm, src_w, src_h,
                    -(data.horizontalLeftOrigin.x as f32), -(data.horizontalLeftOrigin.y as f32), scale,
                ));
            }
        }
    }
    None
}

pub(crate) fn decode_png_to_premul_rgba8(png_bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(png_bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let buf_len = reader.output_buffer_size()?;
    let mut raw = vec![0u8; buf_len];
    let info = reader.next_frame(&mut raw).ok()?;
    let (w, h) = (info.width, info.height);
    let px_count = (w as usize).checked_mul(h as usize)?;
    let mut out = vec![0u8; px_count.checked_mul(4)?];

    match info.color_type {
        png::ColorType::Rgba => {
            for (dst, src) in out.as_chunks_mut::<4>().0.iter_mut().zip(raw[..px_count * 4].as_chunks::<4>().0) {
                let a = src[3] as u32;
                dst[0] = ((src[0] as u32 * a + 127) / 255) as u8;
                dst[1] = ((src[1] as u32 * a + 127) / 255) as u8;
                dst[2] = ((src[2] as u32 * a + 127) / 255) as u8;
                dst[3] = a as u8;
            }
        }
        png::ColorType::Rgb => {
            for (dst, src) in out.as_chunks_mut::<4>().0.iter_mut().zip(raw[..px_count * 3].as_chunks::<3>().0) {
                dst[0..3].copy_from_slice(src);
                dst[3] = 255;
            }
        }
        png::ColorType::GrayscaleAlpha => {
            for (dst, src) in out.as_chunks_mut::<4>().0.iter_mut().zip(raw[..px_count * 2].as_chunks::<2>().0) {
                let pm = ((src[0] as u32 * src[1] as u32 + 127) / 255) as u8;
                dst[0..3].fill(pm);
                dst[3] = src[1];
            }
        }
        png::ColorType::Grayscale => {
            for (dst, &l) in out.as_chunks_mut::<4>().0.iter_mut().zip(&raw[..px_count]) {
                dst[0..3].fill(l);
                dst[3] = 255;
            }
        }
        png::ColorType::Indexed => return None,
    }
    Some((w, h, out))
}

pub(crate) fn scale_and_crop_premul_glyph(
    src_rgba_pm: &[u8],
    src_w: u32,
    src_h: u32,
    origin_left_src: f32,
    origin_top_src: f32,
    scale: f32,
) -> (i16, i16, u32, u32, Vec<u8>) {
    let dst_w = ((src_w as f32) * scale).round().clamp(1.0, (ATLAS_SIZE - 16) as f32) as u32;
    let dst_h = ((src_h as f32) * scale).round().clamp(1.0, (ATLAS_SIZE - 16) as f32) as u32;

    let scaled = if dst_w == src_w && dst_h == src_h {
        src_rgba_pm.to_vec()
    } else {
        let mut buf = vec![0u8; (dst_w * dst_h * 4) as usize];
        let (inv_x, inv_y) = ((src_w as f32) / (dst_w as f32), (src_h as f32) / (dst_h as f32));
        for dy in 0..dst_h {
            let sy = ((dy as f32 + 0.5) * inv_y - 0.5).clamp(0.0, (src_h - 1) as f32);
            let (y0, y1, fy) = (sy.floor() as u32, (sy.floor() as u32 + 1).min(src_h - 1), sy.fract());
            for dx in 0..dst_w {
                let sx = ((dx as f32 + 0.5) * inv_x - 0.5).clamp(0.0, (src_w - 1) as f32);
                let (x0, x1, fx) = (sx.floor() as u32, (sx.floor() as u32 + 1).min(src_w - 1), sx.fract());
                let (i00, i10) = (((y0 * src_w + x0) * 4) as usize, ((y0 * src_w + x1) * 4) as usize);
                let (i01, i11) = (((y1 * src_w + x0) * 4) as usize, ((y1 * src_w + x1) * 4) as usize);
                let out_i = ((dy * dst_w + dx) * 4) as usize;
                let mut c = [0u8; 4];
                for ch in 0..4 {
                    let top = (src_rgba_pm[i00 + ch] as f32) * (1.0 - fx) + (src_rgba_pm[i10 + ch] as f32) * fx;
                    let bot = (src_rgba_pm[i01 + ch] as f32) * (1.0 - fx) + (src_rgba_pm[i11 + ch] as f32) * fx;
                    c[ch] = (top * (1.0 - fy) + bot * fy).round().clamp(0.0, 255.0) as u8;
                }
                buf[out_i] = c[0].min(c[3]);
                buf[out_i + 1] = c[1].min(c[3]);
                buf[out_i + 2] = c[2].min(c[3]);
                buf[out_i + 3] = c[3];
            }
        }
        buf
    };

    let (mut min_x, mut min_y, mut max_x, mut max_y) = (dst_w, dst_h, 0u32, 0u32);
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

    let (crop_w, crop_h) = (max_x - min_x + 1, max_y - min_y + 1);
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
        crop_w, crop_h, cropped,
    )
}
