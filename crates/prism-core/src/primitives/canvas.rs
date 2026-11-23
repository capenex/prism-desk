//! 原语 6：ShaderCanvas（暴露底层 GPU SDF 线段/图元直绘回调，专供 144Hz 实时阻尼波形与频谱仪）

use crate::primitives::div::MaterialAttachment;
use crate::primitives::Element;
use prism_math::{Color, Corners, LogicalPx, PhysicalPx, Point, Rect, ScaleFactor};
use prism_renderer_d3d11::{
    FontRole, MaterialPrimitive, PaintLayer, ScenePrimitiveList, SdfRectPrimitive,
    SdfSegmentPrimitive, TextRunPrimitive,
};
use std::rc::Rc;

pub struct CanvasPainter<'a> {
    pub bounds_logical: Rect<LogicalPx>,
    pub bounds_physical: Rect<PhysicalPx>,
    pub clip_physical: Rect<PhysicalPx>,
    pub scale: ScaleFactor,
    layer: PaintLayer,
    opacity: f32,
    scene: &'a mut ScenePrimitiveList,
}

impl<'a> CanvasPainter<'a> {
    #[allow(dead_code)]
    pub(crate) fn new(
        bounds_logical: Rect<LogicalPx>,
        clip_physical: Rect<PhysicalPx>,
        scale: ScaleFactor,
        scene: &'a mut ScenePrimitiveList,
    ) -> Self {
        Self::new_on_layer_with_opacity(
            PaintLayer::Base,
            bounds_logical,
            clip_physical,
            scale,
            1.0,
            scene,
        )
    }

    #[allow(dead_code)]
    pub(crate) fn new_on_layer(
        layer: PaintLayer,
        bounds_logical: Rect<LogicalPx>,
        clip_physical: Rect<PhysicalPx>,
        scale: ScaleFactor,
        scene: &'a mut ScenePrimitiveList,
    ) -> Self {
        Self::new_on_layer_with_opacity(layer, bounds_logical, clip_physical, scale, 1.0, scene)
    }

    pub(crate) fn new_on_layer_with_opacity(
        layer: PaintLayer,
        bounds_logical: Rect<LogicalPx>,
        clip_physical: Rect<PhysicalPx>,
        scale: ScaleFactor,
        opacity: f32,
        scene: &'a mut ScenePrimitiveList,
    ) -> Self {
        let bounds_physical = bounds_logical.snap_to_pixel(scale);
        let merged_clip = bounds_physical.intersect(clip_physical);
        Self {
            bounds_logical,
            bounds_physical,
            clip_physical: merged_clip,
            scale,
            layer,
            opacity: opacity.clamp(0.0, 1.0),
            scene,
        }
    }

    #[inline]
    pub fn opacity(&self) -> f32 {
        self.opacity
    }

    #[inline]
    fn modulate(&self, c: Color) -> Color {
        if (self.opacity - 1.0).abs() <= 1e-6 {
            c
        } else {
            c.with_alpha((c.a * self.opacity).clamp(0.0, 1.0))
        }
    }

    /// 在画布局部逻辑坐标系内绘制抗锯齿线段（自动转换物理像素并并入主 SDF DrawCall）
    pub fn draw_line(
        &mut self,
        p0_local: Point<LogicalPx>,
        p1_local: Point<LogicalPx>,
        thickness_logical: f32,
        color: Color,
    ) {
        self.draw_gradient_line(p0_local, p1_local, thickness_logical, color, color);
    }

    pub fn draw_gradient_line(
        &mut self,
        p0_local: Point<LogicalPx>,
        p1_local: Point<LogicalPx>,
        thickness_logical: f32,
        c0: Color,
        c1: Color,
    ) {
        let x0 = (self.bounds_logical.x.0 + p0_local.x.0) * self.scale.0;
        let y0 = (self.bounds_logical.y.0 + p0_local.y.0) * self.scale.0;
        let x1 = (self.bounds_logical.x.0 + p1_local.x.0) * self.scale.0;
        let y1 = (self.bounds_logical.y.0 + p1_local.y.0) * self.scale.0;
        let half_t = ((thickness_logical * 0.5) * self.scale.0).max(0.6);

        self.scene.sdf_segments.push(SdfSegmentPrimitive {
            layer: self.layer,
            p0: Point::new(PhysicalPx(x0), PhysicalPx(y0)),
            p1: Point::new(PhysicalPx(x1), PhysicalPx(y1)),
            half_thickness: PhysicalPx(half_t),
            clip: self.clip_physical,
            color_start: self.modulate(c0),
            color_end: self.modulate(c1),
        });
    }

