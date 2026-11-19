//! L3 轻量数据图表组件配方（100% 基于 `ShaderCanvas` + `Div` + `Text`，0 额外 DrawCall、0 新着色器）
//!
//! 提供 3 套深色/浅色通用的开箱即用图表组件：
//! - [`line_chart`]：平滑折线图（Catmull-Rom 细分、柔光渐变折线、参考网格线、等宽刻度、数据锚点）
//! - [`bar_chart`]：圆角柱状图（顶部微圆角渐变柱体、自动归一化高度、柱顶数值与底部居中标签）
//! - [`ring_gauge`]：环形进度仪表盘（高频短线段抗锯齿圆弧底轨 + 主题色渐变进度弧 + 中心大号等宽百分比）

use crate::theme::DesignTheme;
use prism_core::{Align, Div, Justify, ShaderCanvas, Text};
use prism_math::{Color, LogicalPx, Point, Rect};
use std::f32::consts::{FRAC_PI_2, TAU};

/// 平滑折线图配置参数。
#[derive(Debug, Clone)]
pub struct LineChartProps<'a> {
    pub title: Option<&'a str>,
    pub unit: Option<&'a str>,
    pub values: &'a [f32],
    pub height_px: f32,
    pub accent: Option<Color>,
}

/// 单个柱状图数据项。
#[derive(Debug, Clone, Copy)]
pub struct BarDatum<'a> {
    pub label: &'a str,
    pub value: f32,
}

/// 圆角柱状图配置参数。
#[derive(Debug, Clone)]
pub struct BarChartProps<'a> {
    pub title: Option<&'a str>,
    pub unit: Option<&'a str>,
    pub bars: &'a [BarDatum<'a>],
    pub height_px: f32,
    pub accent: Option<Color>,
}

/// 环形进度仪表盘配置参数。
#[derive(Debug, Clone)]
pub struct RingGaugeProps<'a> {
    pub title: Option<&'a str>,
    pub subtitle: &'a str,
    /// 进度比例 `0.0..=1.0`（自动钳制并屏蔽 NaN/Inf）
    pub ratio: f32,
    pub size_px: f32,
    pub thickness_px: f32,
    pub accent: Option<Color>,
}

#[derive(Debug, Clone)]
struct NormalizedSeries {
    norm: Vec<f32>,
    min_v: f64,
    max_v: f64,
    latest_v: Option<f64>,
}

fn normalize_line_values(values: &[f32]) -> NormalizedSeries {
    let finite: Vec<f64> = values
        .iter()
        .copied()
        .filter(|v| v.is_finite())
        .map(f64::from)
        .collect();
    if finite.is_empty() {
        return NormalizedSeries {
            norm: Vec::new(),
            min_v: 0.0,
            max_v: 0.0,
            latest_v: None,
        };
    }
    let mut min_v = finite[0];
    let mut max_v = finite[0];
    for &v in &finite[1..] {
        if v < min_v {
            min_v = v;
        }
        if v > max_v {
            max_v = v;
        }
    }
    let span = max_v - min_v;
    let norm = if !span.is_finite() || span <= 1e-12 {
        vec![0.5_f32; finite.len()]
    } else {
        finite
            .iter()
            .map(|&v| ((v - min_v) / span).clamp(0.0, 1.0) as f32)
            .collect()
    };
    NormalizedSeries {
        norm,
        min_v,
        max_v,
        latest_v: finite.last().copied(),
    }
}

