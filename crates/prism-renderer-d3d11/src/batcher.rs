//! 无状态扁平图元列表与双层 Instanced 合批器（铁律 1 & 铁律 5：常规帧严格 ≤ 4 DrawCall）

use crate::atlas::GlyphTextureAtlas;
use crate::device::{GlyphInstanceGpu, GpuDeviceContext, SdfInstanceGpu};
use crate::fluid_sim::{FluidFieldInput, MetaballFieldSpec};
use crate::glass_backdrop::SceneBackdrop;
use crate::material_registry::MaterialDrawHandle;
use crate::material_slot::MaterialPrimitive;
use crate::offscreen_slot::OffscreenPassSpec;
use crate::theme_transition::ThemeTransitionSpec;
use crate::stage1_contract::{
    compute_fitted_rect_and_uv, sanitize_bitmap_atlas_key, AtlasSamplingMode, ImageFit,
    PositionedGlyph, SvgRasterSpec,
};
use crate::svg_raster::rasterize_svg;
use crate::text_engine::{DirectWriteTextEngine, FontRole, RichTextSpan};
use crate::wic_image::decode_image_bytes_with_fit;
use prism_math::{Color, Corners, LogicalPx, PhysicalPx, Point, Rect, ScaleFactor};
use std::collections::HashSet;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PaintLayer {
    /// 常规主界面层（1 次 SDF DrawCall + 1 次 Glyph/Atlas DrawCall）
    #[default]
    Base,
    /// 浮层与 F12 调试透视镜层（关闭时 0 DrawCall；开启时最多 +2 DrawCall，总计 ≤ 4）
    Overlay,
}

/// 组件级原生 GPU 特效模式（复用 `params.w`，0 额外 DrawCall / 0 额外顶点字节）
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum WidgetFxMode {
    #[default]
    None,
    /// `0.01..=1.0`：液态铬银水银 + 光标诱发 Rosensweig 磁尖刺
    Ferrofluid(f32),
    /// `0.01..=1.0`：沿圆角轮廓持续旋转的多色极光光束 + 光标聚光爆亮
    AuroraBeam(f32),
    /// `0.01..=1.0`：宣纸纸纤维毛边羽化 + 悬停墨韵外晕
    XuanInk(f32),
    /// `0.01..=1.0`：手工篆刻朱砂石印斑驳微肌理 + 刻石自然微缺口边
    XuanSeal(f32),
}

impl WidgetFxMode {
    #[inline]
    pub fn is_active(self) -> bool {
        match self {
            Self::None => false,
            Self::Ferrofluid(s) | Self::AuroraBeam(s) | Self::XuanInk(s) | Self::XuanSeal(s) => {
                s.is_finite() && s > 0.005
            }
        }
    }

