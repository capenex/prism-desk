//! 原语 5：ImageSvg（内置分辨率无关抗锯齿矢量图标、轻量 SVG 光栅、原生 WIC 图像与动态 RGBA8 图集缓存）

use crate::primitives::Element;
use prism_math::{Color, Corners, LogicalPx, PhysicalPx, Point, Rect, ScaleFactor};
use prism_renderer_d3d11::{
    compute_image_atlas_key, compute_svg_atlas_key, sanitize_bitmap_atlas_key, AtlasSamplingMode,
    BitmapSourceData, PaintLayer, RasterBitmapPrimitive, ScenePrimitiveList, SdfRectPrimitive,
    SdfSegmentPrimitive, SvgRasterSpec,
};
use std::rc::Rc;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VectorIcon {
    PrismMark,
    Sun,
    Moon,
    InspectorEye,
    ExternalWindow,
    PassthroughTarget,
    Bolt,
    Minimize,
    Maximize,
    Close,
}

#[derive(Clone)]
pub enum ImageSource {
    Vector {
        icon: VectorIcon,
        color: Color,
    },
    RgbaBitmap {
        cache_key: u64,
        width_px: u32,
        height_px: u32,
        pixels: Rc<Vec<u8>>,
        opacity: f32,
    },
    /// 内存图像字节流（支持 PNG / JPEG / WebP / BMP / ICO），经渲染桥接层原生 WIC 解码并缓存至 GPU 图集
    EncodedImage {
        bytes: Arc<[u8]>,
        opacity: f32,
    },
    /// 内联轻量 SVG 矢量文档（可选主题色跟随 `tint`），经解析面积抗锯齿引擎光栅化并缓存至 GPU 图集
    InlineSvg {
        svg_xml: Arc<str>,
        tint: Option<Color>,
        opacity: f32,
    },
}

#[derive(Clone)]
pub struct ImageSvg {
    pub width: LogicalPx,
    pub height: LogicalPx,
    pub source: ImageSource,
}

impl ImageSvg {
    pub fn icon(icon: VectorIcon, size_px: f32, color: Color) -> Self {
        Self {
            width: LogicalPx(size_px),
            height: LogicalPx(size_px),
            source: ImageSource::Vector { icon, color },
        }
    }

    pub fn rgba(
        cache_key: u64,
        width_px: u32,
        height_px: u32,
        pixels: Rc<Vec<u8>>,
        display_size_px: f32,
    ) -> Self {
        Self {
            width: LogicalPx(display_size_px),
            height: LogicalPx(display_size_px),
            source: ImageSource::RgbaBitmap {
                cache_key,
                width_px,
                height_px,
                pixels,
                opacity: 1.0,
            },
        }
    }

    /// 创建保留 SVG 原生多色配色的内联矢量图像（按 `snap_to_pixel` 整数物理尺寸光栅化）
    pub fn svg(svg_xml: impl Into<Arc<str>>, size_px: f32) -> Self {
        Self {
            width: LogicalPx(size_px),
            height: LogicalPx(size_px),
            source: ImageSource::InlineSvg {
                svg_xml: svg_xml.into(),
                tint: None,
                opacity: 1.0,
            },
        }
    }

    /// 创建跟随主题色的单色内联 SVG 图标（动画变色期间零重光栅化，直接复用 GPU 图集单纹素条目）
    pub fn svg_tinted(svg_xml: impl Into<Arc<str>>, size_px: f32, tint: Color) -> Self {
        Self {
            width: LogicalPx(size_px),
            height: LogicalPx(size_px),
            source: ImageSource::InlineSvg {
                svg_xml: svg_xml.into(),
                tint: Some(tint),
                opacity: 1.0,
            },
        }
    }

    /// 创建基于内存编码字节（PNG / BMP / JPEG / WebP / ICO）的原生 WIC 图像组件
    pub fn image_bytes(bytes: impl Into<Arc<[u8]>>, width_px: f32, height_px: f32) -> Self {
        Self {
            width: LogicalPx(width_px),
            height: LogicalPx(height_px),
            source: ImageSource::EncodedImage {
                bytes: bytes.into(),
                opacity: 1.0,
            },
        }
    }

    pub fn dimensions(mut self, width_px: f32, height_px: f32) -> Self {
        self.width = LogicalPx(width_px);
        self.height = LogicalPx(height_px);
        self
    }

    pub fn tint(mut self, color: Color) -> Self {
        match &mut self.source {
            ImageSource::InlineSvg { tint, .. } => *tint = Some(color),
            ImageSource::Vector { color: c, .. } => *c = color,
            _ => {}
        }
        self
    }

