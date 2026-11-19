//! DirectWrite 逐字形排版缓存、`Segoe UI Emoji` 彩色字形拆解、段内富文本、字体回退与离屏光栅门面

mod color_glyph;
mod font_fallback;
mod glyph_cache;
mod hit_test;
mod layout;
mod raster;
mod types;

#[cfg(test)]
mod cache_tests;
#[cfg(test)]
mod hit_test_tests;
#[cfg(test)]
mod tests;

pub use types::{FontRole, RichTextSpan, TextSpanStyle};

use self::color_glyph::emit_collected_run;
use self::font_fallback::resolve_system_fonts;
use self::glyph_cache::{collect_runs_from_layout, GrayscaleGlyphCache};
use self::layout::LayoutCache;
use self::raster::OffscreenRasterizer;
use self::types::{compute_rich_text_cache_key, compute_text_cache_key};
use crate::atlas::{AtlasEntry, GlyphTextureAtlas, ATLAS_SIZE};
use crate::stage1_contract::PositionedGlyph;
use prism_math::{Color, LogicalPx, PhysicalPx, Point, Rect, ScaleFactor, Size};
use std::collections::HashMap;
use windows::core::Interface;
use windows::Win32::Graphics::Direct3D11::ID3D11DeviceContext;
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteFactory2, IDWriteFactory4,
    DWRITE_FACTORY_TYPE_SHARED,
};

const MAX_SHAPED_RUN_CACHE_ENTRIES: usize = 2048;

pub struct DirectWriteTextEngine {
    dwrite_factory2: Option<IDWriteFactory2>,
    dwrite_factory4: Option<IDWriteFactory4>,
    layout: LayoutCache,
    raster: OffscreenRasterizer,
    glyph_cache: GrayscaleGlyphCache,
    shaped_run_cache: HashMap<u64, Vec<PositionedGlyph>>,
    shaped_cache_generation: u64,
    shaped_cache_hits: u64,
    shaped_cache_misses: u64,

    pub ui_latin_family: String,
    pub ui_cjk_family: String,
    pub mono_family: String,
    pub emoji_family: String,
}

impl DirectWriteTextEngine {
    pub fn new() -> Result<Self, String> {
        let dwrite_factory: IDWriteFactory = unsafe {
            DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)
                .map_err(|e| format!("DWriteCreateFactory failed: {e}"))?
        };
        let dwrite_factory2 = dwrite_factory.cast::<IDWriteFactory2>().ok();
        let dwrite_factory4 = dwrite_factory.cast::<IDWriteFactory4>().ok();

        let fonts = resolve_system_fonts(&dwrite_factory);
        let layout = LayoutCache::new(dwrite_factory.clone(), &fonts);
        let raster = OffscreenRasterizer::new()?;
        let glyph_cache = GrayscaleGlyphCache::new(dwrite_factory, dwrite_factory2.clone());

