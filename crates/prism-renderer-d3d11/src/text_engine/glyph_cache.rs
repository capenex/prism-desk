//! 灰度逐字形光栅化、字形运行收集与共享位置缓存（依赖 `types`）

use super::types::{
    CachedGlyphPlacement, CollectedGlyphRun, FontFaceRegistry, GlyphRunCollector, ScopedGlyphRun,
};
use crate::atlas::{AtlasEntry, GlyphTextureAtlas, ATLAS_SIZE};
use crate::stage1_contract::{AtlasSamplingMode, GlyphCacheKey, PositionedGlyph};
use prism_math::{PhysicalPx, Point};
use std::cell::RefCell;
use std::collections::HashMap;
use windows::core::BOOL;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D11::ID3D11DeviceContext;
use windows::Win32::Graphics::DirectWrite::*;
use windows_core::AsImpl;

pub(crate) struct GrayscaleGlyphCache {
    dwrite_factory: IDWriteFactory,
    dwrite_factory2: Option<IDWriteFactory2>,
    face_registry: FontFaceRegistry,
    glyph_placements: HashMap<u64, CachedGlyphPlacement>,
    scratch_alpha: Vec<u8>,
    scratch_rgba: Vec<u8>,
}

impl GrayscaleGlyphCache {
    pub(crate) fn new(
        dwrite_factory: IDWriteFactory,
        dwrite_factory2: Option<IDWriteFactory2>,
    ) -> Self {
        Self {
            dwrite_factory,
            dwrite_factory2,
            face_registry: FontFaceRegistry::new(),
            glyph_placements: HashMap::with_capacity(4096),
            scratch_alpha: Vec::with_capacity(16 * 1024),
            scratch_rgba: Vec::with_capacity(64 * 1024),
        }
    }

    pub(crate) fn trim_if_oversized(&mut self) {
        if self.glyph_placements.len() > 65_536 {
            self.glyph_placements.clear();
        }
    }

    pub(crate) fn register_font_face_id(&mut self, font_face: &IDWriteFontFace) -> u32 {
        self.face_registry.register(font_face)
    }

    pub(crate) fn get_placement(&self, atlas_key: u64) -> Option<CachedGlyphPlacement> {
        self.glyph_placements.get(&atlas_key).copied()
    }

    pub(crate) fn insert_placement(&mut self, atlas_key: u64, placement: CachedGlyphPlacement) {
        self.glyph_placements.insert(atlas_key, placement);
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn emit_raw_glyph_subrun_grayscale(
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
        let Some(font_face) = (*raw_run.fontFace).clone() else {
            return;
        };
        let font_face_id = self.register_font_face_id(&font_face);
        let font_size_tenths =
            (raw_run.fontEmSize * 10.0).round().clamp(10.0, u16::MAX as f32) as u16;

        for_each_glyph_in_run(raw_run, baseline_x, baseline_y, |glyph_id, glyph_x, glyph_y| {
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
        });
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

        // 优先提取 CLEARTYPE_3x1 并以对称零相位核 [1, 2, 1]/4 融合为高锐度单通道覆盖率纹素；
        // 若字体仅支持单通道则无缝回退 ALIASED_1x1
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
}

/// 驱动 `IDWriteTextLayout::Draw` 将排版结果收集为扁平字形运行序列（含段内 `span_color_pm`）
pub(crate) fn collect_runs_from_layout(
    layout: &IDWriteTextLayout,
    origin: Point<PhysicalPx>,
) -> Result<Vec<CollectedGlyphRun>, String> {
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

    let collected_runs: Vec<CollectedGlyphRun> = unsafe {
        let impl_ref: &GlyphRunCollector = renderer.as_impl();
        match impl_ref.runs.try_borrow_mut() {
            Ok(mut guard) => core::mem::take(&mut *guard),
            Err(_) => Vec::new(),
        }
    };
    Ok(collected_runs)
}

/// 沿 LTR / RTL 基线遍历单个 `DWRITE_GLYPH_RUN` 中的每一枚字形及其基线坐标
pub(crate) fn for_each_glyph_in_run(
    raw_run: &DWRITE_GLYPH_RUN,
    baseline_x: f32,
    baseline_y: f32,
    mut visit: impl FnMut(u16, f32, f32),
) {
    let count = raw_run.glyphCount as usize;
    if count == 0 || raw_run.glyphIndices.is_null() {
        return;
    }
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
    for (i, &glyph_id) in indices.iter().enumerate() {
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

        visit(glyph_id, glyph_x, glyph_y);
    }
}