    pub fn opacity(mut self, alpha: f32) -> Self {
        let clamped = alpha.clamp(0.0, 1.0);
        match &mut self.source {
            ImageSource::RgbaBitmap { opacity, .. }
            | ImageSource::EncodedImage { opacity, .. }
            | ImageSource::InlineSvg { opacity, .. } => {
                *opacity = clamped;
            }
            ImageSource::Vector { color, .. } => {
                *color = color.with_alpha(color.a * clamped);
            }
        }
        self
    }
}

impl From<ImageSvg> for Element {
    fn from(img: ImageSvg) -> Self {
        Element::ImageSvg(img)
    }
}

/// 将矢量图标、内联 SVG 或 WIC 位图发射至无状态图元列表（零额外 DrawCall，完全汇入主 SDF / Atlas 批次！）
pub fn emit_image_svg(
    img: &ImageSvg,
    logical_rect: Rect<LogicalPx>,
    clip_phys: Rect<PhysicalPx>,
    scale: ScaleFactor,
    scene: &mut ScenePrimitiveList,
) {
    emit_image_svg_on_layer(img, PaintLayer::Base, logical_rect, clip_phys, scale, scene);
}

/// 按指定渲染层（`Base` 或 `Overlay`）发射矢量图标、内联 SVG 或 WIC 位图。
pub fn emit_image_svg_on_layer(
    img: &ImageSvg,
    layer: PaintLayer,
    logical_rect: Rect<LogicalPx>,
    clip_phys: Rect<PhysicalPx>,
    scale: ScaleFactor,
    scene: &mut ScenePrimitiveList,
) {
    let phys_rect = logical_rect.snap_to_pixel(scale);
    if phys_rect.width.0 < 1.0 || phys_rect.height.0 < 1.0 {
        return;
    }
    let target_w = (phys_rect.width.0.round() as u32).max(1);
    let target_h = (phys_rect.height.0.round() as u32).max(1);

    match &img.source {
        ImageSource::RgbaBitmap {
            cache_key,
            width_px,
            height_px,
            pixels,
            opacity,
        } => {
            let op = opacity.clamp(0.0, 1.0);
            if op <= 0.001 {
                return;
            }
            scene.bitmaps.push(RasterBitmapPrimitive {
                layer,
                cache_key: sanitize_bitmap_atlas_key(*cache_key),
                dst_rect: phys_rect,
                clip: clip_phys,
                color_pm: [op, op, op, op],
                source: BitmapSourceData::RawRgba8 {
                    width_px: *width_px,
                    height_px: *height_px,
                    pixels: Arc::from(pixels.as_slice()),
                    sampling_mode: AtlasSamplingMode::StraightRgba,
                },
            });
        }
        ImageSource::EncodedImage { bytes, opacity } => {
            let op = opacity.clamp(0.0, 1.0);
            if op <= 0.001 || bytes.is_empty() {
                return;
            }
            let target_sz = Some((target_w, target_h));
            let key = compute_image_atlas_key(bytes, target_sz);
            scene.bitmaps.push(RasterBitmapPrimitive {
                layer,
                cache_key: key,
                dst_rect: phys_rect,
                clip: clip_phys,
                color_pm: [op, op, op, op],
                source: BitmapSourceData::EncodedBytes {
                    bytes: bytes.clone(),
                    target_size_px: target_sz,
                },
            });
        }
        ImageSource::InlineSvg {
            svg_xml,
            tint,
            opacity,
        } => {
            let op = opacity.clamp(0.0, 1.0);
            if op <= 0.001 || svg_xml.is_empty() {
                return;
            }
            let (spec, color_pm) = match tint {
                Some(t_col) => {
                    let effective = t_col.with_alpha((t_col.a * op).clamp(0.0, 1.0));
                    if effective.a <= 0.001 {
                        return;
                    }
                    (
                        SvgRasterSpec {
                            target_width_px: target_w,
                            target_height_px: target_h,
                            tint_rgba: Some([255, 255, 255, 255]),
                        },
                        effective.to_premultiplied_linear_array(),
                    )
                }
                None => (
                    SvgRasterSpec {
                        target_width_px: target_w,
                        target_height_px: target_h,
                        tint_rgba: None,
                    },
                    [op, op, op, op],
                ),
            };
            let key = compute_svg_atlas_key(svg_xml, &spec);
            scene.bitmaps.push(RasterBitmapPrimitive {
                layer,
                cache_key: key,
                dst_rect: phys_rect,
                clip: clip_phys,
                color_pm,
                source: BitmapSourceData::InlineSvg {
                    svg_xml: svg_xml.clone(),
                    spec,
                },
            });
        }
        ImageSource::Vector { icon, color } => {
            emit_vector_icon(*icon, *color, layer, phys_rect, clip_phys, scale, scene);
        }
    }
}

