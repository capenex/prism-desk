//! DirectWrite 多行命中测试、光学基线光标与无缝跨行选区单元测试

use super::DirectWriteTextEngine;
use crate::text_engine::FontRole;
use prism_math::{LogicalPx, ScaleFactor};

#[test]
fn single_line_cjk_latin_emoji_caret_and_hit_test_roundtrip() {
    let mut engine = DirectWriteTextEngine::new().expect("DirectWriteTextEngine");
    let scale = ScaleFactor::new(1.25);
    let text = "Hello 双子星 🚀✨ World";
    let font_sz = LogicalPx(15.0);
    let total_chars = text.chars().count();

    let mut prev_x = -1.0f32;
    for idx in 0..=total_chars {
        let (cx, cy, lh, baseline) = engine.caret_visual_metrics_wrapped(
            text,
            idx,
            FontRole::UiRegular,
            font_sz,
            None,
            scale,
        );
        assert!(lh >= font_sz.0, "line height {lh} must be >= font size");
        assert!(
            cy >= -0.5 && cy < lh * 0.35,
            "single line caret y={cy} should remain on line 0 (lh={lh})"
        );
        assert!(
            baseline > cy + font_sz.0 * 0.6 && baseline <= cy + lh + 0.5,
            "baseline {baseline} must lie inside visual line [{cy}, {}]",
            cy + lh
        );
        assert!(
            cx >= prev_x - 0.5,
            "caret x must be monotonic at char {idx}: prev={prev_x}, cur={cx}"
        );
        prev_x = cx;
    }

    // 在每个字符中点命中，必须精确映射到该字符或紧邻边界，且绝不因 Emoji UTF-16 代理对偏移
    for idx in 0..total_chars {
        let (x0, y0, lh) = engine.caret_rect_wrapped(
            text,
            idx,
            FontRole::UiRegular,
            font_sz,
            None,
            scale,
        );
        let (x1, _, _) = engine.caret_rect_wrapped(
            text,
            idx + 1,
            FontRole::UiRegular,
            font_sz,
            None,
            scale,
        );
        let probe_lead = x0 + (x1 - x0) * 0.2;
        let probe_trail = x0 + (x1 - x0) * 0.8;
        let hit_lead = engine.hit_test_point_wrapped(
            text,
            LogicalPx(probe_lead),
            LogicalPx(y0 + lh * 0.5),
            FontRole::UiRegular,
            font_sz,
            None,
            scale,
        );
        let hit_trail = engine.hit_test_point_wrapped(
            text,
            LogicalPx(probe_trail),
            LogicalPx(y0 + lh * 0.5),
            FontRole::UiRegular,
            font_sz,
            None,
            scale,
        );
        assert_eq!(hit_lead, idx, "leading hit mismatch for char {idx}");
        assert_eq!(hit_trail, idx + 1, "trailing hit mismatch for char {idx}");
    }
}

