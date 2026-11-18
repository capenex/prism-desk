//! 无状态扁平图元列表与双层 Instanced 合批器（铁律 1 & 铁律 5：常规帧严格 ≤ 4 DrawCall）

use crate::atlas::GlyphTextureAtlas;
use crate::device::{GlyphInstanceGpu, GpuDeviceContext, SdfInstanceGpu};
use crate::text_engine::{DirectWriteTextEngine, FontRole};
use prism_math::{Color, Corners, LogicalPx, PhysicalPx, Point, Rect, ScaleFactor};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaintLayer {
    /// 常规主界面层（1 次 SDF DrawCall + 1 次 Glyph/Atlas DrawCall）
    Base,
    /// 浮层与 F12 调试透视镜层（关闭时 0 DrawCall；开启时最多 +2 DrawCall，总计 ≤ 4）
    Overlay,
}

#[derive(Debug, Clone, Copy)]
pub struct SdfRectPrimitive {
    pub layer: PaintLayer,
    pub rect: Rect<PhysicalPx>,
    pub clip: Rect<PhysicalPx>,
    pub radii: Corners<PhysicalPx>,
    pub fill_top: Color,
    pub fill_bottom: Color,
    pub border_color: Color,
    pub border_width: PhysicalPx,
    pub shadow_color: Color,
    pub shadow_blur: PhysicalPx,
    pub shadow_offset_y: PhysicalPx,
    pub immune_to_punch_hole: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct SdfSegmentPrimitive {
    pub layer: PaintLayer,
    pub p0: Point<PhysicalPx>,
    pub p1: Point<PhysicalPx>,
    pub half_thickness: PhysicalPx,
    pub clip: Rect<PhysicalPx>,
    pub color_start: Color,
    pub color_end: Color,
}

#[derive(Debug, Clone)]
pub struct TextRunPrimitive {
    pub layer: PaintLayer,
    pub origin: Point<PhysicalPx>,
    pub clip: Rect<PhysicalPx>,
    pub text: String,
    pub font_role: FontRole,
    pub logical_font_size: LogicalPx,
    pub color: Color,
    pub max_logical_width: Option<LogicalPx>,
    pub ellipsis: bool,
}

#[derive(Debug, Clone)]
pub struct RasterBitmapPrimitive {
    pub layer: PaintLayer,
    pub cache_key: u64,
    pub dst_rect: Rect<PhysicalPx>,
    pub clip: Rect<PhysicalPx>,
    pub width_px: u32,
    pub height_px: u32,
    pub rgba8_pixels: Vec<u8>,
    pub opacity: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct PunchOutHole {
    pub rect: Rect<PhysicalPx>,
    pub radius: PhysicalPx,
}

/// 纯无状态渲染输入包：完全不知道按钮、输入框或列表等 UI 概念
#[derive(Debug, Clone, Default)]
pub struct ScenePrimitiveList {
    pub clear_color: Color,
    pub window_corner_clip_px: f32,
    pub punch_out_hole: Option<PunchOutHole>,
    pub sdf_rects: Vec<SdfRectPrimitive>,
    pub sdf_segments: Vec<SdfSegmentPrimitive>,
    pub texts: Vec<TextRunPrimitive>,
    pub bitmaps: Vec<RasterBitmapPrimitive>,
}

impl ScenePrimitiveList {
    pub fn clear(&mut self) {
        self.punch_out_hole = None;
        self.window_corner_clip_px = 0.0;
        self.sdf_rects.clear();
        self.sdf_segments.clear();
        self.texts.clear();
        self.bitmaps.clear();
    }
}

#[derive(Debug, Clone, Default)]
pub struct CompiledFrameBatches {
    pub base_sdf_count: usize,
    pub overlay_sdf_count: usize,
    pub all_sdf: Vec<SdfInstanceGpu>,

    pub base_glyph_count: usize,
    pub overlay_glyph_count: usize,
    pub all_glyphs: Vec<GlyphInstanceGpu>,
}

impl CompiledFrameBatches {
    pub fn compile(
        &mut self,
        scene: &ScenePrimitiveList,
        scale: ScaleFactor,
        frame_id: u64,
        gpu: &GpuDeviceContext,
        atlas: &mut GlyphTextureAtlas,
        text_engine: &mut DirectWriteTextEngine,
    ) {
        self.all_sdf.clear();
        self.all_glyphs.clear();

        // 1. Base 层 SDF 实例（矩形 + 胶囊线段合入同一批！）
        for r in scene.sdf_rects.iter().filter(|x| x.layer == PaintLayer::Base) {
            self.all_sdf.push(encode_rect(r));
        }
        for seg in scene
            .sdf_segments
            .iter()
            .filter(|x| x.layer == PaintLayer::Base)
        {
            self.all_sdf.push(encode_segment(seg));
        }
        self.base_sdf_count = self.all_sdf.len();

        // 2. Overlay 层 SDF 实例
        for r in scene
            .sdf_rects
            .iter()
            .filter(|x| x.layer == PaintLayer::Overlay)
        {
            self.all_sdf.push(encode_rect(r));
        }
        for seg in scene
            .sdf_segments
            .iter()
            .filter(|x| x.layer == PaintLayer::Overlay)
        {
            self.all_sdf.push(encode_segment(seg));
        }
        self.overlay_sdf_count = self.all_sdf.len() - self.base_sdf_count;

        // 3 & 4. 原子化构建 Base + Overlay 两层字形与位图图集实例：
        // 若当前帧动态字符串导致图集满载（overflowed），绝不在帧中途踩踏旧 UV，
        // 而是整页清空图集后完整重建当前帧实例缓冲，保证单帧全部实例 100% 指向同一代有效图集纹素！
        self.compile_glyph_layers(scene, scale, frame_id, gpu, atlas, text_engine);
        if atlas.take_overflowed() {
            atlas.clear_all_gpu(&gpu.context);
            self.compile_glyph_layers(scene, scale, frame_id, gpu, atlas, text_engine);
            let _ = atlas.take_overflowed();
        }
    }

