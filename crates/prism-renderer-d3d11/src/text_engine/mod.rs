//! DirectWrite 逐字形排版缓存、`Segoe UI Emoji` 彩色字形拆解、段内富文本、字体回退与离屏光栅门面

mod color_glyph;
mod font_fallback;
mod glyph_cache;
mod layout;
mod raster;
mod types;

#[cfg(test)]
mod tests;

pub use types::{FontRole, RichTextSpan, TextSpanStyle};

use self::color_glyph::emit_collected_run;
use self::font_fallback::resolve_system_fonts;
use self::glyph_cache::{collect_runs_from_layout, GrayscaleGlyphCache};
use self::layout::LayoutCache;
use self::raster::OffscreenRasterizer;
use self::types::compute_text_cache_key;
use crate::atlas::{AtlasEntry, GlyphTextureAtlas, ATLAS_SIZE};
use crate::stage1_contract::PositionedGlyph;
use prism_math::{Color, LogicalPx, PhysicalPx, Point, ScaleFactor, Size};
use windows::core::Interface;
use windows::Win32::Graphics::Direct3D11::ID3D11DeviceContext;
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteFactory2, IDWriteFactory4,
    DWRITE_FACTORY_TYPE_SHARED,
};

pub struct DirectWriteTextEngine {
    dwrite_factory2: Option<IDWriteFactory2>,
    dwrite_factory4: Option<IDWriteFactory4>,
    layout: LayoutCache,
    raster: OffscreenRasterizer,
    glyph_cache: GrayscaleGlyphCache,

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
            ui_latin_family: fonts.ui_latin_family,
            ui_cjk_family: fonts.ui_cjk_family,
            mono_family: fonts.mono_family,
            emoji_family: fonts.emoji_family,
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
            .map(|w| (w.0 * scale.0).round().max(4.0))
            .unwrap_or(65_536.0);

        let layout = self
            .layout
            .build_layout(text, role, phys_font_tenths, max_phys_w, ellipsis)?;
        self.emit_layout_glyphs(d3d_context, atlas, frame_id, &layout, origin, out_glyphs)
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
            .map(|w| (w.0 * scale.0).round().max(4.0))
            .unwrap_or(65_536.0);

        let layout = self
            .layout
            .build_rich_layout(spans, base_role, phys_font_tenths, max_phys_w, ellipsis)?;
        self.emit_layout_glyphs(d3d_context, atlas, frame_id, &layout, origin, out_glyphs)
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
