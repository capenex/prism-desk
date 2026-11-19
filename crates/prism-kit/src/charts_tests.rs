use super::*;
use crate::theme::StylePreset;
use prism_core::{render_element_headless_png, Div, Element, ThemeId, UiContext};
use prism_math::ScaleFactor;

#[test]
fn charts_handle_empty_single_and_extreme_values_without_panic_or_nan() {
    let theme = StylePreset::default().resolve(None);

    // 1. LineChart: 空数据、全 NaN、单点、常数、极大极小值
    for case in [
        &[][..],
        &[f32::NAN, f32::INFINITY, f32::NEG_INFINITY][..],
        &[42.0][..],
        &[7.0, 7.0, 7.0][..],
        &[-1e30, 0.0, 1e30][..],
        &[f32::MIN, f32::MAX][..],
    ] {
        let s = normalize_line_values(case);
        for &v in &s.norm {
            assert!(v.is_finite() && (0.0..=1.0).contains(&v), "invalid norm {v}");
        }
        let _div = line_chart(
            &theme,
            &LineChartProps {
                title: Some("Line Edge"),
                unit: Some("ms"),
                values: case,
                height_px: 120.0,
                accent: None,
            },
        );
    }

    // 2. BarChart: 空数据、单柱、负值/NaN/Inf/极大值
    let edge_bars = [
        BarDatum { label: "NaN", value: f32::NAN },
        BarDatum { label: "Neg", value: -50.0 },
        BarDatum { label: "Inf", value: f32::INFINITY },
        BarDatum { label: "Max", value: 1e20 },
    ];
    let (norms, max_v) = normalize_bar_values(&edge_bars);
    assert!(max_v.is_finite() && max_v > 0.0);
    for &n in &norms {
        assert!(n.is_finite() && (0.0..=1.0).contains(&n));
    }

    // 3. RingGauge: NaN / 负值 / 超 1.0 / 0.0 / 1.0
    for r in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -0.5, 0.0, 0.5, 1.0, 99.0] {
        let sr = sanitize_ratio(r);
        assert!(sr.is_finite() && (0.0..=1.0).contains(&sr));
    }

    // 4. 真实离屏执行全部边界图表回调，确认 GPU 路径 0 panic / 0 NaN
    let edge_root: Element = Div::col()
        .width_full()
        .height_full()
        .gap(8.0)
        .padding_all(8.0)
        .child(line_chart(
            &theme,
            &LineChartProps {
                title: Some("Empty"),
                unit: Some("ms"),
                values: &[],
                height_px: 80.0,
                accent: None,
            },
        ))
        .child(line_chart(
            &theme,
            &LineChartProps {
                title: Some("Single"),
                unit: None,
                values: &[42.0],
                height_px: 80.0,
                accent: None,
            },
        ))
        .child(bar_chart(
            &theme,
            &BarChartProps {
                title: Some("Extreme"),
                unit: Some("%"),
                bars: &edge_bars,
                height_px: 80.0,
                accent: None,
            },
        ))
        .child(ring_gauge(
            &theme,
            &RingGaugeProps {
                title: Some("NaN Gauge"),
                subtitle: "EDGE",
                ratio: f32::NAN,
                size_px: 96.0,
                thickness_px: 8.0,
                accent: None,
            },
        ))
        .into();

    let mut ctx = UiContext::new(ThemeId::InkNight);
    let tmp = std::env::temp_dir().join(format!("prism_charts_edge_{}.png", std::process::id()));
    render_element_headless_png(&edge_root, &mut ctx, 420, 480, ScaleFactor::new(1.0), true, &tmp)
        .expect("edge charts must render cleanly");
    let _ = std::fs::remove_file(&tmp);
}