    fn compile_glyph_layers(
        &mut self,
        scene: &ScenePrimitiveList,
        scale: ScaleFactor,
        frame_id: u64,
        gpu: &GpuDeviceContext,
        atlas: &mut GlyphTextureAtlas,
        text_engine: &mut DirectWriteTextEngine,
    ) {
        self.all_glyphs.clear();
        self.emit_layer_glyphs(
            PaintLayer::Base,
            scene,
            scale,
            frame_id,
            gpu,
            atlas,
            text_engine,
        );
        self.base_glyph_count = self.all_glyphs.len();

        self.emit_layer_glyphs(
            PaintLayer::Overlay,
            scene,
            scale,
            frame_id,
            gpu,
            atlas,
            text_engine,
        );
        self.overlay_glyph_count = self.all_glyphs.len() - self.base_glyph_count;
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_layer_glyphs(
        &mut self,
        layer: PaintLayer,
        scene: &ScenePrimitiveList,
        scale: ScaleFactor,
        frame_id: u64,
        gpu: &GpuDeviceContext,
        atlas: &mut GlyphTextureAtlas,
        text_engine: &mut DirectWriteTextEngine,
    ) {
        for bmp in scene.bitmaps.iter().filter(|b| b.layer == layer) {
            let entry = atlas.get(bmp.cache_key, frame_id).or_else(|| {
                atlas.insert_rgba8(
                    &gpu.context,
                    bmp.cache_key,
                    bmp.width_px,
                    bmp.height_px,
                    &bmp.rgba8_pixels,
                    true,
                    frame_id,
                )
            });
            if let Some(e) = entry {
                self.all_glyphs.push(GlyphInstanceGpu {
                    dst_ltrb: bmp.dst_rect.to_ltrb_array(),
                    uv_ltrb: e.uv_ltrb,
                    clip_ltrb: bmp.clip.to_ltrb_array(),
                    color_pm: [bmp.opacity, bmp.opacity, bmp.opacity, bmp.opacity],
                    params: [1.0, 0.0, 0.0, 0.0],
                });
            }
        }

        for t in scene.texts.iter().filter(|x| x.layer == layer) {
            if let Some(entry) = text_engine.rasterize_or_get(
                &gpu.context,
                atlas,
                frame_id,
                &t.text,
                t.font_role,
                t.logical_font_size,
                scale,
                t.max_logical_width,
                t.ellipsis,
            ) {
                // 物理整数像素网格对齐（抵消 1px 光栅内边距）
                let x0 = (t.origin.x.0 - 1.0).round();
                let y0 = (t.origin.y.0 - 1.0).round();
                let x1 = x0 + (entry.width_px as f32);
                let y1 = y0 + (entry.height_px as f32);
                self.all_glyphs.push(GlyphInstanceGpu {
                    dst_ltrb: [x0, y0, x1, y1],
                    uv_ltrb: entry.uv_ltrb,
                    clip_ltrb: t.clip.to_ltrb_array(),
                    color_pm: t.color.to_premultiplied_linear_array(),
                    params: [0.0, 0.0, 0.0, 0.0],
                });
            }
        }
    }
}

fn encode_rect(r: &SdfRectPrimitive) -> SdfInstanceGpu {
    let mode = if r.immune_to_punch_hole || r.layer == PaintLayer::Overlay {
        2.0
    } else {
        0.0
    };
    SdfInstanceGpu {
        rect_ltrb: r.rect.to_ltrb_array(),
        clip_ltrb: r.clip.to_ltrb_array(),
        radii: r.radii.to_array(),
        fill_top: r.fill_top.to_premultiplied_linear_array(),
        fill_bottom: r.fill_bottom.to_premultiplied_linear_array(),
        border_color: r.border_color.to_premultiplied_linear_array(),
        shadow_color: r.shadow_color.to_premultiplied_linear_array(),
        params: [
            r.border_width.0,
            r.shadow_blur.0,
            r.shadow_offset_y.0,
            mode,
        ],
    }
}

fn encode_segment(s: &SdfSegmentPrimitive) -> SdfInstanceGpu {
    SdfInstanceGpu {
        rect_ltrb: [s.p0.x.0, s.p0.y.0, s.p1.x.0, s.p1.y.0],
        clip_ltrb: s.clip.to_ltrb_array(),
        radii: [s.half_thickness.0.max(0.6), 0.0, 0.0, 0.0],
        fill_top: s.color_start.to_premultiplied_linear_array(),
        fill_bottom: s.color_end.to_premultiplied_linear_array(),
        border_color: [0.0; 4],
        shadow_color: [0.0; 4],
        params: [0.0, 0.0, 0.0, 1.0],
    }
}