fn emit_vector_icon(
    icon: VectorIcon,
    color: Color,
    layer: PaintLayer,
    r: Rect<PhysicalPx>,
    clip: Rect<PhysicalPx>,
    scale: ScaleFactor,
    scene: &mut ScenePrimitiveList,
) {
    let cx = r.x.0 + r.width.0 * 0.5;
    let cy = r.y.0 + r.height.0 * 0.5;
    let s = r.width.0.min(r.height.0);
    let stroke_half = PhysicalPx((0.75 * scale.0).max(0.75));
    let stroke_1px = PhysicalPx::snap_stroke_width(LogicalPx(1.35), scale);
    let immune = layer == PaintLayer::Overlay;

    let mut seg = |x0: f32, y0: f32, x1: f32, y1: f32| {
        scene.sdf_segments.push(SdfSegmentPrimitive {
            layer,
            p0: Point::new(PhysicalPx(x0), PhysicalPx(y0)),
            p1: Point::new(PhysicalPx(x1), PhysicalPx(y1)),
            half_thickness: stroke_half,
            clip,
            color_start: color,
            color_end: color,
        });
    };

    match icon {
        VectorIcon::PrismMark => {
            // 棱镜三角几何徽标 + 折射光束
            let top = (cx, cy - s * 0.38);
            let bl = (cx - s * 0.38, cy + s * 0.34);
            let br = (cx + s * 0.38, cy + s * 0.34);
            seg(top.0, top.1, bl.0, bl.1);
            seg(bl.0, bl.1, br.0, br.1);
            seg(br.0, br.1, top.0, top.1);
            seg(cx, top.1 + s * 0.14, cx + s * 0.24, cy + s * 0.18);
        }
        VectorIcon::Sun => {
            let rad = (s * 0.22).round();
            scene.sdf_rects.push(SdfRectPrimitive {
                layer,
                rect: Rect::<PhysicalPx>::from_xywh(cx - rad, cy - rad, rad * 2.0, rad * 2.0),
                clip,
                radii: Corners {
                    top_left: PhysicalPx(rad),
                    top_right: PhysicalPx(rad),
                    bottom_right: PhysicalPx(rad),
                    bottom_left: PhysicalPx(rad),
                },
                fill_top: Color::TRANSPARENT,
                fill_bottom: Color::TRANSPARENT,
                border_color: color,
                border_width: stroke_1px,
                shadow_color: Color::TRANSPARENT,
                shadow_blur: PhysicalPx::ZERO,
                shadow_offset_y: PhysicalPx::ZERO,
                immune_to_punch_hole: immune,
            });
            for i in 0..8 {
                let ang = (i as f32) * core::f32::consts::FRAC_PI_4;
                let r0 = s * 0.31;
                let r1 = s * 0.44;
                seg(
                    cx + ang.cos() * r0,
                    cy + ang.sin() * r0,
                    cx + ang.cos() * r1,
                    cy + ang.sin() * r1,
                );
            }
        }
        VectorIcon::Moon => {
            let r0 = s * 0.34;
            seg(cx - r0 * 0.2, cy - r0, cx - r0 * 0.85, cy - r0 * 0.2);
            seg(cx - r0 * 0.85, cy - r0 * 0.2, cx - r0 * 0.65, cy + r0 * 0.65);
            seg(cx - r0 * 0.65, cy + r0 * 0.65, cx + r0 * 0.25, cy + r0 * 0.9);
            seg(cx + r0 * 0.25, cy + r0 * 0.9, cx + r0 * 0.85, cy + r0 * 0.35);
            seg(cx - r0 * 0.2, cy - r0, cx - r0 * 0.15, cy + r0 * 0.25);
            seg(cx - r0 * 0.15, cy + r0 * 0.25, cx + r0 * 0.85, cy + r0 * 0.35);
        }
        VectorIcon::InspectorEye => {
            let w = (s * 0.78).round();
            let h = (s * 0.56).round();
            scene.sdf_rects.push(SdfRectPrimitive {
                layer,
                rect: Rect::<PhysicalPx>::from_xywh((cx - w * 0.5).round(), (cy - h * 0.5).round(), w, h),
                clip,
                radii: Corners {
                    top_left: PhysicalPx((3.0 * scale.0).round()),
                    top_right: PhysicalPx((3.0 * scale.0).round()),
                    bottom_right: PhysicalPx((3.0 * scale.0).round()),
                    bottom_left: PhysicalPx((3.0 * scale.0).round()),
                },
                fill_top: Color::TRANSPARENT,
                fill_bottom: Color::TRANSPARENT,
                border_color: color,
                border_width: stroke_1px,
                shadow_color: Color::TRANSPARENT,
                shadow_blur: PhysicalPx::ZERO,
                shadow_offset_y: PhysicalPx::ZERO,
                immune_to_punch_hole: immune,
            });
            seg(cx, cy - h * 0.5, cx, cy + h * 0.5);
            seg(cx - w * 0.5, cy, cx + w * 0.5, cy);
        }
        VectorIcon::ExternalWindow => {
            let b = s * 0.34;
            seg(cx - b, cy - b * 0.5, cx - b, cy + b);
            seg(cx - b, cy + b, cx + b * 0.6, cy + b);
            seg(cx + b * 0.6, cy + b, cx + b * 0.6, cy + b * 0.15);
            // 右上弹出箭头
            seg(cx - b * 0.1, cy + b * 0.1, cx + b, cy - b);
            seg(cx + b * 0.25, cy - b, cx + b, cy - b);
            seg(cx + b, cy - b, cx + b, cy - b * 0.25);
        }
        VectorIcon::PassthroughTarget => {
            let rad = (s * 0.34).round();
            scene.sdf_rects.push(SdfRectPrimitive {
                layer,
                rect: Rect::<PhysicalPx>::from_xywh(cx - rad, cy - rad, rad * 2.0, rad * 2.0),
                clip,
                radii: Corners {
                    top_left: PhysicalPx(rad),
                    top_right: PhysicalPx(rad),
                    bottom_right: PhysicalPx(rad),
                    bottom_left: PhysicalPx(rad),
                },
                fill_top: Color::TRANSPARENT,
                fill_bottom: Color::TRANSPARENT,
                border_color: color,
                border_width: stroke_1px,
                shadow_color: Color::TRANSPARENT,
                shadow_blur: PhysicalPx::ZERO,
                shadow_offset_y: PhysicalPx::ZERO,
                immune_to_punch_hole: true,
            });
            seg(cx - s * 0.46, cy, cx - s * 0.16, cy);
            seg(cx + s * 0.16, cy, cx + s * 0.46, cy);
            seg(cx, cy - s * 0.46, cx, cy - s * 0.16);
            seg(cx, cy + s * 0.16, cx, cy + s * 0.46);
        }
        VectorIcon::Bolt => {
            seg(cx + s * 0.08, cy - s * 0.40, cx - s * 0.22, cy + s * 0.04);
            seg(cx - s * 0.22, cy + s * 0.04, cx + s * 0.06, cy + s * 0.04);
            seg(cx + s * 0.06, cy + s * 0.04, cx - s * 0.08, cy + s * 0.40);
        }
        VectorIcon::Minimize => {
            let y = cy.round();
            seg((cx - s * 0.32).round(), y, (cx + s * 0.32).round(), y);
        }
        VectorIcon::Maximize => {
            let half = (s * 0.29).round();
            scene.sdf_rects.push(SdfRectPrimitive {
                layer,
                rect: Rect::<PhysicalPx>::from_xywh(
                    (cx - half).round(),
                    (cy - half).round(),
                    half * 2.0,
                    half * 2.0,
                ),
                clip,
                radii: Corners {
                    top_left: PhysicalPx((1.5 * scale.0).round()),
                    top_right: PhysicalPx((1.5 * scale.0).round()),
                    bottom_right: PhysicalPx((1.5 * scale.0).round()),
                    bottom_left: PhysicalPx((1.5 * scale.0).round()),
                },
                fill_top: Color::TRANSPARENT,
                fill_bottom: Color::TRANSPARENT,
                border_color: color,
                border_width: PhysicalPx::snap_stroke_width(LogicalPx(1.2), scale),
                shadow_color: Color::TRANSPARENT,
                shadow_blur: PhysicalPx::ZERO,
                shadow_offset_y: PhysicalPx::ZERO,
                immune_to_punch_hole: immune,
            });
        }
        VectorIcon::Close => {
            let d = s * 0.28;
            seg(cx - d, cy - d, cx + d, cy + d);
            seg(cx + d, cy - d, cx - d, cy + d);
        }
    }
}