fn normalize_bar_values(bars: &[BarDatum<'_>]) -> (Vec<f32>, f64) {
    let mut max_v = 0.0_f64;
    let mut clean = Vec::with_capacity(bars.len());
    for b in bars {
        let v = if b.value.is_finite() && b.value > 0.0 {
            f64::from(b.value)
        } else {
            0.0
        };
        if v > max_v {
            max_v = v;
        }
        clean.push(v);
    }
    if max_v <= 1e-12 || !max_v.is_finite() {
        return (vec![0.0_f32; bars.len()], 0.0);
    }
    let norms = clean
        .into_iter()
        .map(|v| (v / max_v).clamp(0.0, 1.0) as f32)
        .collect();
    (norms, max_v)
}

fn sanitize_ratio(ratio: f32) -> f32 {
    if ratio.is_finite() {
        ratio.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn format_metric(v: f64, unit: Option<&str>) -> String {
    let core = if !v.is_finite() {
        "--".to_string()
    } else {
        let abs = v.abs();
        if abs >= 1_000_000_000.0 {
            format!("{:.1}G", v / 1_000_000_000.0)
        } else if abs >= 1_000_000.0 {
            format!("{:.1}M", v / 1_000_000.0)
        } else if abs >= 10_000.0 {
            format!("{:.1}k", v / 1_000.0)
        } else if (v - v.round()).abs() < 0.05 {
            format!("{:.0}", v)
        } else {
            format!("{:.1}", v)
        }
    };
    match unit {
        Some(u) if !u.is_empty() && core != "--" => format!("{core}{u}"),
        _ => core,
    }
}

/// 估算等宽字体文本逻辑宽度，用于 `CanvasPainter::draw_mono_label` 居中对齐。
fn estimate_mono_width(text: &str, font_size: f32) -> f32 {
    text.chars()
        .map(|c| if c.is_ascii() { 0.58 } else { 1.02 })
        .sum::<f32>()
        * font_size
}

/// Catmull-Rom 单调安全样条插值（钳制在相邻段纵坐标包络内，杜绝尖峰过冲）。
fn sample_smooth_y(pts: &[(f32, f32)], idx: usize, t: f32) -> f32 {
    let n = pts.len();
    let y0 = pts[idx.saturating_sub(1)].1;
    let y1 = pts[idx].1;
    let y2 = pts[(idx + 1).min(n - 1)].1;
    let y3 = pts[(idx + 2).min(n - 1)].1;
    let t2 = t * t;
    let t3 = t2 * t;
    let raw = 0.5
        * ((2.0 * y1)
            + (-y0 + y2) * t
            + (2.0 * y0 - 5.0 * y1 + 4.0 * y2 - y3) * t2
            + (-y0 + 3.0 * y1 - 3.0 * y2 + y3) * t3);
    let lo = y1.min(y2);
    let hi = y1.max(y2);
    raw.clamp(lo, hi)
}

/// 平滑折线图：支持多点数据序列、柔光渐变折线、水平参考网格线、顶部/底部 `mono` 数值刻度标签与数据锚点圆点。
pub fn line_chart(theme: &DesignTheme, props: &LineChartProps<'_>) -> Div {
    let series = normalize_line_values(props.values);
    let accent = props.accent.unwrap_or(theme.semantic.accent);
    let accent_hi = if theme.is_light {
        accent.lerp_linear(Color::from_rgba8(14, 165, 233, 255), 0.32)
    } else {
        accent.lerp_linear(Color::from_rgba8(165, 243, 252, 255), 0.35)
    };
    let grid_col = if theme.is_light {
        Color::rgba(0.06, 0.09, 0.16, 0.09)
    } else {
        Color::rgba(0.88, 0.94, 1.0, 0.10)
    };
    let label_col = theme.semantic.text_muted;
    let dot_core = if theme.is_light {
        Color::WHITE
    } else {
        Color::from_rgba8(15, 23, 42, 255)
    };

    let height_px = if props.height_px.is_finite() {
        props.height_px.clamp(72.0, 480.0)
    } else {
        136.0
    };
    let unit = props.unit.map(str::to_string);
    let top_label = if series.norm.is_empty() {
        "--".to_string()
    } else {
        format_metric(series.max_v, unit.as_deref())
    };
    let bot_label = if series.norm.is_empty() {
        "--".to_string()
    } else {
        format_metric(series.min_v, unit.as_deref())
    };
    let latest_text = series
        .latest_v
        .map(|v| format_metric(v, unit.as_deref()))
        .unwrap_or_else(|| "--".to_string());

    let norm_points = series.norm;
    let canvas = ShaderCanvas::new(move |p| {
        let w = p.bounds_logical.width.0.max(16.0);
        let h = p.bounds_logical.height.0.max(16.0);
        let pad_l = 48.0_f32.min(w * 0.28);
        let pad_r = 12.0;
        let pad_t = 14.0;
        let pad_b = 14.0;
        let plot_w = (w - pad_l - pad_r).max(4.0);
        let plot_h = (h - pad_t - pad_b).max(4.0);

        // 3 条水平参考网格线（顶 / 中 / 底）
        for step in 0..3 {
            let gy = pad_t + plot_h * (step as f32 * 0.5);
            p.draw_line(
                Point::new(LogicalPx(pad_l), LogicalPx(gy)),
                Point::new(LogicalPx(pad_l + plot_w), LogicalPx(gy)),
                1.0,
                grid_col,
            );
        }
        // 顶部/底部等宽刻度标签
        p.draw_mono_label(
            Point::new(LogicalPx(2.0), LogicalPx((pad_t - 6.0).max(0.0))),
            top_label.as_str(),
            10.5,
            label_col,
        );
        p.draw_mono_label(
            Point::new(LogicalPx(2.0), LogicalPx((pad_t + plot_h - 6.0).max(0.0))),
            bot_label.as_str(),
            10.5,
            label_col,
        );

        if norm_points.is_empty() {
            return;
        }
        let coords: Vec<(f32, f32)> = if norm_points.len() == 1 {
            vec![(pad_l + plot_w * 0.5, pad_t + plot_h * (1.0 - norm_points[0]))]
        } else {
            let denom = (norm_points.len() - 1) as f32;
            norm_points
                .iter()
                .enumerate()
                .map(|(i, &ny)| {
                    let x = pad_l + plot_w * (i as f32 / denom);
                    let y = pad_t + plot_h * (1.0 - ny.clamp(0.0, 1.0));
                    (x, y)
                })
                .collect()
        };

        // 折线柔光底层 + 锐利主折线（每段 6 子步平滑样条）
        if coords.len() >= 2 {
            let sub_steps = 6usize;
            let total_segs = (coords.len() - 1) * sub_steps;
            let mut prev = coords[0];
            let mut seg_idx = 0usize;
            for i in 0..(coords.len() - 1) {
                let (x0, _) = coords[i];
                let (x1, _) = coords[i + 1];
                for s in 1..=sub_steps {
                    let t = s as f32 / sub_steps as f32;
                    let nx = x0 + (x1 - x0) * t;
                    let ny = sample_smooth_y(&coords, i, t);
                    let g0 = seg_idx as f32 / total_segs.max(1) as f32;
                    let g1 = (seg_idx + 1) as f32 / total_segs.max(1) as f32;
                    let c0 = accent.lerp_linear(accent_hi, g0);
                    let c1 = accent.lerp_linear(accent_hi, g1);
                    let p0 = Point::new(LogicalPx(prev.0), LogicalPx(prev.1));
                    let p1 = Point::new(LogicalPx(nx), LogicalPx(ny));
                    p.draw_gradient_line(p0, p1, 6.0, c0.with_alpha(0.18), c1.with_alpha(0.22));
                    p.draw_gradient_line(p0, p1, 2.2, c0, c1);
                    prev = (nx, ny);
                    seg_idx += 1;
                }
            }
        }

        // 数据锚点圆点（外环柔光 + 主题色实心 + 中心高光点）
        let last_idx = coords.len().saturating_sub(1);
        for (i, &(x, y)) in coords.iter().enumerate() {
            let t = if last_idx == 0 {
                1.0
            } else {
                i as f32 / last_idx as f32
            };
            let dot_col = accent.lerp_linear(accent_hi, t);
            let outer_r = if i == last_idx { 6.5 } else { 4.2 };
            let r = if i == last_idx { 3.6 } else { 2.6 };
            p.fill_rounded_rect(
                Rect::<LogicalPx>::from_xywh(x - outer_r, y - outer_r, outer_r * 2.0, outer_r * 2.0),
                outer_r,
                dot_col.with_alpha(0.24),
                dot_col.with_alpha(0.14),
            );
            p.fill_rounded_rect(
                Rect::<LogicalPx>::from_xywh(x - r, y - r, r * 2.0, r * 2.0),
                r,
                dot_col,
                dot_col,
            );
            if i == last_idx {
                let ir = 1.4;
                p.fill_rounded_rect(
                    Rect::<LogicalPx>::from_xywh(x - ir, y - ir, ir * 2.0, ir * 2.0),
                    ir,
                    dot_core,
                    dot_core,
                );
            }
        }
    })
    .height(height_px);

    let mut root = Div::col().gap(8.0).width_full();
    if let Some(title) = props.title {
        root = root.child(
            Div::row()
                .justify(Justify::SpaceBetween)
                .align(Align::Center)
                .child(Text::new(title).size(12.5).semibold().color(theme.semantic.text_primary))
                .child(Text::new(latest_text).size(12.0).mono().color(accent)),
        );
    }
    root.child(canvas)
}

/// 圆角柱状图：支持标签 + 数值、顶部微圆角渐变柱体、自动归一化高度与底部居中标签。
pub fn bar_chart(theme: &DesignTheme, props: &BarChartProps<'_>) -> Div {
    let (norms, max_v) = normalize_bar_values(props.bars);
    let accent = props.accent.unwrap_or(theme.semantic.accent);
    let bar_top = if theme.is_light {
        accent.lerp_linear(Color::WHITE, 0.08)
    } else {
        accent.lerp_linear(Color::from_rgba8(186, 230, 253, 255), 0.22)
    };
    let bar_bottom = accent.with_alpha(if theme.is_light { 0.42 } else { 0.34 });
    let grid_col = if theme.is_light {
        Color::rgba(0.06, 0.09, 0.16, 0.09)
    } else {
        Color::rgba(0.88, 0.94, 1.0, 0.10)
    };
    let val_col = theme.semantic.text_secondary;
    let height_px = if props.height_px.is_finite() {
        props.height_px.clamp(68.0, 480.0)
    } else {
        118.0
    };

    let unit = props.unit.map(str::to_string);
    let value_labels: Vec<String> = props
        .bars
        .iter()
        .map(|b| {
            let v = if b.value.is_finite() {
                f64::from(b.value.max(0.0))
            } else {
                0.0
            };
            format_metric(v, unit.as_deref())
        })
        .collect();
    let max_badge = if props.bars.is_empty() {
        "--".to_string()
    } else {
        format!("max {}", format_metric(max_v, unit.as_deref()))
    };

    let canvas = ShaderCanvas::new(move |p| {
        let w = p.bounds_logical.width.0.max(16.0);
        let h = p.bounds_logical.height.0.max(16.0);
        let pad_x = 8.0;
        let pad_t = 20.0;
        let pad_b = 4.0;
        let plot_w = (w - pad_x * 2.0).max(4.0);
        let plot_h = (h - pad_t - pad_b).max(4.0);

        for step in 0..3 {
            let gy = pad_t + plot_h * (step as f32 * 0.5);
            p.draw_line(
                Point::new(LogicalPx(pad_x), LogicalPx(gy)),
                Point::new(LogicalPx(pad_x + plot_w), LogicalPx(gy)),
                1.0,
                grid_col,
            );
        }

        let count = norms.len();
        if count == 0 {
            return;
        }
        let slot_w = plot_w / count as f32;
        let bar_w = (slot_w * 0.56).clamp(8.0, 38.0);
        let radius = (bar_w * 0.24).clamp(2.0, 6.0);

        for (i, &n) in norms.iter().enumerate() {
            let cx = pad_x + slot_w * (i as f32 + 0.5);
            let bar_h = (plot_h * n.clamp(0.0, 1.0)).max(if n > 0.0 { 4.0 } else { 2.0 });
            let x = cx - bar_w * 0.5;
            let y = pad_t + plot_h - bar_h;
            p.fill_rounded_rect(
                Rect::<LogicalPx>::from_xywh(x, y, bar_w, bar_h),
                radius,
                bar_top,
                bar_bottom,
            );
            if let Some(lbl) = value_labels.get(i) {
                let lw = estimate_mono_width(lbl, 10.0);
                let lx = (cx - lw * 0.5).clamp(2.0, (w - lw - 2.0).max(2.0));
                let ly = (y - 15.0).max(1.0);
                p.draw_mono_label(Point::new(LogicalPx(lx), LogicalPx(ly)), lbl.as_str(), 10.0, val_col);
            }
        }
    })
    .height(height_px);

    let mut label_row = Div::row().width_full().padding_xy(8.0, 0.0);
    for bar in props.bars {
        label_row = label_row.child(
            Div::row()
                .width(1.0)
                .flex_grow(1.0)
                .justify(Justify::Center)
                .child(Text::new(bar.label).size(11.0).color(theme.semantic.text_muted)),
        );
    }

    let mut root = Div::col().gap(6.0).width_full();
    if let Some(title) = props.title {
        root = root.child(
            Div::row()
                .justify(Justify::SpaceBetween)
                .align(Align::Center)
                .child(Text::new(title).size(12.5).semibold().color(theme.semantic.text_primary))
                .child(Text::new(max_badge).size(11.5).mono().color(theme.semantic.text_muted)),
        );
    }
    root.child(canvas).child(label_row)
}

/// 环形进度仪表盘：高频短线段抗锯齿绘制底轨与主题色进度弧，中心配大号等宽（`tnum`）百分比数字与副标题。
pub fn ring_gauge(theme: &DesignTheme, props: &RingGaugeProps<'_>) -> Div {
    let ratio = sanitize_ratio(props.ratio);
    let accent = props.accent.unwrap_or(theme.semantic.accent);
    let accent_end = if theme.is_light {
        accent.lerp_linear(Color::from_rgba8(16, 185, 129, 255), 0.32)
    } else {
        accent.lerp_linear(Color::from_rgba8(125, 211, 252, 255), 0.38)
    };
    // 底轨采用与卡片基色融合的不透明实心色，确保相邻短线段胶囊端点重叠处 100% 均匀零接缝/珠链感
    let track_col = if theme.is_light {
        Color::from_rgba8(218, 226, 238, 255)
    } else {
        Color::from_rgba8(34, 43, 60, 255)
    };
    let pct_col = theme.semantic.text_primary;
    let sub_col = theme.semantic.text_muted;

    let size_px = if props.size_px.is_finite() {
        props.size_px.clamp(84.0, 320.0)
    } else {
        142.0
    };
    let thickness = if props.thickness_px.is_finite() {
        props.thickness_px.clamp(4.0, size_px * 0.22)
    } else {
        10.0
    };
    let pct_text = format!("{}%", (ratio * 100.0).round() as u32);
    let subtitle = props.subtitle.to_string();

    let canvas = ShaderCanvas::new(move |p| {
        let w = p.bounds_logical.width.0.max(24.0);
        let h = p.bounds_logical.height.0.max(24.0);
        let cx = w * 0.5;
        let cy = h * 0.5;
        let radius = (w.min(h) * 0.5 - thickness * 0.75 - 4.0).max(12.0);
        let start_angle = -FRAC_PI_2;

        // 1. 72 段高频短线段抗锯齿完整圆环底轨（实心不透明，杜绝半透明胶囊重叠斑纹）
        let track_segs = 72usize;
        for i in 0..track_segs {
            let a0 = start_angle + TAU * (i as f32 / track_segs as f32);
            let a1 = start_angle + TAU * ((i + 1) as f32 / track_segs as f32);
            p.draw_line(
                Point::new(LogicalPx(cx + a0.cos() * radius), LogicalPx(cy + a0.sin() * radius)),
                Point::new(LogicalPx(cx + a1.cos() * radius), LogicalPx(cy + a1.sin() * radius)),
                thickness,
                track_col,
            );
        }

        // 2. 主题色高频短线段渐变进度弧（两端自动呈现圆润抗锯齿端帽）
        if ratio > 0.002 {
            let arc_segs = ((ratio * 96.0).ceil() as usize).clamp(4, 96);
            let sweep = TAU * ratio;
            for i in 0..arc_segs {
                let t0 = i as f32 / arc_segs as f32;
                let t1 = (i + 1) as f32 / arc_segs as f32;
                let a0 = start_angle + sweep * t0;
                let a1 = start_angle + sweep * t1;
                let p0 = Point::new(LogicalPx(cx + a0.cos() * radius), LogicalPx(cy + a0.sin() * radius));
                let p1 = Point::new(LogicalPx(cx + a1.cos() * radius), LogicalPx(cy + a1.sin() * radius));
                let c0 = accent.lerp_linear(accent_end, t0);
                let c1 = accent.lerp_linear(accent_end, t1);
                p.draw_gradient_line(p0, p1, thickness, c0, c1);
            }
        }

        // 3. 中心大号等宽 (tnum) 百分比数字与副标题
        let pct_font = (radius * 0.44).clamp(16.0, 30.0);
        let pct_w = estimate_mono_width(&pct_text, pct_font);
        let pct_x = (cx - pct_w * 0.5).max(4.0);
        let pct_y = cy - pct_font * 0.72;
        p.draw_mono_label(
            Point::new(LogicalPx(pct_x), LogicalPx(pct_y)),
            pct_text.as_str(),
            pct_font,
            pct_col,
        );

        if !subtitle.is_empty() {
            let sub_font = (radius * 0.20).clamp(10.0, 12.0);
            let sub_w = estimate_mono_width(&subtitle, sub_font);
            let sub_x = (cx - sub_w * 0.5).max(4.0);
            let sub_y = cy + pct_font * 0.36;
            p.draw_mono_label(
                Point::new(LogicalPx(sub_x), LogicalPx(sub_y)),
                subtitle.as_str(),
                sub_font,
                sub_col,
            );
        }
    })
    .height(size_px);

    let mut root = Div::col().gap(6.0).width_full();
    if let Some(title) = props.title {
        root = root.child(
            Div::row()
                .justify(Justify::SpaceBetween)
                .align(Align::Center)
                .child(Text::new(title).size(12.5).semibold().color(theme.semantic.text_primary))
                .child(Text::new(format!("{:.0}%", ratio * 100.0)).size(11.5).mono().color(accent)),
        );
    }
    root.child(canvas)
}

#[cfg(test)]
#[path = "charts_tests.rs"]
mod tests;