    /// 在画布局部逻辑坐标系内绘制圆角矩形/频谱柱/采样点
    pub fn fill_rounded_rect(
        &mut self,
        local_rect: Rect<LogicalPx>,
        radius_logical: f32,
        fill_top: Color,
        fill_bottom: Color,
    ) {
        let abs_logical = Rect::<LogicalPx>::from_xywh(
            self.bounds_logical.x.0 + local_rect.x.0,
            self.bounds_logical.y.0 + local_rect.y.0,
            local_rect.width.0,
            local_rect.height.0,
        );
        let phys = abs_logical.snap_to_pixel(self.scale);
        let radii = Corners::all_px(radius_logical).to_physical_clamped(self.scale, phys);
        self.scene.sdf_rects.push(SdfRectPrimitive {
            layer: self.layer,
            rect: phys,
            clip: self.clip_physical,
            radii,
            fill_top: self.modulate(fill_top),
            fill_bottom: self.modulate(fill_bottom),
            immune_to_punch_hole: self.layer == PaintLayer::Overlay,
            ..Default::default()
        });
    }

    /// 在画布局部逻辑坐标上绘制等宽刻度/指标标签
    pub fn draw_mono_label(
        &mut self,
        local_pos: Point<LogicalPx>,
        text: impl Into<String>,
        font_size_px: f32,
        color: Color,
    ) {
        let abs_pt = Point::new(
            self.bounds_logical.x + local_pos.x,
            self.bounds_logical.y + local_pos.y,
        )
        .snap_to_pixel(self.scale);
        let max_w = (self.bounds_logical.width.0 - local_pos.x.0 - 10.0).max(8.0);
        self.scene.texts.push(TextRunPrimitive {
            layer: self.layer,
            origin: abs_pt,
            clip: self.clip_physical,
            text: text.into(),
            font_role: FontRole::Mono,
            logical_font_size: LogicalPx(font_size_px),
            color: self.modulate(color),
            max_logical_width: Some(LogicalPx(max_w)),
            ellipsis: true,
        });
    }

    /// 在画布局部逻辑坐标上绘制可插拔自定义材质卡带
    pub fn draw_material(
        &mut self,
        local_rect: Rect<LogicalPx>,
        radii: Corners<LogicalPx>,
        attachment: MaterialAttachment,
    ) {
        let abs_logical = Rect::<LogicalPx>::from_xywh(
            self.bounds_logical.x.0 + local_rect.x.0,
            self.bounds_logical.y.0 + local_rect.y.0,
            local_rect.width.0,
            local_rect.height.0,
        );
        let phys_rect = abs_logical.snap_to_pixel(self.scale);
        let radii_phys = radii.to_physical_clamped(self.scale, phys_rect);
        let pad_phys = LogicalPx(attachment.padding_logical.max(0.0))
            .to_physical(self.scale)
            .0;
        self.scene.materials.push(MaterialPrimitive {
            layer: self.layer,
            rect: phys_rect.to_ltrb_array(),
            clip: self.clip_physical.to_ltrb_array(),
            radii: radii_phys.to_array(),
            material_id: attachment.id,
            uniforms: attachment.uniforms,
            opacity: self.opacity,
            needs_live_backdrop: attachment.needs_live_backdrop,
            padding_px: pad_phys,
            offscreen_t3: attachment.offscreen_t3,
            offscreen_t4: attachment.offscreen_t4,
        });
    }
}

#[derive(Clone)]
pub struct ShaderCanvas {
    pub height: Option<LogicalPx>,
    pub flex_grow: f32,
    pub bg: Color,
    pub border_color: Color,
    pub radius: LogicalPx,
    pub material: Option<MaterialAttachment>,
    pub draw_fn: Rc<dyn Fn(&mut CanvasPainter<'_>)>,
}

impl ShaderCanvas {
    pub fn new<F>(draw_fn: F) -> Self
    where
        F: Fn(&mut CanvasPainter<'_>) + 'static,
    {
        Self {
            height: Some(LogicalPx(180.0)),
            flex_grow: 0.0,
            bg: Color::TRANSPARENT,
            border_color: Color::TRANSPARENT,
            radius: LogicalPx(10.0),
            material: None,
            draw_fn: Rc::new(draw_fn),
        }
    }

    pub fn height(mut self, px: f32) -> Self {
        self.height = Some(LogicalPx(px));
        self
    }

    pub fn flex_grow(mut self, g: f32) -> Self {
        self.flex_grow = g;
        self
    }

    pub fn chrome(mut self, bg: Color, border: Color, radius_px: f32) -> Self {
        self.bg = bg;
        self.border_color = border;
        self.radius = LogicalPx(radius_px);
        self
    }

    pub fn material(mut self, attachment: MaterialAttachment) -> Self {
        self.material = Some(attachment);
        self
    }
}

impl From<ShaderCanvas> for Element {
    fn from(sc: ShaderCanvas) -> Self {
        Element::ShaderCanvas(sc)
    }
}
