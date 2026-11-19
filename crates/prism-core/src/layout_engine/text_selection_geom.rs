//! 文本选区一体化连通轮廓几何算法与光标光学样式辅助（供 `TextInput` / `TextArea` / `SelectableText` 共享）

use super::compositor::CompositorState;
use prism_math::{Color, Corners, LogicalPx, PhysicalPx, Rect, ScaleFactor};
use prism_renderer_d3d11::{PaintLayer, ScenePrimitiveList, SdfRectPrimitive};

/// 默认高级清透选区高亮底色（彻底消除暗底浑浊青灰）
#[inline]
pub(super) fn default_selection_bg(is_dark: bool) -> Color {
    if is_dark {
        Color::rgba(0.28, 0.58, 1.0, 0.28)
    } else {
        Color::rgba(0.18, 0.48, 0.98, 0.20)
    }
}

/// 根据前景文字亮度或主题明暗判定当前文本控件是否处于深色语义环境
#[inline]
pub(super) fn is_dark_text_context(theme_is_dark: bool, text_color: Color) -> bool {
    let lum = 0.2126 * text_color.r + 0.7152 * text_color.g + 0.0722 * text_color.b;
    theme_is_dark || lum > 0.55
}

/// 精修光标配色与极轻柔光：
/// - 深色模式：将强调色向纯白混合 55% 得到清亮高对比冰白/浅天蓝，并附带 `2.5px` 低透明柔光；
/// - 浅色模式：保持利落主题蓝/深墨色，无多余外光晕。
#[inline]
pub(super) fn resolve_caret_style(base_caret: Color, is_dark: bool) -> (Color, Color, f32) {
    if is_dark {
        let core = base_caret
            .lerp_linear(Color::WHITE, 0.55)
            .with_alpha(base_caret.a);
        let glow = base_caret.with_alpha(0.30 * base_caret.a);
        (core, glow, 2.5)
    } else {
        (base_caret, Color::TRANSPARENT, 0.0)
    }
}

/// 基于 DirectWrite 视觉行真实 `(line_top, line_h, baseline_y)` 计算光学居中且永不越界的光标逻辑矩形：
/// - 逻辑宽度收细至 `1.5px`
/// - 高度严格控制在 `1.10 * font_size` 且永不超出 `line_h`
/// - 视觉重心对齐字形本体中心（`baseline_y - 0.31 * font_size`），兼顾汉字字框与拉丁升降部
#[inline]
pub(super) fn compute_optical_caret_rect(
    caret_x: f32,
    line_top: f32,
    line_h: f32,
    baseline_y: f32,
    font_size: f32,
) -> Rect<LogicalPx> {
    let clamped_line_h = line_h.max(font_size);
    let caret_h = (font_size * 1.10).min(clamped_line_h);
    let optical_center = baseline_y - font_size * 0.34;
    let max_top = (line_top + clamped_line_h - caret_h).max(line_top);
    let caret_top = (optical_center - caret_h * 0.5).clamp(line_top, max_top);
    Rect::<LogicalPx>::from_xywh(caret_x, caret_top, 1.5, caret_h)
}

#[inline]
fn corner_radius_against_neighbor(
    edge_x: f32,
    is_left_edge: bool,
    neighbor: Option<Rect<LogicalPx>>,
    cur: Rect<LogicalPx>,
    neighbor_is_above: bool,
    radius: f32,
) -> f32 {
    let Some(nb) = neighbor else {
        return radius;
    };
    let vertical_gap = if neighbor_is_above {
        (cur.y.0 - nb.bottom().0).abs()
    } else {
        (nb.y.0 - cur.bottom().0).abs()
    };
    if vertical_gap > 1.5 {
        return radius;
    }

    let nb_l = nb.x.0;
    let nb_r = nb.right().0;
    const FLUSH_EPS: f32 = 1.5;

    if is_left_edge {
        if edge_x < nb_l - FLUSH_EPS {
            // 向邻行左侧探出的外露凸角：限制圆角不超过探出台阶宽度，避免在接缝处挖出小缺口
            radius.min(nb_l - edge_x)
        } else if edge_x <= nb_r + 0.5 {
            // 位于邻行水平覆盖区间内部或与左边缘平齐：直角无缝衔接
            0.0
        } else {
            radius
        }
    } else if edge_x > nb_r + FLUSH_EPS {
        radius.min(edge_x - nb_r)
    } else if edge_x >= nb_l - 0.5 {
        0.0
    } else {
        radius
    }
}

