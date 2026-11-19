//! DirectWrite 热路径 Shaped-Run Cache 像素坐标一致性与 Atlas 代际失效单测

use super::*;
use crate::atlas::GlyphTextureAtlas;
use crate::device::GpuDeviceContext;
use prism_math::{Color, LogicalPx, PhysicalPx, Point, ScaleFactor};

#[test]
fn shaped_run_cache_matches_uncached_coords_and_rebuilds_after_atlas_clear() {
    let gpu = GpuDeviceContext::create(true).expect("WARP GPU context");
    let mut atlas = GlyphTextureAtlas::create(&gpu.device).expect("Atlas");
    assert_eq!(atlas.generation(), 1);

    let mut cached_engine = DirectWriteTextEngine::new().expect("cached engine");
    let mut fresh_engine = DirectWriteTextEngine::new().expect("fresh engine");
    let mut fresh_atlas = GlyphTextureAtlas::create(&gpu.device).expect("fresh atlas");

    let scale = ScaleFactor::new(1.5);
    let origin_a = Point::new(PhysicalPx(14.4), PhysicalPx(22.6));
    let origin_b = Point::new(PhysicalPx(137.3), PhysicalPx(88.7));
    let sample = "Prism-Desk 微光夜璃 120Hz VSync 排版缓存验证 🚀";

    // 1. 纯文本首次 Miss，二次不同原点 Hit：像素坐标必须与全新未缓存排版 100% 一致
    let mut g_miss = Vec::new();
    cached_engine
        .shape_and_cache_glyphs_into(
            &gpu.context, &mut atlas, 1, sample, FontRole::UiRegular, LogicalPx(13.0), scale,
            origin_a, Some(LogicalPx(420.0)), false, &mut g_miss,
        )
        .expect("plain miss");
    assert!(!g_miss.is_empty());
    assert_eq!(cached_engine.shaped_cache_stats(), (0, 1, 1));

    let mut g_hit = Vec::new();
    cached_engine
        .shape_and_cache_glyphs_into(
            &gpu.context, &mut atlas, 2, sample, FontRole::UiRegular, LogicalPx(13.0), scale,
            origin_b, Some(LogicalPx(420.0)), false, &mut g_hit,
        )
        .expect("plain hit");
    assert_eq!(cached_engine.shaped_cache_stats(), (1, 1, 1));

    let mut g_uncached = Vec::new();
    fresh_engine
        .shape_and_cache_glyphs_into(
            &gpu.context, &mut fresh_atlas, 1, sample, FontRole::UiRegular, LogicalPx(13.0), scale,
            origin_b, Some(LogicalPx(420.0)), false, &mut g_uncached,
        )
        .expect("plain uncached");
    assert_eq!(g_hit.len(), g_uncached.len());
    for (a, b) in g_hit.iter().zip(g_uncached.iter()) {
        assert_eq!(a.dst_ltrb, b.dst_ltrb, "Cached plain glyph dst_ltrb diverged from uncached");
        assert_eq!(a.sampling_mode, b.sampling_mode);
        assert_eq!(a.color_override_pm, b.color_override_pm);
    }

    // 2. 富文本（含独立颜色/粗斜等宽）：不同原点 Hit 与未缓存 100% 一致，且改色必须触发 Miss
    let red = Color::from_rgba8(220, 38, 38, 255);
    let green = Color::from_rgba8(22, 163, 74, 255);
    let base_ink = Color::from_rgba8(240, 244, 248, 255);
    let make_spans = |accent: Color| {
        vec![
            RichTextSpan { text: "01 | ".into(), style: TextSpanStyle::default() },
            RichTextSpan {
                text: "fn ".into(),
                style: TextSpanStyle { bold: true, italic: false, mono: true, color: Some(accent) },
            },
            RichTextSpan {
                text: "main() { /* 微光 */ } 🚀".into(),
                style: TextSpanStyle { bold: false, italic: true, mono: false, color: None },
            },
        ]
    };

    let spans_red = make_spans(red);
    let mut r_miss = Vec::new();
    cached_engine
        .shape_and_cache_rich_glyphs_into(
            &gpu.context, &mut atlas, 3, &spans_red, FontRole::Mono, LogicalPx(11.0), base_ink,
            scale, origin_a, Some(LogicalPx(260.0)), false, &mut r_miss,
        )
        .expect("rich miss");
    assert_eq!(cached_engine.shaped_cache_stats(), (1, 2, 2));

    let mut r_hit = Vec::new();
    cached_engine
        .shape_and_cache_rich_glyphs_into(
            &gpu.context, &mut atlas, 4, &spans_red, FontRole::Mono, LogicalPx(11.0), base_ink,
            scale, origin_b, Some(LogicalPx(260.0)), false, &mut r_hit,
        )
        .expect("rich hit");
    assert_eq!(cached_engine.shaped_cache_stats(), (2, 2, 2));

    let mut r_uncached = Vec::new();
    fresh_engine
        .shape_and_cache_rich_glyphs_into(
            &gpu.context, &mut fresh_atlas, 2, &spans_red, FontRole::Mono, LogicalPx(11.0), base_ink,
            scale, origin_b, Some(LogicalPx(260.0)), false, &mut r_uncached,
        )
        .expect("rich uncached");
    assert_eq!(r_hit.len(), r_uncached.len());
    for (a, b) in r_hit.iter().zip(r_uncached.iter()) {
        assert_eq!(a.dst_ltrb, b.dst_ltrb, "Cached rich glyph dst_ltrb diverged from uncached");
        assert_eq!(a.color_override_pm, b.color_override_pm);
        assert_eq!(a.sampling_mode, b.sampling_mode);
    }

    // 改变 span.style.color 必须产生不同的缓存键并输出新颜色
    let spans_green = make_spans(green);
    let mut r_green = Vec::new();
    cached_engine
        .shape_and_cache_rich_glyphs_into(
            &gpu.context, &mut atlas, 5, &spans_green, FontRole::Mono, LogicalPx(11.0), base_ink,
            scale, origin_b, Some(LogicalPx(260.0)), false, &mut r_green,
        )
        .expect("rich green miss");
    assert_eq!(cached_engine.shaped_cache_stats(), (2, 3, 3));
    let green_pm = green.to_premultiplied_linear_array();
    assert!(
        r_green.iter().any(|g| {
            g.color_override_pm
                .map(|c| (c[1] - green_pm[1]).abs() < 1e-3 && (c[0] - green_pm[0]).abs() < 1e-3)
                .unwrap_or(false)
        }),
        "Changing RichTextSpan color must miss cache and emit updated color_override_pm"
    );

    // 3. Atlas clear_all_gpu() 后 generation 递增，旧排版缓存自动清零并安全重建有效 UV
    atlas.clear_all_gpu(&gpu.context);
    assert_eq!(atlas.generation(), 2);
    assert_eq!(atlas.entry_count(), 0);

    let mut g_rebuilt = Vec::new();
    cached_engine
        .shape_and_cache_glyphs_into(
            &gpu.context, &mut atlas, 6, sample, FontRole::UiRegular, LogicalPx(13.0), scale,
            origin_b, Some(LogicalPx(420.0)), false, &mut g_rebuilt,
        )
        .expect("rebuild after clear_all_gpu");
    assert_eq!(cached_engine.shaped_cache_stats(), (2, 4, 1));
    assert!(atlas.entry_count() > 0, "Rebuilt glyphs must re-populate fresh atlas");
    assert_eq!(g_rebuilt.len(), g_uncached.len());
    for (a, b) in g_rebuilt.iter().zip(g_uncached.iter()) {
        assert_eq!(a.dst_ltrb, b.dst_ltrb);
        assert!(a.uv_ltrb[2] > a.uv_ltrb[0] && a.uv_ltrb[3] > a.uv_ltrb[1]);
    }

    // 4. 量化 34 行代码预览富文本 60 帧动效热路径加速比（冷排版 vs Shaped-Run Cache 命中）
    let mut code_spans = Vec::with_capacity(136);
    for line_no in 1..=34usize {
        code_spans.push(RichTextSpan {
            text: format!("{line_no:02} | "),
            style: TextSpanStyle { bold: false, italic: false, mono: true, color: Some(base_ink) },
        });
        code_spans.push(RichTextSpan {
            text: "pub fn ".into(),
            style: TextSpanStyle { bold: true, italic: false, mono: true, color: Some(red) },
        });
        code_spans.push(RichTextSpan {
            text: format!("render_frame_{line_no}(dt: f32) -> u32 {{ /* line {line_no} */ }}\n"),
            style: TextSpanStyle { bold: false, italic: false, mono: true, color: Some(green) },
        });
    }
    let mut bench_buf = Vec::with_capacity(2048);
    let t_cold = std::time::Instant::now();
    for frame in 0..60u64 {
        bench_buf.clear();
        cached_engine.invalidate_shaped_cache();
        cached_engine
            .shape_and_cache_rich_glyphs_into(
                &gpu.context, &mut atlas, 100 + frame, &code_spans, FontRole::Mono, LogicalPx(11.0),
                base_ink, scale, Point::new(PhysicalPx(900.0 + frame as f32), PhysicalPx(96.0)),
                Some(LogicalPx(256.0)), false, &mut bench_buf,
            )
            .expect("bench cold");
    }
    let cold_us = t_cold.elapsed().as_micros();

    // 预热 1 帧后连续 60 帧不同原点命中缓存
    bench_buf.clear();
    cached_engine
        .shape_and_cache_rich_glyphs_into(
            &gpu.context, &mut atlas, 200, &code_spans, FontRole::Mono, LogicalPx(11.0),
            base_ink, scale, Point::new(PhysicalPx(900.0), PhysicalPx(96.0)),
            Some(LogicalPx(256.0)), false, &mut bench_buf,
        )
        .expect("bench warmup");
    let t_hot = std::time::Instant::now();
    for frame in 0..60u64 {
        bench_buf.clear();
        cached_engine
            .shape_and_cache_rich_glyphs_into(
                &gpu.context, &mut atlas, 201 + frame, &code_spans, FontRole::Mono, LogicalPx(11.0),
                base_ink, scale, Point::new(PhysicalPx(900.0 + frame as f32), PhysicalPx(96.0)),
                Some(LogicalPx(256.0)), false, &mut bench_buf,
            )
            .expect("bench hot");
    }
    let hot_us = t_hot.elapsed().as_micros();
    eprintln!(
        "[Shaped-Run Cache 34-line rich text x60 frames] cold={}us ({:.2}ms/frame) vs hot={}us ({:.3}ms/frame), speedup={:.1}x, glyphs/frame={}",
        cold_us,
        cold_us as f64 / 60_000.0,
        hot_us,
        hot_us as f64 / 60_000.0,
        (cold_us.max(1) as f64) / (hot_us.max(1) as f64),
        bench_buf.len()
    );
}