#[test]
fn hard_newlines_and_soft_wrap_caret_hit_test_and_seamless_selection_rects() {
    let mut engine = DirectWriteTextEngine::new().expect("DirectWriteTextEngine");
    let scale = ScaleFactor::new(1.5);
    let font_sz = LogicalPx(14.0);
    let max_w = Some(LogicalPx(180.0));
    let text = "第一行 Prism GPU\n第二行包含很长的中英文混排句子用来触发自动软折行 🚀✨\n第三行末尾";

    let total_h = engine.measure_text_height_wrapped(
        text,
        FontRole::UiRegular,
        font_sz,
        max_w,
        scale,
    );
    assert!(
        total_h.0 >= font_sz.0 * 3.5,
        "wrapped multiline text height {} should span >= 4 visual lines",
        total_h.0
    );

    let line2_start = text.chars().position(|c| c == '\n').expect("newline") + 1;
    let (x0, y0, lh0) = engine.caret_rect_wrapped(
        text,
        0,
        FontRole::UiRegular,
        font_sz,
        max_w,
        scale,
    );
    let (x2, y2, lh2) = engine.caret_rect_wrapped(
        text,
        line2_start,
        FontRole::UiRegular,
        font_sz,
        max_w,
        scale,
    );
    assert!(x0.abs() < 1.0 && x2.abs() < 1.0);
    assert!(
        y2 > y0 + lh0 * 0.7,
        "line 2 y={y2} must be below line 1 y={y0}"
    );

    // 点击第一行右侧空白处必须停在第一行末尾（换行符之前），绝不跳到第二行行首
    let hit_line1_end = engine.hit_test_point_wrapped(
        text,
        LogicalPx(175.0),
        LogicalPx(y0 + lh0 * 0.5),
        FontRole::UiRegular,
        font_sz,
        max_w,
        scale,
    );
    assert_eq!(hit_line1_end, line2_start - 1);

    // 点击第二行起始区域必须命中第二行
    let hit_line2 = engine.hit_test_point_wrapped(
        text,
        LogicalPx(2.0),
        LogicalPx(y2 + lh2 * 0.5),
        FontRole::UiRegular,
        font_sz,
        max_w,
        scale,
    );
    assert_eq!(hit_line2, line2_start);

    // 跨越硬换行与软折行的选区必须产出 >= 3 个逐行无缝拼接的选区矩形（0 缝隙、0 重叠）
    let total_chars = text.chars().count();
    let rects = engine.selection_rects_wrapped(
        text,
        3,
        total_chars - 2,
        FontRole::UiRegular,
        font_sz,
        max_w,
        scale,
    );
    assert!(
        rects.len() >= 3,
        "expected >= 3 wrapped selection lines, got {}",
        rects.len()
    );
    for pair in rects.windows(2) {
        let prev_bottom = pair[0].bottom().0;
        let next_top = pair[1].y.0;
        assert!(
            (next_top - prev_bottom).abs() < 0.01,
            "adjacent selection lines must stitch seamlessly (0 gap, 0 overlap): prev_bottom={prev_bottom}, next_top={next_top}"
        );
    }
    for r in &rects {
        assert!(r.width.0 > 1.0 && r.height.0 >= font_sz.0 * 0.9);
    }

    // 反向选区（start > end）必须与正向选区结果一致
    let rev_rects = engine.selection_rects_wrapped(
        text,
        total_chars - 2,
        3,
        FontRole::UiRegular,
        font_sz,
        max_w,
        scale,
    );
    assert_eq!(rects.len(), rev_rects.len());
}

#[test]
fn trailing_newline_places_caret_on_new_empty_line() {
    let mut engine = DirectWriteTextEngine::new().expect("DirectWriteTextEngine");
    let scale = ScaleFactor::new(1.0);
    let text = "Line1\n";
    let (_, y0, lh0, base0) = engine.caret_visual_metrics_wrapped(
        text,
        0,
        FontRole::Mono,
        LogicalPx(14.0),
        Some(LogicalPx(240.0)),
        scale,
    );
    let (x1, y1, lh1, base1) = engine.caret_visual_metrics_wrapped(
        text,
        text.chars().count(),
        FontRole::Mono,
        LogicalPx(14.0),
        Some(LogicalPx(240.0)),
        scale,
    );
    assert!(
        x1.abs() < 1.0,
        "caret after trailing newline should be at x=0, got {x1}"
    );
    assert!(
        y1 > y0 + lh0 * 0.7,
        "caret after trailing newline should advance to next line: y0={y0}, y1={y1}"
    );
    assert!(base0 > y0 && base1 > y1 && base1 <= y1 + lh1 + 0.5);
}

#[test]
fn empty_text_caret_visual_metrics_has_valid_baseline() {
    let mut engine = DirectWriteTextEngine::new().expect("DirectWriteTextEngine");
    let (x, top, lh, base) = engine.caret_visual_metrics_wrapped(
        "",
        0,
        FontRole::UiRegular,
        LogicalPx(14.0),
        Some(LogicalPx(300.0)),
        ScaleFactor::new(1.5),
    );
    assert_eq!(x, 0.0);
    assert_eq!(top, 0.0);
    assert!(lh >= 14.0);
    assert!(base > 9.0 && base <= lh + 0.5);
}