/// 计算多行连通选区的逐行四角独立圆角：
/// - 单行选区：四角统一 `radius`（默认 `3.0px`）；
/// - 多行连通选区：紧贴邻行水平覆盖区间内部或平齐边缘的内角置 `0.0px`，外露凸角保留柔和圆角，
///   形成类 macOS / VS Code / Zed 的一体化连通轮廓。
pub(super) fn compute_connected_selection_corners(
    rects: &[Rect<LogicalPx>],
    radius: f32,
) -> Vec<Corners<LogicalPx>> {
    let r = radius.max(0.0);
    let mut out = Vec::with_capacity(rects.len());
    for (i, &cur) in rects.iter().enumerate() {
        let prev = i.checked_sub(1).and_then(|idx| rects.get(idx)).copied();
        let next = rects.get(i + 1).copied();
        let left = cur.x.0;
        let right = cur.right().0;

        let tl = corner_radius_against_neighbor(left, true, prev, cur, true, r);
        let tr = corner_radius_against_neighbor(right, false, prev, cur, true, r);
        let br = corner_radius_against_neighbor(right, false, next, cur, false, r);
        let bl = corner_radius_against_neighbor(left, true, next, cur, false, r);

        out.push(Corners {
            top_left: LogicalPx(tl),
            top_right: LogicalPx(tr),
            bottom_right: LogicalPx(br),
            bottom_left: LogicalPx(bl),
        });
    }
    out
}