    #[inline]
    pub fn modulate_alpha(self, alpha: f32) -> Self {
        let a = if alpha.is_finite() {
            alpha.clamp(0.0, 1.0)
        } else {
            0.0
        };
        if a <= 0.005 {
            return Self::None;
        }
        let scale_s = |s: f32| -> Option<f32> {
            let v = if s.is_finite() { s.clamp(0.0, 1.0) * a } else { 0.0 };
            (v > 0.005).then_some(v.clamp(0.01, 1.0))
        };
        match self {
            Self::None => Self::None,
            Self::Ferrofluid(s) => scale_s(s).map_or(Self::None, Self::Ferrofluid),
            Self::AuroraBeam(s) => scale_s(s).map_or(Self::None, Self::AuroraBeam),
            Self::XuanInk(s) => scale_s(s).map_or(Self::None, Self::XuanInk),
            Self::XuanSeal(s) => scale_s(s).map_or(Self::None, Self::XuanSeal),
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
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
    /// `0.0` 为普通 SDF 矩形，`0.01..=1.0` 开启硬件毛玻璃背景模糊采样
    pub glass_strength: f32,
    /// `0.0..=1.0` 玻璃顶部与边缘方向性高光反光强度
    pub specular_rim: f32,
    /// `0.0..=1.0` 鼠标追光玻璃微反光强度（复用 `glass_params.w`，0 额外 DrawCall）
    pub hover_sheen: f32,
    /// `0.0` 为传统磨砂玻璃，`0.01..=1.0` 开启液态玻璃凸透镜强折射、色散与双极菲涅尔高光环（复用 `params.w`，0 额外字节/DC）
    pub liquid_lens: f32,
    /// 为 `true` 时在矩形区域内求 Smooth-Min 多水滴隐式并集 SDF 与液桥光追（复用 `params.w = 7.0 + liquid`，0 额外字节/DC）
    pub liquid_metaball_stage: bool,
    /// 为 `true` 时在矩形区域内渲染 3D Rosensweig 磁尖刺 + 黑亮液态铬银水银磁流体（复用 `params.w = 9.0 + liquid`，0 额外字节/DC）
    pub ferrofluid_stage: bool,
    /// 组件级纯 GPU 特效模式（磁流体 / 极光绕边光束 / 宣纸纤维墨晕 / 朱砂石印）
    pub widget_fx: WidgetFxMode,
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
pub struct RichTextRunPrimitive {
    pub layer: PaintLayer,
    pub origin: Point<PhysicalPx>,
    pub clip: Rect<PhysicalPx>,
    pub spans: Vec<RichTextSpan>,
    pub base_font_role: FontRole,
    pub logical_font_size: LogicalPx,
    pub base_color: Color,
    pub max_logical_width: Option<LogicalPx>,
    pub ellipsis: bool,
}

/// 位图与 SVG 图集通道数据源：仅在 GPU `GlyphTextureAtlas` 未命中时按需触发解码或解析抗锯齿光栅化。
#[derive(Debug, Clone)]
pub enum BitmapSourceData {
    /// 内存原始 RGBA8 像素缓冲（支持 `StraightRgba` 或 `PremultipliedRgba`）
    RawRgba8 {
        width_px: u32,
        height_px: u32,
        pixels: Arc<[u8]>,
        sampling_mode: AtlasSamplingMode,
    },
    /// 编码图像字节流（PNG / JPEG / WebP / BMP / ICO），Atlas 未命中时经原生 Win32 WIC 解码为 `PremultipliedRgba`
    EncodedBytes {
        bytes: Arc<[u8]>,
        target_size_px: Option<(u32, u32)>,
    },
    /// 内联 SVG 文本，Atlas 未命中时经纯 Rust 解析面积抗锯齿引擎光栅化为 `PremultipliedRgba`
    InlineSvg {
        svg_xml: Arc<str>,
        spec: SvgRasterSpec,
    },
}

#[derive(Debug, Clone)]
pub struct RasterBitmapPrimitive {
    pub layer: PaintLayer,
    pub cache_key: u64,
    pub dst_rect: Rect<PhysicalPx>,
    pub clip: Rect<PhysicalPx>,
    /// 线性空间预乘着色因子（无染色时为 `[opacity, opacity, opacity, opacity]`，主题染色时为预乘线性色）
    pub color_pm: [f32; 4],
    /// 物理像素圆角半径（`0.0` 为直角零开销；大于等于半短边时在着色器内自动钳制为正圆/胶囊）
    pub corner_radius_px: f32,
    /// 图像在目标矩形内的适配填充模式（`Fill` / `Contain` / `Cover`）
    pub fit: ImageFit,
    pub source: BitmapSourceData,
}

#[derive(Debug, Clone, Copy)]
pub struct PunchOutHole {
    pub rect: Rect<PhysicalPx>,
    pub radius: PhysicalPx,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClickPulseSpec {
    pub origin: Point<PhysicalPx>,
    pub progress: f32,
    pub color: Color,
    pub strength: f32,
}

/// 纯无状态渲染输入包：完全不知道按钮、输入框或列表等 UI 概念
#[derive(Debug, Clone, Default)]
pub struct ScenePrimitiveList {
    pub clear_color: Color,
    pub backdrop: Option<SceneBackdrop>,
    pub window_corner_clip_px: f32,
    pub punch_out_hole: Option<PunchOutHole>,
    pub cursor_pos: Option<Point<PhysicalPx>>,
    pub click_pulse: Option<ClickPulseSpec>,
    pub theme_transition: Option<ThemeTransitionSpec>,
    /// 液态玻璃流体动效时间轴（秒）
    pub fluid_time: f32,
    /// 液态玻璃流体波动强度倍率（`0.0` 为静态零扰动，`0.01..=2.0` 启用活体流动）
    pub fluid_intensity: f32,
    /// 可选 GPU 128×128 二维阻尼波动方程 + 冷凝水雾蒸发场输入（`None` 时 0 显存、0 DrawCall）
    pub fluid_field: Option<FluidFieldInput>,
    /// 可选 Smooth-Min 多水滴实时液桥拓扑场（`None` 时 0 额外开销）
    pub metaball_field: Option<MetaballFieldSpec>,
    pub sdf_rects: Vec<SdfRectPrimitive>,
    pub sdf_segments: Vec<SdfSegmentPrimitive>,
    pub texts: Vec<TextRunPrimitive>,
    pub rich_texts: Vec<RichTextRunPrimitive>,
    pub bitmaps: Vec<RasterBitmapPrimitive>,
    /// 可插拔自定义材质卡带图元（为空时 0 额外 DrawCall）
    pub materials: Vec<MaterialPrimitive>,
    /// 通用离屏乒乓 PS（`ps_4_0`）与计算着色器（`cs_5_0`）通道列表（为空时 0 VRAM / 0 DC）
    pub offscreen_passes: Vec<OffscreenPassSpec>,
}

impl ScenePrimitiveList {
    pub fn clear(&mut self) {
        self.backdrop = None;
        self.punch_out_hole = None;
        self.cursor_pos = None;
        self.click_pulse = None;
        self.theme_transition = None;
        self.fluid_time = 0.0;
        self.fluid_intensity = 0.0;
        self.fluid_field = None;
        self.metaball_field = None;
        self.window_corner_clip_px = 0.0;
        self.sdf_rects.clear();
        self.sdf_segments.clear();
        self.texts.clear();
        self.rich_texts.clear();
        self.bitmaps.clear();
        self.materials.clear();
        self.offscreen_passes.clear();
    }
}

#[derive(Debug, Clone, Default)]
pub struct CompiledFrameBatches {
    pub base_sdf_count: usize,
    pub overlay_sdf_count: usize,
    pub overlay_has_liquid_glass: bool,
    pub all_sdf: Vec<SdfInstanceGpu>,

    pub base_glyph_count: usize,
    pub overlay_glyph_count: usize,
    pub all_glyphs: Vec<GlyphInstanceGpu>,
    pub base_materials: Vec<MaterialPrimitive>,
    pub overlay_materials: Vec<MaterialPrimitive>,
    pub(crate) material_handle: Option<MaterialDrawHandle>,
    pub last_text_shape_ms: f32,
    pub dpi_scale: f32,

    glyph_scratch: Vec<PositionedGlyph>,
    failed_bitmap_keys: HashSet<u64>,
}

impl CompiledFrameBatches {
    #[inline]
    pub(crate) fn set_material_handle(&mut self, handle: Option<MaterialDrawHandle>) {
        self.material_handle = handle;
    }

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
        self.base_materials.clear();
        self.overlay_materials.clear();
        self.dpi_scale = scale.0.clamp(0.5, 6.0);

        for m in &scene.materials {
            match m.layer {
                PaintLayer::Base => self.base_materials.push(*m),
                PaintLayer::Overlay => self.overlay_materials.push(*m),
            }
        }

        let grain_strength = scene
            .backdrop
            .as_ref()
            .map(|b| b.grain_strength.clamp(0.0, 1.0))
            .unwrap_or(0.0);

        // 1. Base 层 SDF 实例（矩形 + 胶囊线段合入同一批！）
        for r in scene.sdf_rects.iter().filter(|x| x.layer == PaintLayer::Base) {
            self.all_sdf.push(encode_rect(r, grain_strength));
        }
        for seg in scene.sdf_segments.iter().filter(|x| x.layer == PaintLayer::Base) {
            self.all_sdf.push(encode_segment(seg));
        }
        self.base_sdf_count = self.all_sdf.len();

        // 2. Overlay 层 SDF 实例
        self.overlay_has_liquid_glass = false;
        for r in scene.sdf_rects.iter().filter(|x| x.layer == PaintLayer::Overlay) {
            if r.liquid_lens > 0.001 || r.liquid_metaball_stage {
                self.overlay_has_liquid_glass = true;
            }
            self.all_sdf.push(encode_rect(r, grain_strength));
        }
        for seg in scene.sdf_segments.iter().filter(|x| x.layer == PaintLayer::Overlay) {
            self.all_sdf.push(encode_segment(seg));
        }
        self.overlay_sdf_count = self.all_sdf.len() - self.base_sdf_count;

        // 3 & 4. 原子化构建 Base + Overlay 两层字形与位图图集实例：
        // 若当前帧动态字符串导致图集满载（overflowed），绝不在帧中途踩踏旧 UV，
        // 而是整页清空图集后完整重建当前帧实例缓冲，保证单帧全部实例 100% 指向同一代有效图集纹素！
        let shape_start = std::time::Instant::now();
        self.compile_glyph_layers(scene, scale, frame_id, gpu, atlas, text_engine);
        if atlas.take_overflowed() {
            atlas.clear_all_gpu(&gpu.context);
            self.compile_glyph_layers(scene, scale, frame_id, gpu, atlas, text_engine);
            let _ = atlas.take_overflowed();
        }
        self.last_text_shape_ms = shape_start.elapsed().as_secs_f32() * 1000.0;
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
        self.emit_layer_glyphs(PaintLayer::Base, scene, scale, frame_id, gpu, atlas, text_engine);
        self.base_glyph_count = self.all_glyphs.len();
        self.emit_layer_glyphs(PaintLayer::Overlay, scene, scale, frame_id, gpu, atlas, text_engine);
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
        // 1. 位图 / WIC 原生图像解码 / 轻量解析抗锯齿 SVG 图集通道（统一清除 Bit 63 防碰撞）
        for bmp in scene.bitmaps.iter().filter(|b| b.layer == layer) {
            let safe_key = sanitize_bitmap_atlas_key(bmp.cache_key);
            let sampling_mode = match &bmp.source {
                BitmapSourceData::RawRgba8 { sampling_mode, .. } => *sampling_mode,
                BitmapSourceData::EncodedBytes { .. } | BitmapSourceData::InlineSvg { .. } => {
                    AtlasSamplingMode::PremultipliedRgba
                }
            };

            let entry = if let Some(hit) = atlas.get(safe_key, frame_id) {
                Some(hit)
            } else if self.failed_bitmap_keys.contains(&safe_key) {
                None
            } else {
                match &bmp.source {
                    BitmapSourceData::RawRgba8 {
                        width_px,
                        height_px,
                        pixels,
                        sampling_mode,
                    } => atlas.insert_rgba8(
                        &gpu.context,
                        safe_key,
                        *width_px,
                        *height_px,
                        pixels,
                        sampling_mode.is_color_bitmap(),
                        frame_id,
                    ),
                    BitmapSourceData::EncodedBytes {
                        bytes,
                        target_size_px,
                    } => match decode_image_bytes_with_fit(bytes, *target_size_px, bmp.fit) {
                        Ok(decoded) => atlas.insert_rgba8(
                            &gpu.context,
                            safe_key,
                            decoded.width_px,
                            decoded.height_px,
                            &decoded.premul_rgba8,
                            true,
                            frame_id,
                        ),
                        Err(_) => {
                            if self.failed_bitmap_keys.len() >= 256 {
                                self.failed_bitmap_keys.clear();
                            }
                            self.failed_bitmap_keys.insert(safe_key);
                            None
                        }
                    },
                    BitmapSourceData::InlineSvg { svg_xml, spec } => {
                        match rasterize_svg(svg_xml, spec) {
                            Ok(decoded) => atlas.insert_rgba8(
                                &gpu.context,
                                safe_key,
                                decoded.width_px,
                                decoded.height_px,
                                &decoded.premul_rgba8,
                                true,
                                frame_id,
                            ),
                            Err(_) => {
                                if self.failed_bitmap_keys.len() >= 256 {
                                    self.failed_bitmap_keys.clear();
                                }
                                self.failed_bitmap_keys.insert(safe_key);
                                None
                            }
                        }
                    }
                }
            };

            if let Some(e) = entry {
                let (fitted_dst, fitted_uv) = compute_fitted_rect_and_uv(
                    bmp.dst_rect,
                    e.width_px,
                    e.height_px,
                    e.uv_ltrb,
                    bmp.fit,
                );
                let max_rad = (fitted_dst.width.0 * 0.5).min(fitted_dst.height.0 * 0.5).max(0.0);
                let radius_px = if bmp.corner_radius_px.is_finite() {
                    bmp.corner_radius_px.clamp(0.0, max_rad)
                } else {
                    0.0
                };
                self.all_glyphs.push(GlyphInstanceGpu {
                    dst_ltrb: fitted_dst.to_ltrb_array(),
                    uv_ltrb: fitted_uv,
                    clip_ltrb: bmp.clip.to_ltrb_array(),
                    color_pm: bmp.color_pm,
                    params: [sampling_mode.as_shader_param(), 0.0, radius_px, 0.0],
                });
            }
        }

        // 2. Stage 1 逐字形缓存 + Segoe UI Emoji 彩色字形拆解发射通道
        for t in scene.texts.iter().filter(|x| x.layer == layer) {
            self.glyph_scratch.clear();
            if text_engine
                .shape_and_cache_glyphs_into(
                    &gpu.context,
                    atlas,
                    frame_id,
                    &t.text,
                    t.font_role,
                    t.logical_font_size,
                    scale,
                    t.origin,
                    t.max_logical_width,
                    t.ellipsis,
                    &mut self.glyph_scratch,
                )
                .is_ok()
            {
                push_glyph_scratch(&self.glyph_scratch, t.color, t.clip, &mut self.all_glyphs);
            }
        }

        // 3. 段内富文本（RichTextSpan）复用同一 Glyph Pass，严格 0 额外 DrawCall
        for rt in scene.rich_texts.iter().filter(|x| x.layer == layer) {
            self.glyph_scratch.clear();
            if text_engine
                .shape_and_cache_rich_glyphs_into(
                    &gpu.context,
                    atlas,
                    frame_id,
                    &rt.spans,
                    rt.base_font_role,
                    rt.logical_font_size,
                    rt.base_color,
                    scale,
                    rt.origin,
                    rt.max_logical_width,
                    rt.ellipsis,
                    &mut self.glyph_scratch,
                )
                .is_ok()
            {
                push_glyph_scratch(
                    &self.glyph_scratch,
                    rt.base_color,
                    rt.clip,
                    &mut self.all_glyphs,
                );
            }
        }
    }
}

fn push_glyph_scratch(
    glyphs: &[PositionedGlyph],
    base_color: Color,
    clip: Rect<PhysicalPx>,
    out: &mut Vec<GlyphInstanceGpu>,
) {
    let base_color_pm = base_color.to_premultiplied_linear_array();
    let text_alpha = base_color.a.clamp(0.0, 1.0);
    let clip_ltrb = clip.to_ltrb_array();

    for g in glyphs {
        let color_pm = match g.color_override_pm {
            Some(override_pm) => [
                override_pm[0] * text_alpha,
                override_pm[1] * text_alpha,
                override_pm[2] * text_alpha,
                override_pm[3] * text_alpha,
            ],
            None => match g.sampling_mode {
                AtlasSamplingMode::GrayscaleMask => base_color_pm,
                AtlasSamplingMode::StraightRgba | AtlasSamplingMode::PremultipliedRgba => {
                    [text_alpha, text_alpha, text_alpha, text_alpha]
                }
            },
        };
        out.push(GlyphInstanceGpu {
            dst_ltrb: g.dst_ltrb,
            uv_ltrb: g.uv_ltrb,
            clip_ltrb,
            color_pm,
            params: [g.sampling_mode.as_shader_param(), 0.0, 0.0, 0.0],
        });
    }
}

#[inline]
fn encode_widget_fx_mode(fx: WidgetFxMode, immune: bool) -> Option<f32> {
    let encode = |base: f32, s: f32| -> Option<f32> {
        if !s.is_finite() || s <= 0.005 {
            return None;
        }
        let clamped = s.clamp(0.01, 1.0);
        Some(if immune { base + 2.0 + clamped } else { base + clamped })
    };
    match fx {
        WidgetFxMode::None => None,
        WidgetFxMode::Ferrofluid(s) => encode(11.0, s),
        WidgetFxMode::AuroraBeam(s) => encode(15.0, s),
        WidgetFxMode::XuanInk(s) => encode(19.0, s),
        WidgetFxMode::XuanSeal(s) => encode(23.0, s),
    }
}

fn encode_rect(r: &SdfRectPrimitive, grain_strength: f32) -> SdfInstanceGpu {
    let is_stage = r.liquid_metaball_stage || r.ferrofluid_stage;
    let liquid = if is_stage {
        r.liquid_lens.clamp(0.01, 1.0)
    } else {
        r.liquid_lens.clamp(0.0, 1.0)
    };
    let immune = r.immune_to_punch_hole || r.layer == PaintLayer::Overlay || is_stage;
    let mode = if r.ferrofluid_stage {
        9.0 + liquid
    } else if r.liquid_metaball_stage {
        7.0 + liquid
    } else if let Some(fx_mode) = encode_widget_fx_mode(r.widget_fx, immune) {
        fx_mode
    } else if liquid > 0.001 {
        if immune {
            5.0 + liquid
        } else {
            3.0 + liquid
        }
    } else if immune {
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
        glass_params: [
            r.glass_strength.clamp(0.0, 1.0),
            r.specular_rim.clamp(0.0, 1.0),
            grain_strength,
            r.hover_sheen.clamp(0.0, 1.0),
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
        glass_params: [0.0; 4],
    }
}