        Ok(Self {
            dwrite_factory2,
            dwrite_factory4,
            layout,
            raster,
            glyph_cache,
            shaped_run_cache: HashMap::with_capacity(512),
            shaped_cache_generation: 0,
            shaped_cache_hits: 0,
            shaped_cache_misses: 0,
            ui_latin_family: fonts.ui_latin_family,
            ui_cjk_family: fonts.ui_cjk_family,
            mono_family: fonts.mono_family,
            emoji_family: fonts.emoji_family,
        })
    }

    /// 显式清空热路径排版缓存（供设备丢失/后端切换重建新 Atlas 时调用）
    pub fn invalidate_shaped_cache(&mut self) {
        self.shaped_run_cache.clear();
        self.shaped_cache_generation = 0;
    }

    /// 查询热路径排版缓存命中统计 `(hits, misses, entries)`
    pub fn shaped_cache_stats(&self) -> (u64, u64, usize) {
        (
            self.shaped_cache_hits,
            self.shaped_cache_misses,
            self.shaped_run_cache.len(),
        )
    }

    fn sync_shaped_cache_generation(&mut self, atlas_gen: u64) {
        if self.shaped_cache_generation != atlas_gen {
            self.shaped_run_cache.clear();
            self.shaped_cache_generation = atlas_gen;
        }
    }

    fn push_shifted_glyphs(
        rel_glyphs: &[PositionedGlyph],
        origin: Point<PhysicalPx>,
        out_glyphs: &mut Vec<PositionedGlyph>,
    ) {
        let dx = origin.x.0.round();
        let dy = origin.y.0.round();
        out_glyphs.reserve(rel_glyphs.len());
        for g in rel_glyphs {
            let mut shifted = *g;
            shifted.dst_ltrb[0] += dx;
            shifted.dst_ltrb[1] += dy;
            shifted.dst_ltrb[2] += dx;
            shifted.dst_ltrb[3] += dy;
            out_glyphs.push(shifted);
        }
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
        self.layout
            .measure_text(text, role, logical_font_size, scale, max_logical_width)
    }

    /// 测量段内富文本（含粗体/斜体/等宽混排）在逻辑坐标系下的尺寸
    pub fn measure_rich_text(
        &mut self,
        spans: &[RichTextSpan],
        base_role: FontRole,
        logical_font_size: LogicalPx,
        scale: ScaleFactor,
        max_logical_width: Option<LogicalPx>,
    ) -> Size<LogicalPx> {
        self.layout.measure_rich_text(
            spans,
            base_role,
            logical_font_size,
            scale,
            max_logical_width,
        )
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
        self.layout
            .caret_x_at_char(text, char_index, role, logical_font_size, scale)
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
        self.layout
            .char_index_at_x(text, local_x, role, logical_font_size, scale)
    }

    /// 多行/折行文本二维坐标命中测试（严格处理 `is_trailing_hit`、硬换行 `\n` 与 Emoji UTF-16 代理对）
    #[allow(clippy::too_many_arguments)]
    pub fn hit_test_point_wrapped(
        &mut self,
        text: &str,
        local_x: LogicalPx,
        local_y: LogicalPx,
        role: FontRole,
        logical_font_size: LogicalPx,
        max_width: Option<LogicalPx>,
        scale: ScaleFactor,
    ) -> usize {
        self.layout.hit_test_point_wrapped(
            text,
            local_x,
            local_y,
            role,
            logical_font_size,
            max_width,
            scale,
        )
    }

    /// 富文本 Spans 二维坐标命中测试（与 `shape_and_cache_rich_glyphs_into` 100% 像素对齐）
    #[allow(clippy::too_many_arguments)]
    pub fn hit_test_point_rich_wrapped(
        &mut self,
        spans: &[RichTextSpan],
        plain_text: &str,
        local_x: LogicalPx,
        local_y: LogicalPx,
        base_role: FontRole,
        logical_font_size: LogicalPx,
        max_width: Option<LogicalPx>,
        scale: ScaleFactor,
    ) -> usize {
        self.layout.hit_test_point_rich_wrapped(
            spans,
            plain_text,
            local_x,
            local_y,
            base_role,
            logical_font_size,
            max_width,
            scale,
        )
    }

    /// 多行/折行文本指定 `char` 索引处的逻辑光标坐标与行高 `(x, line_top, line_height)`
    #[allow(clippy::too_many_arguments)]
    pub fn caret_rect_wrapped(
        &mut self,
        text: &str,
        char_idx: usize,
        role: FontRole,
        logical_font_size: LogicalPx,
        max_width: Option<LogicalPx>,
        scale: ScaleFactor,
    ) -> (f32, f32, f32) {
        self.layout.caret_rect_wrapped(
            text,
            char_idx,
            role,
            logical_font_size,
            max_width,
            scale,
        )
    }

    /// 多行/折行文本指定 `char` 索引处的完整光学行度量 `(x, line_top, line_height, baseline_y)`
    #[allow(clippy::too_many_arguments)]
    pub fn caret_visual_metrics_wrapped(
        &mut self,
        text: &str,
        char_idx: usize,
        role: FontRole,
        logical_font_size: LogicalPx,
        max_width: Option<LogicalPx>,
        scale: ScaleFactor,
    ) -> (f32, f32, f32, f32) {
        self.layout.caret_visual_metrics_wrapped(
            text,
            char_idx,
            role,
            logical_font_size,
            max_width,
            scale,
        )
    }

    /// 多行/折行文本指定 `char` 区间的逐行精确逻辑选区矩形列表（跨软折行与硬换行 `\n`）
    #[allow(clippy::too_many_arguments)]
    pub fn selection_rects_wrapped(
        &mut self,
        text: &str,
        start_char: usize,
        end_char: usize,
        role: FontRole,
        logical_font_size: LogicalPx,
        max_width: Option<LogicalPx>,
        scale: ScaleFactor,
    ) -> Vec<Rect<LogicalPx>> {
        self.layout.selection_rects_wrapped(
            text,
            start_char,
            end_char,
            role,
            logical_font_size,
            max_width,
            scale,
        )
    }

    /// 富文本 Spans 跨行精确逻辑选区矩形列表
    #[allow(clippy::too_many_arguments)]
    pub fn selection_rects_rich_wrapped(
        &mut self,
        spans: &[RichTextSpan],
        plain_text: &str,
        start_char: usize,
        end_char: usize,
        base_role: FontRole,
        logical_font_size: LogicalPx,
        max_width: Option<LogicalPx>,
        scale: ScaleFactor,
    ) -> Vec<Rect<LogicalPx>> {
        self.layout.selection_rects_rich_wrapped(
            spans,
            plain_text,
            start_char,
            end_char,
            base_role,
            logical_font_size,
            max_width,
            scale,
        )
    }

    /// 计算多行/折行文本在指定最大逻辑宽度下的总内容高度（用于垂直滚动钳制）
    pub fn measure_text_height_wrapped(
        &mut self,
        text: &str,
        role: FontRole,
        logical_font_size: LogicalPx,
        max_width: Option<LogicalPx>,
        scale: ScaleFactor,
    ) -> LogicalPx {
        self.layout.measure_text_height_wrapped(
            text,
            role,
            logical_font_size,
            max_width,
            scale,
        )
    }

    /// 光栅化或命中缓存，返回该文本块在动态图集中的 AtlasEntry
    #[allow(clippy::too_many_arguments)]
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
            .layout
            .build_layout(text, role, phys_font_tenths, max_phys_w, ellipsis)
            .ok()?;

        self.raster.rasterize_layout_to_atlas(
            d3d_context,
            atlas,
            frame_id,
            key,
            &layout,
            max_phys_w,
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
            .map(|w| (w.0 * scale.0).round().clamp(4.0, 65_536.0))
            .unwrap_or(65_536.0);

        self.sync_shaped_cache_generation(atlas.generation());
        let key = compute_text_cache_key(text, role, phys_font_tenths, max_phys_w as u32, ellipsis);
        if let Some(cached) = self.shaped_run_cache.get(&key) {
            self.shaped_cache_hits = self.shaped_cache_hits.saturating_add(1);
            Self::push_shifted_glyphs(cached, origin, out_glyphs);
            return Ok(());
        }

        self.shaped_cache_misses = self.shaped_cache_misses.saturating_add(1);
        let layout = self
            .layout
            .build_layout(text, role, phys_font_tenths, max_phys_w, ellipsis)?;
        let mut rel_glyphs = Vec::with_capacity(text.len().min(256));
        self.emit_layout_glyphs(
            d3d_context,
            atlas,
            frame_id,
            &layout,
            Point::new(PhysicalPx(0.0), PhysicalPx(0.0)),
            &mut rel_glyphs,
        )?;
        Self::push_shifted_glyphs(&rel_glyphs, origin, out_glyphs);
        if !atlas.is_overflowed() {
            if self.shaped_run_cache.len() >= MAX_SHAPED_RUN_CACHE_ENTRIES {
                self.shaped_run_cache.clear();
            }
            self.shaped_run_cache.insert(key, rel_glyphs);
        }
        Ok(())
    }

    /// 段内富文本逐字形排版、颜色透传与彩色 Emoji 拆解缓存入口（0 额外 DrawCall）
    #[allow(clippy::too_many_arguments)]
    pub fn shape_and_cache_rich_glyphs_into(
        &mut self,
        d3d_context: &ID3D11DeviceContext,
        atlas: &mut GlyphTextureAtlas,
        frame_id: u64,
        spans: &[RichTextSpan],
        base_role: FontRole,
        logical_font_size: LogicalPx,
        _base_color: Color,
        scale: ScaleFactor,
        origin: Point<PhysicalPx>,
        max_logical_width: Option<LogicalPx>,
        ellipsis: bool,
        out_glyphs: &mut Vec<PositionedGlyph>,
    ) -> Result<(), String> {
        if spans.is_empty() || spans.iter().all(|s| s.text.is_empty()) {
            return Ok(());
        }

        let phys_font_tenths =
            ((logical_font_size.0 * scale.0 * 10.0).round() as u32).clamp(60, u16::MAX as u32);
        let max_phys_w = max_logical_width
            .map(|w| (w.0 * scale.0).round().clamp(4.0, 65_536.0))
            .unwrap_or(65_536.0);

        self.sync_shaped_cache_generation(atlas.generation());
        let key = compute_rich_text_cache_key(
            spans,
            base_role,
            phys_font_tenths,
            max_phys_w as u32,
            ellipsis,
        );
        if let Some(cached) = self.shaped_run_cache.get(&key) {
            self.shaped_cache_hits = self.shaped_cache_hits.saturating_add(1);
            Self::push_shifted_glyphs(cached, origin, out_glyphs);
            return Ok(());
        }

        self.shaped_cache_misses = self.shaped_cache_misses.saturating_add(1);
        let layout = self
            .layout
            .build_rich_layout(spans, base_role, phys_font_tenths, max_phys_w, ellipsis)?;
        let cap: usize = spans.iter().map(|s| s.text.len()).sum::<usize>().min(512);
        let mut rel_glyphs = Vec::with_capacity(cap);
        self.emit_layout_glyphs(
            d3d_context,
            atlas,
            frame_id,
            &layout,
            Point::new(PhysicalPx(0.0), PhysicalPx(0.0)),
            &mut rel_glyphs,
        )?;
        Self::push_shifted_glyphs(&rel_glyphs, origin, out_glyphs);
        if !atlas.is_overflowed() {
            if self.shaped_run_cache.len() >= MAX_SHAPED_RUN_CACHE_ENTRIES {
                self.shaped_run_cache.clear();
            }
            self.shaped_run_cache.insert(key, rel_glyphs);
        }
        Ok(())
    }

    fn emit_layout_glyphs(
        &mut self,
        d3d_context: &ID3D11DeviceContext,
        atlas: &mut GlyphTextureAtlas,
        frame_id: u64,
        layout: &windows::Win32::Graphics::DirectWrite::IDWriteTextLayout,
        origin: Point<PhysicalPx>,
        out_glyphs: &mut Vec<PositionedGlyph>,
    ) -> Result<(), String> {
        let collected_runs = collect_runs_from_layout(layout, origin)?;
        self.glyph_cache.trim_if_oversized();

        let f4 = self.dwrite_factory4.as_ref();
        let f2 = self.dwrite_factory2.as_ref();
        for run in &collected_runs {
            emit_collected_run(
                f4,
                f2,
                d3d_context,
                atlas,
                frame_id,
                run,
                &mut self.glyph_cache,
                &mut self.raster,
                out_glyphs,
            );
        }
        Ok(())
    }
}