/// 将逻辑选区矩形序列转换为无缝物理像素 SDF 图元并合批发射（0 额外 DrawCall、0 行间缝隙、0 重叠亮带）
#[allow(clippy::too_many_arguments)]
pub(super) fn emit_connected_selection_rects(
    rects: &[Rect<LogicalPx>],
    origin_x: f32,
    origin_y: f32,
    clip_phys: Rect<PhysicalPx>,
    layer: PaintLayer,
    scale: ScaleFactor,
    comp: CompositorState,
    sel_color: Color,
    scene: &mut ScenePrimitiveList,
) {
    if rects.is_empty() {
        return;
    }
    let is_overlay = layer == PaintLayer::Overlay;
    let corners = compute_connected_selection_corners(rects, 3.0);

    let mut phys_rects: Vec<Rect<PhysicalPx>> = rects
        .iter()
        .map(|r| {
            Rect::<LogicalPx>::from_xywh(
                origin_x + r.x.0 * comp.scale,
                origin_y + r.y.0 * comp.scale,
                (r.width.0 * comp.scale).max(2.0),
                r.height.0 * comp.scale,
            )
            .snap_to_pixel(scale)
        })
        .collect();

    // 物理像素整数网格二次无缝锁边：消除 1.25x / 1.5x 缩放下独立取整造成的 1px 缝隙或双倍透明亮带
    for i in 1..phys_rects.len() {
        let logical_gap = (rects[i].y.0 - rects[i - 1].bottom().0).abs();
        if logical_gap <= 1.5 {
            let seam_y = phys_rects[i - 1].bottom().0;
            let cur_bottom = phys_rects[i].bottom().0;
            phys_rects[i].y = PhysicalPx(seam_y);
            phys_rects[i].height = PhysicalPx((cur_bottom - seam_y).max(1.0));
        }
    }

    for (phys, c) in phys_rects.into_iter().zip(corners) {
        let scaled_corners = Corners {
            top_left: LogicalPx(c.top_left.0 * comp.scale),
            top_right: LogicalPx(c.top_right.0 * comp.scale),
            bottom_right: LogicalPx(c.bottom_right.0 * comp.scale),
            bottom_left: LogicalPx(c.bottom_left.0 * comp.scale),
        };
        scene.sdf_rects.push(SdfRectPrimitive {
            layer,
            rect: phys,
            clip: clip_phys,
            radii: scaled_corners.to_physical_clamped(scale, phys),
            fill_top: sel_color,
            fill_bottom: sel_color,
            border_color: Color::TRANSPARENT,
            border_width: PhysicalPx::ZERO,
            immune_to_punch_hole: is_overlay,
            ..Default::default()
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_line_selection_rounds_all_four_corners() {
        let rects = [Rect::<LogicalPx>::from_xywh(10.0, 20.0, 120.0, 18.0)];
        let corners = compute_connected_selection_corners(&rects, 3.0);
        assert_eq!(corners.len(), 1);
        assert_eq!(corners[0], Corners::all(LogicalPx(3.0)));
    }

    #[test]
    fn two_line_prose_selection_flattens_interior_corners_and_rounds_convex_outer_corners() {
        // 第 1 行从中间起选 [120..300]，第 2 行从左边界起选 [0..200]，无缝拼接于 y=38
        let rects = [
            Rect::<LogicalPx>::from_xywh(120.0, 20.0, 180.0, 18.0),
            Rect::<LogicalPx>::from_xywh(0.0, 38.0, 200.0, 18.0),
        ];
        let c = compute_connected_selection_corners(&rects, 3.0);
        assert_eq!(c[0].top_left.0, 3.0);
        assert_eq!(c[0].top_right.0, 3.0);
        assert_eq!(c[0].bottom_left.0, 0.0); // 120 落在下一行 [0..200] 内部
        assert_eq!(c[0].bottom_right.0, 3.0); // 300 超出下一行 200

        assert_eq!(c[1].top_left.0, 3.0); // 0 探出上一行 120 左侧
        assert_eq!(c[1].top_right.0, 0.0); // 200 落在上一行 [120..300] 内部
        assert_eq!(c[1].bottom_left.0, 3.0);
        assert_eq!(c[1].bottom_right.0, 3.0);
    }

    #[test]
    fn code_block_flush_left_edge_has_zero_notches() {
        // 模拟 4 行代码块选区：首行缩进，后 3 行左对齐且右边缘长短不一
        let rects = [
            Rect::<LogicalPx>::from_xywh(30.0, 0.0, 220.0, 16.0),
            Rect::<LogicalPx>::from_xywh(0.0, 16.0, 210.0, 15.0),
            Rect::<LogicalPx>::from_xywh(0.0, 31.0, 280.0, 15.0),
            Rect::<LogicalPx>::from_xywh(0.0, 46.0, 140.0, 15.0),
        ];
        let c = compute_connected_selection_corners(&rects, 3.0);
        // 第 2..4 行平齐左边缘绝不产生圆角内凹缺口
        assert_eq!(c[1].top_left.0, 3.0);
        assert_eq!(c[1].bottom_left.0, 0.0);
        assert_eq!(c[2].top_left.0, 0.0);
        assert_eq!(c[2].bottom_left.0, 0.0);
        assert_eq!(c[3].top_left.0, 0.0);
        assert_eq!(c[3].bottom_left.0, 3.0);

        // 第 3 行向右突出 70px -> top_right / bottom_right 柔和圆角
        assert_eq!(c[2].top_right.0, 3.0);
        assert_eq!(c[2].bottom_right.0, 3.0);
        // 第 2 行右边界 210 落在上下行 [0..250] / [0..280] 内 -> 两个右角均置 0
        assert_eq!(c[1].top_right.0, 0.0);
        assert_eq!(c[1].bottom_right.0, 0.0);
    }

    #[test]
    fn optical_caret_stays_strictly_within_line_bounds_and_height_cap() {
        let r = compute_optical_caret_rect(42.0, 20.0, 20.0, 35.8, 13.8);
        assert_eq!(r.width.0, 1.5);
        assert!((r.height.0 - 13.8 * 1.10).abs() < 0.01);
        assert!(r.y.0 >= 20.0 && r.bottom().0 <= 40.0);
    }
}
