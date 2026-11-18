//! 原语 5：ImageSvg（内置分辨率无关抗锯齿矢量图标与动态 RGBA8 位图图集缓存）

use crate::primitives::Element;
use prism_math::{Color, Corners, LogicalPx, PhysicalPx, Point, Rect, ScaleFactor};
use prism_renderer_d3d11::{
    PaintLayer, RasterBitmapPrimitive, ScenePrimitiveList, SdfRectPrimitive, SdfSegmentPrimitive,
};
use std::rc::Rc;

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
    Vector { icon: VectorIcon, color: Color },
    RgbaBitmap {
        cache_key: u64,
        width_px: u32,
        height_px: u32,
        pixels: Rc<Vec<u8>>,
        opacity: f32,
    },
}

#[derive(Clone)]
pub struct ImageSvg {
    pub size: LogicalPx,
    pub source: ImageSource,
}

impl ImageSvg {
    pub fn icon(icon: VectorIcon, size_px: f32, color: Color) -> Self {
        Self {
            size: LogicalPx(size_px),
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
            size: LogicalPx(display_size_px),
            source: ImageSource::RgbaBitmap {
                cache_key,
                width_px,
                height_px,
                pixels,
                opacity: 1.0,
            },
        }
    }
}

impl From<ImageSvg> for Element {
    fn from(img: ImageSvg) -> Self {
        Element::ImageSvg(img)
    }
}

/// 将矢量图标或位图渲染至无状态图元列表（零额外 DrawCall，完全汇入主 SDF / Atlas 批次！）
pub fn emit_image_svg(
    img: &ImageSvg,
    logical_rect: Rect<LogicalPx>,
    clip_phys: Rect<PhysicalPx>,
    scale: ScaleFactor,
    scene: &mut ScenePrimitiveList,
) {
    let phys_rect = logical_rect.snap_to_pixel(scale);
    match &img.source {
        ImageSource::RgbaBitmap {
            cache_key,
            width_px,
            height_px,
            pixels,
            opacity,
        } => {
            scene.bitmaps.push(RasterBitmapPrimitive {
                layer: PaintLayer::Base,
                cache_key: *cache_key,
                dst_rect: phys_rect,
                clip: clip_phys,
                width_px: *width_px,
                height_px: *height_px,
                rgba8_pixels: (**pixels).clone(),
                opacity: *opacity,
            });
        }
        ImageSource::Vector { icon, color } => {
            emit_vector_icon(*icon, *color, phys_rect, clip_phys, scale, scene);
        }
    }
}

fn emit_vector_icon(
    icon: VectorIcon,
    color: Color,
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

    let mut seg = |x0: f32, y0: f32, x1: f32, y1: f32| {
        scene.sdf_segments.push(SdfSegmentPrimitive {
            layer: PaintLayer::Base,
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
                layer: PaintLayer::Base,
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
                immune_to_punch_hole: false,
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
                layer: PaintLayer::Base,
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
                immune_to_punch_hole: false,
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
                layer: PaintLayer::Base,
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
                layer: PaintLayer::Base,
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
                immune_to_punch_hole: false,
            });
        }
        VectorIcon::Close => {
            let d = s * 0.28;
            seg(cx - d, cy - d, cx + d, cy + d);
            seg(cx + d, cy - d, cx - d, cy + d);
        }
    }
}
