//! Direct2D DIB 离屏整行光栅回退、彩色字形 D2D 兜底光栅与 DIB 动态扩容（依赖 `types`）

use super::types::{CachedGlyphPlacement, OffscreenDib, ScopedGlyphRun};
use crate::atlas::{AtlasEntry, GlyphTextureAtlas, ATLAS_SIZE};
use crate::stage1_contract::AtlasSamplingMode;
use windows::core::{Interface, BOOL};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1DeviceContext4, ID2D1Factory,
    ID2D1SolidColorBrush, ID2D1SvgGlyphStyle, D2D1_COLOR_BITMAP_GLYPH_SNAP_OPTION_DEFAULT,
    D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_DEFAULT, D2D1_RENDER_TARGET_USAGE_NONE,
    D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::Direct3D11::ID3D11DeviceContext;
use windows::Win32::Graphics::DirectWrite::{
    IDWriteFontFace, IDWriteTextLayout, DWRITE_GLYPH_IMAGE_FORMATS, DWRITE_GLYPH_IMAGE_FORMATS_SVG,
    DWRITE_GLYPH_OFFSET, DWRITE_MEASURING_MODE, DWRITE_TEXT_METRICS,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows_numerics::Vector2;

pub(crate) struct OffscreenRasterizer {
    _d2d_factory: ID2D1Factory,
    dc_target: ID2D1DCRenderTarget,
    d2d_dc4: Option<ID2D1DeviceContext4>,
    white_brush: ID2D1SolidColorBrush,
    dib: OffscreenDib,
    scratch_rgba: Vec<u8>,
}

impl OffscreenRasterizer {
    pub(crate) fn new() -> Result<Self, String> {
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
        Ok(Self {
            _d2d_factory: d2d_factory,
            dc_target,
            d2d_dc4,
            white_brush,
            dib,
            scratch_rgba: Vec::with_capacity(64 * 1024),
        })
    }

    pub(crate) fn ensure_dib_size(&mut self, req_w: u32, req_h: u32) -> Result<(), String> {
        if req_w <= self.dib.width && req_h <= self.dib.height {
            return Ok(());
        }
        let nw = req_w.next_power_of_two().max(self.dib.width).min(2048);
        let nh = req_h.next_power_of_two().max(self.dib.height).min(1024);
        self.dib = OffscreenDib::create(nw, nh)?;
        Ok(())
    }

    /// 整行灰阶文本离屏光栅化并写入共享图集（兼容 `rasterize_or_get`）
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn rasterize_layout_to_atlas(
        &mut self,
        d3d_context: &ID3D11DeviceContext,
        atlas: &mut GlyphTextureAtlas,
        frame_id: u64,
        key: u64,
        layout: &IDWriteTextLayout,
        max_phys_w: f32,
    ) -> Option<AtlasEntry> {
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
                layout,
                &self.white_brush,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
            );
            let _ = self.dc_target.EndDraw(None, None);
        }

        let pixel_count = (bmp_w * bmp_h) as usize;
        self.scratch_rgba.resize(pixel_count * 4, 0);
        let src_stride = (self.dib.width * 4) as usize;
        unsafe {
            for y in 0..(bmp_h as usize) {
                let src_row = self.dib.bits.add(y * src_stride);
                let dst_row = &mut self.scratch_rgba
                    [y * (bmp_w as usize) * 4..(y + 1) * (bmp_w as usize) * 4];
                for x in 0..(bmp_w as usize) {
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
            &self.scratch_rgba[..pixel_count * 4],
            false,
            frame_id,
        )
    }

    /// 通用离屏 Direct2D Premultiplied BGRA8 彩色位图 / SVG 字形光栅兜底并裁剪紧凑包围盒
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn rasterize_color_glyph_via_d2d(
        &mut self,
        d3d_context: &ID3D11DeviceContext,
        atlas: &mut GlyphTextureAtlas,
        frame_id: u64,
        atlas_key: u64,
        glyph_id: u16,
        font_face: &IDWriteFontFace,
        font_em_size: f32,
        is_sideways: BOOL,
        image_format: DWRITE_GLYPH_IMAGE_FORMATS,
        measuring_mode: DWRITE_MEASURING_MODE,
    ) -> Result<Option<(AtlasEntry, CachedGlyphPlacement)>, ()> {
        let pad = ((font_em_size.ceil() as u32) * 2).clamp(32, 192);
        let canvas_sz = pad * 2;
        if self.ensure_dib_size(canvas_sz, canvas_sz).is_err() {
            return Err(());
        }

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

        let single_idx = [glyph_id];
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
            if self.dc_target.BindDC(self.dib.hdc, &bind_rc).is_err() {
                return Err(());
            }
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
                return Err(());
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
                    if *row.add((x as usize) * 4 + 3) > 0 {
                        min_x = min_x.min(x);
                        min_y = min_y.min(y);
                        max_x = max_x.max(x);
                        max_y = max_y.max(y);
                    }
                }
            }
        }

        if min_x > max_x || min_y > max_y {
            return Ok(None);
        }

        let w = (max_x - min_x + 1).min(ATLAS_SIZE - 16);
        let h = (max_y - min_y + 1).min(ATLAS_SIZE - 16);
        let pixel_count = (w as usize) * (h as usize);
        self.scratch_rgba.resize(pixel_count * 4, 0);

        unsafe {
            for y in 0..h {
                let src_row = self.dib.bits.add(((min_y + y) as usize) * src_stride);
                let dst_row = &mut self.scratch_rgba
                    [(y as usize) * (w as usize) * 4..((y + 1) as usize) * (w as usize) * 4];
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

        let Some(entry) = atlas.insert_rgba8(
            d3d_context,
            atlas_key,
            w,
            h,
            &self.scratch_rgba[..pixel_count * 4],
            true,
            frame_id,
        ) else {
            return Err(());
        };
        Ok(Some((entry, placement)))
    }
}
